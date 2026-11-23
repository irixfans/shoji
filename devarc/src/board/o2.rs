//! O2 (IP32) on QEMU's o2 machine with the little-endian CPU option. Console
//! is MACE UART A; RAM sits at physical 0.
use crate::cpu::{ld64, sd64};
use crate::tree::*;
use core::ptr::{read_volatile, write_volatile};

pub const NAME: &str = "O2 (IP32)";
pub const RAM_BYTES: u32 = 128 << 20;
/// QEMU's loader device puts the disk image here.
pub const RAMDISK_PHYS: u32 = 0x0400_0000;
/// CP0 Count runs at half the 195 MHz CPU clock in the model.
pub const COUNT_HZ: u32 = 97_500_000;
/// ARC name of the RAM disk, whose partitions follow.
pub const BOOT_DEV: &str = "multi(0)disk(0)rdisk(0)";
/// Firmware pages that outlive the boot (none on this board).
pub const PERMANENT_PAGES: (u32, u32) = (0, 0);

/// Called once the tree and the environment exist.
pub fn ready() {}

/// ARC FlushAllCaches: nothing to write back, no cache is initialised here.
pub fn flush_caches() {}

const MACE_RING_BASE: u32 = 0xbf31_0000; // bit 0 holds the ISA bus, and the UARTs, in reset
const UART: u32 = 0xbf39_0000; // registers 256 bytes apart
const CRIME_ID: u32 = 0xb400_0000;

pub fn init() {
    unsafe {
        sd64(MACE_RING_BASE, 0);
        write_volatile((UART + 3 * 0x100) as *mut u8, 0x03); // 8N1
    }
}

pub fn put(b: u8) {
    unsafe {
        while read_volatile((UART + 5 * 0x100) as *const u8) & 0x20 == 0 {}
        write_volatile(UART as *mut u8, b);
    }
}

pub fn rx_ready() -> bool {
    unsafe { read_volatile((UART + 5 * 0x100) as *const u8) & 1 != 0 }
}

pub fn get_blocking() -> u8 {
    while !rx_ready() {}
    unsafe { read_volatile(UART as *const u8) }
}

pub fn cpu_name() -> &'static str {
    match crate::cpu::prid() >> 8 & 0xff {
        0x09 => "R10000",
        0x23 => "R5000",
        _ => "unknown",
    }
}

pub fn crime_id() -> u64 {
    unsafe { ld64(CRIME_ID) }
}

const CACHE: u32 = cache_key(32 << 10, 32);
const IO: u32 = INPUT | OUTPUT;

static SERIAL_CFG: [u8; 64] = serial_config(0xbf390000, 4, 0x19, 0x0040_9980);

pub static TREE: &[Spec] = &[
    node(-1, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP32\0", &[]),
    node(0, PROCESSOR, CPU, 0, 0, "MIPS-R5000\0", &[]),
    node(1, CACHE_CLASS, PRIMARY_ICACHE, 0, CACHE, "\0", &[]),
    node(1, CACHE_CLASS, PRIMARY_DCACHE, 0, CACHE, "\0", &[]),
    node(1, PROCESSOR, FPU, 0, 0, "MIPS-R5000FPC\0", &[]),
    node(0, ADAPTER, MULTI_ADAPTER, 0, 0, "RAMDISK-BUS\0", &[]),
    node(5, CONTROLLER, DISK_CONTROLLER, IO, 0, "RAMDISK-CTL\0", &[]),
    node(6, PERIPHERAL, DISK_PERIPHERAL, IO, 0, "DEVARC-RAMDISK\0", &[]),
    node(5, CONTROLLER, SERIAL_CONTROLLER, IO | CONSOLE_IN | CONSOLE_OUT, 0, "MACE-UART-A\0", &SERIAL_CFG),
];
