//! Device, memory and coprocessor access shared by every module. Each helper is one instruction of the
//! width its name says, so a translated routine keeps SGI's request order and widths.
//!
//! Byte order. SGI's code is big-endian. A little-endian build reaches the same bytes at the same
//! addresses and reverses every 16-, 32- and 64-bit value it moves, so it writes what SGI's code writes
//! and reads what SGI's code reads; on the big-endian build every helper below is the identity. Memory has
//! four classes, and a module picks the class by what the address is:
//!
//! - SGI-layout memory (KLCONFIG, the PROM's tables and globals, console buffers): `rd16`/`rd32`/`rd64`
//!   and `wr16`/`wr32`/`wr64`. Bytes (`rd8`, `wr8`) have no order.
//! - Out-parameter cells: a CPU variable whose address goes to a callee that fills it through those
//!   helpers holds SGI's order afterwards. Read it with `cell16`/`cell32`/`cell64`, and set one the
//!   same way before the callee reads it.
//! - Hub registers: `rd_hub`/`wr_hub` reverse by one switch, `HUB_REG_SWAP`, that
//!   follows `crates/hub`. Bridge, XBridge, PIC and IOC3 registers follow the byte-address
//!   rule, as devarc's front-ends do: a 32-bit register at doubleword offset 4 is read at offset 4 and
//!   reversed (`rd_bus*`, `wr_bus*`). A byte register's lane on a little-endian bus is not settled and
//!   stays with `rd8`/`wr8`.
//! - Flash: `rd_flash*`/`wr_flash*` follow `FLASH_LANE`, how the node hands a flash doubleword to a
//!   little-endian CPU. That is unknown on hardware, so a build for one reading runs only if the
//!   hardware matches it.
//!
//! A `repr(C)` structure that another function reads or writes at SGI's offsets (the main routine's
//! frame, the `Nofault` jump buffer, `UpdateFrame`) is SGI-layout memory: every field goes through the
//! helpers, never through a Rust field access, and a copy of it in a local goes through `cell*`.

#[cfg(not(test))]
use core::arch::asm;

/// True on the little-endian build.
pub const LE: bool = cfg!(target_endian = "little");

/// A value with a byte order to change: the one place bytes are swapped.
trait Word: Copy {
    fn rev(self, rev: bool) -> Self;
}
macro_rules! word {
    ($($t:ty),*) => {$(
        impl Word for $t {
            #[inline(always)]
            fn rev(self, rev: bool) -> Self {
                if rev { self.swap_bytes() } else { self }
            }
        }
    )*};
}
word!(u8, u16, u32, u64);

#[inline(always)]
unsafe fn load<T: Word>(rev: bool, addr: u64) -> T {
    unsafe { core::ptr::read_volatile(addr as *const T) }.rev(rev)
}
#[inline(always)]
unsafe fn store<T: Word>(rev: bool, addr: u64, v: T) {
    unsafe { core::ptr::write_volatile(addr as *mut T, v.rev(rev)) }
}

// Out of line on the little-endian build, as the O2's helpers are: every access calls one, and inline they
// would not fit SGI's spans.
macro_rules! sgi {
    ($t:ty, $rd:ident, $wr:ident, $cell:ident) => {
        /// Volatile load of SGI-layout memory, in the CPU's order.
        #[cfg_attr(target_endian = "little", inline(never))]
        #[cfg_attr(target_endian = "big", inline(always))]
        pub unsafe fn $rd(addr: u64) -> $t {
            unsafe { load(LE, addr) }
        }
        /// Volatile store to SGI-layout memory, in SGI's order.
        #[cfg_attr(target_endian = "little", inline(never))]
        #[cfg_attr(target_endian = "big", inline(always))]
        pub unsafe fn $wr(addr: u64, v: $t) {
            unsafe { store(LE, addr, v) }
        }
        /// A cell's value in the CPU's order from SGI's, or the other way.
        #[cfg_attr(target_endian = "little", inline(never))]
        #[cfg_attr(target_endian = "big", inline(always))]
        pub fn $cell(v: $t) -> $t {
            v.rev(LE)
        }
    };
}
/// Volatile load of this width, not reversed: a byte has no order.
#[inline(always)]
pub unsafe fn rd8(addr: u64) -> u8 {
    unsafe { load(false, addr) }
}
/// Volatile store of this width, not reversed: a byte has no order.
#[inline(always)]
pub unsafe fn wr8(addr: u64, v: u8) {
    unsafe { store(false, addr, v) }
}
sgi!(u16, rd16, wr16, cell16);
sgi!(u32, rd32, wr32, cell32);
sgi!(u64, rd64, wr64, cell64);

/// Twins of the SGI-layout accessors for code that runs on SGI's stack frame (the main routine's body). That code must make no
/// call the compiler sees and keep no value in a callee-saved register, or the compiler builds a frame of its own. The reversal
/// is hand-written for that: left to the compiler, the swap's mask constants are hoisted into registers that live across SGI's
/// calls. Little-endian only; on the big-endian build the plain accessors are identity and already inline.
pub mod inline {
    #[cfg(all(target_endian = "little", not(test)))]
    use core::arch::asm;

    #[cfg(all(target_endian = "little", not(test)))]
    macro_rules! swap32 {
        ($x:expr) => {{
            let r: u64;
            unsafe {
                asm!(
                    ".set push\n .set noat",
                    "srl {r}, {x}, 24", "sll {t}, {x}, 24", "or {r}, {r}, {t}",
                    "srl {t}, {x}, 8", "andi {t}, {t}, 0xff00", "or {r}, {r}, {t}",
                    "andi {t}, {x}, 0xff00", "sll {t}, {t}, 8", "or {r}, {r}, {t}",
                    "dsll32 {r}, {r}, 0", "dsrl32 {r}, {r}, 0",
                    ".set pop",
                    r = out(reg) r, t = out(reg) _, x = in(reg) ($x) as u64, options(nomem, nostack)
                )
            };
            r
        }};
    }

    #[cfg(all(target_endian = "little", not(test)))]
    #[inline(always)]
    fn rev32(x: u32) -> u32 {
        swap32!(x) as u32
    }
    #[cfg(all(target_endian = "little", not(test)))]
    #[inline(always)]
    fn rev16(x: u16) -> u16 {
        (swap32!(x) >> 16) as u16
    }
    #[cfg(all(target_endian = "little", not(test)))]
    #[inline(always)]
    fn rev64(x: u64) -> u64 {
        let hi: u64;
        unsafe { asm!("dsrl32 {h}, {x}, 0", h = out(reg) hi, x = in(reg) x, options(nomem, nostack)) };
        let lo = swap32!(x);
        let hi = swap32!(hi);
        let r: u64;
        unsafe { asm!("dsll32 {r}, {l}, 0", "or {r}, {r}, {h}", r = out(reg) r, l = in(reg) lo, h = in(reg) hi, options(nomem, nostack)) };
        r
    }
    // The host tests run the portable reversal: the sequence above is MIPS assembly.
    #[cfg(test)]
    #[inline(always)]
    fn rev16(x: u16) -> u16 {
        if cfg!(target_endian = "little") { x.swap_bytes() } else { x }
    }
    #[cfg(test)]
    #[inline(always)]
    fn rev32(x: u32) -> u32 {
        if cfg!(target_endian = "little") { x.swap_bytes() } else { x }
    }
    #[cfg(test)]
    #[inline(always)]
    fn rev64(x: u64) -> u64 {
        if cfg!(target_endian = "little") { x.swap_bytes() } else { x }
    }
    #[cfg(all(target_endian = "big", not(test)))]
    #[inline(always)]
    fn rev16(x: u16) -> u16 {
        x
    }
    #[cfg(all(target_endian = "big", not(test)))]
    #[inline(always)]
    fn rev32(x: u32) -> u32 {
        x
    }
    #[cfg(all(target_endian = "big", not(test)))]
    #[inline(always)]
    fn rev64(x: u64) -> u64 {
        x
    }

    #[inline(always)]
    pub unsafe fn rd16(addr: u64) -> u16 {
        rev16(unsafe { core::ptr::read_volatile(addr as *const u16) })
    }
    #[inline(always)]
    pub unsafe fn rd32(addr: u64) -> u32 {
        rev32(unsafe { core::ptr::read_volatile(addr as *const u32) })
    }
    #[inline(always)]
    pub unsafe fn wr32(addr: u64, v: u32) {
        unsafe { core::ptr::write_volatile(addr as *mut u32, rev32(v)) }
    }
    #[inline(always)]
    pub unsafe fn rd64(addr: u64) -> u64 {
        rev64(unsafe { core::ptr::read_volatile(addr as *const u64) })
    }
    #[inline(always)]
    pub unsafe fn wr64(addr: u64, v: u64) {
        unsafe { core::ptr::write_volatile(addr as *mut u64, rev64(v)) }
    }
    /// A store of a constant: reversed at compile time, so it costs no register that lives across a call.
    #[inline(always)]
    pub unsafe fn wr32c<const V: u32>(addr: u64) {
        unsafe { core::ptr::write_volatile(addr as *mut u32, if cfg!(target_endian = "little") { V.swap_bytes() } else { V }) }
    }
    #[inline(always)]
    pub unsafe fn wr64c<const V: u64>(addr: u64) {
        unsafe { core::ptr::write_volatile(addr as *mut u64, if cfg!(target_endian = "little") { V.swap_bytes() } else { V }) }
    }
}

/// What the main routine's body reads and writes SGI-layout memory with. On the little-endian build the inline twins, so the body
/// makes no call the compiler sees; on the big-endian build the plain accessors, which are identity and already inline.
pub mod frame {
    pub use super::inline::{wr32c, wr64c};
    #[cfg(target_endian = "big")]
    pub use super::{rd16, rd32, rd64, wr32, wr64};
    #[cfg(target_endian = "little")]
    pub use super::inline::{rd16, rd32, rd64, wr32, wr64};
}

macro_rules! bus {
    ($t:ty, $rd:ident, $wr:ident, $sgi_rd:ident, $sgi_wr:ident) => {
        /// Volatile load of a bus register: the byte-address rule, the same bytes as SGI-layout memory.
        #[inline(always)]
        pub unsafe fn $rd(addr: u64) -> $t {
            unsafe { $sgi_rd(addr) }
        }
        /// Volatile store to a bus register.
        #[inline(always)]
        pub unsafe fn $wr(addr: u64, v: $t) {
            unsafe { $sgi_wr(addr, v) }
        }
    };
}
bus!(u16, rd_bus16, wr_bus16, rd16, wr16);
bus!(u32, rd_bus32, wr_bus32, rd32, wr32);
bus!(u64, rd_bus64, wr_bus64, rd64, wr64);

/// Whether a little-endian CPU reverses a 64-bit Hub register. It must equal `HUB_REG_SWAP` in `crates/hub`
/// (a host test checks): a little-endian CPU reads such a register byte-reversed in QEMU's model, and hardware
/// probably preserves the doubleword (inferred), so this stays on until that is settled.
pub const HUB_REG_SWAP: bool = true;
/// Volatile load of a 64-bit Hub register, in the CPU's order.
#[inline(always)]
pub unsafe fn rd_hub(addr: u64) -> u64 {
    unsafe { load(LE && HUB_REG_SWAP, addr) }
}
/// Volatile store to a 64-bit Hub register.
#[inline(always)]
pub unsafe fn wr_hub(addr: u64, v: u64) {
    unsafe { store(LE && HUB_REG_SWAP, addr, v) }
}

/// How the node hands a flash doubleword to a little-endian CPU, named as `crates/nodeflash` names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lane {
    /// A load at `A` gets the stored bytes at `A` onward, least significant first (QEMU's IP35 flash).
    Bytes,
    /// A load at `A` gets the stored big-endian word that holds `A` (inferred as one of two readings).
    Words,
    /// A load gets the stored big-endian doubleword unchanged, so a word at `A` comes from `A ^ 4` (QEMU's IP27 flash).
    WordPairs,
}
/// The reading this build is for: one of the `flash-*` features, else `WordPairs`, QEMU's IP27 model.
#[cfg(feature = "flash-bytes")]
pub const FLASH_LANE: Lane = Lane::Bytes;
#[cfg(feature = "flash-words")]
pub const FLASH_LANE: Lane = Lane::Words;
#[cfg(feature = "flash-pairs")]
pub const FLASH_LANE: Lane = Lane::WordPairs;
#[cfg(not(any(feature = "flash-bytes", feature = "flash-words", feature = "flash-pairs")))]
pub const FLASH_LANE: Lane = Lane::WordPairs;

/// The address a `w`-byte load or store must use, and whether its value is then reversed, for the value
/// SGI's code means at `addr`. A big-endian CPU sees the stored image as is.
const fn flash_at(lane: Lane, le: bool, addr: u64, w: u64) -> (u64, bool) {
    if !le {
        return (addr, false);
    }
    match lane {
        Lane::Bytes => (addr, true),
        Lane::Words => (addr ^ (4 - w), false),
        Lane::WordPairs => (addr ^ (8 - w), false),
    }
}

macro_rules! flash {
    ($t:ty, $w:expr, $rd:ident, $wr:ident, $rd_in:ident, $wr_in:ident) => {
        #[inline(always)]
        unsafe fn $rd_in(lane: Lane, le: bool, addr: u64) -> $t {
            let (a, rev) = flash_at(lane, le, addr, $w);
            unsafe { load(rev, a) }
        }
        #[inline(always)]
        unsafe fn $wr_in(lane: Lane, le: bool, addr: u64, v: $t) {
            let (a, rev) = flash_at(lane, le, addr, $w);
            unsafe { store(rev, a, v) }
        }
        /// Volatile load from flash, in the CPU's order, under `FLASH_LANE`.
        #[inline(always)]
        pub unsafe fn $rd(addr: u64) -> $t {
            unsafe { $rd_in(FLASH_LANE, LE, addr) }
        }
        /// Volatile store to flash, in SGI's order, under `FLASH_LANE`.
        #[inline(always)]
        pub unsafe fn $wr(addr: u64, v: $t) {
            unsafe { $wr_in(FLASH_LANE, LE, addr, v) }
        }
    };
}
flash!(u8, 1, rd_flash8, wr_flash8, rd_flash8_in, wr_flash8_in);
flash!(u16, 2, rd_flash16, wr_flash16, rd_flash16_in, wr_flash16_in);
flash!(u32, 4, rd_flash32, wr_flash32, rd_flash32_in, wr_flash32_in);

// The `Words` reading says nothing about a doubleword, so it is two word accesses, high word first as SGI's
// big-endian doubleword has it; the other readings hand the doubleword over in one access.
#[inline(always)]
unsafe fn rd_flash64_in(lane: Lane, le: bool, addr: u64) -> u64 {
    if le && lane == Lane::Words {
        let hi = unsafe { rd_flash32_in(lane, le, addr) } as u64;
        let lo = unsafe { rd_flash32_in(lane, le, addr + 4) } as u64;
        return hi << 32 | lo;
    }
    let (a, rev) = flash_at(lane, le, addr, 8);
    unsafe { load(rev, a) }
}
#[inline(always)]
unsafe fn wr_flash64_in(lane: Lane, le: bool, addr: u64, v: u64) {
    if le && lane == Lane::Words {
        unsafe { wr_flash32_in(lane, le, addr, (v >> 32) as u32) };
        unsafe { wr_flash32_in(lane, le, addr + 4, v as u32) };
        return;
    }
    let (a, rev) = flash_at(lane, le, addr, 8);
    unsafe { store(rev, a, v) }
}
/// Volatile load of a flash doubleword, in the CPU's order, under `FLASH_LANE`.
#[inline(always)]
pub unsafe fn rd_flash64(addr: u64) -> u64 {
    unsafe { rd_flash64_in(FLASH_LANE, LE, addr) }
}
/// Volatile store of a flash doubleword, in SGI's order, under `FLASH_LANE`.
#[inline(always)]
pub unsafe fn wr_flash64(addr: u64, v: u64) {
    unsafe { wr_flash64_in(FLASH_LANE, LE, addr, v) }
}

/// The address of the function at flash offset `$off`: SGI's in the default layout, the symbol `$sym`'s in the free
/// one, where the function moves.
#[macro_export]
macro_rules! code_at {
    ($off:expr, $sym:path) => {{
        #[cfg(free_link)]
        let a = $sym as usize;
        #[cfg(not(free_link))]
        let a = 0xc000_0000_1fc0_0000usize + $off;
        a
    }};
}

/// `mfc0 reg, sel` (32-bit read, sign-extended).
#[macro_export]
macro_rules! mfc0 {
    ($reg:literal, $sel:literal) => {{
        let v: u64;
        unsafe { core::arch::asm!(concat!("mfc0 {v}, $", $reg, ", ", $sel), v = out(reg) v, options(nomem, nostack)) };
        v
    }};
    ($reg:literal) => { $crate::mfc0!($reg, 0) };
}
/// `dmfc0 reg, sel`.
#[macro_export]
macro_rules! dmfc0 {
    ($reg:literal) => {{
        let v: u64;
        unsafe { core::arch::asm!(concat!("dmfc0 {v}, $", $reg), v = out(reg) v, options(nomem, nostack)) };
        v
    }};
}
/// `mtc0 value, reg`.
#[macro_export]
macro_rules! mtc0 {
    ($reg:literal, $v:expr) => {
        unsafe { core::arch::asm!(concat!("mtc0 {v}, $", $reg), v = in(reg) ($v) as u64, options(nomem, nostack)) }
    };
}
/// `dmtc0 value, reg`.
#[macro_export]
macro_rules! dmtc0 {
    ($reg:literal, $v:expr) => {
        unsafe { core::arch::asm!(concat!("dmtc0 {v}, $", $reg), v = in(reg) ($v) as u64, options(nomem, nostack)) }
    };
}

/// `cache OP, 0(addr)`.
#[macro_export]
macro_rules! cache_op {
    ($op:literal, $addr:expr) => {
        unsafe { core::arch::asm!(concat!("cache ", $op, ", 0({a})"), a = in(reg) ($addr) as u64, options(nostack)) }
    };
}

/// `sync`.
#[cfg(not(test))]
#[inline(always)]
pub fn sync() {
    unsafe { asm!("sync", options(nostack)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMG: [u8; 16] = [
        0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10,
    ];
    /// An array a volatile access of any width may point into.
    #[repr(align(8))]
    struct A<const N: usize>([u8; N]);
    const LANES: [Lane; 3] = [Lane::Bytes, Lane::Words, Lane::WordPairs];

    /// The big-endian number SGI's code means by these stored bytes.
    fn be(b: &[u8]) -> u64 {
        b.iter().fold(0, |a, &x| a << 8 | x as u64)
    }
    fn at<T>(x: &T) -> u64 {
        x as *const T as u64
    }
    fn mask(w: usize) -> u64 {
        if w == 8 { u64::MAX } else { (1 << (8 * w)) - 1 }
    }
    /// What a little-endian CPU's `w`-byte load at `a` gets from the stored image under each reading,
    /// written from the readings' definitions rather than from `flash_at`.
    fn bus_load(lane: Lane, img: &[u8; 16], a: usize, w: usize) -> u64 {
        match lane {
            Lane::Bytes => img[a..a + w].iter().rev().fold(0, |n, &x| n << 8 | x as u64),
            Lane::Words | Lane::WordPairs => {
                let u = if lane == Lane::Words { 4 } else { 8 };
                (be(&img[a & !(u - 1)..][..u]) >> (8 * (a % u))) & mask(w)
            }
        }
    }
    /// The same for a store: the image after the CPU stores `v`.
    fn bus_store(lane: Lane, img: &mut [u8; 16], a: usize, w: usize, v: u64) {
        match lane {
            Lane::Bytes => (0..w).for_each(|i| img[a + i] = (v >> (8 * i)) as u8),
            Lane::Words | Lane::WordPairs => {
                let u = if lane == Lane::Words { 4 } else { 8 };
                let (s, sh) = (a & !(u - 1), 8 * (a % u));
                let n = (be(&img[s..s + u]) & !(mask(w) << sh)) | (v & mask(w)) << sh;
                (0..u).for_each(|i| img[s + i] = (n >> (8 * (u - 1 - i))) as u8);
            }
        }
    }

    #[test]
    fn le_matches_the_target() {
        assert_eq!(LE, cfg!(target_endian = "little"));
    }

    #[test]
    fn sgi_memory_in_both_orders() {
        for le in [true, false] {
            unsafe {
                let m = A(IMG);
                let (a, native) = (at(&m), |n: usize| &m.0[..n]);
                assert_eq!(load::<u16>(le, a), if le { be(&m.0[..2]) as u16 } else { u16::from_ne_bytes(native(2).try_into().unwrap()) });
                assert_eq!(load::<u32>(le, a), if le { be(&m.0[..4]) as u32 } else { u32::from_ne_bytes(native(4).try_into().unwrap()) });
                assert_eq!(load::<u64>(le, a), if le { be(&m.0[..8]) } else { u64::from_ne_bytes(native(8).try_into().unwrap()) });
                assert_eq!(load::<u8>(le, a), 0x01);
                let o = A([0u8; 8]);
                store(le, at(&o), 0x1122_3344_5566_7788u64);
                assert_eq!(o.0, if le { 0x1122_3344_5566_7788u64.to_be_bytes() } else { 0x1122_3344_5566_7788u64.to_ne_bytes() });
                store(le, at(&o), 0x99aau16);
                assert_eq!(&o.0[..2], &if le { 0x99aau16.to_be_bytes() } else { 0x99aau16.to_ne_bytes() });
            }
        }
    }

    #[test]
    fn sgi_memory_helpers_follow_the_build() {
        unsafe {
            let m = A(IMG);
            if LE {
                assert_eq!(rd16(at(&m)) as u64, be(&m.0[..2]));
                assert_eq!(rd32(at(&m)) as u64, be(&m.0[..4]));
                assert_eq!(rd64(at(&m)), be(&m.0[..8]));
            }
            assert_eq!(rd8(at(&m)), 1);
            let o = A([0u8; 8]);
            wr32(at(&o), 0xdead_beef);
            wr16(at(&o) + 4, 0x1234);
            wr8(at(&o) + 6, 0x56);
            if LE {
                assert_eq!(o.0[..7], [0xde, 0xad, 0xbe, 0xef, 0x12, 0x34, 0x56]);
                wr64(at(&o), 0x0102_0304_0506_0708);
                assert_eq!(o.0, [1, 2, 3, 4, 5, 6, 7, 8]);
            }
        }
    }

    #[test]
    fn the_inline_twins_move_the_same_bytes_as_the_accessors() {
        unsafe {
            let m = A(IMG);
            assert_eq!(inline::rd16(at(&m)), rd16(at(&m)));
            assert_eq!(inline::rd32(at(&m)), rd32(at(&m)));
            assert_eq!(inline::rd64(at(&m)), rd64(at(&m)));
            let (a, b) = (A([0u8; 8]), A([0u8; 8]));
            inline::wr32(at(&a), 0xdead_beef);
            wr32(at(&b), 0xdead_beef);
            inline::wr64(at(&a), 0x0102_0304_0506_0708);
            wr64(at(&b), 0x0102_0304_0506_0708);
            assert_eq!(a.0, b.0);
        }
    }

    #[test]
    fn a_cell_filled_through_the_helpers_reads_back() {
        let (mut a, mut b, mut c) = (0u16, 0u32, 0u64);
        unsafe {
            wr16(&mut a as *mut u16 as u64, 0x1234);
            wr32(&mut b as *mut u32 as u64, 0x1234_5678);
            wr64(&mut c as *mut u64 as u64, 0x1234_5678_9abc_def0);
        }
        assert_eq!((cell16(a), cell32(b), cell64(c)), (0x1234, 0x1234_5678, 0x1234_5678_9abc_def0));
        // and the other way: a value set as a cell is what a callee's `rd` sees
        let d = cell32(0xcafe_f00d);
        assert_eq!(unsafe { rd32(at(&d)) }, 0xcafe_f00d);
        assert_eq!(0x1122u16.rev(false), 0x1122);
        assert_eq!(0x1122u16.rev(true), 0x2211);
    }

    #[test]
    fn chip_registers_reverse_by_the_one_switch() {
        for le in [true, false] {
            unsafe {
                let m = A(IMG);
                let want = if le && HUB_REG_SWAP { be(&m.0[..8]) } else { u64::from_ne_bytes(m.0[..8].try_into().unwrap()) };
                assert_eq!(load::<u64>(le && HUB_REG_SWAP, at(&m)), want);
            }
        }
        unsafe {
            let m = A(IMG);
            assert_eq!(rd_hub(at(&m)), if LE && HUB_REG_SWAP { be(&m.0[..8]) } else { rd64_raw(at(&m)) });
            let o = A([0u8; 8]);
            wr_hub(at(&o), 0x0102_0304_0506_0708);
            assert_eq!(o.0, if LE && HUB_REG_SWAP { [1, 2, 3, 4, 5, 6, 7, 8] } else { 0x0102_0304_0506_0708u64.to_ne_bytes() });
        }
    }
    unsafe fn rd64_raw(a: u64) -> u64 {
        unsafe { load(false, a) }
    }

    #[test]
    fn chip_switch_equals_the_chip_crate() {
        let src = include_str!("../../../crates/hub/src/lib.rs");
        let line = src.lines().find(|l| l.starts_with(concat!("pub const ", "HUB_REG_SWAP", ": bool = "))).unwrap();
        let v = line.rsplit('=').next().unwrap().trim().trim_end_matches(';');
        assert_eq!(HUB_REG_SWAP, v.parse::<bool>().unwrap(), "{line}");
    }

    #[test]
    fn bus_registers_follow_the_byte_address_rule() {
        unsafe {
            let m = A(IMG);
            // a 32-bit register at doubleword offset 4 is read at offset 4 and reversed
            assert_eq!(rd_bus32(at(&m) + 4) as u64, if LE { be(&m.0[4..8]) } else { rd32(at(&m) + 4) as u64 });
            assert_eq!(rd_bus16(at(&m) + 2), rd16(at(&m) + 2));
            assert_eq!(rd_bus64(at(&m)), rd64(at(&m)));
            let (a, b) = (A([0u8; 8]), A([0u8; 8]));
            wr_bus32(at(&a) + 4, 0x0a0b_0c0d);
            wr32(at(&b) + 4, 0x0a0b_0c0d);
            wr_bus16(at(&a), 0x0102);
            wr16(at(&b), 0x0102);
            assert_eq!(a.0, b.0);
            if LE {
                assert_eq!(a.0, [1, 2, 0, 0, 0x0a, 0x0b, 0x0c, 0x0d]);
            }
            wr_bus64(at(&a), 0x1122_3344_5566_7788);
            wr64(at(&b), 0x1122_3344_5566_7788);
            assert_eq!(a.0, b.0);
        }
    }

    #[test]
    fn flash_reads_the_stored_value_under_each_reading() {
        for lane in LANES {
            for w in [1usize, 2, 4, 8] {
                for a in (0..16).step_by(w) {
                    let want = be(&IMG[a..a + w]);
                    let got = if w == 8 && lane == Lane::Words {
                        // two word accesses, high word first
                        let word = |x: usize| {
                            let (wa, wr) = flash_at(lane, true, x as u64, 4);
                            let v = bus_load(lane, &IMG, wa as usize, 4) as u32;
                            (if wr { v.swap_bytes() } else { v }) as u64
                        };
                        word(a) << 32 | word(a + 4)
                    } else {
                        let (ba, rev) = flash_at(lane, true, a as u64, w as u64);
                        let v = bus_load(lane, &IMG, ba as usize, w);
                        match (w, rev) {
                            (2, true) => (v as u16).swap_bytes() as u64,
                            (4, true) => (v as u32).swap_bytes() as u64,
                            (8, true) => v.swap_bytes(),
                            _ => v,
                        }
                    };
                    assert_eq!(got, want, "{lane:?} w={w} a={a}");
                }
            }
        }
    }

    #[test]
    fn flash_writes_land_where_sgis_code_means() {
        for lane in LANES {
            for w in [1usize, 2, 4, 8] {
                for a in (0..16).step_by(w) {
                    let v = 0x1122_3344_5566_7788u64 & mask(w);
                    let mut img = IMG;
                    let mut want = IMG;
                    (0..w).for_each(|i| want[a + i] = (v >> (8 * (w - 1 - i))) as u8);
                    let sv = |x: u64, n: usize| match n {
                        2 => (x as u16).swap_bytes() as u64,
                        4 => (x as u32).swap_bytes() as u64,
                        8 => x.swap_bytes(),
                        _ => x,
                    };
                    if w == 8 && lane == Lane::Words {
                        for (x, part) in [(a, v >> 32), (a + 4, v & 0xffff_ffff)] {
                            let (ba, rev) = flash_at(lane, true, x as u64, 4);
                            bus_store(lane, &mut img, ba as usize, 4, if rev { sv(part, 4) } else { part });
                        }
                    } else {
                        let (ba, rev) = flash_at(lane, true, a as u64, w as u64);
                        bus_store(lane, &mut img, ba as usize, w, if rev { sv(v, w) } else { v });
                    }
                    assert_eq!(img, want, "{lane:?} w={w} a={a}");
                }
            }
        }
    }

    #[test]
    fn flash_helpers_on_host_memory_and_big_endian() {
        // host memory is the Bytes reading
        unsafe {
            let m = A(IMG);
            assert_eq!(rd_flash32_in(Lane::Bytes, true, at(&m)) as u64, be(&m.0[..4]));
            assert_eq!(rd_flash64_in(Lane::Bytes, true, at(&m)), be(&m.0[..8]));
            assert_eq!(rd_flash16_in(Lane::Bytes, true, at(&m) + 2) as u64, be(&m.0[2..4]));
            let o = A([0u8; 8]);
            wr_flash32_in(Lane::Bytes, true, at(&o) + 4, 0x0102_0304);
            assert_eq!(o.0[4..], [1, 2, 3, 4]);
            // a big-endian CPU sees the image as stored, whatever the reading
            for lane in LANES {
                assert_eq!(flash_at(lane, false, 12, 4), (12, false));
                assert_eq!(rd_flash32_in(lane, false, at(&m)), load::<u32>(false, at(&m)));
                assert_eq!(rd_flash8_in(lane, false, at(&m) + 3), 0x67);
            }
        }
    }

}
