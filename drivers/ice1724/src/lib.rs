//! `ice1724.sys`: the wave driver for the ICE1724 (Envy24HT) audio controller of the DMediaPro DM8, as winmm's `mmdrv.dll` drives a
//! kernel wave device (`\Device\WaveOut0` and `\Device\WaveIn0`, device control codes for format, state, position and volume,
//! buffers as pended writes and reads). The chip logic and the buffer queues are in `ice1724`; this is the NT glue. The chip
//! raises no interrupt in this use, so a 10 ms timer's deferred routine feeds and empties the rings.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null_mut, read_volatile, write_volatile};

use ice1724::{bars, caps_formats, dma_fits, find_on_buses, Bar, ConfigSource, Dma, Format, Player, Recorder, Regs, Space, Variant, CCS_BYTES, DMA_BYTES, MT_BYTES, START_RATE};
use ntglue::*;

const NAME: &str = "ice1724";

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

/// A packed `WAVEINCAPSW`: the same as the wave-out one without the support word.
const IN_CAPS_LEN: usize = 78;
/// A packed `WAVEOUTCAPSW`: ids, version, 32 characters of name, formats, channels, support.
const CAPS_LEN: usize = 82;
const CAPS_NAME: &str = "SGI DMediaPro DM8 Audio";
/// WAVECAPS_VOLUME | WAVECAPS_LRVOLUME
const CAPS_SUPPORT: u32 = 0xc;

const PCI_BUS: u32 = 5;
const PCI_CONFIGURATION: u32 = 4;
const TICK_MS: i32 = 10;

/// The two mapped windows: `Space::Ccs` is BAR0, `Space::Mt` BAR1, and an offset is a byte offset into the window.
// unknown: the byte lanes of the Tezro's PCI I/O window; offsets are used as the datasheet gives them
struct Win;

impl Win {
    fn at(space: Space, off: u32) -> *mut u8 {
        let base = if space == Space::Ccs { g().ccs } else { g().mt };
        unsafe { base.add(off as usize) }
    }
}

impl Regs for Win {
    fn read(&mut self, space: Space, off: u32, bytes: u8) -> u32 {
        let p = Win::at(space, off);
        unsafe {
            match bytes {
                1 => read_volatile(p) as u32,
                2 => read_volatile(p.cast::<u16>()) as u32,
                _ => read_volatile(p.cast::<u32>()),
            }
        }
    }
    fn write(&mut self, space: Space, off: u32, bytes: u8, v: u32) {
        let p = Win::at(space, off);
        unsafe {
            match bytes {
                1 => write_volatile(p, v as u8),
                2 => write_volatile(p.cast::<u16>(), v as u16),
                _ => write_volatile(p.cast::<u32>(), v),
            }
        }
    }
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
    /// The mapped BAR0 and BAR1.
    ccs: *mut u8,
    mt: *mut u8,
    /// The file object that opened the device for playing.
    owner: *mut c_void,
    /// The wave-in device object, and the file object that set its format (the one recording).
    in_dev: *mut c_void,
    in_owner: *mut c_void,
    /// What the board's sub-device ID says it is, which decides the rates it plays.
    variant: Variant,
}

static mut G: Globals = Globals {
    magic: 0x4943_4531,
    dpc: Dpc([0; 32]),
    timer: Timer([0; 40]),
    lock: 0,
    ccs: null_mut(),
    mt: null_mut(),
    owner: null_mut(),
    in_dev: null_mut(),
    in_owner: null_mut(),
    variant: Variant::Revolution,
};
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

type Deferred = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void);

extern "system" {
    fn IoCreateDevice(driver: *mut c_void, ext: u32, name: *const UnicodeString, ty: u32, chars: u32, excl: u8, out: *mut *mut c_void) -> NtStatus;
    fn IoCreateSymbolicLink(link: *const UnicodeString, target: *const UnicodeString) -> NtStatus;
    fn KeInitializeDpc(dpc: *mut c_void, routine: Deferred, ctx: *mut c_void);
    fn KeInitializeTimerEx(t: *mut c_void, ty: u32);
    fn KeSetTimerEx(t: *mut c_void, due: i64, period: i32, dpc: *mut c_void) -> u8;
    fn KeInitializeSpinLock(lock: *mut u32);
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
    let old = lock::acquire(&mut *lock);
    let r = f(player());
    lock::release(&mut *lock, old);
    r
}

/// Runs `f` on the recorder and the chip it shares with the player, with the same lock.
unsafe fn locked_rec<R>(f: impl FnOnce(&mut Recorder, &mut ice1724::Chip<Win>) -> R) -> R {
    let lock = addr_of_mut!(G.lock);
    let old = lock::acquire(&mut *lock);
    let r = f(recorder(), &mut player().chip);
    lock::release(&mut *lock, old);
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
unsafe extern "system" fn tick(_d: *mut c_void, _ctx: *mut c_void, _a: *mut c_void, _b: *mut c_void) {
    let lock = addr_of_mut!(G.lock);
    lock::acquire_at_dpc(&mut *lock);
    player().pump();
    recorder().pump(&mut player().chip);
    lock::release_at_dpc(&mut *lock);
    complete_done();
    complete_recorded();
}

unsafe fn stack(irp: *mut c_void) -> *mut u8 {
    *(irp as *mut u8).add(IRP_STACK).cast::<*mut u8>()
}

unsafe fn sysbuf(irp: *mut c_void) -> *mut u8 {
    *(irp as *mut u8).add(IRP_SYSTEM_BUFFER).cast::<*mut u8>()
}

unsafe extern "system" fn dispatch_create(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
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

unsafe extern "system" fn dispatch_cleanup(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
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
        let (overruns, lost) = locked(|pl| {
            pl.reset();
            (pl.overruns(), pl.lost_frames())
        });
        if overruns != 0 {
            say_hex(NAME, "refills late enough to replay old frames: ", Some(overruns));
            say_hex(NAME, "frames replayed: ", Some(lost as u32));
        }
        complete_done();
        g().owner = null_mut();
    }
    finish(irp, SUCCESS, 0, 0)
}

unsafe extern "system" fn dispatch_close(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    finish(irp, SUCCESS, 0, 0)
}

unsafe extern "system" fn dispatch_write(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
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

unsafe extern "system" fn dispatch_read(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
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

/// The format in an IOCTL's input buffer, if the board plays it at its own rate.
unsafe fn parse_format(p: *const u8, len: u32) -> Option<Format> {
    Format::from_wire(core::slice::from_raw_parts(p, len as usize), g().variant)
}

unsafe fn put(irp: *mut c_void, out_len: u32, bytes: &[u8]) -> NtStatus {
    let n = bytes.len().min(out_len as usize);
    core::ptr::copy_nonoverlapping(bytes.as_ptr(), sysbuf(irp), n);
    finish(irp, SUCCESS, n as u32, 0)
}

/// The name, formats and channels both capability structures start with, after the manufacturer and product ids (left zero) and the
/// driver version.
fn fill_caps(c: &mut [u8]) {
    c[4..8].copy_from_slice(&0x0100u32.to_le_bytes());
    for (i, b) in CAPS_NAME.bytes().take(31).enumerate() {
        c[8 + 2 * i] = b;
    }
    c[72..76].copy_from_slice(&caps_formats(g().variant).to_le_bytes());
    c[76..78].copy_from_slice(&2u16.to_le_bytes());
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
            // one clock serves both directions: the chip refuses a rate change under a running stream
            if !locked_rec(|rec, chip| rec.set_format(chip, f)) {
                return finish(irp, STATUS_DEVICE_BUSY, 0, 0);
            }
            g().in_owner = fo;
            finish(irp, SUCCESS, 0, 0)
        }
        GET_CAPABILITIES => {
            let mut c = [0u8; IN_CAPS_LEN];
            fill_caps(&mut c);
            put(irp, out_len, &c)
        }
        SET_STATE => match word() {
            Some(WAVE_DD_RECORD) => {
                if locked_rec(|rec, chip| rec.start(chip)) {
                    finish(irp, SUCCESS, 0, 0)
                } else {
                    finish(irp, UNSUCCESSFUL, 0, 0)
                }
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

unsafe extern "system" fn dispatch_control(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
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
            fill_caps(&mut c);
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

/// Has the HAL place the card's two windows (and turn on decode and bus mastering) and gives back where it put them. NT 4.0's HAL
/// refuses a null registry path, so `DriverEntry`'s own goes to it.
unsafe fn assign(registry: *mut c_void, driver: *mut c_void, bus: u32, slot: u32) -> Result<ice1724::Bars, NtStatus> {
    if registry.is_null() {
        say(NAME, "no registry path to assign the card's resources with");
        return Err(INVALID_PARAMETER);
    }
    let mut list: *mut c_void = null_mut();
    let st = HalAssignSlotResources(registry, null_mut(), driver, null_mut(), PCI_BUS, bus, slot, &mut list);
    if st != SUCCESS {
        say_hex(NAME, "cannot assign the card's resources, status ", Some(st as u32));
        return Err(st);
    }
    let w = list.cast::<u32>();
    let found = bars(core::slice::from_raw_parts(w, 5 + 4 * *w.add(4) as usize));
    ExFreePool(list);
    found.ok_or_else(|| {
        say(NAME, "the card's resources are not two windows of 32 and 128 bytes");
        NO_SUCH_DEVICE
    })
}

/// A pointer to one window. The HAL's translation of an I/O port address is a pointer it has already mapped (address space 1), and of
/// a memory address a physical one for `MmMapIoSpace`.
unsafe fn map(bus: u32, bar: Bar, len: u32) -> Result<*mut u8, NtStatus> {
    let (mut space, mut pa) = (bar.port as u32, 0i64);
    if HalTranslateBusAddress(PCI_BUS, bus, bar.start as i64, &mut space, &mut pa) == 0 {
        say(NAME, "cannot translate a BAR");
        return Err(UNSUCCESSFUL);
    }
    let p = if space != 0 { pa as u32 as *mut u8 } else { MmMapIoSpace(pa, len, 0).cast::<u8>() };
    if p.is_null() {
        say(NAME, "cannot map a BAR");
        return Err(UNSUCCESSFUL);
    }
    Ok(p)
}

/// Creates a wave device and its link; `name` and `link` are NUL-terminated wide strings.
unsafe fn create_device(driver: *mut c_void, name: *const u16, link: *const u16, ty: u32) -> Result<*mut c_void, NtStatus> {
    let mut u = UnicodeString { length: 0, max: 0, buffer: null_mut() };
    RtlInitUnicodeString(&mut u, name);
    let mut dev: *mut c_void = null_mut();
    let st = IoCreateDevice(driver, 0, &u, ty, 0, 0, &mut dev);
    if st != SUCCESS {
        say_hex(NAME, "cannot create a device, status ", Some(st as u32));
        return Err(st);
    }
    let mut l = UnicodeString { length: 0, max: 0, buffer: null_mut() };
    RtlInitUnicodeString(&mut l, link);
    let st = IoCreateSymbolicLink(&l, &u);
    if st != SUCCESS {
        say_hex(NAME, "cannot create a symbolic link, status ", Some(st as u32));
        return Err(st);
    }
    let p = dev as *mut u8;
    *p.add(DEV_FLAGS).cast::<u32>() |= DO_BUFFERED_IO;
    *p.add(DEV_FLAGS).cast::<u32>() &= !DO_DEVICE_INITIALIZING;
    Ok(dev)
}

#[no_mangle]
pub unsafe extern "system" fn DriverEntry(driver: *mut c_void, registry: *mut c_void) -> NtStatus {
    let Some(found) = find_on_buses(|bus, slot, cfg| HalGetBusData(PCI_CONFIGURATION, bus, slot, cfg.as_mut_ptr().cast(), 256) as usize) else {
        say(NAME, "no ICE1724 on any PCI bus");
        return NO_SUCH_DEVICE;
    };
    say_hex(NAME, "ICE1724 on PCI bus ", Some(found.bus));
    say_hex(NAME, "ICE1724 in slot ", Some(found.slot));
    say_hex(NAME, "PCI revision ", Some(found.revision as u32));
    say_hex(NAME, "PCI subsystem ", Some((found.subsystem_device as u32) << 16 | found.subsystem_vendor as u32));
    let b = match assign(registry, driver, found.bus, found.slot) {
        Ok(b) => b,
        Err(st) => return st,
    };
    say_hex(NAME, "BAR0 at bus address ", Some(b.ccs.start));
    say_hex(NAME, "BAR1 at bus address ", Some(b.mt.start));
    g().ccs = match map(found.bus, b.ccs, CCS_BYTES) {
        Ok(p) => p,
        Err(st) => return st,
    };
    g().mt = match map(found.bus, b.mt, MT_BYTES) {
        Ok(p) => p,
        Err(st) => return st,
    };

    // the engines read and write their rings as a bus master: uncached memory the chip's 32-bit addresses reach
    let desc = DeviceDescription {
        version: 0,
        master: 1,
        scatter_gather: 1,
        demand_mode: 0,
        auto_initialize: 0,
        dma_32bit: 1,
        ignore_count: 0,
        reserved: [0; 2],
        bus_number: found.bus,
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
    if va.is_null() || !dma_fits(logical as u64, DMA_BYTES) {
        say(NAME, "no common buffer below 4 GiB");
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    say_hex(NAME, "rings at bus address ", Some(logical as u32));

    let mut chip = ice1724::Chip::new(Win);
    match chip.init(found.subsystem_device) {
        Ok(ConfigSource::Eeprom) => say(NAME, "configuration from the EEPROM"),
        Ok(ConfigSource::Defaults) => say(NAME, "no EEPROM image: default configuration"),
        Err(_) => {
            say(NAME, "the board did not start");
            return UNSUCCESSFUL;
        }
    }
    g().variant = chip.variant();
    say(NAME, if chip.variant() == Variant::Revolution { "converters on the GPIO pins" } else { "AC'97 codec, 48 kHz only" });
    say_hex(NAME, "analog channels ", Some(chip.analog_channels() as u32));
    let (play, rec) = Dma { va: va.cast(), bus: logical as u32 }.rings();
    (*addr_of_mut!(PLAYER)).write(Player::new(chip, play));
    (*addr_of_mut!(RECORDER)).write(Recorder::new(Format { channels: 2, bits: 16, rate: START_RATE }, rec));

    KeInitializeSpinLock(addr_of_mut!(G.lock));
    let (t, d) = (g().timer.0.as_mut_ptr().cast::<c_void>(), g().dpc.0.as_mut_ptr().cast::<c_void>());
    KeInitializeDpc(d, tick, null_mut());
    KeInitializeTimerEx(t, 0);

    if let Err(st) = create_device(driver, wstr!("\\Device\\WaveOut0"), wstr!("\\DosDevices\\WaveOut0"), FILE_DEVICE_WAVE_OUT) {
        return st;
    }
    match create_device(driver, wstr!("\\Device\\WaveIn0"), wstr!("\\DosDevices\\WaveIn0"), FILE_DEVICE_WAVE_IN) {
        Ok(dev) => g().in_dev = dev,
        Err(st) => return st,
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
