//! Origin 200 (IP27 software platform) on QEMU's origin200 machine with the
//! little-endian switch. Console is the IOC3 UART behind the Bridge, reached
//! through a TLB entry with the uncached I/O attribute; KSEG1 cannot reach it.
use crate::tree::*;
use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

pub const NAME: &str = "Origin 200 (IP27)";
pub const RAM_BYTES: u32 = 128 << 20;
pub const RAMDISK_PHYS: u32 = 0x0400_0000;
/// CP0 Count runs at half the 180 MHz CPU clock in the model (measured against the Hub RT
/// counter: 90.0 MHz).
pub const COUNT_HZ: u32 = 90_000_000;
/// ARC name of the RAM disk, whose partitions follow.
pub const BOOT_DEV: &str = "multi(0)disk(0)rdisk(0)";
/// Firmware pages that outlive the boot (none on this board).
pub const PERMANENT_PAGES: (u32, u32) = (0, 0);

/// Called once the tree and the environment exist.
pub fn ready() {}

/// ARC FlushAllCaches: nothing to write back, no cache is initialised here.
pub fn flush_caches() {}

const BRIDGE_PHYS: u32 = 0x0800_0000;
const VA_BRIDGE: u32 = 0xc200_0000;
const IOC3_WIN: u32 = 0x60_0000;
const UART: u32 = VA_BRIDGE + IOC3_WIN + 0x20178; // byte registers, stride 1

/// One 16 MiB I/O page pair: EntryLo0 with the I/O bit (62) and the uncached
/// attribute, EntryLo1 invalid. `dmtc0` works with KX clear.
unsafe fn map_io(index: u32, va: u32, pa: u32) {
    let lo = (pa >> 6) | 0x17;
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "mtc0 {pm}, $5",
            "mtc0 {va}, $10",
            "lui {t}, 0x4000",
            "dsll32 {t}, {t}, 0",
            "or {t}, {t}, {lo}",
            "dmtc0 {t}, $2",
            "li {u}, 1",
            "mtc0 {u}, $3",
            "mtc0 {ix}, $0",
            "nop", "nop", "nop", "nop",
            "tlbwi",
            "nop", "nop", "nop", "nop",
            ".set pop",
            pm = in(reg) 0x01ff_e000u32, va = in(reg) va, lo = in(reg) lo, ix = in(reg) index,
            t = out(reg) _, u = out(reg) _,
            options(nostack),
        );
    }
}

/// A Bridge register or PCI configuration dword: the model keeps the bytes of
/// the big-endian lane, so the value goes in swapped.
unsafe fn bridge32(off: u32, v: u32) {
    unsafe { write_volatile((VA_BRIDGE + off) as *mut u32, v.swap_bytes()) };
}

/// What the hand-off stage owes the HAL: Bridge in default system mode (Control bit 9, SYS_END,
/// clear) and no device swapping bytes (Device register bits 20, 19 and 13).
unsafe fn hand_off_bridge() {
    const SYS_END: u32 = 1 << 9;
    const DEV_SWAPS: u32 = (1 << 20) | (1 << 19) | (1 << 13);
    unsafe {
        let ctl = read_volatile((VA_BRIDGE + 0x20 + 4) as *const u32).swap_bytes();
        bridge32(0x20 + 4, ctl & !SYS_END);
        for dev in 0..8 {
            let at = 0x200 + 8 * dev + 4;
            let v = read_volatile((VA_BRIDGE + at) as *const u32).swap_bytes();
            if v & DEV_SWAPS != 0 {
                bridge32(at, v & !DEV_SWAPS);
            }
        }
    }
}

pub fn init() {
    unsafe {
        map_io(0, VA_BRIDGE, BRIDGE_PHYS);
        let cfg2 = 0x2_0000 + 2 * 0x1000;
        bridge32(cfg2 + 0x10, 0x1000_0000); // IOC3 BAR0
        bridge32(cfg2 + 0x04, 0x6); // memory and bus master
        bridge32(0x200 + 8 * 2 + 4, 0x1100); // Bridge device(2) window
        bridge32(0x80 + 4, 0); // direct map
        bridge32(IOC3_WIN + 0x28, 0x0007_ae5e); // IOC3 chip control
        write_volatile((UART + 3) as *mut u8, 0x03); // 8N1
        hand_off_bridge();
    }
}

pub fn put(b: u8) {
    unsafe {
        while read_volatile((UART + 5) as *const u8) & 0x20 == 0 {}
        write_volatile(UART as *mut u8, b);
    }
}

pub fn rx_ready() -> bool {
    unsafe { read_volatile((UART + 5) as *const u8) & 1 != 0 }
}

pub fn get_blocking() -> u8 {
    while !rx_ready() {}
    unsafe { read_volatile(UART as *const u8) }
}

pub fn cpu_name() -> &'static str {
    match crate::cpu::prid() >> 8 & 0xff {
        0x09 => "R10000",
        0x0e => "R12000",
        _ => "unknown",
    }
}

const CACHE: u32 = cache_key(32 << 10, 32);
const IO: u32 = INPUT | OUTPUT;

/// The platform block the HAL reads from the system node: a partial resource list (version 1,
/// revision 2) with one device-specific descriptor whose data is OrigiNT's platform words:
/// version 1, board 1 (Origin 200), Bridge widget 8, Hub widget 0, nasid 0, one CPU slice,
/// IOC3 interrupt pin 3, IOC3 device 2.
const fn platform_config() -> [u8; 56] {
    let words: [u32; 14] = [0x0002_0001, 1, 0x0000_0005, 32, 0, 0, 1, 1, 8, 0, 0, 1, 3, 2];
    let mut b = [0u8; 56];
    let mut i = 0;
    while i < 14 {
        let w = words[i].to_le_bytes();
        b[4 * i] = w[0];
        b[4 * i + 1] = w[1];
        b[4 * i + 2] = w[2];
        b[4 * i + 3] = w[3];
        i += 1;
    }
    b
}

static PLATFORM_CFG: [u8; 56] = platform_config();
static SERIAL_CFG: [u8; 64] = serial_config(0xc2620178, 4, 0x19, 0x0040_9980);

pub static TREE: &[Spec] = &[
    node(-1, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP27\0", &PLATFORM_CFG),
    node(0, PROCESSOR, CPU, 0, 0, "MIPS-R10000\0", &[]),
    node(1, CACHE_CLASS, PRIMARY_ICACHE, 0, CACHE, "\0", &[]),
    node(1, CACHE_CLASS, PRIMARY_DCACHE, 0, CACHE, "\0", &[]),
    node(1, PROCESSOR, FPU, 0, 0, "MIPS-R10000FPC\0", &[]),
    node(0, ADAPTER, MULTI_ADAPTER, 0, 0, "RAMDISK-BUS\0", &[]),
    node(5, CONTROLLER, DISK_CONTROLLER, IO, 0, "RAMDISK-CTL\0", &[]),
    node(6, PERIPHERAL, DISK_PERIPHERAL, IO, 0, "DEVARC-RAMDISK\0", &[]),
    node(5, CONTROLLER, SERIAL_CONTROLLER, IO | CONSOLE_IN | CONSOLE_OUT, 0, "IOC3-UART\0", &SERIAL_CFG),
];
