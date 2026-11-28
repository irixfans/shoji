//! The loader's view of the machine: loads and stores at fixed addresses and
//! the one indirect call into the next segment.
//!
//! Code that touches the machine is generic over [`Hw`], so the same source
//! runs on the target ([`Mmio`]) and against a recording stand-in in unit
//! tests. A word on the bus is a big-endian word: flash headers, MACE and CRIME registers are
//! defined that way, and a little-endian CPU reaches the same bytes at the same addresses, so
//! `Mmio` reverses each word it moves and the loader sees the values a big-endian CPU would.

pub trait Hw {
    fn r8(&mut self, addr: u32) -> u8;
    fn r32(&mut self, addr: u32) -> u32;
    fn w8(&mut self, addr: u32, v: u8);
    fn w32(&mut self, addr: u32, v: u32);
    /// Enter the next boot segment at `entry` with o32 arguments; returns
    /// what it returns.
    fn call(&mut self, entry: u32, a0: u32, a1: u32, a2: i32) -> u32;
}

#[cfg(target_arch = "mips")]
pub use target::Mmio;

#[cfg(target_arch = "mips")]
mod target {
    use super::Hw;
    use core::ptr::{read_volatile, write_volatile};

    /// The real bus.
    pub struct Mmio;

    impl Hw for Mmio {
        #[inline(always)]
        fn r8(&mut self, a: u32) -> u8 {
            unsafe { read_volatile(a as *const u8) }
        }
        #[inline(always)]
        fn r32(&mut self, a: u32) -> u32 {
            u32::from_be(unsafe { read_volatile(a as *const u32) })
        }
        #[inline(always)]
        fn w8(&mut self, a: u32, v: u8) {
            unsafe { write_volatile(a as *mut u8, v) }
        }
        #[inline(always)]
        fn w32(&mut self, a: u32, v: u32) {
            unsafe { write_volatile(a as *mut u32, v.to_be()) }
        }
        fn call(&mut self, entry: u32, a0: u32, a1: u32, a2: i32) -> u32 {
            let f: extern "C" fn(u32, u32, i32) -> u32 = unsafe { core::mem::transmute(entry) };
            f(a0, a1, a2)
        }
    }
}
