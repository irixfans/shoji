//! Origin 200 (IP27 software platform) on QEMU's origin200 machine with the
//! little-endian restart. Console is the IOC3 UART behind the Bridge, reached
//! through a TLB entry with the uncached I/O attribute; KSEG1 cannot reach it.
use crate::tree::*;
use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

pub const NAME: &str = if cfg!(feature = "origin2000") { "Origin 2000 (IP27)" } else { "Origin 200 (IP27)" };
pub const RAM_BYTES: u32 = 128 << 20;
pub const RAMDISK_PHYS: u32 = 0x0400_0000;
/// CP0 Count runs at half the 180 MHz CPU clock in the model (measured against the Hub RT
/// counter: 90.0 MHz).
pub const COUNT_HZ: u32 = 90_000_000;
/// ARC name of the RAM disk, whose partitions follow.
pub const BOOT_DEV: &str = "multi(0)disk(0)rdisk(0)";
/// Firmware pages that outlive the boot: .bss, where the restart blocks are.
pub const PERMANENT_PAGES: (u32, u32) = (2, 4);
pub const SHADOW_RESERVE: u32 = 0;

/// Called once the tree and the environment exist.
pub fn ready() {
    #[cfg(feature = "origin2000")]
    if *NODE1.m() {
        crate::p!("Hub on the other node numbered 1\n");
    }
}

/// ARC FlushAllCaches: nothing to write back, no cache is initialised here.
pub fn flush_caches() {}

/// No memory setup of its own to check.
pub fn memory_ok() -> bool {
    true
}

const BRIDGE_PHYS: u32 = 0x0800_0000;
const HUB_PHYS: u32 = 0x0100_0000;
const VA_HUB: u32 = 0xc400_0000;
const NI: u32 = VA_HUB + 0x60_0000;
const VA_BRIDGE: u32 = 0xc200_0000;
const IOC3_WIN: u32 = 0x60_0000;
const UART: u32 = VA_BRIDGE + IOC3_WIN + 0x20178; // byte registers, stride 1
/// With the Bridge in little-endian system mode the model's byte registers are at the address
/// XOR 3 (measured: a store at UART+3 reached register 0). The spike branch needs none.
const UART_XOR: u32 = if BRIDGE_LE { 3 } else { 0 };
const fn reg(n: u32) -> u32 {
    UART + (n ^ UART_XOR)
}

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

/// QEMU's Bridge with the little-endian system mode change answers 32-bit registers at the
/// slot's own offset in natural byte order. Older Origin 200 branches predate it: registers
/// at slot offset 4, byte-swapped. Build with feature `bridge-le` for the former.
const BRIDGE_LE: bool = cfg!(feature = "bridge-le");
const REG_LANE: u32 = if BRIDGE_LE { 0 } else { 4 };

fn word(v: u32) -> u32 {
    if BRIDGE_LE { v } else { v.swap_bytes() }
}

/// A Bridge register or PCI configuration dword, in the model's byte order.
unsafe fn bridge32(off: u32, v: u32) {
    unsafe { write_volatile((VA_BRIDGE + off) as *mut u32, word(v)) };
}

/// What the hand-off stage owes the HAL: Bridge in default system mode (Control bit 9, SYS_END,
/// clear) and no device swapping bytes (Device register bits 20, 19 and 13). The Bridge comes out
/// of reset in big-endian system mode, so this runs first and with the big-endian lanes
/// (registers at slot offset 4, byte-swapped); once SYS_END is clear a little-endian model
/// answers at the slot offset in natural order, which [`bridge32`] uses under `bridge-le`.
unsafe fn hand_off_bridge() {
    const SYS_END: u32 = 1 << 9;
    const DEV_SWAPS: u32 = (1 << 20) | (1 << 19) | (1 << 13);
    let rd = |at: u32| unsafe { read_volatile((VA_BRIDGE + at + 4) as *const u32).swap_bytes() };
    let wr = |at: u32, v: u32| unsafe { write_volatile((VA_BRIDGE + at + 4) as *mut u32, v.swap_bytes()) };
    for dev in 0..8 {
        let at = 0x200 + 8 * dev;
        let v = rd(at);
        if v & DEV_SWAPS != 0 {
            wr(at, v & !DEV_SWAPS);
        }
    }
    // last: from here on a little-endian model answers at the other lanes
    wr(0x20, rd(0x20) & !SYS_END);
}

/// Hub registers are doublewords that a little-endian processor reads and writes byte-swapped.
#[cfg(feature = "origin2000")]
unsafe fn hub_rd(a: u32) -> u64 {
    unsafe { crate::cpu::ld64(a).swap_bytes() }
}

#[cfg(feature = "origin2000")]
unsafe fn hub_wr(a: u32, v: u64) {
    unsafe { crate::cpu::sd64(a, v.swap_bytes()) }
}

/// One vector PIO operation (how firmware reaches a Hub with no node number) over route 0, the
/// Hub across the cable. `op` 0 reads, 1 writes; `reg` is the offset in the NI block.
#[cfg(feature = "origin2000")]
unsafe fn vector(op: u64, reg: u64, data: u64) -> Option<u64> {
    unsafe {
        hub_wr(NI + 0x380, 0); // clear the status
        hub_wr(NI + 0x208, 0); // route: the Hub on the other end of the cable
        hub_wr(NI + 0x210, data);
        hub_wr(NI + 0x200, reg | op); // launches
        for _ in 0..100_000 {
            let st = hub_rd(NI + 0x300);
            if st >> 63 != 0 {
                return if st & 7 == 4 { None } else { Some(hub_rd(NI + 0x310)) };
            }
        }
    }
    None
}

/// Gives the Hub on the other end of the cable node number 1 (every Hub comes up as node 0), so
/// its processor can see this node's memory. Returns whether a Hub answered.
#[cfg(feature = "origin2000")]
unsafe fn number_partner() -> bool {
    const NODE_SHIFT: u32 = 8;
    const NODE_MASK: u64 = 0x1ff << NODE_SHIFT;
    unsafe {
        let Some(status) = vector(0, 0, 0) else { return false };
        vector(1, 0, (status & !NODE_MASK) | 1 << NODE_SHIFT).is_some()
    }
}

pub fn init() {
    unsafe {
        map_io(0, VA_BRIDGE, BRIDGE_PHYS);
        #[cfg(feature = "origin2000")]
        {
            map_io(1, VA_HUB, HUB_PHYS);
            *NODE1.m() = number_partner();
        }
        hand_off_bridge();
        let cfg2 = 0x2_0000 + 2 * 0x1000;
        bridge32(cfg2 + 0x10, 0x1000_0000); // IOC3 BAR0
        bridge32(cfg2 + 0x04, 0x6); // memory and bus master
        bridge32(0x200 + 8 * 2 + REG_LANE, 0x1100); // Bridge device(2) window
        // direct map to the Hub; on an Origin 2000 the HAL fills in the Hub's widget
        bridge32(0x80 + REG_LANE, if HUB_WIDGET == 0xff { 0 } else { HUB_WIDGET << 20 });
        bridge32(IOC3_WIN + 0x28, 0x0007_ae5e); // IOC3 chip control
        write_volatile(reg(3) as *mut u8, 0x03); // 8N1
        if cfg!(feature = "display5") {
            // Legacy VGA ports and 0xa0000 answer only with I/O and memory decode on; the
            // frame buffer BAR (up to 4 MiB) and the register BAR go to free PCI memory.
            let cfg5 = 0x2_0000 + 5 * 0x1000;
            bridge32(cfg5 + 0x10, 0x0c00_0000);
            bridge32(cfg5 + 0x18, 0x0c40_0000);
            bridge32(cfg5 + 0x04, 0x7);
        }
    }
}

/// Set when a second node was found and numbered.
#[cfg(feature = "origin2000")]
static NODE1: crate::cpu::Global<bool> = crate::cpu::Global::new(false);

pub fn put(b: u8) {
    unsafe {
        while read_volatile(reg(5) as *const u8) & 0x20 == 0 {}
        write_volatile(reg(0) as *mut u8, b);
    }
}

pub fn rx_ready() -> bool {
    unsafe { read_volatile(reg(5) as *const u8) & 1 != 0 }
}

pub fn get_blocking() -> u8 {
    while !rx_ready() {}
    unsafe { read_volatile(reg(0) as *const u8) }
}

pub fn cpu_name() -> &'static str {
    match crate::cpu::prid() >> 8 & 0xff {
        0x09 => "R10000",
        0x0e => "R12000",
        _ => "unknown",
    }
}

/// Device slots holding a card: the base machine's, plus a display in slot 5 under `display5`.
const SLOTS: u32 = if cfg!(feature = "display5") { 0b0010_0111 } else { 0b0000_0111 };
/// The widget the Bridge's packets name to reach the Hub: any on a direct-attached Origin 200. On
/// an Origin 2000 it is the Hub's Crossbow port (9 on QEMU's one-node deskside), which the HAL
/// finds from the Crossbow's link status when the word says 0xff.
const HUB_WIDGET: u32 = if cfg!(feature = "origin2000") { 0xff } else { 0 };
/// Bridge pin of the IOC3's interrupt: 3 on the Origin 200's system board, 4 on a BaseIO.
const IOC3_PIN: u32 = if cfg!(feature = "origin2000") { 4 } else { 3 };
/// Platform block board kind: 1 Origin 200, 2 Origin 2000.
const BOARD_KIND: u32 = if cfg!(feature = "origin2000") { 2 } else { 1 };
const CACHE: u32 = cache_key(32 << 10, 32);
const IO: u32 = INPUT | OUTPUT;

/// The platform block the HAL reads from the system node: a partial resource list (version 1,
/// revision 2) with one device-specific descriptor whose data is OrigiNT's platform words:
/// version 2, board 1 (Origin 200), Bridge widget 8, Hub widget 0, nasid 0, one CPU slice,
/// IOC3 interrupt pin 3, IOC3 device 2 and the mask of device slots holding a card. A real
/// loader probes the slots (an empty one answers a configuration read with a bus error); this
/// one knows the model's base machine: two ISP1040s and the IOC3 at devices 0 to 2.
const fn platform_config() -> [u8; 60] {
    let words: [u32; 15] = [0x0002_0001, 1, 0x0000_0005, 36, 0, 0, 2, BOARD_KIND, 8, HUB_WIDGET, 0, 1, IOC3_PIN, 2, SLOTS];
    let mut b = [0u8; 60];
    let mut i = 0;
    while i < 15 {
        let w = words[i].to_le_bytes();
        b[4 * i] = w[0];
        b[4 * i + 1] = w[1];
        b[4 * i + 2] = w[2];
        b[4 * i + 3] = w[3];
        i += 1;
    }
    b
}

static PLATFORM_CFG: [u8; 60] = platform_config();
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
    // NT's IoQueryDeviceDescription finds the PCI bus in the registry copy of this tree, and
    // scsiport looks for its adapters through it: without the node a PCI miniport is never asked.
    node(0, ADAPTER, MULTI_ADAPTER, 0, 0, "PCI\0", &[]),
];
