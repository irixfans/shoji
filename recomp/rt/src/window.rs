//! Device windows and SGI's data tables as the generated code reaches them. Both are big-endian, and a little-endian CPU
//! reaches the same bytes at the same addresses, so halfwords and wider are reversed there (the O2's rule).

use core::ptr::{read_volatile, write_volatile};

/// A block of device registers at a CPU address.
#[derive(Clone, Copy)]
pub struct Window {
    base: usize,
}

impl Window {
    pub const fn new(base: usize) -> Window {
        Window { base }
    }

    fn ptr<T>(self, off: u32) -> *mut T {
        (self.base + off as usize) as *mut T
    }

    pub unsafe fn read8(self, off: u32) -> u8 {
        read_volatile(self.ptr(off))
    }

    #[cfg_attr(recomp_trace, inline(never))]
    pub unsafe fn read16(self, off: u32) -> u16 {
        u16::from_be(read_volatile(self.ptr(off)))
    }

    #[cfg_attr(recomp_trace, inline(never))]
    pub unsafe fn read32(self, off: u32) -> u32 {
        u32::from_be(read_volatile(self.ptr(off)))
    }

    #[cfg_attr(recomp_trace, inline(never))]
    pub unsafe fn read64(self, off: u32) -> u64 {
        u64::from_be(load64(self.ptr(off)))
    }

    pub unsafe fn write8(self, off: u32, v: u8) {
        write_volatile(self.ptr(off), v)
    }

    #[cfg_attr(recomp_trace, inline(never))]
    pub unsafe fn write16(self, off: u32, v: u16) {
        write_volatile(self.ptr(off), v.to_be())
    }

    #[cfg_attr(recomp_trace, inline(never))]
    pub unsafe fn write32(self, off: u32, v: u32) {
        write_volatile(self.ptr(off), v.to_be())
    }

    #[cfg_attr(recomp_trace, inline(never))]
    pub unsafe fn write64(self, off: u32, v: u64) {
        store64(self.ptr(off), v.to_be())
    }
}

/// The same block on each node of a NUMA machine; `node` is the address bits that pick one.
#[cfg(target_pointer_width = "64")]
#[derive(Clone, Copy)]
pub struct NodeWindow {
    base: usize,
}

#[cfg(target_pointer_width = "64")]
impl NodeWindow {
    pub const fn new(base: usize) -> NodeWindow {
        NodeWindow { base }
    }

    fn window(self, node: u64) -> Window {
        Window::new(self.base + node as usize)
    }

    pub unsafe fn read8(self, node: u64, off: u32) -> u8 {
        self.window(node).read8(off)
    }

    pub unsafe fn write8(self, node: u64, off: u32, v: u8) {
        self.window(node).write8(off, v)
    }

    pub unsafe fn read16(self, node: u64, off: u32) -> u16 {
        self.window(node).read16(off)
    }

    pub unsafe fn write16(self, node: u64, off: u32, v: u16) {
        self.window(node).write16(off, v)
    }

    pub unsafe fn read32(self, node: u64, off: u32) -> u32 {
        self.window(node).read32(off)
    }

    pub unsafe fn write32(self, node: u64, off: u32, v: u32) {
        self.window(node).write32(off, v)
    }

    pub unsafe fn read64(self, node: u64, off: u32) -> u64 {
        self.window(node).read64(off)
    }

    pub unsafe fn write64(self, node: u64, off: u32, v: u64) {
        self.window(node).write64(off, v)
    }
}

#[cfg(target_pointer_width = "64")]
unsafe fn load64(p: *const u64) -> u64 {
    read_volatile(p)
}

#[cfg(target_pointer_width = "64")]
unsafe fn store64(p: *mut u64, v: u64) {
    write_volatile(p, v)
}

// Translated routines reach devices through plain pointers. The O2's devices are big-endian, so a little-endian CPU
// reverses what it moves between CRIME and the flash (uncached); RAM holds the CPU's own order.
#[cfg(target_pointer_width = "32")]
#[inline(always)]
fn on_device(address: usize) -> bool {
    // MACE's PCI I/O window places bytes straight
    cfg!(all(target_endian = "little", not(feature = "ip24")))
        && (0xb400_0000..0xbfc0_0000).contains(&address)
        && !(0xb800_0000..0xba00_0000).contains(&address)
}

/// Where a little-endian Indy reaches the register SGI's big-endian code addressed. Its values are unchanged; the MC's
/// words answer four bytes lower, and bytes and halfwords in the GIO slots and the HPC3 sit in the other lane.
#[cfg(target_pointer_width = "32")]
#[inline(always)]
fn bus_address<T>(p: *const T) -> *const T {
    let (address, size) = (p as usize, core::mem::size_of::<T>());
    let kernel = (0x8000_0000..0xc000_0000).contains(&address) && size == core::mem::align_of::<T>();
    if !cfg!(all(target_endian = "little", feature = "ip24")) || !kernel {
        return p;
    }
    let flip = match (address & 0x1fff_ffff, size) {
        (0x1fa0_0000..0x1fa2_0000, 4) => 4,
        (0x1f00_0000..0x1fa0_0000 | 0x1fb0_0000..0x1fc0_0000, 1 | 2) => 4 - size,
        _ => 0,
    };
    (address ^ flip) as *const T
}

/// SGI sets up HPC3 DMA for a big-endian CPU. A little-endian Indy's descriptors (GIO_MISC) and SCSI data (channel
/// control) are in its own order, so bit 1 of those words stays set.
#[cfg(target_pointer_width = "32")]
#[inline(always)]
unsafe fn dma_order<T>(mut v: T, address: *const T) -> T {
    let hpc3 = matches!(address as usize & 0x1fff_ffff, 0x1fbb_0004 | 0x1fb9_1004 | 0x1fb9_3004);
    if cfg!(all(target_endian = "little", feature = "ip24")) && core::mem::size_of::<T>() == 4 && hpc3 {
        *core::ptr::addr_of_mut!(v).cast::<u32>() |= 2;
    }
    v
}

#[cfg(target_pointer_width = "32")]
#[inline(always)]
unsafe fn bus_order<T>(mut v: T, address: *const T) -> T {
    let size = core::mem::size_of::<T>();
    // one register's width; an array or a structure has a smaller alignment than size
    if on_device(address as usize) && size == core::mem::align_of::<T>() {
        let p = core::ptr::addr_of_mut!(v);
        match size {
            2 => *p.cast::<u16>() = (*p.cast::<u16>()).swap_bytes(),
            4 => *p.cast::<u32>() = (*p.cast::<u32>()).swap_bytes(),
            8 => *p.cast::<u64>() = (*p.cast::<u64>()).swap_bytes(),
            _ => {}
        }
    }
    v
}

/// A translated routine's volatile load.
#[cfg(target_pointer_width = "32")]
#[cfg_attr(target_endian = "little", inline(never))]
#[cfg_attr(target_endian = "big", inline(always))]
pub unsafe fn bus_read<T>(p: *const T) -> T {
    bus_order(read_volatile(bus_address(p)), p)
}

/// SGI's two halfword loads, where a translated routine reads them as one word: the first is the high half.
#[cfg(target_pointer_width = "32")]
#[inline]
pub unsafe fn read_halves(p: *const u32) -> u32 {
    let half = p.cast::<u16>();
    u32::from(bus_read(half)) << 16 | u32::from(bus_read(half.add(1)))
}

/// A translated routine's volatile store.
#[cfg(target_pointer_width = "32")]
#[cfg_attr(target_endian = "little", inline(never))]
#[cfg_attr(target_endian = "big", inline(always))]
pub unsafe fn bus_write<T>(p: *mut T, v: T) {
    write_volatile(bus_address(p).cast_mut(), bus_order(dma_order(v, p), p))
}

/// A translated routine's doubleword load.
#[cfg(target_pointer_width = "32")]
#[cfg_attr(recomp_trace, inline(never))]
pub unsafe fn bus_load64(p: *const u64) -> u64 {
    bus_order(load64(p), p)
}

/// A translated routine's doubleword store.
#[cfg(target_pointer_width = "32")]
#[cfg_attr(recomp_trace, inline(never))]
pub unsafe fn bus_store64(p: *mut u64, v: u64) {
    store64(p, bus_order(v, p))
}

// o32 splits a 64-bit volatile into two word accesses, which these devices refuse.
/// One doubleword load, in the CPU's byte order.
#[cfg(target_pointer_width = "32")]
pub unsafe fn load64(p: *const u64) -> u64 {
    let (high, low): (u32, u32);
    core::arch::asm!(
        ".set push", ".set mips3", ".set noat",
        "ld {t}, 0({p})", "dsra32 {h}, {t}, 0", "sll {l}, {t}, 0",
        ".set pop",
        p = in(reg) p, t = out(reg) _, h = lateout(reg) high, l = lateout(reg) low, options(nostack),
    );
    u64::from(high) << 32 | u64::from(low)
}

/// One doubleword store, in the CPU's byte order.
#[cfg(target_pointer_width = "32")]
pub unsafe fn store64(p: *mut u64, v: u64) {
    core::arch::asm!(
        ".set push", ".set mips3", ".set noat",
        "dsll32 {t}, {h}, 0", "dsll32 {u}, {l}, 0", "dsrl32 {u}, {u}, 0", "or {t}, {t}, {u}", "sd {t}, 0({p})",
        ".set pop",
        p = in(reg) p, h = in(reg) (v >> 32) as u32, l = in(reg) v as u32, t = out(reg) _, u = out(reg) _, options(nostack),
    );
}

macro_rules! be_read {
    ($($name:ident: $ty:ty;)*) => {$(
        /// Reads a big-endian table entry.
        pub unsafe fn $name(addr: usize) -> $ty {
            <$ty>::from_be(core::ptr::read(addr as *const $ty))
        }
    )*};
}

be_read! {
    be_read8: u8;
    be_read16: u16;
    be_read32: u32;
    be_read64: u64;
}
