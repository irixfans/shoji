//! Port driver for a PS/2 keyboard and mouse controller without an 8042, in place of `i8042prt.sys`:
//! the IOC3 (default) or, with the `mace` feature, the O2's MACE. It makes `\Device\KeyboardPort0`
//! and `\Device\PointerPort0`, takes the class drivers' connect requests and, from a 15 ms timer,
//! reads the two receive paths and calls the class service callbacks. Polled: no interrupt is enabled.
#![no_std]
#![no_builtins]
#![cfg_attr(feature = "mace", feature(asm_experimental_arch))]

use core::ffi::c_void;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr::{null_mut, read_volatile, write_volatile};

type NtStatus = i32;
const SUCCESS: NtStatus = 0;
const UNSUCCESSFUL: NtStatus = 0xc000_0001u32 as i32;
const NOT_IMPLEMENTED: NtStatus = 0xc000_0002u32 as i32;
const INVALID_PARAMETER: NtStatus = 0xc000_000du32 as i32;
const NO_SUCH_DEVICE: NtStatus = 0xc000_000eu32 as i32;
const INVALID_DEVICE_REQUEST: NtStatus = 0xc000_0010u32 as i32;
const BUFFER_TOO_SMALL: NtStatus = 0xc000_0023u32 as i32;
const SHARING_VIOLATION: NtStatus = 0xc000_0043u32 as i32;

// Offsets into the NT 4.0 structures (MIPS o32), from a clang probe of the DDK headers.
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
    regs: *mut u32,
    kbd_dev: *mut c_void,
    mou_dev: *mut c_void,
    translator: Option<ps2::Translator>,
    mouse: MouseState,
}

static mut G: Globals = Globals {
    magic: 0x4b42_4431,
    timer: Timer([0; 40]),
    dpc: Dpc([0; 32]),
    regs: null_mut(),
    kbd_dev: null_mut(),
    mou_dev: null_mut(),
    translator: None,
    mouse: MouseState { bytes: [0; 3], n: 0, buttons: 0 },
};

fn g() -> &'static mut Globals {
    unsafe { &mut *core::ptr::addr_of_mut!(G) }
}

extern "C" {
    fn IoCreateDevice(driver: *mut c_void, ext: u32, name: *const UnicodeString, ty: u32, chars: u32, excl: u8, out: *mut *mut c_void) -> NtStatus;
    fn IofCompleteRequest(irp: *mut c_void, boost: i8);
    fn RtlInitUnicodeString(dst: *mut UnicodeString, src: *const u16);
    fn RtlWriteRegistryValue(rel: u32, path: *const u16, name: *const u16, ty: u32, data: *const c_void, len: u32) -> NtStatus;
    fn KeInitializeDpc(dpc: *mut c_void, routine: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void), ctx: *mut c_void);
    fn KeInitializeTimerEx(t: *mut c_void, ty: u32);
    fn KeSetTimerEx(t: *mut c_void, due: i64, period: i32, dpc: *mut c_void) -> u8;
    fn KeStallExecutionProcessor(us: u32);
    fn MmMapIoSpace(pa: i64, len: u32, cache: u8) -> *mut c_void;
    fn HalGetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32;
    fn HalTranslateBusAddress(iface: u32, bus: u32, addr: i64, space: *mut u32, out: *mut i64) -> u8;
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

fn say(s: &[u8]) {
    unsafe { HalDisplayString(s.as_ptr()) }
}

fn say_hex(tag: &[u8], v: u32) {
    let mut line = [0u8; 64]; // up to 48 of tag, 8 digits, newline, NUL
    let mut n = 0;
    for &b in tag.iter().take(48) {
        unsafe { *line.get_unchecked_mut(n) = b };
        n += 1;
    }
    for i in (0..8).rev() {
        unsafe { *line.get_unchecked_mut(n) = b"0123456789abcdef"[(v >> (4 * i)) as usize & 15] };
        n += 1;
    }
    unsafe { *line.get_unchecked_mut(n) = b'\n' };
    say(&line);
}

/// The two PS/2 ports, as `hw` numbers them.
const KBD_PORT: usize = 0;
const MOU_PORT: usize = 1;

#[cfg(not(feature = "mace"))]
mod hw {
    //! The IOC3's PS/2 block, in words from the memory BAR.
    use super::*;

    const CTRL: usize = 0x9c / 4;
    const RX: [usize; 2] = [0xa0 / 4, 0xa4 / 4];
    const TX: [usize; 2] = [0xa8 / 4, 0xac / 4];
    /// Clamp each port's clock after three characters, as Linux does: the device waits in itself.
    const CLAMP_3: u32 = 3 << 22;
    const IOC3_VENDOR: u16 = 0x10a9;
    const IOC3_DEVICE: u16 = 0x0003;

    unsafe fn rd(i: usize) -> u32 {
        read_volatile(g().regs.add(i))
    }
    unsafe fn wr(i: usize, v: u32) {
        write_volatile(g().regs.add(i), v)
    }

    /// The IOC3's memory BAR0 as a bus address, from the first slot that holds the chip.
    unsafe fn find_bar() -> Option<u32> {
        let mut cfg = [0u32; 64];
        for slot in 0..8 {
            let n = HalGetBusData(4, 0, slot, cfg.as_mut_ptr().cast(), 256);
            if n >= 0x14 && cfg[0] as u16 == IOC3_VENDOR && (cfg[0] >> 16) as u16 == IOC3_DEVICE {
                return Some(cfg[4] & !0xf);
            }
        }
        None
    }

    pub unsafe fn map() -> NtStatus {
        let Some(bar) = find_bar() else {
            say(b"originkbd: no IOC3\n");
            return NO_SUCH_DEVICE;
        };
        let mut space = 0u32;
        let mut pa = 0i64;
        if HalTranslateBusAddress(5, 0, bar as i64, &mut space, &mut pa) == 0 {
            say(b"originkbd: cannot translate the IOC3 BAR\n");
            return UNSUCCESSFUL;
        }
        g().regs = MmMapIoSpace(pa, 0x1000, 0).cast();
        if g().regs.is_null() {
            say(b"originkbd: cannot map the IOC3\n");
            return UNSUCCESSFUL;
        }
        say_hex(b"originkbd: IOC3 at bus address ", bar);
        wr(CTRL, CLAMP_3);
        SUCCESS
    }

    pub unsafe fn send(port: usize, b: u8) {
        wr(TX[port], b as u32);
    }

    /// The characters a receive register holds, oldest first (slot 2 is the oldest).
    pub unsafe fn recv(port: usize) -> ([u8; 8], usize) {
        let v = rd(RX[port]);
        let mut out = [0u8; 8];
        let mut n = 0;
        for slot in (0..3).rev() {
            if v & 1 << (29 + slot) != 0 {
                // the loop runs three times at most, so n stays below 3
                unsafe { *out.get_unchecked_mut(n) = (v >> (8 * slot)) as u8 };
                n += 1;
            }
        }
        (out, n)
    }
}

#[cfg(feature = "mace")]
mod hw {
    //! The O2's MACE PS/2 ports: 64-bit big-endian registers (transmit buffer, receive buffer with
    //! the status in bits 15:8, control, status) 0x20 apart from 0x1f320000, doubleword accesses, the
    //! value swapped for a little-endian CPU. The register layout, the bit positions and the transmit
    //! sequence (wait for the buffer to empty, clear control, 100 us, write the byte, set transmit and
    //! clock enable) are SGI's PROM's, from `windo2/prom/firmware/src/keyboard_ps2.rs` (the shipped
    //! 4.18 segment), and the public Linux `maceps2.c`.
    use super::*;
    use core::arch::asm;

    const BASE: i64 = 0x1f32_0000;
    const PORT_STRIDE: usize = 0x20;
    const TX: usize = 0x00;
    const RX: usize = 0x08;
    const CTRL: usize = 0x10;
    const STATUS: usize = 0x18;
    const TX_EMPTY: u64 = 1 << 3;
    const RX_FULL: u64 = 1 << 4;
    /// Transmit enable and clock enable; the other bits stay clear.
    const CTRL_RUN: u64 = 1 << 1 | 1 << 4;

    unsafe fn ld(p: *const u8) -> u64 {
        let (hi, lo): (u32, u32);
        asm!(
            ".set push", ".set noat", ".set mips3",
            "ld {t}, 0({a})",
            "dsra32 {hi}, {t}, 0",
            "sll {lo}, {t}, 0",
            ".set pop",
            a = in(reg) p, t = out(reg) _, hi = out(reg) hi, lo = out(reg) lo,
            options(nostack),
        );
        u64::from_be((u64::from(hi) << 32) | u64::from(lo))
    }

    unsafe fn sd(p: *mut u8, v: u64) {
        let v = v.to_be();
        let (hi, lo) = ((v >> 32) as u32, v as u32);
        asm!(
            ".set push", ".set noat", ".set mips3",
            "dsll32 {t}, {hi}, 0",
            "dsll32 {u}, {lo}, 0",
            "dsrl32 {u}, {u}, 0",
            "or {t}, {t}, {u}",
            "sd {t}, 0({a})",
            ".set pop",
            a = in(reg) p, hi = in(reg) hi, lo = in(reg) lo, t = out(reg) _, u = out(reg) _,
            options(nostack),
        );
    }

    fn port(i: usize) -> *mut u8 {
        unsafe { (g().regs as *mut u8).add(i * PORT_STRIDE) }
    }

    pub unsafe fn map() -> NtStatus {
        g().regs = MmMapIoSpace(BASE, 0x1000, 0).cast();
        if g().regs.is_null() {
            say(b"originkbd: cannot map the MACE PS/2 ports\n");
            return UNSUCCESSFUL;
        }
        for i in 0..2 {
            sd(port(i).add(CTRL), CTRL_RUN);
        }
        SUCCESS
    }

    pub unsafe fn send(i: usize, b: u8) {
        for _ in 0..1000 {
            if ld(port(i).add(STATUS)) & TX_EMPTY != 0 {
                break;
            }
            KeStallExecutionProcessor(10);
        }
        sd(port(i).add(CTRL), 0);
        KeStallExecutionProcessor(100);
        sd(port(i).add(TX), b as u64);
        sd(port(i).add(CTRL), CTRL_RUN);
    }

    /// Every byte waiting, up to eight; each read of the receive buffer frees the next.
    pub unsafe fn recv(i: usize) -> ([u8; 8], usize) {
        let mut out = [0u8; 8];
        let mut n = 0;
        while n < 8 && ld(port(i).add(STATUS)) & RX_FULL != 0 {
            unsafe { *out.get_unchecked_mut(n) = ld(port(i).add(RX)) as u8 };
            n += 1;
        }
        (out, n)
    }
}

/// Sends a command byte to a port and collects its replies for about `ms` milliseconds.
unsafe fn command(port: usize, cmd: u8, ms: u32, out: &mut [u8; 8]) -> usize {
    hw::send(port, cmd);
    let mut n = 0;
    for _ in 0..ms {
        KeStallExecutionProcessor(1000);
        let (c, k) = hw::recv(port);
        for &b in unsafe { c.get_unchecked(..k) } {
            if n < out.len() {
                out[n] = b;
                n += 1;
            }
        }
    }
    n
}

unsafe fn init_devices() {
    let mut r = [0u8; 8];
    let n = command(KBD_PORT, 0xff, 100, &mut r);
    say_hex(b"originkbd: keyboard reset replies ", n as u32 | (r[0] as u32) << 8 | (r[1] as u32) << 16);
    let n = command(KBD_PORT, 0xf4, 20, &mut r);
    say_hex(b"originkbd: keyboard enable replies ", n as u32 | (r[0] as u32) << 8);
    let n = command(MOU_PORT, 0xff, 100, &mut r);
    say_hex(b"originkbd: mouse reset replies ", n as u32 | (r[0] as u32) << 8 | (r[1] as u32) << 16 | (r[2] as u32) << 24);
    let n = command(MOU_PORT, 0xf4, 20, &mut r);
    say_hex(b"originkbd: mouse enable replies ", n as u32 | (r[0] as u32) << 8);
}

struct MouseState {
    bytes: [u8; 3],
    n: usize,
    buttons: u8,
}

type KeyService = unsafe extern "C" fn(*mut c_void, *mut KeyData, *mut KeyData, *mut u32);
type MouseService = unsafe extern "C" fn(*mut c_void, *mut MouseData, *mut MouseData, *mut u32);

unsafe fn ext_of(dev: *mut c_void) -> &'static mut PortExt {
    &mut *(*(dev as *mut u8).add(DEV_EXTENSION).cast::<*mut PortExt>())
}

unsafe extern "C" fn poll(_dpc: *mut c_void, _ctx: *mut c_void, _a: *mut c_void, _b: *mut c_void) {
    if g().regs.is_null() {
        return;
    }
    // keyboard: set 2 bytes to set 1 key events
    let (c, k) = hw::recv(KBD_PORT);
    let mut keys = [KeyData { unit: 0, make: 0, flags: 0, reserved: 0, extra: 0 }; 24];
    let mut nk = 0;
    let t = g().translator.get_or_insert_with(ps2::Translator::new);
    for &b in unsafe { c.get_unchecked(..k) } {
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
            if nk < keys.len() {
                keys[nk].make = (x & 0x7f) as u16;
                keys[nk].flags = if x & 0x80 != 0 { KEY_BREAK } else { 0 } | if e0 { KEY_E0 } else { 0 };
                nk += 1;
            }
            e0 = false;
        }
    }
    if nk > 0 && !g().kbd_dev.is_null() {
        let e = ext_of(g().kbd_dev);
        if e.enabled && e.connect.class_service != 0 {
            let svc: KeyService = core::mem::transmute(e.connect.class_service);
            let mut consumed = 0u32;
            svc(e.connect.class_device, keys.as_mut_ptr(), keys.as_mut_ptr().add(nk), &mut consumed);
        }
    }
    // mouse: three-byte packets
    let (c, k) = hw::recv(MOU_PORT);
    let mut moves = [MouseData { unit: 0, flags: 0, button_flags: 0, button_data: 0, raw_buttons: 0, x: 0, y: 0, extra: 0 }; 8];
    let mut nm = 0;
    let ms = &mut g().mouse;
    for &b in unsafe { c.get_unchecked(..k) } {
        if ms.n == 0 && b & 0x08 == 0 {
            continue;
        }
        // n is 0 to 2 here: it resets at 3
        unsafe { *ms.bytes.get_unchecked_mut(ms.n) = b };
        ms.n += 1;
        if ms.n < 3 {
            continue;
        }
        ms.n = 0;
        let h = ms.bytes[0];
        let dx = ms.bytes[1] as i32 - if h & 0x10 != 0 { 256 } else { 0 };
        let dy = ms.bytes[2] as i32 - if h & 0x20 != 0 { 256 } else { 0 };
        let now = h & 7;
        let changed = now ^ ms.buttons;
        let mut bf = 0u16;
        for (bit, down, up) in [(1u8, 1u16, 2u16), (2, 4, 8), (4, 0x10, 0x20)] {
            if changed & bit != 0 {
                bf |= if now & bit != 0 { down } else { up };
            }
        }
        ms.buttons = now;
        if nm < moves.len() {
            moves[nm].button_flags = bf;
            moves[nm].raw_buttons = now as u32;
            moves[nm].x = dx;
            moves[nm].y = -dy;
            nm += 1;
        }
    }
    if nm > 0 && !g().mou_dev.is_null() {
        let e = ext_of(g().mou_dev);
        if e.enabled && e.connect.class_service != 0 {
            let svc: MouseService = core::mem::transmute(e.connect.class_service);
            let mut consumed = 0u32;
            svc(e.connect.class_device, moves.as_mut_ptr(), moves.as_mut_ptr().add(nm), &mut consumed);
        }
    }
}

unsafe fn complete(irp: *mut c_void, status: NtStatus, info: u32) -> NtStatus {
    let p = irp as *mut u8;
    *p.add(IRP_STATUS).cast::<i32>() = status;
    *p.add(IRP_INFORMATION).cast::<u32>() = info;
    IofCompleteRequest(irp, 0);
    status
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
                queue_len: 100 * size_of::<KeyData>() as u32,
                min_unit: 0,
                min_rate: 2,
                min_delay: 250,
                max_unit: 0,
                max_rate: 30,
                max_delay: 1000,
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
        K_QUERY_INDICATORS => out_struct(irp, out_len, [0u16; 2]),
        K_QUERY_TYPEMATIC => out_struct(irp, out_len, [0u16, 30, 250]),
        K_SET_INDICATORS | K_SET_TYPEMATIC => complete(irp, SUCCESS, 0),
        M_QUERY_ATTRIBUTES => out_struct(irp, out_len, MouseAttributes { id: 2, buttons: 2, sample_rate: 60, queue_len: 100 * size_of::<MouseData>() as u32 }),
        _ => complete(irp, INVALID_DEVICE_REQUEST, 0),
    }
}

unsafe fn make_device(driver: *mut c_void, name: *const u16, mouse: bool) -> *mut c_void {
    let mut u = UnicodeString { length: 0, max: 0, buffer: null_mut() };
    RtlInitUnicodeString(&mut u, name);
    let mut dev: *mut c_void = null_mut();
    if IoCreateDevice(driver, size_of::<PortExt>() as u32, &u, FILE_DEVICE_8042_PORT, 0, 0, &mut dev) != SUCCESS {
        return null_mut();
    }
    let p = dev as *mut u8;
    *p.add(DEV_FLAGS).cast::<u32>() |= DO_BUFFERED_IO;
    let e = &mut *(*p.add(DEV_EXTENSION).cast::<*mut PortExt>());
    e.mouse = mouse;
    e.enabled = false;
    e.connect = ConnectData { class_device: null_mut(), class_service: 0 };
    // clear DO_DEVICE_INITIALIZING (0x80)
    *p.add(DEV_FLAGS).cast::<u32>() &= !0x80;
    dev
}

unsafe fn device_map(key: *const u16, name: *const u16) {
    // the class drivers count these values to learn how many ports there are
    let path = wstr!("\\Registry\\Machine\\System\\CurrentControlSet\\Services\\i8042prt\\Parameters");
    let mut n = 0;
    while *path.add(n) != 0 {
        n += 1;
    }
    RtlWriteRegistryValue(4, key, name, 1, path.cast(), (2 * n) as u32);
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    let st = hw::map();
    if st != SUCCESS {
        return st;
    }
    init_devices();

    let mf = driver.cast::<u8>().add(DRV_MAJOR_FUNCTION).cast::<usize>();
    *mf.add(IRP_MJ_CREATE) = dispatch_open_close as *const () as usize;
    *mf.add(IRP_MJ_CLOSE) = dispatch_open_close as *const () as usize;
    *mf.add(IRP_MJ_CLEANUP) = dispatch_open_close as *const () as usize;
    *mf.add(IRP_MJ_DEVICE_CONTROL) = dispatch_control as *const () as usize;
    *mf.add(IRP_MJ_INTERNAL_DEVICE_CONTROL) = dispatch_control as *const () as usize;

    g().kbd_dev = make_device(driver, wstr!("\\Device\\KeyboardPort0"), false);
    g().mou_dev = make_device(driver, wstr!("\\Device\\PointerPort0"), true);
    if g().kbd_dev.is_null() || g().mou_dev.is_null() {
        say(b"originkbd: cannot create the port devices\n");
        return UNSUCCESSFUL;
    }
    device_map(wstr!("KeyboardPort"), wstr!("\\Device\\KeyboardPort0"));
    device_map(wstr!("PointerPort"), wstr!("\\Device\\PointerPort0"));

    let (t, d) = (g().timer.0.as_mut_ptr().cast::<c_void>(), g().dpc.0.as_mut_ptr().cast::<c_void>());
    KeInitializeDpc(d, poll, null_mut());
    KeInitializeTimerEx(t, 0);
    KeSetTimerEx(t, -150_000, 15, d);
    say(b"originkbd: ready\n");
    SUCCESS
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
