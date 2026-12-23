//! The port driver for a PS/2 keyboard and mouse controller without an 8042, in place of `i8042prt.sys`,
//! with the controller left to a [`Chip`]. It makes `\Device\KeyboardPort<m>` and `\Device\PointerPort<m>`
//! (the first free `m` of each) and names its own service in the device map,
//! takes the class drivers' connect requests and, from a 15 ms timer, reads the two receive paths and
//! calls the class service callbacks. A chip that names an interrupt source ([`Chip::irq_source`]) also
//! has it connected, the interrupt routine masks the chip and queues the same deferred routine, and the
//! timer stays as the repeat clock and a net for a lost interrupt. A driver crate supplies the chip,
//! `DriverEntry` and the panic handler.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::{null_mut, read_volatile, write_volatile};

pub type NtStatus = i32;
pub const SUCCESS: NtStatus = 0;
pub const UNSUCCESSFUL: NtStatus = 0xc000_0001u32 as i32;
const NOT_IMPLEMENTED: NtStatus = 0xc000_0002u32 as i32;
const INVALID_PARAMETER: NtStatus = 0xc000_000du32 as i32;
pub const NO_SUCH_DEVICE: NtStatus = 0xc000_000eu32 as i32;
const INVALID_DEVICE_REQUEST: NtStatus = 0xc000_0010u32 as i32;
const BUFFER_TOO_SMALL: NtStatus = 0xc000_0023u32 as i32;
const SHARING_VIOLATION: NtStatus = 0xc000_0043u32 as i32;
const NAME_COLLISION: NtStatus = 0xc000_0035u32 as i32;

// Offsets into the NT 4.0 structures (MIPS o32), from a clang probe of the DDK headers.
const DRV_UNLOAD: usize = 52;
const DRV_MAJOR_FUNCTION: usize = 56;
const DEV_EXTENSION: usize = 40;
const DEV_FLAGS: usize = 28;
const IRP_SYSTEM_BUFFER: usize = 12;
const IRP_STATUS: usize = 24;
const IRP_INFORMATION: usize = 28;
const IRP_STACK: usize = 96;
const SL_OUT_LEN: usize = 4;
const SL_IN_LEN: usize = 8;
const SL_CODE: usize = 12;
const SL_TYPE3: usize = 16;
const IRP_MJ_CREATE: usize = 0;
const IRP_MJ_CLOSE: usize = 2;
const IRP_MJ_DEVICE_CONTROL: usize = 14;
const IRP_MJ_INTERNAL_DEVICE_CONTROL: usize = 15;
const IRP_MJ_CLEANUP: usize = 18;
const IRP_MJ_SHUTDOWN: usize = 16;
const DO_BUFFERED_IO: u32 = 4;
const FILE_DEVICE_8042_PORT: u32 = 0x27;

const fn ctl(dev: u32, func: u32, method: u32) -> u32 {
    dev << 16 | func << 2 | method
}
const KBD: u32 = 0x0b;
const MOU: u32 = 0x0f;
const K_CONNECT: u32 = ctl(KBD, 0x80, 3);
const K_DISCONNECT: u32 = ctl(KBD, 0x100, 3);
const K_ENABLE: u32 = ctl(KBD, 0x200, 3);
const K_DISABLE: u32 = ctl(KBD, 0x400, 3);
const K_QUERY_ATTRIBUTES: u32 = ctl(KBD, 0, 0);
const K_SET_TYPEMATIC: u32 = ctl(KBD, 1, 0);
const K_SET_INDICATORS: u32 = ctl(KBD, 2, 0);
const K_QUERY_TYPEMATIC: u32 = ctl(KBD, 8, 0);
const K_QUERY_INDICATORS: u32 = ctl(KBD, 0x10, 0);
const K_QUERY_TRANSLATION: u32 = ctl(KBD, 0x20, 0);
const M_CONNECT: u32 = ctl(MOU, 0x80, 3);
const M_DISCONNECT: u32 = ctl(MOU, 0x100, 3);
const M_ENABLE: u32 = ctl(MOU, 0x200, 3);
const M_DISABLE: u32 = ctl(MOU, 0x400, 3);
const M_QUERY_ATTRIBUTES: u32 = ctl(MOU, 0, 0);

/// The typematic limits [`K_QUERY_ATTRIBUTES`] reports: repeats per second and the delay before the first one.
const TYPEMATIC_RATE_MIN: u16 = 2;
const TYPEMATIC_RATE_MAX: u16 = 30;
const TYPEMATIC_DELAY_MIN: u16 = 250;
const TYPEMATIC_DELAY_MAX: u16 = 1000;

const KEY_BREAK: u16 = 1;
const KEY_E0: u16 = 2;

#[repr(C)]
#[derive(Clone, Copy)]
struct KeyData {
    unit: u16,
    make: u16,
    flags: u16,
    reserved: u16,
    extra: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseData {
    unit: u16,
    flags: u16,
    button_flags: u16,
    button_data: u16,
    raw_buttons: u32,
    x: i32,
    y: i32,
    extra: u32,
}

#[repr(C)]
struct KeyAttributes {
    id_type: u8,
    id_subtype: u8,
    mode: u16,
    function_keys: u16,
    indicators: u16,
    keys_total: u16,
    queue_len: u32,
    min_unit: u16,
    min_rate: u16,
    min_delay: u16,
    max_unit: u16,
    max_rate: u16,
    max_delay: u16,
}

#[repr(C)]
struct MouseAttributes {
    id: u16,
    buttons: u16,
    sample_rate: u16,
    queue_len: u32,
}

const _: () = {
    assert!(size_of::<KeyData>() == 12);
    assert!(size_of::<MouseData>() == 24);
    assert!(size_of::<KeyAttributes>() == 28);
    assert!(size_of::<MouseAttributes>() == 12);
};

#[repr(C)]
struct ConnectData {
    class_device: *mut c_void,
    class_service: usize,
}

/// Events each port holds for a class driver whose buffer is full, and the queue length it reports.
const QUEUE_LEN: usize = 100;

/// Events the class driver has not taken yet, oldest first. One that arrives when full is dropped.
struct Queue<T, const N: usize> {
    len: usize,
    data: [T; N],
}

impl<T: Copy, const N: usize> Queue<T, N> {
    fn push(&mut self, event: T) {
        if let Some(slot) = self.data.get_mut(self.len) {
            *slot = event;
            self.len += 1;
        }
    }

    /// `offer` gets the start and end of the events and returns how many it took; the rest stay.
    unsafe fn offer(&mut self, offer: impl FnOnce(*mut T, *mut T) -> u32) {
        if self.len == 0 {
            return;
        }
        let start = self.data.as_mut_ptr();
        let taken = (offer(start, start.add(self.len)) as usize).min(self.len);
        self.data.copy_within(taken..self.len, 0);
        self.len -= taken;
    }
}

/// The device extension of both port devices.
#[repr(C)]
struct PortExt {
    mouse: bool,
    enabled: bool,
    connect: ConnectData,
}

#[repr(C, align(8))]
struct Timer([u8; 40]);
#[repr(C, align(8))]
struct Dpc([u8; 32]);

/// All the driver's state in one static with a non-zero first word, so it lands in `.data`: the
/// image check refuses a `.bss` section.
struct Globals {
    #[allow(dead_code)]
    magic: u32,
    timer: Timer,
    dpc: Dpc,
    regs: *mut u8,
    kbd_dev: *mut c_void,
    mou_dev: *mut c_void,
    translator: Option<ps2::Translator>,
    mouse: MouseState,
    keys: Queue<KeyData, QUEUE_LEN>,
    moves: Queue<MouseData, QUEUE_LEN>,
    /// What the class driver last set: lock LEDs (`KEYBOARD_*_LOCK_ON`), repeats per second and
    /// the delay before the first one in milliseconds. A chip that drives them reads these.
    indicators: u16,
    rate: u16,
    delay: u16,
    /// A chip with [`Chip::HOST_COMMANDS`]: the commands to the keyboard in flight, and the settings already sent to it (LEDs, rate, delay).
    cmds: ps2::cmd::Commands,
    sent: (u16, u16, u16),
    interrupt: *mut c_void,
    irq_masked: bool,
    /// Set by an unload: the interrupt and deferred routines then do nothing more.
    unloading: bool,
    kbd_name: WName,
    mou_name: WName,
}

static mut G: Globals = Globals {
    magic: 0x4b42_4431,
    timer: Timer([0; 40]),
    dpc: Dpc([0; 32]),
    regs: null_mut(),
    kbd_dev: null_mut(),
    mou_dev: null_mut(),
    translator: None,
    mouse: MouseState { parser: ps2::mouse::Parser::new(), buttons: 0 },
    keys: Queue { len: 0, data: [KeyData { unit: 0, make: 0, flags: 0, reserved: 0, extra: 0 }; QUEUE_LEN] },
    moves: Queue { len: 0, data: [MouseData { unit: 0, flags: 0, button_flags: 0, button_data: 0, raw_buttons: 0, x: 0, y: 0, extra: 0 }; QUEUE_LEN] },
    indicators: 0,
    rate: TYPEMATIC_RATE_MAX,
    delay: TYPEMATIC_DELAY_MIN,
    cmds: ps2::cmd::Commands::new(),
    sent: (0, TYPEMATIC_RATE_MAX, TYPEMATIC_DELAY_MIN),
    interrupt: null_mut(),
    irq_masked: false,
    unloading: false,
    kbd_name: WName::EMPTY,
    mou_name: WName::EMPTY,
};

fn g() -> &'static mut Globals {
    unsafe { &mut *core::ptr::addr_of_mut!(G) }
}

extern "C" {
    fn IoCreateDevice(driver: *mut c_void, ext: u32, name: *const UnicodeString, ty: u32, chars: u32, excl: u8, out: *mut *mut c_void) -> NtStatus;
    fn IofCompleteRequest(irp: *mut c_void, boost: i8);
    fn IoDeleteDevice(dev: *mut c_void);
    fn IoRegisterShutdownNotification(dev: *mut c_void) -> NtStatus;
    fn RtlInitUnicodeString(dst: *mut UnicodeString, src: *const u16);
    fn RtlWriteRegistryValue(rel: u32, path: *const u16, name: *const u16, ty: u32, data: *const c_void, len: u32) -> NtStatus;
    fn KeInitializeDpc(dpc: *mut c_void, routine: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void), ctx: *mut c_void);
    fn KeInitializeTimerEx(t: *mut c_void, ty: u32);
    fn KeSetTimerEx(t: *mut c_void, due: i64, period: i32, dpc: *mut c_void) -> u8;
    fn KeInsertQueueDpc(dpc: *mut c_void, a: *mut c_void, b: *mut c_void) -> u8;
    fn KeCancelTimer(t: *mut c_void) -> u8;
    fn KeRemoveQueueDpc(dpc: *mut c_void) -> u8;
    fn KeDelayExecutionThread(mode: i8, alertable: u8, interval: *mut i64) -> NtStatus;
    fn IoDisconnectInterrupt(object: *mut c_void);
    fn IoUnregisterShutdownNotification(dev: *mut c_void);
    fn RtlDeleteRegistryValue(rel: u32, path: *const u16, name: *const u16) -> NtStatus;
    fn KeSynchronizeExecution(interrupt: *mut c_void, routine: unsafe extern "C" fn(*mut c_void) -> u8, ctx: *mut c_void) -> u8;
    fn IoConnectInterrupt(
        object: *mut *mut c_void, isr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> u8, ctx: *mut c_void, lock: *mut c_void, vector: u32, irql: u8,
        sync_irql: u8, mode: u32, share: u8, affinity: u32, floating: u8,
    ) -> NtStatus;
    fn HalGetInterruptVector(iface: u32, bus: u32, level: u32, vector: u32, irql: *mut u8, affinity: *mut u32) -> u32;
    pub fn KeStallExecutionProcessor(us: u32);
    pub fn MmMapIoSpace(pa: i64, len: u32, cache: u8) -> *mut c_void;
    pub fn MmUnmapIoSpace(va: *mut c_void, len: u32);
    pub fn HalGetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32;
    pub fn HalTranslateBusAddress(iface: u32, bus: u32, addr: i64, space: *mut u32, out: *mut i64) -> u8;
    fn HalDisplayString(s: *const u8);
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    max: u16,
    buffer: *const u16,
}

macro_rules! wstr {
    ($s:expr) => {{
        const B: &[u8] = concat!($s, "\0").as_bytes();
        static W: [u16; B.len()] = {
            let mut out = [0u16; B.len()];
            let mut i = 0;
            while i < B.len() {
                out[i] = B[i] as u16;
                i += 1;
            }
            out
        };
        W.as_ptr()
    }};
}

/// One console line, `name: text` and a newline.
pub fn say(name: &str, text: &str) {
    say_hex(name, text, None);
}

/// `name: text` and, when given, the value as eight hex digits, then a newline.
pub fn say_hex(name: &str, text: &str, v: Option<u32>) {
    let mut line = [0u8; 96]; // name, text, up to 8 digits, newline, NUL
    let mut n = 0;
    for &b in name.as_bytes().iter().chain(b": ").chain(text.as_bytes()).take(80) {
        if let Some(c) = line.get_mut(n) {
            *c = b;
            n += 1;
        }
    }
    if let Some(v) = v {
        for i in (0..8).rev() {
            if let Some(c) = line.get_mut(n) {
                *c = b"0123456789abcdef"[(v >> (4 * i)) as usize & 15];
                n += 1;
            }
        }
    }
    if let Some(c) = line.get_mut(n) {
        *c = b'\n';
    }
    unsafe { HalDisplayString(line.as_ptr()) }
}

/// The chip's mapped registers: a pointer kept here because a zero-initialised static in a driver crate
/// would land in `.bss`, which the image check refuses.
pub fn regs() -> *mut u8 {
    g().regs
}

pub fn set_regs(p: *mut u8) {
    g().regs = p;
}

/// The lock LEDs the class driver last set, as `KEYBOARD_*_LOCK_ON` bits (scroll 1, num 2, caps 4). A
/// non-PS/2 chip reads this from its events pass and sends them to its keyboards.
pub fn indicators() -> u16 {
    unsafe { read_volatile(&g().indicators) }
}

/// The typematic rate (repeats per second) and delay (milliseconds) the class driver last set, which are
/// within the limits the port reports. A chip whose keyboards do not repeat on their own uses them.
pub fn typematic() -> (u16, u16) {
    unsafe { (read_volatile(&g().rate), read_volatile(&g().delay)) }
}

/// An `IOCTL_KEYBOARD_SET_INDICATORS` buffer (`KEYBOARD_INDICATOR_PARAMETERS`: unit, flags): the flags.
fn parse_indicators(buf: &[u8]) -> Result<u16, NtStatus> {
    match buf {
        [_, _, f0, f1, ..] => Ok(u16::from_le_bytes([*f0, *f1])),
        _ => Err(INVALID_PARAMETER),
    }
}

/// An `IOCTL_KEYBOARD_SET_TYPEMATIC` buffer (`KEYBOARD_TYPEMATIC_PARAMETERS`: unit, rate, delay): the
/// rate and delay, refused outside the limits the port reports.
fn parse_typematic(buf: &[u8]) -> Result<(u16, u16), NtStatus> {
    let [_, _, r0, r1, d0, d1, ..] = *buf else { return Err(INVALID_PARAMETER) };
    let (rate, delay) = (u16::from_le_bytes([r0, r1]), u16::from_le_bytes([d0, d1]));
    if !(TYPEMATIC_RATE_MIN..=TYPEMATIC_RATE_MAX).contains(&rate) || !(TYPEMATIC_DELAY_MIN..=TYPEMATIC_DELAY_MAX).contains(&delay) {
        return Err(INVALID_PARAMETER);
    }
    Ok((rate, delay))
}

/// The byte to send the keyboard this poll, if any: a setting the class driver changed since the last one is queued first.
fn next_host_byte(cmds: &mut ps2::cmd::Commands, sent: &mut (u16, u16, u16), want: (u16, u16, u16)) -> Option<u8> {
    if want.0 & 7 != sent.0 {
        cmds.set_leds(want.0);
        sent.0 = want.0 & 7;
    }
    if (want.1, want.2) != (sent.1, sent.2) {
        cmds.set_typematic(want.1, want.2);
        (sent.1, sent.2) = (want.1, want.2);
    }
    cmds.step()
}

/// The two PS/2 ports, as a [`Chip`] numbers them.
const KBD_PORT: usize = 0;
const MOU_PORT: usize = 1;

/// What `HalGetInterruptVector` is asked for a chip's interrupt: the bus type, bus number, bus interrupt level and vector.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IrqSource {
    pub interface: u32,
    pub bus: u32,
    pub level: u32,
    pub vector: u32,
}

/// The controller behind the two ports. `map` finds and maps its registers and enables the ports.
pub trait Chip {
    /// The driver's name, which prefixes its console lines.
    const NAME: &'static str;
    /// The driver's service key name under `Services`, which the device map points at.
    const SERVICE: &'static str;
    /// False for a chip whose devices are not PS/2 (USB): no device reset at start-up, and the
    /// poll takes [`Chip::events`] instead of [`Chip::recv`].
    const PS2: bool = true;
    /// True for a chip that must be stopped before the machine restarts ([`Chip::shutdown`]).
    const SHUTDOWN: bool = false;
    /// True for a chip whose send path is known to work with a keyboard command in flight, so the port sends the class driver's LED and
    /// typematic settings to a PS/2 keyboard and reads the acknowledge from the receive path. False where that is unknown (IOC3, IOC4).
    const HOST_COMMANDS: bool = false;
    /// True for a chip whose mouse is asked for its wheel at start-up (four-byte packets); follows [`Chip::HOST_COMMANDS`] unless a chip says otherwise.
    const MOUSE_WHEEL: bool = Self::HOST_COMMANDS;
    unsafe fn map() -> NtStatus;
    unsafe fn send(_port: usize, _byte: u8) {}
    /// The bytes a port has received, oldest first, up to eight.
    unsafe fn recv(_port: usize) -> ([u8; 8], usize) {
        ([0; 8], 0)
    }
    /// Key and pointer events a non-PS/2 chip has collected, oldest first.
    unsafe fn events(_key: &mut dyn FnMut(Key), _mouse: &mut dyn FnMut(Pointer)) {}
    /// True for a chip whose driver may be unloaded: [`Chip::wait_idle`], [`Chip::shutdown`] and
    /// [`Chip::release`] then leave nothing running or mapped.
    const UNLOAD: bool = false;
    /// Stops the chip: no DMA and no interrupt after this returns. Also what a shutdown notification runs.
    unsafe fn shutdown() {}
    /// At unload, once the timer and deferred routine are stopped: returns when nothing the chip
    /// queued for another thread is still running.
    unsafe fn wait_idle() {}
    /// At unload, after the chip is stopped and its interrupt disconnected: frees what `map` took.
    unsafe fn release() {}
    /// The chip's interrupt, read once `map` has run; `None` keeps the port polled. An interrupt that
    /// cannot be connected leaves it polled too.
    unsafe fn irq_source() -> Option<IrqSource> {
        None
    }
    /// At device IRQL: true when the chip raised the interrupt, after masking its source so a level
    /// interrupt does not refire before the deferred routine has emptied the receive paths. Must not
    /// read the data registers.
    unsafe fn isr() -> bool {
        false
    }
    /// Unmasks the chip's interrupt source. Called with the interrupt held off, after the connect and
    /// after each deferred pass that followed [`Chip::isr`].
    unsafe fn irq_enable() {}
}

/// A key event as the keyboard class driver wants it: scan code set 1, the 0xe0 prefix as a flag.
#[derive(Clone, Copy)]
pub struct Key {
    pub code: u8,
    pub extended: bool,
    pub released: bool,
}

/// Relative pointer movement, y positive down, the buttons now down (bit 0 left, 1 right, 2 middle) and the wheel's
/// notches, positive away from the user.
#[derive(Clone, Copy)]
pub struct Pointer {
    pub buttons: u8,
    pub dx: i32,
    pub dy: i32,
    pub wheel: i32,
}

/// Sends a command byte to a port and collects its replies for about `ms` milliseconds.
unsafe fn command<C: Chip>(port: usize, cmd: u8, ms: u32, out: &mut [u8; 8]) -> usize {
    C::send(port, cmd);
    let mut n = 0;
    for _ in 0..ms {
        KeStallExecutionProcessor(1000);
        let (c, k) = C::recv(port);
        for &b in unsafe { c.get_unchecked(..k) } {
            if n < out.len() {
                out[n] = b;
                n += 1;
            }
        }
    }
    n
}

unsafe fn init_devices<C: Chip>() {
    let mut r = [0u8; 8];
    let n = command::<C>(KBD_PORT, 0xff, 100, &mut r);
    say_hex(C::NAME, "keyboard reset replies ", Some(n as u32 | (r[0] as u32) << 8 | (r[1] as u32) << 16));
    let n = command::<C>(KBD_PORT, 0xf4, 20, &mut r);
    say_hex(C::NAME, "keyboard enable replies ", Some(n as u32 | (r[0] as u32) << 8));
    let n = command::<C>(MOU_PORT, 0xff, 100, &mut r);
    say_hex(C::NAME, "mouse reset replies ", Some(n as u32 | (r[0] as u32) << 8 | (r[1] as u32) << 16 | (r[2] as u32) << 24));
    if C::MOUSE_WHEEL {
        let wheel = negotiate_wheel(|b, reply| command::<C>(MOU_PORT, b, 20, reply));
        g().mouse.parser.set_wheel(wheel);
        say(C::NAME, if wheel { "mouse has a wheel" } else { "mouse has no wheel" });
    }
    let n = command::<C>(MOU_PORT, 0xf4, 20, &mut r);
    say_hex(C::NAME, "mouse enable replies ", Some(n as u32 | (r[0] as u32) << 8));
}

struct MouseState {
    parser: ps2::mouse::Parser,
    buttons: u8,
}

/// Runs the IntelliMouse sequence through `exchange` (send a byte, collect its replies) and says whether the mouse answered
/// every byte and then ID 3. A mouse that fails any step stays in three-byte packets.
fn negotiate_wheel(mut exchange: impl FnMut(u8, &mut [u8; 8]) -> usize) -> bool {
    let mut r = [0u8; 8];
    let mut n = 0;
    for &b in &ps2::mouse::WHEEL_SEQUENCE {
        n = exchange(b, &mut r);
        if !ps2::mouse::acked(&r[..n.min(8)]) {
            return false;
        }
    }
    ps2::mouse::is_wheel_id(&r[..n.min(8)])
}

/// `MOUSE_WHEEL` in `ButtonFlags`, and the wheel in `ButtonData` as a signed count in units of `WHEEL_DELTA` (120) a notch.
/// The flag is the one later NT releases' mouse class defines; NT 4.0's win32k reading it is a software expectation.
const MOUSE_WHEEL: u16 = 0x0400;
const WHEEL_DELTA: i32 = 120;

fn wheel_data(notches: i32) -> (u16, u16) {
    if notches == 0 {
        return (0, 0);
    }
    (MOUSE_WHEEL, notches.saturating_mul(WHEEL_DELTA).clamp(i16::MIN as i32, i16::MAX as i32) as i16 as u16)
}

fn key_data(make: u16, flags: u16) -> KeyData {
    KeyData { unit: 0, make, flags, reserved: 0, extra: 0 }
}

/// Queues a pointer event, with the transitions from the buttons last seen.
fn queue_move(buttons: u8, x: i32, y: i32, wheel: i32) {
    let ms = &mut g().mouse;
    let (wf, button_data) = wheel_data(wheel);
    let button_flags = button_flags(buttons ^ ms.buttons, buttons) | wf;
    ms.buttons = buttons;
    g().moves.push(MouseData { unit: 0, flags: 0, button_flags, button_data, raw_buttons: buttons as u32, x, y, extra: 0 });
}

/// The class driver's button transition flags for the buttons in `changed`, given those now down.
fn button_flags(changed: u8, now: u8) -> u16 {
    let mut bf = 0u16;
    for (bit, down, up) in [(1u8, 1u16, 2u16), (2, 4, 8), (4, 0x10, 0x20)] {
        if changed & bit != 0 {
            bf |= if now & bit != 0 { down } else { up };
        }
    }
    bf
}

/// A class driver's service callback: its device, the first event, one past the last, and how many it took.
type Service<T> = unsafe extern "C" fn(*mut c_void, *mut T, *mut T, *mut u32);

unsafe fn ext_of(dev: *mut c_void) -> &'static mut PortExt {
    &mut *(*(dev as *mut u8).add(DEV_EXTENSION).cast::<*mut PortExt>())
}

/// A vector the HAL gave for an [`IrqSource`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Vector {
    vector: u32,
    irql: u8,
    affinity: u32,
}

/// Why an interrupt was not connected.
#[derive(PartialEq, Eq, Debug)]
enum IrqFail {
    NoVector,
    Connect(NtStatus),
}

/// Looks up and connects a chip's interrupt; `translate` is the HAL's vector lookup (`None` for vector 0)
/// and `connect` the shared, level-sensitive connect.
fn connect_irq(src: &IrqSource, translate: impl FnOnce(&IrqSource) -> Option<Vector>, connect: impl FnOnce(&Vector) -> Result<(), NtStatus>) -> Result<(), IrqFail> {
    let v = translate(src).ok_or(IrqFail::NoVector)?;
    connect(&v).map_err(IrqFail::Connect)
}

/// The interrupt routine's body: a claimed interrupt leaves the source masked, remembered in `masked`.
unsafe fn irq_service<C: Chip>(masked: &mut bool) -> bool {
    if !C::isr() {
        return false;
    }
    *masked = true;
    true
}

/// Unmasks the source if the interrupt routine masked it; runs with the interrupt held off.
unsafe fn irq_rearm<C: Chip>(masked: &mut bool) {
    if *masked {
        *masked = false;
        C::irq_enable();
    }
}

unsafe extern "C" fn isr<C: Chip>(_int: *mut c_void, _ctx: *mut c_void) -> u8 {
    if !irq_service::<C>(&mut g().irq_masked) {
        return 0;
    }
    // claimed and masked, but no deferred routine may start once the unload has removed it
    if read_volatile(&g().unloading) {
        return 1;
    }
    KeInsertQueueDpc(g().dpc.0.as_mut_ptr().cast(), null_mut(), null_mut());
    1
}

unsafe extern "C" fn rearm_locked<C: Chip>(_ctx: *mut c_void) -> u8 {
    irq_rearm::<C>(&mut g().irq_masked);
    1
}

unsafe extern "C" fn enable_locked<C: Chip>(_ctx: *mut c_void) -> u8 {
    C::irq_enable();
    1
}

unsafe fn connect_chip_irq<C: Chip>() {
    let Some(src) = C::irq_source() else { return };
    let r = connect_irq(
        &src,
        |s| {
            let (mut irql, mut affinity) = (0u8, 0u32);
            match HalGetInterruptVector(s.interface, s.bus, s.level, s.vector, &mut irql, &mut affinity) {
                0 => None,
                vector => Some(Vector { vector, irql, affinity }),
            }
        },
        |v| match IoConnectInterrupt(&mut g().interrupt, isr::<C>, null_mut(), null_mut(), v.vector, v.irql, v.irql, 0, 1, v.affinity, 0) {
            SUCCESS => Ok(()),
            e => {
                g().interrupt = null_mut();
                Err(e)
            }
        },
    );
    match r {
        Ok(()) => {
            KeSynchronizeExecution(g().interrupt, enable_locked::<C>, null_mut());
        }
        Err(IrqFail::NoVector) => say(C::NAME, "no interrupt vector, polling"),
        Err(IrqFail::Connect(e)) => say_hex(C::NAME, "cannot connect the interrupt, polling, status ", Some(e as u32)),
    }
}

/// Offers a port's queued events to its class driver. A port that is not connected and enabled drops them.
unsafe fn deliver<T: Copy>(dev: *mut c_void, queue: &mut Queue<T, QUEUE_LEN>) {
    if dev.is_null() {
        return;
    }
    let e = ext_of(dev);
    if !e.enabled || e.connect.class_service == 0 {
        queue.len = 0;
        return;
    }
    let svc: Service<T> = core::mem::transmute(e.connect.class_service);
    queue.offer(|start, end| {
        let mut consumed = 0u32;
        svc(e.connect.class_device, start, end, &mut consumed);
        consumed
    });
}

unsafe extern "C" fn poll<C: Chip>(_dpc: *mut c_void, _ctx: *mut c_void, _a: *mut c_void, _b: *mut c_void) {
    if read_volatile(&g().unloading) {
        return;
    }
    // keyboard: set 2 bytes to set 1 key events
    let (c, k) = C::recv(KBD_PORT);
    if !C::PS2 {
        C::events(
            &mut |e| {
                let flags = if e.released { KEY_BREAK } else { 0 } | if e.extended { KEY_E0 } else { 0 };
                g().keys.push(key_data(e.code as u16, flags));
            },
            &mut |e| queue_move(e.buttons, e.dx, e.dy, e.wheel),
        );
    }
    let t = g().translator.get_or_insert_with(ps2::Translator::new);
    for &b in unsafe { c.get_unchecked(..k) } {
        // the reply to a command in flight is not a scan code
        if C::HOST_COMMANDS && g().cmds.filter(b) {
            continue;
        }
        let out = t.feed(b);
        let s = out.as_slice();
        let mut e0 = false;
        for &x in s {
            if x == 0xe1 {
                break;
            }
            if x == 0xe0 {
                e0 = true;
                continue;
            }
            let flags = if x & 0x80 != 0 { KEY_BREAK } else { 0 } | if e0 { KEY_E0 } else { 0 };
            g().keys.push(key_data((x & 0x7f) as u16, flags));
            e0 = false;
        }
    }
    deliver(g().kbd_dev, &mut g().keys);
    if C::PS2 && C::HOST_COMMANDS {
        let (rate, delay) = typematic();
        let want = (indicators(), rate, delay);
        if let Some(b) = next_host_byte(&mut g().cmds, &mut g().sent, want) {
            C::send(KBD_PORT, b);
        }
    }
    // mouse: three-byte packets, four with the wheel
    let (c, k) = C::recv(MOU_PORT);
    for &b in unsafe { c.get_unchecked(..k) } {
        let Some(p) = g().mouse.parser.feed(b) else { continue };
        queue_move(p.buttons, p.dx, p.dy, p.wheel);
    }
    deliver(g().mou_dev, &mut g().moves);
    if g().irq_masked && !g().interrupt.is_null() {
        KeSynchronizeExecution(g().interrupt, rearm_locked::<C>, null_mut());
    }
}

unsafe fn complete(irp: *mut c_void, status: NtStatus, info: u32) -> NtStatus {
    let p = irp as *mut u8;
    *p.add(IRP_STATUS).cast::<i32>() = status;
    *p.add(IRP_INFORMATION).cast::<u32>() = info;
    IofCompleteRequest(irp, 0);
    status
}

unsafe extern "C" fn dispatch_shutdown<C: Chip>(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    C::shutdown();
    complete(irp, SUCCESS, 0)
}

unsafe extern "C" fn dispatch_open_close(_dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    complete(irp, SUCCESS, 0)
}

unsafe fn out_struct<T>(irp: *mut c_void, out_len: u32, v: T) -> NtStatus {
    if (out_len as usize) < size_of::<T>() {
        return complete(irp, BUFFER_TOO_SMALL, 0);
    }
    *(*(irp as *mut u8).add(IRP_SYSTEM_BUFFER).cast::<*mut T>()) = v;
    complete(irp, SUCCESS, size_of::<T>() as u32)
}

unsafe extern "C" fn dispatch_control(dev: *mut c_void, irp: *mut c_void) -> NtStatus {
    let e = ext_of(dev);
    let sp = *(irp as *mut u8).add(IRP_STACK).cast::<*mut u8>();
    let code = *sp.add(SL_CODE).cast::<u32>();
    let out_len = *sp.add(SL_OUT_LEN).cast::<u32>();
    let in_len = *sp.add(SL_IN_LEN).cast::<u32>();
    match code {
        K_CONNECT | M_CONNECT => {
            if e.connect.class_service != 0 {
                return complete(irp, SHARING_VIOLATION, 0);
            }
            if (in_len as usize) < size_of::<ConnectData>() {
                return complete(irp, INVALID_PARAMETER, 0);
            }
            let c = *sp.add(SL_TYPE3).cast::<*const ConnectData>();
            e.connect = ConnectData { class_device: (*c).class_device, class_service: (*c).class_service };
            complete(irp, SUCCESS, 0)
        }
        K_DISCONNECT | M_DISCONNECT => complete(irp, NOT_IMPLEMENTED, 0),
        K_ENABLE | M_ENABLE => {
            e.enabled = true;
            complete(irp, SUCCESS, 0)
        }
        K_DISABLE | M_DISABLE => {
            e.enabled = false;
            complete(irp, SUCCESS, 0)
        }
        K_QUERY_ATTRIBUTES => out_struct(
            irp,
            out_len,
            KeyAttributes {
                id_type: 4,
                id_subtype: 0,
                mode: 1,
                function_keys: 12,
                indicators: 3,
                keys_total: 101,
                queue_len: (QUEUE_LEN * size_of::<KeyData>()) as u32,
                min_unit: 0,
                min_rate: TYPEMATIC_RATE_MIN,
                min_delay: TYPEMATIC_DELAY_MIN,
                max_unit: 0,
                max_rate: TYPEMATIC_RATE_MAX,
                max_delay: TYPEMATIC_DELAY_MAX,
            },
        ),
        K_QUERY_TRANSLATION => {
            // three entries: caps lock, num lock, scroll lock
            const T: [u16; 7] = [3, 0x3a, 4, 0x45, 2, 0x46, 1];
            if (out_len as usize) < size_of::<[u16; 7]>() {
                return complete(irp, BUFFER_TOO_SMALL, 0);
            }
            *(*(irp as *mut u8).add(IRP_SYSTEM_BUFFER).cast::<*mut [u16; 7]>()) = T;
            complete(irp, SUCCESS, size_of::<[u16; 7]>() as u32)
        }
        K_QUERY_INDICATORS => out_struct(irp, out_len, [0u16, indicators()]),
        K_QUERY_TYPEMATIC => {
            let (rate, delay) = typematic();
            out_struct(irp, out_len, [0u16, rate, delay])
        }
        K_SET_INDICATORS | K_SET_TYPEMATIC => {
            let p = *(irp as *mut u8).add(IRP_SYSTEM_BUFFER).cast::<*const u8>();
            let buf = if p.is_null() { &[] } else { core::slice::from_raw_parts(p, in_len as usize) };
            if code == K_SET_INDICATORS {
                match parse_indicators(buf) {
                    Ok(f) => {
                        write_volatile(&mut g().indicators, f);
                        complete(irp, SUCCESS, 0)
                    }
                    Err(e) => complete(irp, e, 0),
                }
            } else {
                match parse_typematic(buf) {
                    Ok((rate, delay)) => {
                        write_volatile(&mut g().rate, rate);
                        write_volatile(&mut g().delay, delay);
                        complete(irp, SUCCESS, 0)
                    }
                    Err(e) => complete(irp, e, 0),
                }
            }
        }
        M_QUERY_ATTRIBUTES => out_struct(irp, out_len, MouseAttributes { id: 2, buttons: 2, sample_rate: 60, queue_len: (QUEUE_LEN * size_of::<MouseData>()) as u32 }),
        _ => complete(irp, INVALID_DEVICE_REQUEST, 0),
    }
}

const NAME_CAP: usize = 96;

/// A NUL-terminated UTF-16 name built on the stack from ASCII parts.
pub struct WName {
    buf: [u16; NAME_CAP],
    len: usize,
}

impl WName {
    const EMPTY: WName = WName { buf: [0; NAME_CAP], len: 0 };

    fn new(parts: &[&str]) -> WName {
        let mut w = WName { buf: [0; NAME_CAP], len: 0 };
        for &b in parts.iter().flat_map(|p| p.as_bytes()) {
            w.push(b);
        }
        w
    }

    fn push(&mut self, b: u8) {
        if self.len < self.buf.len() - 1 {
            self.buf[self.len] = b as u16;
            self.len += 1;
        }
    }

    /// `prefix` and the decimal `unit`.
    fn unit(prefix: &str, unit: u32) -> WName {
        let mut w = WName::new(&[prefix]);
        if unit >= 10 {
            w.push(b'0' + (unit / 10 % 10) as u8);
        }
        w.push(b'0' + (unit % 10) as u8);
        w
    }

    /// The characters, without the terminator.
    pub fn units(&self) -> &[u16] {
        &self.buf[..self.len]
    }

    fn as_ptr(&self) -> *const u16 {
        self.buf.as_ptr()
    }
}

/// How many `<prefix><m>` names are tried before giving up.
const MAX_UNITS: u32 = 16;

/// Calls `create` with `<prefix>0`, `<prefix>1`, ... until one is not taken, and returns what it made and the name.
fn first_free<T>(prefix: &str, mut create: impl FnMut(&WName) -> Result<T, NtStatus>) -> Result<(T, WName), NtStatus> {
    for m in 0..MAX_UNITS {
        let name = WName::unit(prefix, m);
        match create(&name) {
            Ok(v) => return Ok((v, name)),
            Err(NAME_COLLISION) => {}
            Err(e) => return Err(e),
        }
    }
    Err(NAME_COLLISION)
}

unsafe fn make_device(driver: *mut c_void, prefix: &str, mouse: bool) -> Result<(*mut c_void, WName), NtStatus> {
    first_free(prefix, |name| {
        let mut u = UnicodeString { length: 0, max: 0, buffer: null_mut() };
        RtlInitUnicodeString(&mut u, name.as_ptr());
        let mut dev: *mut c_void = null_mut();
        match IoCreateDevice(driver, size_of::<PortExt>() as u32, &u, FILE_DEVICE_8042_PORT, 0, 0, &mut dev) {
            SUCCESS => Ok(dev),
            e => Err(e),
        }
    })
    .map(|(dev, name)| {
        let p = dev as *mut u8;
        *p.add(DEV_FLAGS).cast::<u32>() |= DO_BUFFERED_IO;
        let e = &mut *(*p.add(DEV_EXTENSION).cast::<*mut PortExt>());
        e.mouse = mouse;
        e.enabled = false;
        e.connect = ConnectData { class_device: null_mut(), class_service: 0 };
        // clear DO_DEVICE_INITIALIZING (0x80)
        *p.add(DEV_FLAGS).cast::<u32>() &= !0x80;
        (dev, name)
    })
}

const SERVICES_KEY: &str = "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\";

/// Fails the build of a chip whose `SERVICE` would not fit the device-map data.
struct ServiceFits<C>(core::marker::PhantomData<C>);

impl<C: Chip> ServiceFits<C> {
    const OK: () = assert!(SERVICES_KEY.len() + C::SERVICE.len() < NAME_CAP, "SERVICE is too long for WName");
}

/// The device-map value data: the registry path of the driver's service key.
pub fn device_map_data<C: Chip>() -> WName {
    let () = ServiceFits::<C>::OK;
    WName::new(&[SERVICES_KEY, C::SERVICE])
}

/// Both port devices; when the pointer one fails the keyboard one is deleted again and the failure says which it was.
fn make_ports<T: Copy>(
    mut make: impl FnMut(&str, bool) -> Result<(T, WName), NtStatus>,
    mut delete: impl FnMut(T),
) -> Result<((T, WName), (T, WName)), (&'static str, NtStatus)> {
    let kbd = make("\\Device\\KeyboardPort", false).map_err(|e| ("cannot create the keyboard port device, status ", e))?;
    match make("\\Device\\PointerPort", true) {
        Ok(mou) => Ok((kbd, mou)),
        Err(e) => {
            delete(kbd.0);
            Err(("cannot create the pointer port device, status ", e))
        }
    }
}

unsafe fn device_map<C: Chip>(key: *const u16, name: &WName) {
    // the class drivers count these values to learn how many ports there are
    let data = device_map_data::<C>();
    RtlWriteRegistryValue(4, key, name.as_ptr(), 1, data.as_ptr().cast(), 2 * data.len as u32);
}

/// Sleeps at PASSIVE_LEVEL for about `ms` milliseconds. Inline, so a driver that never calls it does not import the kernel routine.
#[inline]
pub unsafe fn sleep_ms(ms: u32) {
    let mut interval = -(ms as i64) * 10_000;
    KeDelayExecutionThread(0, 0, &mut interval);
}

/// What an unload does, in the order that keeps a routine from running on freed state. Each step
/// leaves the next one's precondition: after `stop_polling` nothing queues the deferred routine or
/// the chip's own work, after `stop_chip` no interrupt arrives, after `disconnect_interrupt` the
/// interrupt routine cannot run.
trait Teardown {
    /// Cancels the timer, removes the deferred routine and lets one already running finish.
    fn stop_polling(&mut self);
    fn wait_chip_idle(&mut self);
    fn stop_chip(&mut self);
    fn disconnect_interrupt(&mut self);
    fn release_chip(&mut self);
    /// The port devices, their device-map values and the shutdown notification.
    fn delete_devices(&mut self);
}

fn unload(t: &mut impl Teardown) {
    t.stop_polling();
    t.wait_chip_idle();
    t.stop_chip();
    t.disconnect_interrupt();
    t.release_chip();
    t.delete_devices();
}

struct NtTeardown<C>(core::marker::PhantomData<C>);

unsafe extern "C" fn stop_chip_locked<C: Chip>(_ctx: *mut c_void) -> u8 {
    C::shutdown();
    1
}

impl<C: Chip> Teardown for NtTeardown<C> {
    fn stop_polling(&mut self) {
        unsafe {
            write_volatile(&mut g().unloading, true);
            KeCancelTimer(g().timer.0.as_mut_ptr().cast());
            KeRemoveQueueDpc(g().dpc.0.as_mut_ptr().cast());
            // NT 4.0 has no way to wait for a running deferred routine; it takes microseconds
            sleep_ms(100);
        }
    }

    fn wait_chip_idle(&mut self) {
        unsafe { C::wait_idle() }
    }

    fn stop_chip(&mut self) {
        unsafe {
            match g().interrupt {
                i if i.is_null() => C::shutdown(),
                i => {
                    KeSynchronizeExecution(i, stop_chip_locked::<C>, null_mut());
                }
            }
        }
    }

    fn disconnect_interrupt(&mut self) {
        unsafe {
            if !g().interrupt.is_null() {
                IoDisconnectInterrupt(g().interrupt);
                g().interrupt = null_mut();
            }
        }
    }

    fn release_chip(&mut self) {
        unsafe { C::release() }
    }

    fn delete_devices(&mut self) {
        unsafe {
            if C::SHUTDOWN {
                IoUnregisterShutdownNotification(g().kbd_dev);
            }
            RtlDeleteRegistryValue(4, wstr!("KeyboardPort"), g().kbd_name.as_ptr());
            RtlDeleteRegistryValue(4, wstr!("PointerPort"), g().mou_name.as_ptr());
            IoDeleteDevice(g().kbd_dev);
            IoDeleteDevice(g().mou_dev);
            g().kbd_dev = null_mut();
            g().mou_dev = null_mut();
        }
    }
}

/// The I/O manager calls this only when no file object is open on either port device, so no class
/// driver is still connected.
unsafe extern "C" fn driver_unload<C: Chip>(_driver: *mut c_void) {
    unload(&mut NtTeardown::<C>(core::marker::PhantomData));
    say(C::NAME, "unloaded");
}

/// What a driver crate's `DriverEntry` calls.
pub unsafe fn driver_entry<C: Chip>(driver: *mut c_void) -> NtStatus {
    let st = C::map();
    if st != SUCCESS {
        return st;
    }
    if C::PS2 {
        init_devices::<C>();
    }

    let mf = driver.cast::<u8>().add(DRV_MAJOR_FUNCTION).cast::<usize>();
    *mf.add(IRP_MJ_CREATE) = dispatch_open_close as *const () as usize;
    *mf.add(IRP_MJ_CLOSE) = dispatch_open_close as *const () as usize;
    *mf.add(IRP_MJ_CLEANUP) = dispatch_open_close as *const () as usize;
    *mf.add(IRP_MJ_DEVICE_CONTROL) = dispatch_control as *const () as usize;
    *mf.add(IRP_MJ_INTERNAL_DEVICE_CONTROL) = dispatch_control as *const () as usize;
    if C::SHUTDOWN {
        *mf.add(IRP_MJ_SHUTDOWN) = dispatch_shutdown::<C> as *const () as usize;
    }
    if C::UNLOAD {
        *driver.cast::<u8>().add(DRV_UNLOAD).cast::<usize>() = driver_unload::<C> as *const () as usize;
    }

    let ((kbd, kbd_name), (mou, mou_name)) = match make_ports(|prefix, mouse| make_device(driver, prefix, mouse), |dev| IoDeleteDevice(dev)) {
        Ok(ports) => ports,
        Err((what, status)) => {
            say_hex(C::NAME, what, Some(status as u32));
            return status;
        }
    };
    g().kbd_dev = kbd;
    g().mou_dev = mou;
    g().kbd_name = kbd_name;
    g().mou_name = mou_name;
    if C::SHUTDOWN {
        IoRegisterShutdownNotification(g().kbd_dev);
    }
    device_map::<C>(wstr!("KeyboardPort"), &g().kbd_name);
    device_map::<C>(wstr!("PointerPort"), &g().mou_name);

    let (t, d) = (g().timer.0.as_mut_ptr().cast::<c_void>(), g().dpc.0.as_mut_ptr().cast::<c_void>());
    KeInitializeDpc(d, poll::<C>, null_mut());
    KeInitializeTimerEx(t, 0);
    connect_chip_irq::<C>();
    KeSetTimerEx(t, -150_000, 15, d);
    say(C::NAME, "ready");
    SUCCESS
}

#[cfg(test)]
mod tests;
