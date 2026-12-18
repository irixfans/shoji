//! `maceaud.sys`: the wave-out driver for the O2's MACE audio interface, as winmm's `mmdrv.dll` drives a kernel
//! wave device (`\Device\WaveOut0`, device control codes for format, state, position and volume, buffers as
//! pended writes). The chip logic and the buffer queue are in `mace-audio`; this is the NT glue.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null_mut};

use crime::nt_io::Window;
use mace_audio::{Audio, Block, Bus, Format, InitError, Input, Player, Recorder, SHARED_ALIGN, SHARED_BYTES, WINDOW};
use mmio::Io;
use ntglue::*;

const NAME: &str = "maceaud";

const FILE_DEVICE_WAVE_IN: u32 = 0x25;
const FILE_DEVICE_WAVE_OUT: u32 = 0x26;
const STATUS_DEVICE_BUSY: NtStatus = 0x8000_0011u32 as i32;
const STATUS_NOT_SUPPORTED: NtStatus = 0xc000_00bbu32 as i32;
const STATUS_INSUFFICIENT_RESOURCES: NtStatus = 0xc000_009au32 as i32;
const STATUS_PENDING: NtStatus = 0x103;
const IO_SOUND_INCREMENT: i8 = 8;
const SL_PENDING_RETURNED: u8 = 1;
const SL_CONTROL: usize = 3;
const SL_FILE_OBJECT: usize = 24;
/// `Parameters.Create.SecurityContext`, and its `DesiredAccess`.
const SL_SECURITY_CONTEXT: usize = 4;
const SC_DESIRED_ACCESS: usize = 8;
const FILE_WRITE_DATA: u32 = 2;
const FILE_APPEND_DATA: u32 = 4;

const fn ctl(func: u32, access: u32) -> u32 {
    0x1d << 16 | access << 14 | func << 2
}
const READ: u32 = 1;
const WRITE: u32 = 2;
const QUERY_FORMAT: u32 = ctl(1, READ);
const SET_FORMAT: u32 = ctl(2, WRITE);
const GET_CAPABILITIES: u32 = ctl(3, READ);
const SET_STATE: u32 = ctl(4, WRITE);
const GET_STATE: u32 = ctl(5, WRITE);
const GET_POSITION: u32 = ctl(6, WRITE);
const SET_VOLUME: u32 = ctl(7, READ);
const GET_VOLUME: u32 = ctl(8, READ);
/// This driver's own codes (function numbers from 0x800, which `ntddsnd.h` leaves to drivers; `sgiaudio` has the same four): DAC2's volume on the
/// wave-out device, and the recording input on the wave-in device as 0 for the line input and 1 for the microphone.
const SET_VOLUME2: u32 = ctl(0x800, READ);
const GET_VOLUME2: u32 = ctl(0x801, READ);
const SET_SOURCE: u32 = ctl(0x802, READ);
const GET_SOURCE: u32 = ctl(0x803, READ);

const WAVE_DD_STOP: u32 = 1;
const WAVE_DD_PLAY: u32 = 2;
const WAVE_DD_RECORD: u32 = 3;
const WAVE_DD_RESET: u32 = 4;
const WAVE_DD_IDLE: u32 = 0;
const WAVE_DD_STOPPED: u32 = 1;
const WAVE_DD_PLAYING: u32 = 2;

/// A packed `WAVEINCAPSW`: the same without the support word.
const IN_CAPS_LEN: usize = 78;
/// A packed `WAVEOUTCAPSW`: ids, version, 32 characters of name, formats, channels, support.
const CAPS_LEN: usize = 82;
const CAPS_NAME: &str = "SGI O2 Audio (MACE, AD1843)";
/// Every PCM format of the 11.025, 22.05 and 44.1 kHz groups the structure can name; the codec does the
/// rest (4 to 48 kHz) through format queries.
const CAPS_FORMATS: u32 = 0xfff;
/// WAVECAPS_VOLUME | WAVECAPS_LRVOLUME
const CAPS_SUPPORT: u32 = 0xc;

/// The window `Window` maps, with the delay the codec code needs.
struct Win(Window);

impl Io for Win {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.0.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.0.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.0.sync()
    }
}

impl Bus for Win {
    fn stall_us(&mut self, us: u32) {
        unsafe { KeStallExecutionProcessor(us) }
    }
}

#[repr(C, align(8))]
struct Dpc([u8; 32]);

/// Non-zero first word: the statics land in `.data`, since the image check refuses `.bss`.
struct Globals {
    #[allow(dead_code)]
    magic: u32,
    dpc: Dpc,
    interrupt: *mut c_void,
    /// The capture channel's interrupt, which only queues the same DPC.
    rec_interrupt: *mut c_void,
    /// The file object that opened the device for playing.
    owner: *mut c_void,
    /// The wave-in device object, and the file object that set its format (the one recording).
    in_dev: *mut c_void,
    in_owner: *mut c_void,
}

static mut G: Globals = Globals { magic: 0x4155_4431, dpc: Dpc([0; 32]), interrupt: null_mut(), rec_interrupt: null_mut(), owner: null_mut(), in_dev: null_mut(), in_owner: null_mut() };
#[link_section = ".data"]
static mut PLAYER: MaybeUninit<Player<Win>> = MaybeUninit::zeroed();
#[link_section = ".data"]
static mut RECORDER: MaybeUninit<Recorder> = MaybeUninit::zeroed();

fn g() -> &'static mut Globals {
    unsafe { &mut *addr_of_mut!(G) }
}

fn player() -> &'static mut Player<Win> {
    unsafe { (*addr_of_mut!(PLAYER)).assume_init_mut() }
}

fn recorder() -> &'static mut Recorder {
    unsafe { (*addr_of_mut!(RECORDER)).assume_init_mut() }
}

#[repr(C)]
struct DeviceDescription {
    version: u32,
    master: u8,
    scatter_gather: u8,
    demand_mode: u8,
    auto_initialize: u8,
    dma_32bit: u8,
    ignore_count: u8,
    reserved: [u8; 2],
    bus_number: u32,
    dma_channel: u32,
    interface_type: u32,
    dma_width: u32,
    dma_speed: u32,
    maximum_length: u32,
    dma_port: u32,
}

type Isr = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u8;
type Deferred = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void);

extern "C" {
    fn IoCreateDevice(driver: *mut c_void, ext: u32, name: *const UnicodeString, ty: u32, chars: u32, excl: u8, out: *mut *mut c_void) -> NtStatus;
    fn IoCreateSymbolicLink(link: *const UnicodeString, target: *const UnicodeString) -> NtStatus;
    fn KeInitializeDpc(dpc: *mut c_void, routine: Deferred, ctx: *mut c_void);
    fn KeInsertQueueDpc(dpc: *mut c_void, a: *mut c_void, b: *mut c_void) -> u8;
    fn IoConnectInterrupt(
        object: *mut *mut c_void, isr: Isr, ctx: *mut c_void, lock: *mut c_void, vector: u32, irql: u8, sync_irql: u8, mode: u32, share: u8,
        affinity: u32, floating: u8,
    ) -> NtStatus;
    fn KeSynchronizeExecution(interrupt: *mut c_void, routine: unsafe extern "C" fn(*mut c_void) -> u8, ctx: *mut c_void) -> u8;
    fn MmUnmapIoSpace(va: *mut c_void, len: u32);
    fn HalGetAdapter(desc: *const DeviceDescription, map_registers: *mut u32) -> *mut c_void;
    fn HalAllocateCommonBuffer(adapter: *mut c_void, len: u32, logical: *mut i64, cached: u8) -> *mut c_void;
    fn HalGetInterruptVector(iface: u32, bus: u32, level: u32, vector: u32, irql: *mut u8, affinity: *mut u32) -> u32;
}

/// Runs `f` with the audio interrupt held off, which is how the driver shares the player with its own
/// interrupt routine; the deferred routine and every dispatch routine come through here.
unsafe fn locked<F: FnOnce(&mut Player<Win>) -> R, R>(f: F) -> R {
    struct Call<F, R> {
        f: Option<F>,
        r: Option<R>,
    }
    unsafe extern "C" fn run<F: FnOnce(&mut Player<Win>) -> R, R>(c: *mut c_void) -> u8 {
        let c = &mut *(c as *mut Call<F, R>);
        if let Some(f) = c.f.take() {
            let pl = player();
            c.r = Some(f(pl));
            if pl.has_done() || recorder().has_done() {
                KeInsertQueueDpc(g().dpc.0.as_mut_ptr().cast(), null_mut(), null_mut());
            }
        }
        1
    }
    let mut call = Call { f: Some(f), r: None };
    KeSynchronizeExecution(g().interrupt, run::<F, R>, &mut call as *mut Call<F, R> as *mut c_void);
    call.r.unwrap_unchecked()
}

unsafe fn finish(irp: *mut c_void, status: NtStatus, info: u32, boost: i8) -> NtStatus {
    let p = irp as *mut u8;
    *p.add(IRP_STATUS).cast::<i32>() = status;
    *p.add(IRP_INFORMATION).cast::<u32>() = info;
    IofCompleteRequest(irp, boost);
    status
}

/// Completes every buffer the player has finished with.
unsafe fn complete_done() {
    while let Some(d) = locked(|pl| pl.take_done()) {
        finish(d.tag as *mut c_void, SUCCESS, d.bytes, IO_SOUND_INCREMENT);
    }
}

/// Completes every buffer the recorder has filled.
unsafe fn complete_recorded() {
    while let Some(d) = locked(|_| recorder().take_done()) {
        finish(d.tag as *mut c_void, SUCCESS, d.bytes, IO_SOUND_INCREMENT);
    }
}

/// The capture ring's half-full condition follows the ring level too: off until the DPC has emptied it.
unsafe extern "C" fn isr_rec(_int: *mut c_void, _ctx: *mut c_void) -> u8 {
    let pl = player();
    if !pl.audio.rec_isr_pending() {
        return 0;
    }
    pl.audio.rec_disarm();
    KeInsertQueueDpc(g().dpc.0.as_mut_ptr().cast(), null_mut(), null_mut());
    1
}

unsafe extern "C" fn isr(_int: *mut c_void, _ctx: *mut c_void) -> u8 {
    let pl = player();
    if !pl.audio.isr_pending() {
        return 0;
    }
    // the condition follows the ring level and would fire again at once: off until the DPC has fed the ring
    pl.audio.disarm();
    KeInsertQueueDpc(g().dpc.0.as_mut_ptr().cast(), null_mut(), null_mut());
    1
}

unsafe extern "C" fn dpc(_d: *mut c_void, _ctx: *mut c_void, _a: *mut c_void, _b: *mut c_void) {
    if locked(|pl| pl.audio.faulted()) {
        say(NAME, "memory error on the playback channel, stream reset");
        locked(|pl| pl.reset());
    } else {
        locked(|pl| pl.pump());
    }
    let before = locked(|_| recorder().overruns());
    locked(|pl| recorder().service(&mut pl.audio));
    if locked(|_| recorder().overruns()) != before {
        say(NAME, "capture FIFO overflow, channel reset and restarted");
    }
    complete_done();
    complete_recorded();
}

unsafe fn stack(irp: *mut c_void) -> *mut u8 {
    *(irp as *mut u8).add(IRP_STACK).cast::<*mut u8>()
}

unsafe fn sysbuf(irp: *mut c_void) -> *mut u8 {
    *(irp as *mut u8).add(IRP_SYSTEM_BUFFER).cast::<*mut u8>()
}

unsafe extern "C" fn dispatch_create(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    if dev == g().in_dev {
        // the recording is claimed by the file that sets the format: mmdrv opens this device read-only for every question too
        return finish(irp, SUCCESS, 0, 0);
    }
    let sp = stack(irp);
    let ctx = *sp.add(SL_SECURITY_CONTEXT).cast::<*const u8>();
    let want = *ctx.add(SC_DESIRED_ACCESS).cast::<u32>();
    let fo = *sp.add(SL_FILE_OBJECT).cast::<*mut c_void>();
    // mmdrv opens with read access to ask questions and with write access to play
    if want & (FILE_WRITE_DATA | FILE_APPEND_DATA) != 0 {
        if !g().owner.is_null() {
            return finish(irp, STATUS_DEVICE_BUSY, 0, 0);
        }
        g().owner = fo;
        locked(|pl| pl.reset());
    }
    finish(irp, SUCCESS, 0, 0)
}

unsafe extern "C" fn dispatch_cleanup(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let fo = *stack(irp).add(SL_FILE_OBJECT).cast::<*mut c_void>();
    if dev == g().in_dev {
        if fo == g().in_owner {
            locked(|pl| recorder().reset(&mut pl.audio));
            complete_recorded();
            g().in_owner = null_mut();
        }
        return finish(irp, SUCCESS, 0, 0);
    }
    if fo == g().owner {
        locked(|pl| pl.reset());
        complete_done();
        g().owner = null_mut();
    }
    finish(irp, SUCCESS, 0, 0)
}

unsafe extern "C" fn dispatch_close(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    finish(irp, SUCCESS, 0, 0)
}

unsafe extern "C" fn dispatch_write(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let sp = stack(irp);
    let len = *sp.add(SL_LENGTH).cast::<u32>();
    let data = sysbuf(irp);
    // the buffer may finish playing before this routine returns: pending first
    *sp.add(SL_CONTROL) |= SL_PENDING_RETURNED;
    let tag = irp as usize;
    let ok = locked(|pl| {
        let ok = pl.submit(tag, data, len);
        if ok {
            pl.pump();
        }
        ok
    });
    if !ok {
        *sp.add(SL_CONTROL) &= !SL_PENDING_RETURNED;
        let st = if len % locked(|pl| pl.format().align()) != 0 || len == 0 { INVALID_PARAMETER } else { STATUS_INSUFFICIENT_RESOURCES };
        return finish(irp, st, 0, 0);
    }
    STATUS_PENDING
}

unsafe extern "C" fn dispatch_read(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let sp = stack(irp);
    let len = *sp.add(SL_LENGTH).cast::<u32>();
    let data = sysbuf(irp);
    *sp.add(SL_CONTROL) |= SL_PENDING_RETURNED;
    let tag = irp as usize;
    let ok = locked(|pl| {
        let rec = recorder();
        let ok = rec.submit(tag, data, len);
        if ok {
            rec.pump(&mut pl.audio);
        }
        ok
    });
    if !ok {
        *sp.add(SL_CONTROL) &= !SL_PENDING_RETURNED;
        let st = if len % recorder().format().align() != 0 || len == 0 { INVALID_PARAMETER } else { STATUS_INSUFFICIENT_RESOURCES };
        return finish(irp, st, 0, 0);
    }
    STATUS_PENDING
}

/// A `PCMWAVEFORMAT` (or the front of a `WAVEFORMATEX`): tag, channels, rate, bytes a second, block align, bits.
unsafe fn parse_format(p: *const u8, len: u32) -> Option<Format> {
    if len < 16 {
        return None;
    }
    let u16_at = |o: usize| u16::from_le_bytes([*p.add(o), *p.add(o + 1)]);
    let u32_at = |o: usize| u32::from_le_bytes([*p.add(o), *p.add(o + 1), *p.add(o + 2), *p.add(o + 3)]);
    let f = Format { channels: u16_at(2), bits: u16_at(14), rate: u32_at(4) };
    let pcm = u16_at(0) == 1 && matches!(f.channels, 1 | 2) && matches!(f.bits, 8 | 16);
    (pcm && u16_at(12) as u32 == f.align() && Audio::<Win>::rate_ok(f.rate)).then_some(f)
}

unsafe fn put(irp: *mut c_void, out_len: u32, bytes: &[u8]) -> NtStatus {
    let n = bytes.len().min(out_len as usize);
    core::ptr::copy_nonoverlapping(bytes.as_ptr(), sysbuf(irp), n);
    finish(irp, SUCCESS, n as u32, 0)
}

/// The control codes of the wave-in device: format, capabilities, record, stop and reset, and the position.
unsafe fn control_in(irp: *mut c_void) -> NtStatus {
    let sp = stack(irp);
    let out_len = *sp.add(SL_LENGTH).cast::<u32>();
    let in_len = *sp.add(SL_IN_LEN).cast::<u32>();
    let code = *sp.add(SL_CODE).cast::<u32>();
    let fo = *sp.add(SL_FILE_OBJECT).cast::<*mut c_void>();
    let buf = sysbuf(irp);
    let word = || if in_len >= 4 { Some(*buf.cast::<u32>()) } else { None };
    match code {
        QUERY_FORMAT => match parse_format(buf, in_len) {
            Some(_) => finish(irp, SUCCESS, 0, 0),
            None => finish(irp, STATUS_NOT_SUPPORTED, 0, 0),
        },
        SET_FORMAT => {
            let Some(f) = parse_format(buf, in_len) else { return finish(irp, STATUS_NOT_SUPPORTED, 0, 0) };
            if !g().in_owner.is_null() && g().in_owner != fo {
                return finish(irp, STATUS_DEVICE_BUSY, 0, 0);
            }
            if !locked(|pl| recorder().set_format(&mut pl.audio, f)) {
                return finish(irp, STATUS_DEVICE_BUSY, 0, 0);
            }
            g().in_owner = fo;
            finish(irp, SUCCESS, 0, 0)
        }
        GET_CAPABILITIES => {
            let mut c = [0u8; IN_CAPS_LEN];
            c[4..8].copy_from_slice(&0x0100u32.to_le_bytes());
            for (i, b) in CAPS_NAME.bytes().take(31).enumerate() {
                c[8 + 2 * i] = b;
            }
            c[72..76].copy_from_slice(&CAPS_FORMATS.to_le_bytes());
            c[76..78].copy_from_slice(&2u16.to_le_bytes());
            put(irp, out_len, &c)
        }
        SET_STATE => match word() {
            Some(WAVE_DD_RECORD) => {
                locked(|pl| recorder().start(&mut pl.audio));
                finish(irp, SUCCESS, 0, 0)
            }
            Some(WAVE_DD_STOP) => {
                locked(|pl| recorder().stop(&mut pl.audio));
                complete_recorded();
                finish(irp, SUCCESS, 0, 0)
            }
            Some(WAVE_DD_RESET) => {
                locked(|pl| recorder().reset(&mut pl.audio));
                complete_recorded();
                finish(irp, SUCCESS, 0, 0)
            }
            _ => finish(irp, INVALID_DEVICE_REQUEST, 0, 0),
        },
        SET_SOURCE => match word() {
            Some(0) => {
                locked(|pl| pl.audio.set_input(Input::Line));
                finish(irp, SUCCESS, 0, 0)
            }
            Some(1) => {
                locked(|pl| pl.audio.set_input(Input::Mic));
                finish(irp, SUCCESS, 0, 0)
            }
            _ => finish(irp, INVALID_PARAMETER, 0, 0),
        },
        GET_SOURCE => {
            let mic = locked(|pl| pl.audio.input() == Input::Mic);
            put(irp, out_len, &(mic as u32).to_le_bytes())
        }
        GET_POSITION => {
            let (bytes, align) = locked(|_| (recorder().bytes(), recorder().format().align()));
            let mut b = [0u8; 8];
            b[..4].copy_from_slice(&((bytes / align as u64) as u32).to_le_bytes());
            b[4..].copy_from_slice(&(bytes as u32).to_le_bytes());
            put(irp, out_len, &b)
        }
        _ => finish(irp, INVALID_DEVICE_REQUEST, 0, 0),
    }
}

unsafe extern "C" fn dispatch_control(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    if dev == g().in_dev {
        return control_in(irp);
    }
    let sp = stack(irp);
    let out_len = *sp.add(SL_LENGTH).cast::<u32>();
    let in_len = *sp.add(SL_IN_LEN).cast::<u32>();
    let code = *sp.add(SL_CODE).cast::<u32>();
    let buf = sysbuf(irp);
    let word = || if in_len >= 4 { Some(*buf.cast::<u32>()) } else { None };
    match code {
        QUERY_FORMAT => match parse_format(buf, in_len) {
            Some(_) => finish(irp, SUCCESS, 0, 0),
            None => finish(irp, STATUS_NOT_SUPPORTED, 0, 0),
        },
        SET_FORMAT => match parse_format(buf, in_len) {
            Some(f) if locked(|pl| pl.set_format(f)) => finish(irp, SUCCESS, 0, 0),
            Some(_) => finish(irp, STATUS_DEVICE_BUSY, 0, 0),
            None => finish(irp, STATUS_NOT_SUPPORTED, 0, 0),
        },
        GET_CAPABILITIES => {
            let mut c = [0u8; CAPS_LEN];
            c[4..8].copy_from_slice(&0x0100u32.to_le_bytes());
            for (i, b) in CAPS_NAME.bytes().take(31).enumerate() {
                c[8 + 2 * i] = b;
            }
            c[72..76].copy_from_slice(&CAPS_FORMATS.to_le_bytes());
            c[76..78].copy_from_slice(&2u16.to_le_bytes());
            c[78..82].copy_from_slice(&CAPS_SUPPORT.to_le_bytes());
            put(irp, out_len, &c)
        }
        SET_STATE => match word() {
            Some(WAVE_DD_STOP) => {
                locked(|pl| pl.pause());
                finish(irp, SUCCESS, 0, 0)
            }
            Some(WAVE_DD_PLAY) => {
                locked(|pl| pl.resume());
                finish(irp, SUCCESS, 0, 0)
            }
            Some(WAVE_DD_RESET) => {
                locked(|pl| pl.reset());
                complete_done();
                finish(irp, SUCCESS, 0, 0)
            }
            _ => finish(irp, INVALID_DEVICE_REQUEST, 0, 0),
        },
        GET_STATE => {
            let s = locked(|pl| if pl.is_idle() { WAVE_DD_IDLE } else if pl.is_paused() { WAVE_DD_STOPPED } else { WAVE_DD_PLAYING });
            put(irp, out_len, &s.to_le_bytes())
        }
        GET_POSITION => {
            let (frames, align) = locked(|pl| (pl.played(), pl.format().align()));
            let mut b = [0u8; 8];
            b[..4].copy_from_slice(&(frames as u32).to_le_bytes());
            b[4..].copy_from_slice(&((frames as u32).wrapping_mul(align)).to_le_bytes());
            put(irp, out_len, &b)
        }
        SET_VOLUME => {
            if in_len < 8 {
                return finish(irp, INVALID_PARAMETER, 0, 0);
            }
            let (l, r) = (*buf.cast::<u32>(), *buf.add(4).cast::<u32>());
            locked(|pl| pl.audio.set_volume(l, r));
            finish(irp, SUCCESS, 0, 0)
        }
        GET_VOLUME => {
            let (l, r) = locked(|pl| pl.audio.volume());
            let mut b = [0u8; 8];
            b[..4].copy_from_slice(&l.to_le_bytes());
            b[4..].copy_from_slice(&r.to_le_bytes());
            put(irp, out_len, &b)
        }
        SET_VOLUME2 => {
            if in_len < 8 {
                return finish(irp, INVALID_PARAMETER, 0, 0);
            }
            let (l, r) = (*buf.cast::<u32>(), *buf.add(4).cast::<u32>());
            locked(|pl| pl.audio.set_volume2(l, r));
            finish(irp, SUCCESS, 0, 0)
        }
        GET_VOLUME2 => {
            let (l, r) = locked(|pl| pl.audio.volume2());
            let mut b = [0u8; 8];
            b[..4].copy_from_slice(&l.to_le_bytes());
            b[4..].copy_from_slice(&r.to_le_bytes());
            put(irp, out_len, &b)
        }
        _ => finish(irp, INVALID_DEVICE_REQUEST, 0, 0),
    }
}

/// Reads the CRIME ID through a short-lived mapping to choose the byte-order rule this image follows.
unsafe fn detect_byte_order() -> bool {
    let va = MmMapIoSpace(crime::BASE as i64, 0x1000, 0);
    if va.is_null() {
        say(NAME, "cannot map CRIME");
        return false;
    }
    let rule = crime::rule::init_at(&mut Win(Window { va: va.cast(), pa_base: crime::BASE }), crime::BASE);
    MmUnmapIoSpace(va, 0x1000);
    if let Err(id) = rule {
        say_hex(NAME, "CRIME ID matches no byte-order rule, high word ", Some((id >> 32) as u32));
        say_hex(NAME, "CRIME ID matches no byte-order rule, low word ", Some(id as u32));
    }
    rule.is_ok()
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    if !detect_byte_order() {
        return UNSUCCESSFUL;
    }
    let regs = MmMapIoSpace(mace_audio::BASE as i64, WINDOW, 0);
    if regs.is_null() {
        say(NAME, "cannot map the MACE audio block");
        return UNSUCCESSFUL;
    }

    // MACE reads the rings as a bus master: a common buffer, 32 KiB aligned
    let desc = DeviceDescription {
        version: 0,
        master: 1,
        scatter_gather: 1,
        demand_mode: 0,
        auto_initialize: 0,
        dma_32bit: 1,
        ignore_count: 0,
        reserved: [0; 2],
        bus_number: 0,
        dma_channel: 0,
        interface_type: 0,
        dma_width: 0,
        dma_speed: 0,
        maximum_length: SHARED_BYTES as u32,
        dma_port: 0,
    };
    let mut regs_count = 0u32;
    let adapter = HalGetAdapter(&desc, &mut regs_count);
    let len = (SHARED_BYTES + SHARED_ALIGN) as u32;
    let mut logical = 0i64;
    let va = if adapter.is_null() { null_mut() } else { HalAllocateCommonBuffer(adapter, len, &mut logical, 0) };
    if va.is_null() || logical as u64 + len as u64 > 1 << 32 {
        say(NAME, "no common buffer below 4 GiB");
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    let skew = (SHARED_ALIGN as u32 - logical as u32 % SHARED_ALIGN as u32) % SHARED_ALIGN as u32;
    say_hex(NAME, "ring block at bus address ", Some(logical as u32 + skew));
    let blk = Block { va: va.cast::<u8>().add(skew as usize), bus: logical as u32 + skew };

    let mut audio = Audio::new(Win(Window { va: regs.cast(), pa_base: mace_audio::BASE }), mace_audio::BASE, blk);
    match audio.init() {
        Ok(rev) => say_hex(NAME, "AD1843 revision ", Some(rev as u32)),
        Err(e) => {
            say(NAME, match e {
                InitError::NoCodec => "no codec on the MACE serial link",
                InitError::NotReady => "codec still busy after reset",
                InitError::PowerUp => "codec did not power up",
            });
            return NO_SUCH_DEVICE;
        }
    }
    (*addr_of_mut!(PLAYER)).write(Player::new(audio));
    (*addr_of_mut!(RECORDER)).write(Recorder::new(Format { channels: 2, bits: 16, rate: mace_audio::RATE_MAX }));

    // the playback 1 threshold is MACE ISA bit 4, bus level 32 + 4 for the HAL
    let (mut irql, mut affinity) = (0u8, 0u32);
    let vector = HalGetInterruptVector(0, 0, 0, 32 + 4, &mut irql, &mut affinity);
    if vector == 0 {
        say(NAME, "no interrupt vector for the playback channel");
        return UNSUCCESSFUL;
    }
    let d = g().dpc.0.as_mut_ptr().cast::<c_void>();
    KeInitializeDpc(d, dpc, null_mut());
    let st = IoConnectInterrupt(&mut g().interrupt, isr, null_mut(), null_mut(), vector, irql, irql, 0, 0, affinity, 0);
    if st != SUCCESS {
        say_hex(NAME, "cannot connect the interrupt, status ", Some(st as u32));
        return st;
    }

    // the capture threshold is MACE ISA bit 2, bus level 32 + 2
    let (mut rirql, mut raffinity) = (0u8, 0u32);
    let rvector = HalGetInterruptVector(0, 0, 0, 32 + 2, &mut rirql, &mut raffinity);
    if rvector == 0 {
        say(NAME, "no interrupt vector for the capture channel");
        return UNSUCCESSFUL;
    }
    let st = IoConnectInterrupt(&mut g().rec_interrupt, isr_rec, null_mut(), null_mut(), rvector, rirql, rirql, 0, 0, raffinity, 0);
    if st != SUCCESS {
        say_hex(NAME, "cannot connect the capture interrupt, status ", Some(st as u32));
        return st;
    }

    let mut u = UnicodeString { length: 0, max: 0, buffer: null_mut() };
    RtlInitUnicodeString(&mut u, wstr!("\\Device\\WaveOut0"));
    let mut dev: *mut c_void = null_mut();
    let st = IoCreateDevice(driver, 0, &u, FILE_DEVICE_WAVE_OUT, 0, 0, &mut dev);
    if st != SUCCESS {
        say_hex(NAME, "cannot create the device, status ", Some(st as u32));
        return st;
    }
    let mut link = UnicodeString { length: 0, max: 0, buffer: null_mut() };
    RtlInitUnicodeString(&mut link, wstr!("\\DosDevices\\WaveOut0"));
    let st = IoCreateSymbolicLink(&link, &u);
    if st != SUCCESS {
        say_hex(NAME, "cannot create the symbolic link, status ", Some(st as u32));
        return st;
    }
    let p = dev as *mut u8;
    *p.add(DEV_FLAGS).cast::<u32>() |= DO_BUFFERED_IO;
    *p.add(DEV_FLAGS).cast::<u32>() &= !DO_DEVICE_INITIALIZING;

    let mut iu = UnicodeString { length: 0, max: 0, buffer: null_mut() };
    RtlInitUnicodeString(&mut iu, wstr!("\\Device\\WaveIn0"));
    let mut idev: *mut c_void = null_mut();
    let st = IoCreateDevice(driver, 0, &iu, FILE_DEVICE_WAVE_IN, 0, 0, &mut idev);
    if st != SUCCESS {
        say_hex(NAME, "cannot create the wave-in device, status ", Some(st as u32));
        return st;
    }
    let mut ilink = UnicodeString { length: 0, max: 0, buffer: null_mut() };
    RtlInitUnicodeString(&mut ilink, wstr!("\\DosDevices\\WaveIn0"));
    let st = IoCreateSymbolicLink(&ilink, &iu);
    if st != SUCCESS {
        say_hex(NAME, "cannot create the wave-in symbolic link, status ", Some(st as u32));
        return st;
    }
    let ip = idev as *mut u8;
    *ip.add(DEV_FLAGS).cast::<u32>() |= DO_BUFFERED_IO;
    *ip.add(DEV_FLAGS).cast::<u32>() &= !DO_DEVICE_INITIALIZING;
    g().in_dev = idev;

    let mf = driver.cast::<u8>().add(DRV_MAJOR_FUNCTION).cast::<usize>();
    *mf.add(IRP_MJ_CREATE) = dispatch_create as *const () as usize;
    *mf.add(IRP_MJ_CLOSE) = dispatch_close as *const () as usize;
    *mf.add(IRP_MJ_CLEANUP) = dispatch_cleanup as *const () as usize;
    *mf.add(IRP_MJ_WRITE) = dispatch_write as *const () as usize;
    *mf.add(IRP_MJ_READ) = dispatch_read as *const () as usize;
    *mf.add(IRP_MJ_DEVICE_CONTROL) = dispatch_control as *const () as usize;
    say(NAME, "ready");
    SUCCESS
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

const _: () = assert!(size_of::<DeviceDescription>() == 40);
