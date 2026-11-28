//! Device and coprocessor access shared by every module. Each helper is one instruction of the
//! width its name says, so a translated routine keeps SGI's request order and widths.

macro_rules! rd {
    ($name:ident, $t:ty) => {
        /// Volatile load of this width.
        #[inline(always)]
        pub unsafe fn $name(addr: u32) -> $t {
            unsafe { core::ptr::read_volatile(addr as *const $t) }
        }
    };
}
macro_rules! wr {
    ($name:ident, $t:ty) => {
        /// Volatile store of this width.
        #[inline(always)]
        pub unsafe fn $name(addr: u32, v: $t) {
            unsafe { core::ptr::write_volatile(addr as *mut $t, v) }
        }
    };
}
rd!(rd8, u8);
rd!(rd16, u16);
rd!(rd32, u32);
wr!(wr8, u8);
wr!(wr16, u16);
wr!(wr32, u32);

/// `mfc0 reg` (32-bit read).
#[macro_export]
macro_rules! mfc0 {
    ($reg:literal) => {{
        let v: u32;
        unsafe { core::arch::asm!(concat!("mfc0 {v}, $", $reg), v = out(reg) v, options(nomem, nostack)) };
        v
    }};
}
/// `mtc0 value, reg`.
#[macro_export]
macro_rules! mtc0 {
    ($reg:literal, $v:expr) => {
        unsafe { core::arch::asm!(concat!("mtc0 {v}, $", $reg), v = in(reg) ($v) as u32, options(nomem, nostack)) }
    };
}
