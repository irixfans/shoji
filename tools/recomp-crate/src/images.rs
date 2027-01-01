//! What differs between the PROMs a crate can be assembled for.

use std::ops::Range;

/// Where a PROM's image goes in memory.
#[derive(Clone, Copy, PartialEq)]
pub enum Layout {
    /// The O2's `firmware` segment, which `recomp-link` packs into a flash image.
    O2,
    /// A flat PROM at its load address: the Origin ones, and the Indy's.
    Flat,
}

#[derive(Clone)]
pub struct Image {
    pub name: &'static str,
    /// The segment's name in chips' facts.
    pub segment: &'static str,
    pub layout: Layout,
    /// Its hand-written routines, under `recomp/`.
    pub hand: &'static str,
    /// Big- then little-endian target specs, under the checkout.
    pub targets: [&'static str; 2],
    /// A second address SGI's code runs at, standing for the load address: uncached, cached, or the reset-vector window.
    pub alias: Option<u64>,
    /// The bytes of the ABI's addresses.
    pub width: u64,
    /// The bytes of one pointer in SGI's data.
    pub pointer: u64,
    /// The load address, when the facts give none.
    pub load: Option<u64>,
    /// Where our `.bss` goes, when not above the RAM the facts record.
    pub bss: Option<Range<u64>>,
    /// SGI's variables outside its image, which translated routines name by address.
    pub ram: Option<Range<u64>>,
    /// The offset of the first vector slot that is an exception vector.
    pub exceptions: u64,
    /// Where the exception frame and stack go, when `.bss` cannot take them.
    pub exception_ram: Option<u64>,
    /// Kernel segments that are RAM, where devices need the runtime to reach them: an access proven to lie in one stays
    /// plain and any other goes through `recomp_rt::bus_*`. Empty when the accesses are left alone.
    pub bus_ram: &'static [Range<u32>],
    /// Where a little-endian image's translated code is unpacked to from the flash, when it does not fit in place.
    pub packed: Option<Range<u64>>,
}

#[allow(clippy::single_range_in_vec_init)]
pub const O2: Image = Image {
    name: "o2",
    segment: "firmware",
    layout: Layout::O2,
    hand: "hand",
    targets: ["ip32/targets/mips-r5000-none.json", "ip32/targets/mipsel-r5000-none.json"],
    alias: Some(0xa100_0000),
    width: 4,
    pointer: 4,
    load: None,
    bss: None,
    ram: None,
    exceptions: 0x100,
    exception_ram: None,
    // below CRIME
    bus_ram: &[0x8000_0000..0xb400_0000],
    packed: None,
};

const ORIGIN_TARGETS: [&str; 2] = ["ip27/prom/targets/mips64-r10000-none.json", "ip27/prom/targets/mips64el-r10000-none.json"];

// a CPU PROM's .bss is in its flash window, so the exception frame and stack are in cache-as-RAM above the boot stack
const ORIGIN_EXCEPTION_RAM: Option<u64> = Some(0xa800_0000_0010_4000);

pub const IP27: Image = Image {
    name: "ip27",
    segment: "ip27prom",
    layout: Layout::Flat,
    hand: "hand/ip27",
    targets: ORIGIN_TARGETS,
    alias: Some(0xffff_ffff_bfc0_0000),
    width: 8,
    pointer: 8,
    load: None,
    bss: None,
    ram: None,
    exceptions: 0x100,
    exception_ram: ORIGIN_EXCEPTION_RAM,
    bus_ram: &[],
    packed: None,
};

pub const IO6: Image = Image { name: "io6", segment: "io6prom", hand: "hand/io6", alias: None, exception_ram: None, ..IP27 };

pub const IP35: Image = Image { name: "ip35", segment: "ip35prom", hand: "hand/ip35", ..IP27 };

/// The Octane's (IP30) 4.17 PROM: n64 code with 32-bit pointers, cached at 0x9fc00000 and entered at 0xbfc00000.
pub const IP30: Image = Image {
    name: "ip30",
    segment: "image",
    hand: "hand/ip30",
    alias: Some(0xffff_ffff_bfc0_0000),
    pointer: 4,
    exceptions: 0x200,
    exception_ram: None,
    ..IP27
};

/// The Indy's (IP24) 5.3 PROM: flash at 0xbfc00000, the same bytes cached at 0x9fc00000, RAM from 0x08000000.
pub const IP24: Image = Image {
    name: "ip24",
    segment: "image",
    layout: Layout::Flat,
    hand: "hand/ip24",
    targets: ["ip22/prom/targets/mips-r4000-none.json", "ip22/prom/targets/mipsel-r4000-none.json"],
    alias: Some(0x9fc0_0000),
    width: 4,
    pointer: 4,
    load: Some(0xbfc0_0000),
    // uncached, under the lowest address SGI's PROM is recorded writing near the top of the first 8 MiB
    bss: Some(0xa872_0000..0xa873_e000),
    ram: Some(0xa873_e000..0xa880_0000),
    exceptions: 0x200,
    exception_ram: None,
    // KSEG0 and KSEG1 below the GIO slots, the MC and the HPC3
    bus_ram: &[0x8000_0000..0x9f00_0000, 0xa000_0000..0xbf00_0000],
    // cached, below our `.bss` (docs/notebooks/recomp-indy.md)
    packed: Some(0x8868_0000..0x8872_0000),
};

impl Image {
    /// An address as the crate's units name it: n64 sign-extends the facts' 32-bit ones.
    pub fn extended(&self, a: u64) -> u64 {
        if self.width == 8 && (0x8000_0000..=0xffff_ffff).contains(&a) {
            a | 0xffff_ffff_0000_0000
        } else {
            a
        }
    }

    pub fn by_name(name: &str) -> Option<&'static Image> {
        [&O2, &IP27, &IO6, &IP35, &IP24, &IP30].into_iter().find(|i| i.name == name)
    }

    /// The program a CPU PROM carries compressed and runs from RAM: its own segment, linked from the same crate.
    pub fn second(&self) -> Option<Image> {
        let segment = match self.segment {
            "ip27prom" => "ip27prom-elf",
            "ip35prom" => "ip35prom-elf",
            _ => return None,
        };
        Some(Image { segment, alias: None, exception_ram: None, ..self.clone() })
    }

    /// The generated crate's package name.
    pub fn krate(&self) -> String {
        format!("recomp-{}", self.name)
    }
}
