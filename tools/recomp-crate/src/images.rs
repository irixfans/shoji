//! What differs between the PROMs a crate can be assembled for.

/// Where a PROM's image goes in memory.
#[derive(Clone, Copy, PartialEq)]
pub enum Layout {
    /// The O2's `firmware` segment, which `recomp-link` packs into a flash image.
    O2,
    /// A flat Origin PROM at its load address; linked and measured, with no image writer yet.
    Origin,
}

pub struct Image {
    pub name: &'static str,
    /// The segment's name in chips' facts.
    pub segment: &'static str,
    pub layout: Layout,
    /// Its hand-written routines, under `recomp/`.
    pub hand: &'static str,
    /// Big- then little-endian target specs, under the checkout.
    pub targets: [&'static str; 2],
    /// A second address SGI's code runs at, standing for the load address: uncached, or the reset-vector window.
    pub alias: Option<u64>,
}

pub const O2: Image = Image {
    name: "o2",
    segment: "firmware",
    layout: Layout::O2,
    hand: "hand",
    targets: ["ip32/targets/mips-r5000-none.json", "ip32/targets/mipsel-r5000-none.json"],
    alias: Some(0xa100_0000),
};

const ORIGIN_TARGETS: [&str; 2] = ["ip27/prom/targets/mips64-r10000-none.json", "ip27/prom/targets/mips64el-r10000-none.json"];

pub const IP27: Image = Image {
    name: "ip27",
    segment: "ip27prom",
    layout: Layout::Origin,
    hand: "hand/ip27",
    targets: ORIGIN_TARGETS,
    alias: Some(0xffff_ffff_bfc0_0000),
};

pub const IO6: Image =
    Image { name: "io6", segment: "io6prom", layout: Layout::Origin, hand: "hand/io6", targets: ORIGIN_TARGETS, alias: None };

pub const IP35: Image = Image {
    name: "ip35",
    segment: "ip35prom",
    layout: Layout::Origin,
    hand: "hand/ip35",
    targets: ORIGIN_TARGETS,
    alias: Some(0xffff_ffff_bfc0_0000),
};

impl Image {
    pub fn by_name(name: &str) -> Option<&'static Image> {
        [&O2, &IP27, &IO6, &IP35].into_iter().find(|i| i.name == name)
    }

    /// The generated crate's package name.
    pub fn krate(&self) -> String {
        format!("recomp-{}", self.name)
    }
}
