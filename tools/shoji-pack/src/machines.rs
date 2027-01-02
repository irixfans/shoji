//! Declarative SGI machine table covering every PROM flash layout in shoji.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    Mips32,
    Mips64,
}

#[derive(Clone, Copy, Debug)]
pub struct Machine {
    pub id: &'static str,
    pub family: &'static str,
    pub arch: Arch,
    pub flash_bytes: usize,
    pub usable_bytes: usize,
    pub le_lane_xor: usize,
    pub be_target: &'static str,
    pub le_target: &'static str,
    pub reserved_note: &'static str,
}

pub const MACHINES: &[Machine] = &[
    Machine {
        id: "ip22",
        family: "Indigo2",
        arch: Arch::Mips32,
        flash_bytes: 512 * 1024,
        usable_bytes: 512 * 1024,
        le_lane_xor: 3,
        be_target: "ip22/prom/targets/mips-r4000-none.json",
        le_target: "ip22/prom/targets/mipsel-r4000-none.json",
        reserved_note: "512 KiB flat flash, LE byte-swapped per 32-bit word",
    },
    Machine {
        id: "ip24",
        family: "Indy",
        arch: Arch::Mips32,
        flash_bytes: 512 * 1024,
        usable_bytes: 512 * 1024,
        le_lane_xor: 3,
        be_target: "ip22/prom/targets/mips-r4000-none.json",
        le_target: "ip22/prom/targets/mipsel-r4000-none.json",
        reserved_note: "512 KiB flat flash, LE byte-swapped per 32-bit word",
    },
    Machine {
        id: "ip27",
        family: "Origin 200 / Origin 2000 / Onyx2",
        arch: Arch::Mips64,
        flash_bytes: 1024 * 1024,
        usable_bytes: 0x0e_0000, // 896 KiB (sectors 14-15 = 128 KiB PROM log reserved for IRIX)
        le_lane_xor: 7,
        be_target: "ip27/prom/targets/mips64-r10000-none.json",
        le_target: "ip27/prom/targets/mips64el-r10000-none.json",
        reserved_note: "sectors 14-15 (0xe0000..0x100000) reserved for SGI/IRIX PROM log; 64-bit lane reverse",
    },
    Machine {
        id: "io6",
        family: "BaseIO-G card (Origin 2000 / Onyx2)",
        arch: Arch::Mips64,
        flash_bytes: 1024 * 1024,
        usable_bytes: 1024 * 1024,
        le_lane_xor: 0,
        be_target: "ip27/prom/targets/mips64-r10000-none.json",
        le_target: "ip27/prom/targets/mips64el-r10000-none.json",
        reserved_note: "optional card PROM (1 MiB AM29LV800B); Origin 200 has no BaseIO card so nothing may live only here",
    },
    Machine {
        id: "ip30",
        family: "Octane / Octane2",
        arch: Arch::Mips64,
        flash_bytes: 1024 * 1024,
        usable_bytes: 0x0f_0000, // 960 KiB (top 64 KiB sector = NVRAM/env)
        le_lane_xor: 0,
        be_target: "ip27/prom/targets/mips64-r10000-none.json",
        le_target: "ip27/prom/targets/mips64el-r10000-none.json",
        reserved_note: "top 64 KiB sector (0xf0000..0x100000) reserved for env variables",
    },
    Machine {
        id: "ip32",
        family: "O2",
        arch: Arch::Mips32,
        flash_bytes: 512 * 1024,
        usable_bytes: 512 * 1024,
        le_lane_xor: 0,
        be_target: "ip32/targets/mips-r5000-none.json",
        le_target: "ip32/targets/mipsel-r5000-none.json",
        reserved_note: "512 KiB segmented flash (sloader/post1/version/env/firmware)",
    },
    Machine {
        id: "ip35",
        family: "Origin 300 / 350 / Fuel / Tezro / Onyx 350",
        arch: Arch::Mips64,
        flash_bytes: 2 * 1024 * 1024,
        usable_bytes: 0x1b_0000, // 1728 KiB below recovery sector
        le_lane_xor: 0,
        be_target: "ip27/prom/targets/mips64-r10000-none.json",
        le_target: "ip27/prom/targets/mips64el-r10000-none.json",
        reserved_note: "sector at 0x1b0000 kept for recovery",
    },
];

pub fn lookup(id: &str) -> Option<&'static Machine> {
    MACHINES.iter().find(|m| m.id == id)
}
