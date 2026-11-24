//! Values the stub and the PROM hook share.
#![allow(dead_code)] // each program uses a subset

/// MC MEMCFG0 and MEMCFG1 for banks of 128, 128, 128 and 64 MiB: bank 1 at
/// physical 0, bank 0 where the PROM left it, banks 2 and 3 above them. Bank 3
/// is 64 MiB so no bank reaches the devices at 0x1f000000.
pub const MEMCFG0: u32 = 0x7f20_7f00;
pub const MEMCFG1: u32 = 0x7f40_2f60;

/// Where the PROM put bank 1 before the remap; the stub stages images at
/// this plus their final physical address.
pub const BANK1_OLD: u32 = 0x1000_0000;
pub const LAYER_PHYS: u32 = 0x0002_0000;
pub const RAMDISK_PHYS: u32 = 0x0400_0000;

/// Hand-off block, in a page the layer keeps (FirmwarePermanent): the hook finds
/// the layer through it, on the first start and after every WR_ST restart.
/// Words: magic, entry, a0, a1, a2, sp, Status, ra, scsihostid.
pub const HANDOFF_PHYS: u32 = 0x0006_0000;
pub const HANDOFF_MAGIC: u32 = 0x1e11_f00d;
pub const LAYER_ENTRY: u32 = 0xa002_0000;
pub const LAYER_STACK: u32 = 0xa006_0000;
pub const LAYER_STATUS: u32 = 0x2000_0000; // CU1, interrupts off, BEV clear

/// The NT ARC stage's environment seed: a text file of NAME=VALUE lines from the volume-header disk,
/// zero-padded, in the page after the boot-variable block. A power cycle returns to it.
pub const SEED_PHYS: u32 = HANDOFF_PHYS + 0x2000;
pub const SEED_SIZE: u32 = 0x1c00;

/// The stock IP24 5.3 PROM's flip routine and the reset-path word the hook returns to.
pub const PROM_FLIP: u32 = 0xbfc0_a810;
pub const PROM_CONTINUE: u32 = 0xbfc0_03fc;
