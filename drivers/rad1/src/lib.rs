//! `rad1.sys`: the wave-out driver for the RAD1 audio ASIC, as winmm's `mmdrv.dll` drives a kernel wave device
//! (`\Device\WaveOut0`, device control codes for format, state, position and volume, buffers as pended writes). The chip
//! logic and the buffer queue are in `rad1`; this is the NT glue. The chip has no interrupt, so a 10 ms timer's deferred
//! routine feeds the ring.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null_mut, read_volatile, write_volatile};

use mmio::Io;
use ntglue::*;
use rad1::{Board, Bus, Chip, Dma, Format, Lanes, Player, Recorder, BAR0_BYTES, DEVICE, DMA_BYTES, START_RATE, VENDOR};

const NAME: &str = "rad1";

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
const CAPS_NAME: &str = "SGI Octane Audio (RAD1)";
const CAPS_NAME_MEDIAIO: &str = "SGI MediaIO Audio (RAD1)";
const CAPS_NAME_PCI: &str = "SGI PCI Digital Audio (RAD1)";
/// Every PCM format of the 11.025, 22.05 and 44.1 kHz groups the structure can name; the clock generators do the
/// rest through format queries.
const CAPS_FORMATS: u32 = 0xfff;
/// WAVECAPS_VOLUME | WAVECAPS_LRVOLUME
const CAPS_SUPPORT: u32 = 0xc;

const PCI_BUS: u32 = 5;
const PCI_CONFIGURATION: u32 = 4;
const TICK_MS: i32 = 10;

/// The mapped BAR0: a register offset given to the chip code is an offset into it.
struct Win;

impl Io for Win {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        if bytes != 4 {
            return 0;
        }
        unsafe { read_volatile(g().regs.add(pa as usize).cast::<u32>()) as u64 }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        if bytes == 4 {
            unsafe { write_volatile(g().regs.add(pa as usize).cast::<u32>(), v as u32) }
        }
    }
    fn sync(&mut self) {}
}

impl Bus for Win {
    fn stall_us(&mut self, us: u32) {
        unsafe { KeStallExecutionProcessor(us) }
    }
}

#[repr(C, align(8))]
struct Dpc([u8; 32]);

#[repr(C, align(8))]
struct Timer([u8; 40]);

/// Non-zero first word: the statics land in `.data`, since the image check refuses `.bss`.
struct Globals {
    #[allow(dead_code)]
    magic: u32,
    dpc: Dpc,
    timer: Timer,
    lock: u32,
    /// The mapped BAR0.
    regs: *mut u8,
    /// The file object that opened the device for playing.
    owner: *mut c_void,
    /// The wave-in device object, and the file object that set its format (the one recording).
    in_dev: *mut c_void,
    in_owner: *mut c_void,
    /// The board, which picks the name the device reports.
    board: Board,
}

static mut G: Globals = Globals { magic: 0x5241_4431, dpc: Dpc([0; 32]), timer: Timer([0; 40]), lock: 0, regs: null_mut(), owner: null_mut(), in_dev: null_mut(), in_owner: null_mut(), board: Board::Octane };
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

type Deferred = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void);

extern "C" {
    fn IoCreateDevice(driver: *mut c_void, ext: u32, name: *const UnicodeString, ty: u32, chars: u32, excl: u8, out: *mut *mut c_void) -> NtStatus;
    fn IoCreateSymbolicLink(link: *const UnicodeString, target: *const UnicodeString) -> NtStatus;
    fn KeInitializeDpc(dpc: *mut c_void, routine: Deferred, ctx: *mut c_void);
    fn KeInitializeTimerEx(t: *mut c_void, ty: u32);
    fn KeSetTimerEx(t: *mut c_void, due: i64, period: i32, dpc: *mut c_void) -> u8;
    fn KeInitializeSpinLock(lock: *mut u32);
    fn KeAcquireSpinLockRaiseToDpc(lock: *mut u32) -> u8;
    fn KeReleaseSpinLock(lock: *mut u32, old: u8);
    fn KeAcquireSpinLockAtDpcLevel(lock: *mut u32);
    fn KeReleaseSpinLockFromDpcLevel(lock: *mut u32);
    fn ExFreePool(p: *mut c_void);
    fn HalGetAdapter(desc: *const DeviceDescription, map_registers: *mut u32) -> *mut c_void;
    fn HalAllocateCommonBuffer(adapter: *mut c_void, len: u32, logical: *mut i64, cached: u8) -> *mut c_void;
    fn HalAssignSlotResources(
        registry: *mut c_void, class: *mut c_void, driver: *mut c_void, device: *mut c_void, bus_type: u32, bus: u32, slot: u32,
        resources: *mut *mut c_void,
    ) -> NtStatus;
}

/// Runs `f` with the player's lock held: the dispatch routines and the timer's deferred routine share it.
unsafe fn locked<R>(f: impl FnOnce(&mut Player<Win>) -> R) -> R {
    let lock = addr_of_mut!(G.lock);
    let old = KeAcquireSpinLockRaiseToDpc(lock);
    let r = f(player());
    KeReleaseSpinLock(lock, old);
    r
}

/// Runs `f` on the recorder and the chip it shares with the player, with the same lock.
unsafe fn locked_rec<R>(f: impl FnOnce(&mut Recorder, &mut Chip<Win>) -> R) -> R {
    let lock = addr_of_mut!(G.lock);
    let old = KeAcquireSpinLockRaiseToDpc(lock);
    let r = f(recorder(), &mut player().chip);
    KeReleaseSpinLock(lock, old);
    r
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
    while let Some(d) = locked_rec(|rec, _| rec.take_done()) {
        finish(d.tag as *mut c_void, SUCCESS, d.bytes, IO_SOUND_INCREMENT);
    }
}

/// The 10 ms tick: the chip has no interrupt, so the output ring is topped up, the input ring emptied and finished buffers
/// completed from here.
unsafe extern "C" fn tick(_d: *mut c_void, _ctx: *mut c_void, _a: *mut c_void, _b: *mut c_void) {
    let lock = addr_of_mut!(G.lock);
    KeAcquireSpinLockAtDpcLevel(lock);
    player().pump();
    recorder().pump(&mut player().chip);
    KeReleaseSpinLockFromDpcLevel(lock);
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
            locked_rec(|rec, chip| rec.reset(chip));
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
    let ok = locked_rec(|rec, chip| {
        let ok = rec.submit(tag, data, len);
        if ok {
            rec.pump(chip);
        }
        ok
    });
    if !ok {
        *sp.add(SL_CONTROL) &= !SL_PENDING_RETURNED;
        let st = if len % locked_rec(|rec, _| rec.format().align()) != 0 || len == 0 { INVALID_PARAMETER } else { STATUS_INSUFFICIENT_RESOURCES };
        return finish(irp, st, 0, 0);
    }
    complete_recorded();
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
    (pcm && u16_at(12) as u32 == f.align() && Player::<Win>::rate_ok(f.rate)).then_some(f)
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
            // the analog pair shares one clock generator: a recording cannot change the rate under a playing stream
            let (idle, rate) = locked(|pl| (pl.is_idle(), pl.format().rate));
            let ok = (idle || rate == f.rate) && locked_rec(|rec, chip| rec.set_format(chip, f));
            if !ok {
                return finish(irp, STATUS_DEVICE_BUSY, 0, 0);
            }
            g().in_owner = fo;
            finish(irp, SUCCESS, 0, 0)
        }
        GET_CAPABILITIES => {
            let mut c = [0u8; IN_CAPS_LEN];
            c[4..8].copy_from_slice(&0x0100u32.to_le_bytes());
            let name = match g().board {
                Board::MediaIo => CAPS_NAME_MEDIAIO,
                _ => CAPS_NAME,
            };
            for (i, b) in name.bytes().take(31).enumerate() {
                c[8 + 2 * i] = b;
            }
            c[72..76].copy_from_slice(&CAPS_FORMATS.to_le_bytes());
            c[76..78].copy_from_slice(&2u16.to_le_bytes());
            put(irp, out_len, &c)
        }
        SET_STATE => match word() {
            Some(WAVE_DD_RECORD) => {
                locked_rec(|rec, chip| rec.start(chip));
                finish(irp, SUCCESS, 0, 0)
            }
            Some(WAVE_DD_STOP) => {
                locked_rec(|rec, chip| rec.stop(chip));
                complete_recorded();
                finish(irp, SUCCESS, 0, 0)
            }
            Some(WAVE_DD_RESET) => {
                locked_rec(|rec, chip| rec.reset(chip));
                complete_recorded();
                finish(irp, SUCCESS, 0, 0)
            }
            _ => finish(irp, INVALID_DEVICE_REQUEST, 0, 0),
        },
        GET_POSITION => {
            let (bytes, align) = locked_rec(|rec, _| (rec.bytes(), rec.format().align()));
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
            let name = match g().board {
                Board::MediaIo => CAPS_NAME_MEDIAIO,
                Board::Pci => CAPS_NAME_PCI,
                Board::Octane => CAPS_NAME,
            };
            for (i, b) in name.bytes().take(31).enumerate() {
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
            locked(|pl| pl.set_volume(l, r));
            finish(irp, SUCCESS, 0, 0)
        }
        GET_VOLUME => {
            let (l, r) = locked(|pl| pl.volume());
            let mut b = [0u8; 8];
            b[..4].copy_from_slice(&l.to_le_bytes());
            b[4..].copy_from_slice(&r.to_le_bytes());
            put(irp, out_len, &b)
        }
        _ => finish(irp, INVALID_DEVICE_REQUEST, 0, 0),
    }
}

/// The first RAD1 on PCI bus 0: its slot and revision byte.
unsafe fn find() -> Option<(u32, u8)> {
    let mut cfg = [0u32; 64];
    for slot in 0..8 {
        let n = HalGetBusData(PCI_CONFIGURATION, 0, slot, cfg.as_mut_ptr().cast(), 256);
        if n >= 0x14 && cfg[0] as u16 == VENDOR && (cfg[0] >> 16) as u16 == DEVICE {
            return Some((slot, cfg[2] as u8));
        }
    }
    None
}

/// Has the HAL place BAR0, turn on memory decode and bus mastering, and give back the BAR's bus address.
unsafe fn bar0(driver: *mut c_void, slot: u32) -> Result<u32, NtStatus> {
    let mut list: *mut c_void = null_mut();
    let st = HalAssignSlotResources(null_mut(), null_mut(), driver, null_mut(), PCI_BUS, 0, slot, &mut list);
    if st != SUCCESS {
        say_hex(NAME, "cannot assign the card's resources, status ", Some(st as u32));
        return Err(st);
    }
    // CM_RESOURCE_LIST: five header words, then four words a descriptor (type, start low, start high, length)
    let w = list.cast::<u32>();
    let mut bar = None;
    for i in 0..*w.add(4) as usize {
        let d = w.add(5 + 4 * i);
        if *d & 0xff == 3 && *d.add(3) >= BAR0_BYTES {
            bar = Some(*d.add(1));
            break;
        }
    }
    ExFreePool(list);
    bar.ok_or_else(|| {
        say(NAME, "the card has no memory BAR");
        NO_SUCH_DEVICE
    })
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    let Some((slot, rev)) = find() else {
        say(NAME, "no RAD1 on PCI bus 0");
        return NO_SUCH_DEVICE;
    };
    let board = Board::from_revision(rev);
    say_hex(NAME, "RAD1 in slot ", Some(slot));
    say_hex(NAME, "PCI revision ", Some(rev as u32));
    let Some(board) = board else {
        say(NAME, "unknown board number");
        return NO_SUCH_DEVICE;
    };
    g().board = board;
    let bar = match bar0(driver, slot) {
        Ok(b) => b,
        Err(st) => return st,
    };
    let (mut space, mut pa) = (0u32, 0i64);
    if HalTranslateBusAddress(PCI_BUS, 0, bar as i64, &mut space, &mut pa) == 0 {
        say(NAME, "cannot translate BAR0");
        return UNSUCCESSFUL;
    }
    // address space 1: the HAL's pointer is already mapped
    let regs = if space != 0 { pa as u32 as *mut u8 } else { MmMapIoSpace(pa, BAR0_BYTES, 0).cast::<u8>() };
    if regs.is_null() {
        say(NAME, "cannot map BAR0");
        return UNSUCCESSFUL;
    }
    g().regs = regs;
    say_hex(NAME, "BAR0 at bus address ", Some(bar));

    // the engine reads its ring as a bus master: uncached memory below the Bridge's direct map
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
        interface_type: PCI_BUS,
        dma_width: 0,
        dma_speed: 0,
        maximum_length: DMA_BYTES as u32,
        dma_port: 0,
    };
    let mut maps = 0u32;
    let adapter = HalGetAdapter(&desc, &mut maps);
    let mut logical = 0i64;
    let va = if adapter.is_null() { null_mut() } else { HalAllocateCommonBuffer(adapter, DMA_BYTES as u32, &mut logical, 0) };
    if va.is_null() || logical as u64 + DMA_BYTES as u64 > 1 << 32 {
        say(NAME, "no common buffer below 4 GiB");
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    say_hex(NAME, "ring at bus address ", Some(logical as u32));

    let mut chip = Chip::new(Win, board, Dma { va: va.cast(), bus: logical as u32 });
    chip.init();
    match chip.probe_lanes() {
        Some(l) => {
            chip.set_lanes(l);
            say(NAME, if l == Lanes::Native { "DMA writes arrive in native byte order" } else { "DMA writes arrive byte-reversed" });
        }
        None => say(NAME, "no status word arrived; native byte order assumed"),
    }
    chip.set_rate(START_RATE);
    let has_input = chip.has_input();
    (*addr_of_mut!(PLAYER)).write(Player::new(chip));
    (*addr_of_mut!(RECORDER)).write(Recorder::new(Format { channels: 2, bits: 16, rate: START_RATE }));

    KeInitializeSpinLock(addr_of_mut!(G.lock));
    let (t, d) = (g().timer.0.as_mut_ptr().cast::<c_void>(), g().dpc.0.as_mut_ptr().cast::<c_void>());
    KeInitializeDpc(d, tick, null_mut());
    KeInitializeTimerEx(t, 0);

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

    if has_input {
        let mut u = UnicodeString { length: 0, max: 0, buffer: null_mut() };
        RtlInitUnicodeString(&mut u, wstr!("\\Device\\WaveIn0"));
        let mut idev: *mut c_void = null_mut();
        let st = IoCreateDevice(driver, 0, &u, FILE_DEVICE_WAVE_IN, 0, 0, &mut idev);
        if st != SUCCESS {
            say_hex(NAME, "cannot create the wave-in device, status ", Some(st as u32));
            return st;
        }
        let mut link = UnicodeString { length: 0, max: 0, buffer: null_mut() };
        RtlInitUnicodeString(&mut link, wstr!("\\DosDevices\\WaveIn0"));
        let st = IoCreateSymbolicLink(&link, &u);
        if st != SUCCESS {
            say_hex(NAME, "cannot create the wave-in symbolic link, status ", Some(st as u32));
            return st;
        }
        let p = idev as *mut u8;
        *p.add(DEV_FLAGS).cast::<u32>() |= DO_BUFFERED_IO;
        *p.add(DEV_FLAGS).cast::<u32>() &= !DO_DEVICE_INITIALIZING;
        g().in_dev = idev;
    }

    let mf = driver.cast::<u8>().add(DRV_MAJOR_FUNCTION).cast::<usize>();
    *mf.add(IRP_MJ_CREATE) = dispatch_create as *const () as usize;
    *mf.add(IRP_MJ_CLOSE) = dispatch_close as *const () as usize;
    *mf.add(IRP_MJ_CLEANUP) = dispatch_cleanup as *const () as usize;
    *mf.add(IRP_MJ_WRITE) = dispatch_write as *const () as usize;
    *mf.add(IRP_MJ_READ) = dispatch_read as *const () as usize;
    *mf.add(IRP_MJ_DEVICE_CONTROL) = dispatch_control as *const () as usize;
    KeSetTimerEx(t, -(TICK_MS as i64) * 10_000, TICK_MS, d);
    say(NAME, "ready");
    SUCCESS
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

const _: () = assert!(size_of::<DeviceDescription>() == 40);
