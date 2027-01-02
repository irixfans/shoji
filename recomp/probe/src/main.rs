#![no_std]
#![no_main]

use recomp_rt as rt;

macro_rules! probe {
    ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? = $call:expr;)*) => {$(
        #[no_mangle]
        unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? { $call }
    )*};
}

probe! {
    p_mfc0() -> u32 = rt::mfc0::<12>();
    p_mtc0(v: u32) = rt::mtc0::<12>(v);
    p_cache(addr: usize) = rt::cache::<0x15>(addr);
    p_tlbr() = rt::tlbr();
    p_tlbwi() = rt::tlbwi();
    p_tlbwr() = rt::tlbwr();
    p_tlbp() = rt::tlbp();
    p_sync() = rt::sync();
    p_mfc1() -> u32 = rt::mfc1::<12>();
    p_mtc1(v: u32) = rt::mtc1::<12>(v);
    p_cfc1() -> u32 = rt::cfc1::<31>();
    p_ctc1(v: u32) = rt::ctc1::<31>(v);
    p_trap() = rt::trap::<7>();
    p_divide() = rt::trap::<7168>();
}

#[cfg(target_pointer_width = "64")]
probe! {
    p_dmfc0() -> u64 = rt::dmfc0::<14>();
    p_dmtc0(v: u64) = rt::dmtc0::<14>(v);
    p_dmfc1() -> u64 = rt::dmfc1::<14>();
    p_dmtc1(v: u64) = rt::dmtc1::<14>(v);
}

/// test_rt.py's device: plain RAM.
const DEVICE: usize = 0x8028_0000_u32 as i32 as isize as usize;
const WINDOW: rt::Window = rt::Window::new(DEVICE);

probe! {
    p_read8(off: u32) -> u32 = u32::from(WINDOW.read8(off));
    p_read16(off: u32) -> u32 = u32::from(WINDOW.read16(off));
    p_read32(off: u32) -> u32 = WINDOW.read32(off);
    p_read64_high(off: u32) -> u32 = (WINDOW.read64(off) >> 32) as u32;
    p_read64_low(off: u32) -> u32 = WINDOW.read64(off) as u32;
    p_write8(off: u32, v: u32) = WINDOW.write8(off, v as u8);
    p_write16(off: u32, v: u32) = WINDOW.write16(off, v as u16);
    p_write32(off: u32, v: u32) = WINDOW.write32(off, v);
    p_write64(off: u32, high: u32, low: u32) = WINDOW.write64(off, u64::from(high) << 32 | u64::from(low));
    p_be_read32(off: u32) -> u32 = rt::be_read32(DEVICE + off as usize);
}

probe! {
    p_mem_read8(p: *const u8) -> u32 = u32::from(rt::bus::read8(p));
    p_mem_read16(p: *const u16) -> u32 = u32::from(rt::bus::read16(p));
    p_mem_read32(p: *const u32) -> u32 = rt::bus::read32(p);
    // one doubleword on, or a big-endian build folds these into p_load64_low and p_store64
    p_mem_read64_high(p: *const u64) -> u32 = (rt::bus::read64(p.add(1)) >> 32) as u32;
    p_mem_read64_low(p: *const u64) -> u32 = rt::bus::read64(p.add(1)) as u32;
    p_mem_write8(p: *mut u8, v: u32) = rt::bus::write8(p, v as u8);
    p_mem_write16(p: *mut u16, v: u32) = rt::bus::write16(p, v as u16);
    p_mem_write32(p: *mut u32, v: u32) = rt::bus::write32(p, v);
    p_mem_write64(p: *mut u64, high: u32, low: u32) = rt::bus::write64(p.add(1), u64::from(high) << 32 | u64::from(low));
}

#[cfg(target_pointer_width = "32")]
probe! {
    p_bus_read8(p: *const u8) -> u32 = u32::from(rt::bus_read(p));
    p_bus_read16(p: *const u16) -> u32 = u32::from(rt::bus_read(p));
    p_bus_read32(p: *const u32) -> u32 = rt::bus_read(p);
    p_read_halves(p: *const u32) -> u32 = rt::read_halves(p);
    p_bus_write16(p: *mut u16, v: u32) = rt::bus_write(p, v as u16);
    p_bus_write32(p: *mut u32, v: u32) = rt::bus_write(p, v);
    // unlike p_load64_low and p_store64 in their arguments, or a big-endian build folds the pairs together
    p_bus_load64(p: *const u64, shift: u32) -> u32 = (rt::bus_load64(p) >> shift) as u32;
    p_bus_store64(p: *mut u64, low: u32, high: u32) = rt::bus_store64(p, u64::from(high) << 32 | u64::from(low));
    p_load64_low(p: *const u64) -> u32 = rt::load64(p) as u32;
    p_store64(p: *mut u64, high: u32, low: u32) = rt::store64(p, u64::from(high) << 32 | u64::from(low));
    p_setjmp_twice(buf: *mut u32) -> i32 = setjmp_twice(buf);
    p_call_on_stack(function: i32, top: u32) -> i32 = rt::call_on_stack(1, 2, 3, function, top);
    p_seen(a: i32, b: i32, c: i32, d: i32) -> i32 = seen(a, b, c, d);
    p_save_fp(to: *mut u32) = rt::save_fp(to, to.add(32));
    p_restore_fp(from: *const u32) = rt::restore_fp(from, from.add(32));
}

/// Fills the buffer, jumps back into it once and returns what the second return gave.
#[cfg(target_pointer_width = "32")]
unsafe fn setjmp_twice(buf: *mut u32) -> i32 {
    let got = rt::setjmp(buf);
    if got == 0 {
        rt::longjmp(buf.cast(), core::ptr::read_volatile(buf.add(13)) as i32);
    }
    got
}

/// What the call on a chosen stack reached: its arguments and an address on that stack, at DEVICE + 0x100.
#[cfg(target_pointer_width = "32")]
unsafe fn seen(a: i32, b: i32, c: i32, d: i32) -> i32 {
    let local = 0u32;
    let log = (DEVICE + 0x100) as *mut u32;
    for (n, v) in [a as u32, b as u32, c as u32, d as u32, core::ptr::addr_of!(local) as u32].into_iter().enumerate() {
        log.add(n).write_volatile(v);
    }
    0x51
}

// the device sits one "node" above the window's own base
#[cfg(target_pointer_width = "64")]
const NODE_WINDOW: rt::NodeWindow = rt::NodeWindow::new(DEVICE - 0x10_0000);

#[cfg(target_pointer_width = "64")]
probe! {
    p_node_read32(node: u64, off: u32) -> u32 = NODE_WINDOW.read32(node, off);
    p_node_write64(node: u64, off: u32, v: u64) = NODE_WINDOW.write64(node, off, v);
}

/// What test_rt.py's trampoline run expects: a changed result register and resume address.
#[no_mangle]
pub extern "C" fn recomp_exception(frame: &mut rt::Frame) {
    frame.regs[2] = frame.regs[4].wrapping_add(frame.regs[5]);
    frame.regs[3] = frame.cause;
    frame.epc = frame.epc.wrapping_add(4);
    // test_rt.py asks for a hook by naming one here
    frame.resume = unsafe { core::ptr::read_volatile(DEVICE as *const u32) } as i32 as isize as usize;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
