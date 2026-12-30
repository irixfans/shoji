//! Origin 200 and Origin 2000 (IP27 software platform) on QEMU, started little-endian at the reset
//! vector by the flash image's mode word (`flash-conf.py`). The console is the IOC3 UART behind the Bridge, reached through a
//! TLB entry with the uncached I/O attribute (KSEG1 cannot reach it). Disks are found by probing the
//! Bridge's slots and the SCSI targets behind each ISP1040.
use core::arch::{asm, global_asm};
use core::ptr::{read_volatile, write_volatile};

use mmio::Io;
use arcfw::devsvc::{DevServices, RamMap};
use arcfw::disk::Disk;
use arcfw::env::{ByteMem, Ip27Nvram, NvBlock, Store};
use arcfw::fw::{self, Global};
use arcfw::memdesc::*;
use arcfw::stage::{Exit, Layout, Platform, Time};
use arcfw::tree::*;

use crate::isp::{Isp, IspDisk, Rings};

/// The IOC3 port nodes' resource list, one definition with the HAL's report of the same ranges.
#[path = "../../ip27/hal/src/serial_nodes.rs"]
mod serial_nodes;

const NAME: &str = if cfg!(feature = "origin2000") { "Origin 2000 (IP27)" } else { "Origin 200 (IP27)" };
/// CP0 Count runs at half the 180 MHz CPU clock in the model (measured against the Hub RT
/// counter: 90.0 MHz).
const COUNT_HZ: u32 = 90_000_000;
/// Firmware pages: exception block, SPB, the restart blocks (kept for the HAL), then code, data and stack.
const FIRMWARE_END_PAGE: u32 = RAM_PAGE + 0x60;
const PERMANENT_PAGES: (u32, u32) = (RAM_PAGE + 2, RAM_PAGE + 4);
const KEPT_END: u32 = sn_kept_end(RAM_PAGE, PERMANENT_PAGES.1);
/// Where the stage's RAM starts. Chained, it sits above the PROM's low memory and the debuggers' stacks there (link-origin-chain.ld).
#[cfg(feature = "chain")]
const RAM_PAGE: u32 = 0x80;
#[cfg(not(feature = "chain"))]
const RAM_PAGE: u32 = 0;
/// The tops of the stack and of the exception stack, as `lui` immediates.
const STACK_HI: u32 = 0xa000 | FIRMWARE_END_PAGE >> 4;
const EXC_STACK_HI: u32 = STACK_HI - 1;
/// The PROM's low memory, (first page, end page), on each node when the hand-over says the PROM still runs; empty after the chain
/// loader's reset.
#[cfg(feature = "chain")]
static PROM_PAGES: Global<(u32, u32)> = Global::new((0, 0));

/// Where the emulator's loader device puts the RAM disk (`run-qemu.py`'s DISK_AT).
#[cfg(feature = "ramdisk")]
const RAMDISK_PHYS: u32 = 0x0400_0000;
const BRIDGE_PHYS: u32 = 0x0800_0000;
const HUB_PHYS: u32 = 0x0100_0000;
const VA_HUB: u32 = 0xc400_0000;
#[cfg(feature = "origin2000")]
const NI: u32 = VA_HUB + 0x60_0000;
const VA_BRIDGE: u32 = 0xc200_0000;
/// The small window of a second Bridge, on an XIO board behind the Crossbow (the Origin 2000's PCI carrier), in a 32 MiB pair of its own.
#[cfg(feature = "origin2000")]
const VA_CARRIER: u32 = 0xc800_0000;
const IOC3_DEV: u32 = 2;
/// Where the first IOC3 card on the carrier's Bridge has its BAR0, clear of the RAD4's megabytes at 0x1060_0000.
#[cfg(feature = "origin2000")]
const CARRIER_IOC3_PCI: u32 = 0x1000_0000;
const IOC3_WIN: u32 = 0x60_0000;
/// Where the Bridge's own IOC3 has its BAR0 on PCI bus 0.
const IOC3_PCI: u32 = 0x1000_0000;
/// IOC3 cards the tree lists ports for: the Bridge's and the carrier's, as many as the HAL's report holds.
const MAX_IOC3: usize = 4;
/// Where the stage puts a PCI display card's frame buffer BAR (16 MiB by default) and its register BAR, clear of each other.
const VGA_BAR0: u32 = 0x0c00_0000;
const VGA_BAR2: u32 = 0x0d00_0000;
/// The IOC3's keyboard and pointer identifiers, mapped by the `[[driver]]` table (ioc3kbd) of each `ip27/setup*` directory.
const KEYBOARD_ID: &str = "SGI-IOC3-KEYB";
const POINTER_ID: &str = "SGI-IOC3M";
const UART: u32 = VA_BRIDGE + IOC3_WIN + 0x20178; // byte registers, stride 1
const NVRAM: u32 = VA_BRIDGE + IOC3_WIN + 0x80000;

// ---- reset, exceptions and the probe guard

// Status.BEV set, ERL clear, CU1 on for the loaders' FPU probe; exceptions land in flash. The
// stack sits at the top of the firmware's RAM, which .bss leaves free below it.
#[cfg(not(feature = "chain"))]
const STATUS_HI: u32 = 0x2040;
// Chained behind the PROM, BEV is clear: the flash holds the stock PROM's big-endian vectors, so exceptions land in RAM.
#[cfg(feature = "chain")]
const STATUS_HI: u32 = 0x2000;
const CHAIN: u32 = cfg!(feature = "chain") as u32;
/// Whether the reset code copies the stage's code from flash to RAM (link-ip27-ram.ld), which the chained build does not.
const COPY: u32 = !cfg!(feature = "chain") as u32;
#[cfg(feature = "origin2000")]
const O2K: u32 = 1;
#[cfg(not(feature = "origin2000"))]
const O2K: u32 = 0;

global_asm!(
    ".set noreorder",
    ".section .text.reset,\"ax\"",
    ".globl _start",
    "_start:",
    // the flash holds the node's configuration record at 0x60 (flash-conf.py), so the code moves past the vectors
    ".if {copy}",
    "  j start_ip27",
    "  nop",
    ".section .text.start,\"ax\"",
    "start_ip27:",
    ".endif",
    "  mtc0 $zero, $13",
    "  lui $8, {status}",
    "  mtc0 $8, $12",
    // A processor whose PI_CPU_NUM is not 0 parks instead of running the stage (the Hub register is
    // read through the KX window, 0x9200_0000_0000_0000 | pa). On the Origin 2000 every node's first
    // processor reads 0, so only the node in slot 1 (slot identity 7 in MD_SLOTID_USTAT, the
    // eight-processor module's first slot) runs it; $14 says whether this processor is on another node.
    "  .set mips3",
    "  lui $9, {status}",
    "  ori $9, $9, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  lui $25, 0x9200",
    "  dsll32 $25, $25, 0",
    "  lui $10, 0x0100",
    "  or $10, $10, $25",
    "  ld $12, 0x20($10)",
    // $24 is this processor's slice (PI_CPU_NUM, nonzero for slice B)
    "  sltu $24, $0, $12",
    ".if {o2k}",
    "  lui $11, 0x0122",
    "  or $11, $11, $25",
    "  ld $13, 0x48($11)",
    // a little-endian processor reads a Hub doubleword byte-swapped: the low byte is the top one
    "  dsrl32 $13, $13, 24",
    "  andi $13, $13, 7",
    "  xori $14, $13, 7",
    "  or $12, $12, $14",
    // $24 becomes the restart block this processor takes: node k's slices follow k nodes of as many slices as this Hub has
    // (PI_CPU_PRESENT_B says whether it has two, so k nodes have k << that bit; nodes are fitted alike, and node k is slot Nk+1,
    // $14). A node's processors wait for the master to number its Hub below, so a node that was not numbered never takes a block.
    "  beqz $14, 9f",
    "  ld $13, 0x48($10)",
    "  dsrl32 $13, $13, 24",
    "  andi $13, $13, 1",
    "  sllv $13, $14, $13",
    "  addu $24, $24, $13",
    "9:",
    ".endif",
    // the parked processors keep KX, for the node-named addresses below
    "  bnez $12, secondary",
    "  nop",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  lui $29, {stack}",
    "  lui $9, %hi(__bss_start)",
    "  addiu $9, $9, %lo(__bss_start)",
    "  lui $10, %hi(__bss_end)",
    "  addiu $10, $10, %lo(__bss_end)",
    "1: sltu $11, $9, $10",
    "  beqz $11, 2f",
    "  nop",
    "  sw $zero, 0($9)",
    "  b 1b",
    "  addiu $9, $9, 4",
    "2:",
    ".if {copy}",
    // the code runs from RAM (link-ip27-ram.ld); `j` cannot leave the flash's 256 MiB region
    "  lui $9, %hi(__text_load)",
    "  addiu $9, $9, %lo(__text_load)",
    "  lui $10, %hi(__text_start)",
    "  addiu $10, $10, %lo(__text_start)",
    "  lui $11, %hi(__text_end)",
    "  addiu $11, $11, %lo(__text_end)",
    "7: sltu $12, $10, $11",
    "  beqz $12, 8f",
    "  nop",
    "  lw $13, 0($9)",
    "  sw $13, 0($10)",
    "  addiu $9, $9, 4",
    "  b 7b",
    "  addiu $10, $10, 4",
    "8: lui $9, %hi(fw_main)",
    "  addiu $9, $9, %lo(fw_main)",
    "  jr $9",
    "  nop",
    ".else",
    "  j fw_main",
    "  nop",
    ".endif",
    // Wait for the SPB's restart blocks, take the one for this processor's place ($24), mark it ready and wait for the HAL to set
    // ProcessorStart (bit 8 of BootStatus). It then loads a0 and the entry address from the save area
    // and jumps there with interrupts off, in kernel mode with the FPU on.
    "secondary:",
    // On another node this processor's low 64 MiB is its own node's memory until its Hub has a node
    // number (the master's vector write) and the cached alias (PI_CALIAS_SIZE) is off.
    ".if {o2k}",
    "  beqz $14, 4f",
    "  nop",
    "  lui $10, 0x9200",
    "  dsll32 $10, $10, 0",
    "  lui $11, 0x0160",
    "  or $10, $10, $11",
    "5: ld $12, 0($10)",
    // NI_STATUS_REV_ID bits 16:8, in the swapped doubleword
    "  dsrl32 $13, $12, 16",
    "  andi $13, $13, 0xff",
    "  dsrl32 $11, $12, 8",
    "  andi $11, $11, 1",
    "  or $13, $13, $11",
    "  beqz $13, 5b",
    "  nop",
    "  lui $10, 0x9200",
    "  dsll32 $10, $10, 0",
    "  lui $11, 0x0100",
    "  ori $11, $11, 0x28",
    "  or $10, $10, $11",
    "  sd $0, 0($10)",
    "  move $14, $0",
    "4:",
    ".endif",
    // Node-named uncached: slice B's KSEG1 reaches the first 128 KiB with bit 16 flipped.
    "  lui $9, 0x9600",
    "  dsll32 $9, $9, 0",
    "  lw $10, 0x1000($9)",
    "  lui $11, 0x5343",
    "  ori $11, $11, 0x5241",
    "  bne $10, $11, secondary",
    "  lw $10, 0x100c($9)",
    "  beqz $10, secondary",
    // The blocks are contiguous (`arcfw::restart::Blocks`) and the link in the block before this processor's (offset 12
    // less 64) is set once this one is built. A restart leaves the SPB and the links stale until .bss is cleared and the
    // blocks rebuilt, which loses a READY set meanwhile, so the whole check repeats until START and READY is set only
    // while it is clear (a store over START would lose the HAL's).
    "  sll $11, $24, 6",
    "  addu $10, $10, $11",
    "  dsll32 $10, $10, 3",
    "  dsrl32 $10, $10, 3",
    "  or $10, $10, $9",
    "  lw $10, -52($10)",
    "  beqz $10, secondary",
    "  nop",
    "  dsll32 $10, $10, 3",
    "  dsrl32 $10, $10, 3",
    "  or $10, $10, $9",
    "  lw $11, 28($10)",
    "  andi $12, $11, 0x100",
    "  bnez $12, 3f",
    "  andi $12, $11, 0x40",
    "  bnez $12, secondary",
    "  ori $11, $11, 0x40",
    "  b secondary",
    "  sw $11, 28($10)",
    "3: lw $4, 40($10)",
    "  lw $9, 44($10)",
    "  lui $8, 0x2000",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $9",
    "  nop",
    ".if {chain}",
    ".text",
    ".globl fw_exc",
    "fw_exc:",
    "  mfc0 $26, $14",
    "  lui $27, %hi(probe_lw)",
    "  addiu $27, $27, %lo(probe_lw)",
    "  bne $26, $27, 6f",
    "  nop",
    "  lui $26, %hi(probe_fail)",
    "  addiu $26, $26, %lo(probe_fail)",
    "  mtc0 $26, $14",
    "  nop", "  nop",
    "  eret",
    "  nop",
    "6: j fw_exception",
    "  lui $29, {exc_stack}",
    ".else",
    ".section .text.exc200,\"ax\"",
    "  lui $26, %hi(fw_exception)",
    "  addiu $26, $26, %lo(fw_exception)",
    "  jr $26",
    "  lui $29, {exc_stack}",
    ".section .text.exc280,\"ax\"",
    "  lui $26, %hi(fw_exception)",
    "  addiu $26, $26, %lo(fw_exception)",
    "  jr $26",
    "  lui $29, {exc_stack}",
    ".section .text.exc300,\"ax\"",
    "  lui $26, %hi(fw_exception)",
    "  addiu $26, $26, %lo(fw_exception)",
    "  jr $26",
    "  lui $29, {exc_stack}",
    // The general exception vector recovers from one guarded load: a bus error at `probe_lw` resumes
    // at `probe_fail`, as the PROM and the kernels treat a fault on an empty slot as "absent".
    ".section .text.exc380,\"ax\"",
    "  mfc0 $26, $14",
    "  lui $27, %hi(probe_lw)",
    "  addiu $27, $27, %lo(probe_lw)",
    "  bne $26, $27, 6f",
    "  nop",
    "  lui $26, %hi(probe_fail)",
    "  addiu $26, $26, %lo(probe_fail)",
    "  mtc0 $26, $14",
    "  nop", "  nop",
    "  eret",
    "  nop",
    "6: lui $26, %hi(fw_exception)",
    "  addiu $26, $26, %lo(fw_exception)",
    "  jr $26",
    "  lui $29, {exc_stack}",
    ".endif",
    ".text",
    ".globl probe_read",
    "probe_read:",
    "probe_lw:",
    "  lw $2, 0($4)",
    "  jr $31",
    "  move $3, $0",
    "probe_fail:",
    "  li $2, -1",
    "  jr $31",
    "  li $3, 1",
    status = const STATUS_HI,
    stack = const STACK_HI,
    exc_stack = const EXC_STACK_HI,
    o2k = const O2K,
    chain = const CHAIN,
    copy = const COPY,
);

unsafe extern "C" {
    /// A 32-bit load that survives a bus error: `(value, 0)`, or `(!0, 1)` when it faulted.
    fn probe_read(addr: u32) -> u64;
}

/// A load at `addr`, `None` if the access takes a bus error.
fn guarded_read(addr: u32) -> Option<u32> {
    let r = unsafe { probe_read(addr) };
    // o32 returns a u64 in v0 (low word) and v1 (high word): v1 says whether it faulted
    ((r >> 32) as u32 == 0).then_some(r as u32)
}

#[unsafe(no_mangle)]
extern "C" fn fw_main() -> ! {
    boot()
}

#[unsafe(no_mangle)]
extern "C" fn fw_exception() -> ! {
    let (c, e, b, st): (u32, u32, u32, u32);
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $13", "mfc0 {1}, $14", "mfc0 {2}, $8", "mfc0 {3}, $12", ".set pop", out(reg) c, out(reg) e, out(reg) b, out(reg) st, options(nomem, nostack)) };
    arcfw::p!("\ndevarc: exception cause={:#x} epc={:#x} badvaddr={:#x} status={:#x}\n", c, e, b, st);
    loop {}
}

// ---- CPU and window helpers

fn count() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $9", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

fn prid() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $15", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

unsafe fn ld64(addr: u32) -> u64 {
    let (hi, lo): (u32, u32);
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "ld {t}, 0({a})",
            "dsra32 {hi}, {t}, 0",
            "sll {lo}, {t}, 0",
            ".set pop",
            a = in(reg) addr, t = out(reg) _, hi = out(reg) hi, lo = out(reg) lo,
            options(nostack),
        );
    }
    (u64::from(hi) << 32) | u64::from(lo)
}

#[cfg(any(feature = "origin2000", feature = "chain"))]
unsafe fn sd64(addr: u32, v: u64) {
    let (hi, lo) = ((v >> 32) as u32, v as u32);
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "dsll32 {t}, {hi}, 0",
            "dsll32 {u}, {lo}, 0",
            "dsrl32 {u}, {u}, 0",
            "or {t}, {t}, {u}",
            "sd {t}, 0({a})",
            ".set pop",
            a = in(reg) addr, hi = in(reg) hi, lo = in(reg) lo,
            t = out(reg) _, u = out(reg) _,
            options(nostack),
        );
    }
}

/// One 16 MiB I/O page: EntryLo0 with the I/O bit (62) and the uncached attribute, EntryLo1 invalid.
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

/// One 16 MiB page of RAM, uncached, at physical `pa` (36 bits): the stage's way to reach another node's memory.
#[cfg(feature = "origin2000")]
unsafe fn map_ram(index: u32, va: u32, pa: u64) {
    let lo = ((pa >> 6) as u32) | 0x17;
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "mtc0 {pm}, $5",
            "mtc0 {va}, $10",
            "dmtc0 {lo}, $2",
            "li {u}, 1",
            "mtc0 {u}, $3",
            "mtc0 {ix}, $0",
            "nop", "nop", "nop", "nop",
            "tlbwi",
            "nop", "nop", "nop", "nop",
            ".set pop",
            pm = in(reg) 0x01ff_e000u32, va = in(reg) va, lo = in(reg) lo, ix = in(reg) index,
            u = out(reg) _,
            options(nostack),
        );
    }
}

/// Device space as `mmio::Io` for the chip crates: the Bridge's 16 MiB small window is mapped at
/// `VA_BRIDGE`, which is all the stage reaches through it.
struct Bus;
impl Io for Bus {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let va = (pa as u32 - BRIDGE_PHYS) + VA_BRIDGE;
        unsafe {
            match bytes {
                1 => u64::from(read_volatile(va as *const u8)),
                2 => u64::from(read_volatile(va as *const u16)),
                _ => u64::from(read_volatile(va as *const u32)),
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let va = (pa as u32 - BRIDGE_PHYS) + VA_BRIDGE;
        unsafe {
            match bytes {
                1 => write_volatile(va as *mut u8, v as u8),
                2 => write_volatile(va as *mut u16, v as u16),
                _ => write_volatile(va as *mut u32, v as u32),
            }
        }
    }
    fn sync(&mut self) {
        unsafe { asm!("sync", options(nostack)) };
    }
}

/// The Timekeeper NVRAM's bytes, for the environment store: at offset XOR 3 with the Bridge little-endian, as the clock's are, so a
/// big-endian PROM reads the table and the HAL finds it.
struct Nv;
impl ByteMem for Nv {
    fn rd(&mut self, off: u32) -> u8 {
        unsafe { read_volatile((NVRAM + (off ^ 3)) as *const u8) }
    }
    fn wr(&mut self, off: u32, v: u8) {
        unsafe { write_volatile((NVRAM + (off ^ 3)) as *mut u8, v) }
    }
}

// ---- the Bridge

/// With the Bridge in little-endian system mode the model answers 32-bit registers at the slot's
/// own offset in natural byte order.
unsafe fn bridge32(off: u32, v: u32) {
    unsafe { bridge32_at(VA_BRIDGE, off, v) };
}

unsafe fn bridge32_at(va: u32, off: u32, v: u32) {
    unsafe { write_volatile((va + off) as *mut u32, v) };
}

/// What the hand-off stage owes the HAL: Bridge in default system mode (Control bit 9, SYS_END,
/// clear) and no device swapping bytes (Device register bits 20, 19 and 13). The Bridge comes out of
/// reset in big-endian system mode, so this runs first and with the big-endian lanes (registers at
/// slot offset 4, byte-swapped); once SYS_END is clear the model answers at the slot offset.
unsafe fn hand_off_bridge(va: u32) {
    const SYS_END: u32 = 1 << 9;
    const DEV_SWAPS: u32 = (1 << 20) | (1 << 19) | (1 << 13);
    let rd = |at: u32| unsafe { read_volatile((va + at + 4) as *const u32).swap_bytes() };
    let wr = |at: u32, v: u32| unsafe { write_volatile((va + at + 4) as *mut u32, v.swap_bytes()) };
    for dev in 0..8 {
        let at = 0x200 + 8 * dev;
        let v = rd(at);
        if v & DEV_SWAPS != 0 {
            wr(at, v & !DEV_SWAPS);
        }
    }
    // last: from here on the model answers at the other lanes
    wr(0x20, rd(0x20) & !SYS_END);
}

/// Hub registers are doublewords that a little-endian processor reads and writes byte-swapped.
unsafe fn hub_rd(a: u32) -> u64 {
    unsafe { ld64(a).swap_bytes() }
}
#[cfg(any(feature = "origin2000", feature = "chain"))]
unsafe fn hub_wr(a: u32, v: u64) {
    unsafe { sd64(a, v.swap_bytes()) }
}

/// One vector PIO operation (how firmware reaches a chip with no node number) over `route`. `op` 0 reads, 1 writes; `reg` is the
/// offset in the target's own space (address bits 19:3).
#[cfg(feature = "origin2000")]
unsafe fn vector(route: u64, op: u64, reg: u64, data: u64) -> Option<u64> {
    unsafe {
        hub_wr(NI + 0x380, 0); // clear the status
        hub_wr(NI + 0x208, route);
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

/// The module's chips as `hub::net` reaches them: this Hub by its own registers, the rest by vector route.
#[cfg(feature = "origin2000")]
struct Module;

#[cfg(feature = "origin2000")]
impl hub::net::Net for Module {
    fn read(&mut self, at: hub::net::Target, reg: u64) -> Option<u64> {
        match at {
            hub::net::Target::Own => Some(unsafe { hub_rd(NI + reg as u32) }),
            hub::net::Target::Route(r) => unsafe { vector(r, 0, reg, 0) },
        }
    }
    fn write(&mut self, at: hub::net::Target, reg: u64, value: u64) -> bool {
        match at {
            hub::net::Target::Own => {
                unsafe { hub_wr(NI + reg as u32, value) };
                true
            }
            hub::net::Target::Route(r) => unsafe { vector(r, 1, reg, value) }.is_some(),
        }
    }
}

/// The other nodes numbered, bit k for node k (zero, so it stays in .bss; node 0 is this one).
#[cfg(feature = "origin2000")]
static PEERS: Global<u8> = Global::new(0);
/// Each node's RAM, found by `size_node` (index 0 unused: node 0's is `Ip27::ram_bytes`).
#[cfg(feature = "origin2000")]
static NODE_BYTES: Global<[u32; 4]> = Global::new([0; 4]);

/// The widget the Bridge's packets name to reach the Hub: any on a direct-attached Origin 200. On an
/// Origin 2000 it is the Hub's Crossbow port (9 on QEMU's one-node deskside), which the HAL finds
/// from the Crossbow's link status when the word says 0xff, unless a third node shares the Crossbow (`hub_widget_word`).
const HUB_WIDGET: u32 = if cfg!(feature = "origin2000") { 0xff } else { 0 };
/// The widget the stage's own DMA names while it reads the disk: the Hub's Crossbow port on QEMU's
/// one-node deskside (observed). It serves the loader's reads too, so it stays; the HAL finds the
/// port from the Crossbow's link status itself and writes the register when it starts.
const DMA_WIDGET: u32 = if cfg!(feature = "origin2000") { 9 } else { 0 };
/// Bridge pin of the IOC3's interrupt: 3 on the Origin 200's system board, 4 on a BaseIO.
const IOC3_PIN: u32 = if cfg!(feature = "origin2000") { 4 } else { 3 };
/// Platform block board kind: 1 Origin 200, 2 Origin 2000, 3 Onyx2 (an Origin 2000 whose Crossbow has an InfiniteReality pipe;
/// inferred: unknown whether the PROM tells an Onyx2 from an Origin 2000 by anything else).
const fn board_kind(pipe: bool) -> u32 {
    if !cfg!(feature = "origin2000") {
        1
    } else if pipe {
        3
    } else {
        2
    }
}

const fn cfg(dev: u32, reg: u32) -> u32 {
    0x2_0000 + dev * 0x1000 + reg
}

/// What a Bridge slot holds, from its configuration header.
#[derive(Clone, Copy, Default)]
struct Slot {
    present: bool,
    vendor: u16,
    device: u16,
    class: u32,
}

/// Read every slot's identity with the bus-error guard; an empty slot answers with a fault.
fn probe_slots(va: u32) -> [Slot; 8] {
    let mut s = [Slot::default(); 8];
    for (d, slot) in s.iter_mut().enumerate() {
        let Some(id) = guarded_read(va + cfg(d as u32, 0)) else { continue };
        if id == 0xffff_ffff || id == 0 {
            continue;
        }
        let class = guarded_read(va + cfg(d as u32, 8)).unwrap_or(0) >> 8;
        *slot = Slot { present: true, vendor: id as u16, device: (id >> 16) as u16, class };
    }
    s
}

/// A second Bridge on the Origin 2000's Crossbow: the PCI Carrier Assembly in XIO slot 2, widget 12 on QEMU. Widgets 8
/// and 9 are the BaseIO and the Hub, so the search starts past them.
#[cfg(feature = "origin2000")]
struct Carrier {
    widget: u8,
    slots: [Slot; 8],
    mask: u32,
}

/// The Bridge part number, bits 27:12 of its identification register.
#[cfg(feature = "origin2000")]
const BRIDGE_PART: u32 = 0xc002;

/// Maps and hands off the first widget past the BaseIO's and the Hub's that answers as a Bridge; a port with nothing behind
/// it takes a bus error.
#[cfg(feature = "origin2000")]
fn find_carrier() -> Option<Carrier> {
    for widget in 10..16u32 {
        unsafe { map_io(3, VA_CARRIER, widget << 24) };
        // out of reset the Bridge is big-endian: its registers sit at slot offset 4, byte-swapped
        let Some(id) = guarded_read(VA_CARRIER + 4).map(u32::swap_bytes) else { continue };
        if id >> 12 & 0xffff != BRIDGE_PART {
            continue;
        }
        unsafe { hand_off_bridge(VA_CARRIER) };
        let slots = probe_slots(VA_CARRIER);
        let mut mask = 0;
        for (d, s) in slots.iter().enumerate() {
            if s.present {
                mask |= 1 << d;
                arcfw::p!("carrier (widget {}) slot {}: {:04x}:{:04x} class {:06x}\n", widget, d, s.vendor, s.device, s.class);
            }
        }
        return Some(Carrier { widget: widget as u8, slots, mask });
    }
    None
}

/// An InfiniteReality pipe on one of the Crossbow's XIO widgets: the first whose identification word (offset 4) names the
/// XG widget, in either byte order. Its textport answers the lane probe, so the attach runs here too and the stage's console
/// says what it found. Uses TLB entry 3, which the carrier scan that follows takes over.
#[cfg(feature = "origin2000")]
fn find_kona() -> Option<kona::display::Config> {
    for widget in 10..16u32 {
        unsafe { map_io(3, VA_CARRIER, widget << 24) };
        let Some(raw) = guarded_read(VA_CARRIER + 4) else { continue };
        let is_xg = |id: u32| id >> 12 & 0xffff == kona::xg::PART && id >> 1 & 0x7ff == kona::xg::MANUFACTURER;
        if !(is_xg(raw) || is_xg(raw.swap_bytes())) {
            continue;
        }
        let mut kx = kona::kx::Kx { stall: stage_stall, now_us: None };
        let wait = cmd_core::Wait { polls: 5000, stall_us: 1 };
        match kona::bring_up(&mut kx, u64::from(widget) << 24, wait, 0, 4096) {
            Ok(p) => {
                let kind = kona::board::probe(&mut kx, &p);
                arcfw::p!("InfiniteReality at widget {}: revision {}, lane rule {:?}, SYS_END {}, {} map RAM entries, board kind {}\n", widget, p.revision, p.lanes.lane, p.lanes.sys_end, p.map_entries, kind.code());
                return Some(kona::display::Config::new(widget as u8, p.lanes.lane, p.lanes.sys_end).with_kind(kind));
            }
            Err(e) => arcfw::p!("InfiniteReality at widget {} (id word {:#010x}): attach failed: {:?}\n", widget, raw, e),
        }
    }
    None
}

/// An IMPACT board on one of the Crossbow's XIO widgets: the first whose widget identification word (offset 4, big-endian on the
/// widget) names the IMPACT part and manufacturer, with the byte-lane rule that makes its identity word at offset 0 read as one.
/// Reads only. Uses TLB entry 3, which the carrier scan that follows takes over.
#[cfg(feature = "origin2000")]
fn find_mgras() -> Option<mgras::display::Config> {
    for widget in 10..16u32 {
        unsafe { map_io(3, VA_CARRIER, widget << 24) };
        let Some(raw) = guarded_read(VA_CARRIER + 4) else { continue };
        if !(mgras::Identity::decode(raw).is_impact() || mgras::Identity::decode(raw.swap_bytes()).is_impact()) {
            continue;
        }
        match mgras::probe_lane(&mut mmio::Mmio, u64::from(widget) << 24) {
            Ok((lane, id)) => {
                arcfw::p!("IMPACT at widget {}: identity {:#010x}, HQ revision {}, lane rule {:?}\n", widget, id.raw, id.hq_revision, lane);
                return Some(mgras::display::Config::new(widget as u8, lane));
            }
            Err(e) => arcfw::p!("IMPACT at widget {} (id word {:#010x}): no byte-lane rule fits its identity word ({:?})\n", widget, raw, e),
        }
    }
    None
}

/// A busy wait on the CP0 Count, for the chip crates' bounded polls.
#[cfg(feature = "origin2000")]
fn stage_stall(us: u32) {
    let start = count();
    while count().wrapping_sub(start) < us.saturating_mul(COUNT_HZ / 1_000_000) {}
}

// ---- the platform

struct Ip27 {
    last: u32,
    ticks: u64,
    ram_bytes: u32,
    #[cfg_attr(feature = "ramdisk", allow(dead_code))]
    disks: [Option<IspDisk>; 8],
    ndisks: usize,
}

static PLAT: Global<Ip27> = Global::new(Ip27 { last: 0, ticks: 0, ram_bytes: 0, disks: [const { None }; 8], ndisks: 0 });
static NVSTORE: Global<Ip27Nvram<Nv>> = Global::new(Ip27Nvram { m: Nv });
/// The environment as NT's HAL finds it at its start, in the permanent pages: NT's boot paths have no other home, SGI's fields are IRIX's.
#[repr(C, align(4096))]
struct EnvPage([u8; ENV_BYTES as usize]);
const ENV_BYTES: u32 = 4096;
#[unsafe(link_section = ".bss.perm")]
static ENV_PAGE: Global<EnvPage> = Global::new(EnvPage([0; ENV_BYTES as usize]));
static RINGS: Global<[Rings; 2]> = Global::new([Rings::new(), Rings::new()]);
static ISPS: Global<[Option<Isp>; 2]> = Global::new([None, None]);

/// The model's IOC3 byte registers sit at the address XOR 3 once the Bridge is little-endian
/// (measured: a store at UART+3 reached register 0).
fn reg(n: u32) -> u32 {
    UART + (n ^ 3)
}

impl Platform for Ip27 {
    fn put(&mut self, b: u8) {
        unsafe {
            while read_volatile(reg(5) as *const u8) & 0x20 == 0 {}
            write_volatile(reg(0) as *mut u8, b);
        }
    }
    fn get(&mut self) -> Option<u8> {
        unsafe { (read_volatile(reg(5) as *const u8) & 1 != 0).then(|| read_volatile(reg(0) as *const u8)) }
    }
    fn millis(&mut self) -> u64 {
        let now = count();
        self.ticks += u64::from(now.wrapping_sub(self.last));
        self.last = now;
        self.ticks / (u64::from(COUNT_HZ) / 1000)
    }
    fn ndisks(&self) -> usize {
        self.ndisks
    }
    fn disk(&mut self, i: usize) -> &mut dyn Disk {
        #[cfg(feature = "ramdisk")]
        {
            let _ = i;
            return crate::ramdisk::disk();
        }
        #[cfg(not(feature = "ramdisk"))]
        self.disks[i].as_mut().expect("a probed disk")
    }
    fn ram_map(&mut self) -> RamMap {
        #[cfg(feature = "origin2000")]
        return { let (extra_first, extra_pages) = node_pages(1); RamMap { ram_pages: self.ram_bytes >> 12, extra_first, extra_pages } };
        #[cfg(not(feature = "origin2000"))]
        RamMap { ram_pages: self.ram_bytes >> 12, extra_first: 0, extra_pages: 0 }
    }
    fn ram(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
        (u64::from(phys) + u64::from(len) <= u64::from(self.ram_bytes))
            .then(|| unsafe { core::slice::from_raw_parts_mut((0xa000_0000 | phys) as *mut u8, len as usize) })
    }
    fn rtc(&mut self) -> Option<Time> {
        let t = m48t35::read_time_with(&mut m48t35::Lanes(&mut Bus, 3), u64::from(BRIDGE_PHYS + IOC3_WIN + 0x80000 + 0x7ff8), m48t35::Years::Base(1970))?;
        Some(Time { year: t.year, month: u16::from(t.month), day: u16::from(t.day), hour: u16::from(t.hour), minute: u16::from(t.minute), second: u16::from(t.second) })
    }
    fn exit(&mut self, why: Exit) -> ! {
        arcfw::p!("[arc] {:?}: halted\n", why);
        loop {}
    }
}

fn pr(s: &str) {
    arcfw::p!("{}", s);
}

// ---- entered from the chain loader's boot block

/// Exceptions land in RAM at the BEV-clear vectors: the flash holds the stock PROM's big-endian
/// vectors, so BEV is clear and each vector jumps to `fw_exc`. The caches are in no known state
/// after a cold reset and the stage never initialises them, as at the reset vector (the divergence
/// list says so); the vectors run from the uncached KSEG1 copy only if KSEG0 is not relied on.
/// Behind the little-endian PROM they are only for the guarded probes: `restore_vectors` gives its own back.
#[cfg(feature = "chain")]
fn install_vectors() {
    unsafe extern "C" {
        fn fw_exc();
    }
    let target = fw_exc as *const () as usize as u32;
    // lui k0, hi; ori k0, k0, lo; jr k0; nop. The handler moves to the exception stack only when the fault is fatal: a
    // recovered probe returns to its caller, which needs its own stack.
    fw::borrow_vectors([0x3c1a_0000 | target >> 16, 0x375a_0000 | target & 0xffff, 0x0340_0008, 0]);
}

/// Behind the little-endian PROM its vectors go back before NT's loader runs, as they are when IRIX's kernel starts.
/// After the chain loader's reset nothing of the PROM runs, so the layer's stay.
#[cfg(feature = "chain")]
fn restore_vectors() {
    if PROM_PAGES.m().1 != 0 {
        pr(if fw::return_vectors() { "vectors: the PROM's words back, BEV on\n" } else { "vectors: the PROM's did not come back\n" });
    }
}

/// The saved-data record the shim left, read a byte at a time so either order's reader agrees.
#[cfg(feature = "chain")]
fn saved_record() -> Option<chainload::saved::Record<'static>> {
    let base = 0xa000_0000 | chainload::ip27::RECORD_PHYS;
    // the record is validated whole; copy it out of the staging area first
    static COPY: Global<[u8; chainload::saved::MAX]> = Global::new([0; chainload::saved::MAX]);
    let copy = COPY.m();
    for (i, b) in copy.iter_mut().enumerate() {
        *b = unsafe { read_volatile((base + i as u32) as *const u8) };
    }
    match chainload::saved::Record::parse(copy) {
        Ok(r) => Some(r),
        Err(e) => {
            arcfw::p!("saved record refused: {:?}\n", e);
            None
        }
    }
}

/// Puts back the Hub registers the shim read from the PROM-configured node. The Hub's reset may
/// have cleared them; the model keeps them, so the write is then a no-op.
#[cfg(feature = "chain")]
fn restore_hub(rec: &chainload::saved::Record) {
    for (pa, v) in rec.regs() {
        unsafe { hub_wr(VA_HUB + (pa as u32 - HUB_PHYS), v) };
        arcfw::p!("Hub {:#x} <- {:#x}\n", pa, v);
    }
}

/// The top of RAM at 1 MiB granularity below 256 MiB: the highest address a load does not fault on.
fn size_ram() -> u32 {
    let (mut lo, mut hi) = (16u32, 256u32); // MiB known good, MiB limit
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if guarded_read(0xa000_0000 + (mid << 20) - 4).is_some() {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo << 20
}

/// Where node `k`'s RAM starts: nodes sit one 4 GiB node stride apart.
#[cfg(feature = "origin2000")]
const fn node_base(k: u32) -> u64 {
    (k as u64) << 32
}
#[cfg(feature = "origin2000")]
const VA_PROBE: u32 = 0xc600_0000;

/// The PROM's low memory, when the hand-over says the PROM still runs.
#[cfg(feature = "chain")]
fn prom_range() -> Option<(u32, u32)> {
    Some(*PROM_PAGES.m()).filter(|p| p.1 != 0)
}

/// Node `k`'s RAM as (first page, pages), less its low memory: the PROM's, or what its processors' uncached stores reach.
#[cfg(feature = "origin2000")]
fn node_pages(k: usize) -> (u32, u32) {
    let pages = NODE_BYTES.m()[k] >> 12;
    #[cfg(feature = "chain")]
    let prom = prom_range();
    #[cfg(not(feature = "chain"))]
    let prom = None;
    let skip = sn_low_pages(prom).1.min(pages);
    ((node_base(k as u32) >> 12) as u32 + skip, pages - skip)
}

/// The top of node `k`'s RAM at 1 MiB granularity below 256 MiB, found like `size_ram`: the first
/// address that takes a bus error. Beyond that the model maps mirrors of the Hub's own memory
/// windows, so the search stops where `size_ram`'s does.
#[cfg(feature = "origin2000")]
fn size_node(k: u32) -> u32 {
    let readable = |off: u32| {
        unsafe { map_ram(2, VA_PROBE, node_base(k) + u64::from(off & !0xff_ffff)) };
        guarded_read(VA_PROBE + (off & 0xff_ffff)).is_some()
    };
    let (mut lo, mut hi) = (0u32, 256u32); // MiB known good, MiB limit
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if readable((mid << 20) - 4) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo << 20
}

/// CPU name from the processor id.
fn cpu_name() -> &'static str {
    match prid() >> 8 & 0xff {
        0x09 => "R10000",
        0x0e => "R12000",
        0x0f => "R14000",
        0x10 => "R16000",
        _ => "unknown",
    }
}

/// Primary cache keys. The R10000 family's primary caches are fixed by the architecture, 32 KiB
/// two-way with 64-byte instruction lines and 32-byte data lines (R10000 manual); QEMU's Config
/// register does not carry the size fields, so they are not decoded.
fn cache_keys() -> (u32, u32) {
    (cache_key(32 << 10, 64), cache_key(32 << 10, 32))
}

/// The Hub's widget as the platform block carries it: named once a third node puts a second Hub on this Crossbow, else `HUB_WIDGET`.
fn hub_widget_word() -> u32 {
    #[cfg(feature = "origin2000")]
    if let Some(w) = (hub::net::Module { nodes: *PEERS.m() | 1, ..Default::default() }).hub_widget() {
        return u32::from(w);
    }
    HUB_WIDGET
}

/// The platform block the HAL reads from the system node: OrigiNT's platform words (version 2, board
/// kind, widgets, nasid, CPU slice, IOC3 pin and device, mask of slots holding a card, the second Bridge's widget (0 for none)
/// and its mask, the mask of other XIO boards, the environment page's physical address and size).
fn platform_config(slots: u32, carrier: (u32, u32), xio_boards: u32, pipe: bool) -> [u8; 80] {
    let page = ENV_PAGE.m() as *mut EnvPage as u32 & 0x1fff_ffff;
    let words: [u32; 20] =
        [0x0002_0001, 1, 0x0000_0005, 56, 0, 0, 2, board_kind(pipe), 8, hub_widget_word(), 0, 1, IOC3_PIN, IOC3_DEV, slots, carrier.0, carrier.1, xio_boards, page, ENV_BYTES];
    let mut b = [0u8; 80];
    for (i, w) in words.iter().enumerate() {
        b[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    b
}

/// Processors the HAL can start, one restart block each: this Hub's slices and those of every other numbered node, taken to be
/// fitted alike.
fn cpu_count() -> u32 {
    let slice_b = unsafe { hub_rd(VA_HUB + hub::pi::CPU_PRESENT_B as u32) } & 1 != 0;
    #[cfg(feature = "origin2000")]
    let nodes = 1 + PEERS.m().count_ones();
    #[cfg(not(feature = "origin2000"))]
    let nodes = 1;
    (nodes * (1 + u32::from(slice_b))).min(arcfw::restart::MAX_CPUS as u32)
}

fn trim(id: &[u8]) -> &str {
    let s = core::str::from_utf8(id).unwrap_or("");
    s.trim_end_matches(|c: char| c == ' ' || c == '\0')
}

fn boot() -> ! {
    // Before another node is numbered and its processor released: a stale SPB still passes the park loop's signature test.
    fw::withdraw_spb();
    let plat = PLAT.m();
    #[cfg(feature = "chain")]
    install_vectors();
    unsafe {
        map_io(0, VA_BRIDGE, BRIDGE_PHYS);
        map_io(1, VA_HUB, HUB_PHYS);
        #[cfg(feature = "origin2000")]
        {
            let found = hub::net::bring_up(&mut Module);
            *PEERS.m() = found.nodes & !1;
            if found.unknown {
                pr("the first chip on route 0 is neither a Hub nor a Router: no node is numbered\n");
            }
            if found.failed != 0 {
                arcfw::p!("{} routing writes were refused\n", found.failed);
            }
        }
        hand_off_bridge(VA_BRIDGE);
        // the IOC3: BAR0, memory and bus master, its device window, chip control, 8N1
        bridge32(cfg(IOC3_DEV, 0x10), IOC3_PCI);
        bridge32(cfg(IOC3_DEV, 0x04), 0x6);
        bridge32(0x200 + 8 * IOC3_DEV, 0x1100);
        // direct map to the Hub; on an Origin 2000 the HAL fills in the Hub's widget
        bridge32(0x80, DMA_WIDGET << 20);
        bridge32(IOC3_WIN + 0x28, 0x0007_ae5e);
        write_volatile(reg(3) as *mut u8, 0x03);
    }
    plat.last = count();
    fw::set_hooks(DevServices::for_platform(PLAT.m()), NVSTORE.m());
    pr("\ndevarc: bring-up and diagnostics firmware\n");

    #[cfg(feature = "chain")]
    let rec = saved_record();
    #[cfg(feature = "chain")]
    if let Some(r) = &rec {
        arcfw::p!("entered from the boot block: record for IP{}, layer {} bytes\n", r.board, r.header.layer_len);
        *PROM_PAGES.m() = chainload::ip27::prom_pages(r).unwrap_or((0, 0));
        restore_hub(r);
    }
    // after the chain loader's reset nothing of the PROM runs, so its old directory must not send the HAL to its launch loop
    #[cfg(feature = "chain")]
    if PROM_PAGES.m().1 == 0 {
        unsafe { write_volatile(0xa000_2000 as *mut u32, 0) };
    }
    plat.ram_bytes = size_ram();
    // the PROM's memory configuration gives the size; the probe only has to agree with it
    #[cfg(feature = "chain")]
    if let Some(r) = &rec {
        let saved = r.ram_from_zero(|k| k == chainload::ip27::MEMORY_FREE).min(256 << 20) as u32;
        if saved == plat.ram_bytes {
            arcfw::p!("RAM {} MiB from the PROM's memory configuration (the probe agrees)\n", saved >> 20);
        } else {
            arcfw::p!("RAM: the PROM's memory configuration says {} MiB, the probe {} MiB; using the smaller\n", saved >> 20, plat.ram_bytes >> 20);
            plat.ram_bytes = plat.ram_bytes.min(saved);
        }
    }
    arcfw::p!("board {}, CPU {}, RAM {} MiB\n", NAME, cpu_name(), plat.ram_bytes >> 20);
    #[cfg(feature = "origin2000")]
    for k in (1..4).filter(|&k| *PEERS.m() >> k & 1 != 0) {
        arcfw::p!("Hub on the other node numbered {}\n", k);
        NODE_BYTES.m()[k as usize] = size_node(k);
        arcfw::p!("node {} RAM {} MiB at {:#x}\n", k, NODE_BYTES.m()[k as usize] >> 20, node_base(k));
    }

    let slots = probe_slots(VA_BRIDGE);
    let mut mask = 0u32;
    for (d, s) in slots.iter().enumerate() {
        if s.present {
            mask |= 1 << d;
            arcfw::p!("PCI slot {}: {:04x}:{:04x} class {:06x}\n", d, s.vendor, s.device, s.class);
        }
    }

    // a display card gets memory and I/O decode and free PCI memory for its BARs, as a PROM does for the console display;
    // a RAD4's 16 MiB BAR2 does not fit a device window, so the HAL places that card, and the frame buffer of QEMU's VGA card
    // (a 16 MiB BAR0) once it starts; the two BARs just must not overlap until then
    for (d, s) in slots.iter().enumerate() {
        if s.present && s.class >> 16 == 3 && s.vendor != rad4::VENDOR {
            unsafe {
                bridge32(cfg(d as u32, 0x10), VGA_BAR0);
                bridge32(cfg(d as u32, 0x18), VGA_BAR2);
                bridge32(cfg(d as u32, 0x04), 0x7);
            }
        }
    }

    #[cfg(feature = "origin2000")]
    let pipe = find_kona();
    #[cfg(not(feature = "origin2000"))]
    let pipe: Option<kona::display::Config> = None;
    #[cfg(feature = "origin2000")]
    let mgras = find_mgras();
    #[cfg(not(feature = "origin2000"))]
    let mgras: Option<mgras::display::Config> = None;
    #[cfg(feature = "origin2000")]
    let carrier = find_carrier();
    #[cfg(feature = "origin2000")]
    let carrier_words = carrier.as_ref().map_or((0, 0), |c| (u32::from(c.widget), c.mask));
    #[cfg(not(feature = "origin2000"))]
    let carrier_words = (0, 0);
    // a PROM's console display is the first RAD4 it finds; the BaseIO's slots come before the carrier's
    let rad4 = bring_up_rad4(8, VA_BRIDGE, &slots, mask, IOC3_DEV as u8).map(|c| (c, 0));
    #[cfg(feature = "origin2000")]
    let rad4 = rad4.or_else(|| carrier.as_ref().and_then(|c| bring_up_rad4(c.widget, VA_CARRIER, &c.slots, c.mask, 0xff)).map(|c| (c, 1)));
    // each IOC3's (PCI bus, BAR0, interrupt level), for the serial nodes: the Bridge pin plus one, as HalAssignSlotResources
    // gives a card (the BaseIO's SuperIO pin; INTA at the device number for a card on the carrier)
    let mut ioc3s = [(0u32, 0u32, 0u32); MAX_IOC3];
    ioc3s[0] = (0, IOC3_PCI, bridge::pci::bus_level(IOC3_PIN as u8));
    #[allow(unused_mut)]
    let mut nioc3 = 1;
    // an IOC3 on the carrier gives the guest its keyboard, and ioc3kbd.sys never asks the HAL to place a BAR, so it is placed here
    #[cfg(feature = "origin2000")]
    for c in &carrier {
        let cards = c.slots.iter().enumerate().filter(|(_, s)| s.present && s.vendor == 0x10a9 && s.device == 0x0003);
        for (n, (d, _)) in cards.enumerate() {
            let pci = CARRIER_IOC3_PCI + 0x20_0000 * n as u32;
            bridge::pci::place_bar0(&mut mmio::Mmio, c.widget, d as u8, pci);
            arcfw::p!("carrier IOC3 in slot {} at PCI {:#x}\n", d, pci);
            if nioc3 < MAX_IOC3 {
                ioc3s[nioc3] = (1, pci, bridge::pci::bus_level(d as u8));
                nioc3 += 1;
            }
        }
    }

    // the MediaIO's RAD1: BAR0 at a PCI megabyte of its own, as a PROM places it, so the HAL's packer cannot put it on another BAR
    for (d, s) in slots.iter().enumerate() {
        if s.present && s.vendor == 0x10a9 && s.device == 0x0005 {
            unsafe {
                bridge32(cfg(d as u32, 0x10), 0x1060_0000);
                bridge32(cfg(d as u32, 0x04), 0x6);
                bridge32(0x200 + 8 * d as u32, 0x1000 | 0x106);
            }
        }
    }

    // the ISP1040s: BAR1 and the device window at a PCI megabyte of their own, then the targets behind them
    let mut found: [(usize, u32, u8, [u8; 28], u32, u32); 8] = [(0, 0, 0, [0; 28], 0, 0); 8];
    let mut nfound = 0;
    let mut cards = 0;
    for (d, s) in slots.iter().enumerate() {
        if cfg!(feature = "ramdisk") || !(s.present && s.vendor == 0x1077 && s.device == 0x1020) || cards == 2 {
            continue;
        }
        let pci = 0x1020_0000 + 0x20_0000 * cards as u32;
        unsafe {
            bridge32(cfg(d as u32, 0x14), pci);
            bridge32(cfg(d as u32, 0x04), 0x6);
            bridge32(0x200 + 8 * d as u32, 0x1000 | (pci >> 20));
        }
        let win = VA_BRIDGE + if d < 2 { 0x20_0000 + 0x20_0000 * d as u32 } else { 0x60_0000 + 0x10_0000 * (d as u32 - 2) };
        let rings: &'static mut Rings = unsafe { &mut *(&mut RINGS.m()[cards] as *mut Rings) };
        match Isp::start(win, rings, count) {
            Some(isp) => {
                ISPS.m()[cards] = Some(isp);
                let isp = ISPS.m()[cards].as_mut().expect("just started");
                for target in 0..8u32 {
                    if let Some((typ, id)) = isp.inquiry(target) {
                        if (typ == 0 || typ == 5) && nfound < found.len() {
                            let cap = isp.capacity(target).unwrap_or((0, 512));
                            found[nfound] = (cards, target, typ, id, cap.0, cap.1);
                            nfound += 1;
                        }
                    }
                }
            }
            None => arcfw::p!("ISP1040 in slot {} did not answer\n", d),
        }
        cards += 1;
    }

    #[cfg(feature = "ramdisk")]
    match crate::ramdisk::init(RAMDISK_PHYS, plat.ram_bytes) {
        Some(d) => {
            arcfw::p!("RAM disk at {:#x}: {} KiB\n", RAMDISK_PHYS, d.len() / 1024);
            found[0] = (0, 1, 0, crate::ramdisk::ID, (d.len() / 512 - 1) as u32, 512);
            nfound = 1;
        }
        None => arcfw::p!("no RAM disk at {:#x} (no MBR signature)\n", RAMDISK_PHYS),
    }
    // the stage's view of what was found
    #[cfg(not(feature = "ramdisk"))]
    for (i, f) in found[..nfound].iter().enumerate() {
        let (card, target, _, id, last, bs) = *f;
        plat.disks[i] = Some(IspDisk {
            isp: ISPS.m()[card].as_mut().expect("a started card") as *mut Isp,
            target,
            ss: bs,
            sectors: u64::from(last) + 1,
        });
        arcfw::p!("scsi({}) target {}: {} {} MiB, {}-byte blocks\n", card, target, trim(&id), (u64::from(last) + 1) * u64::from(bs) >> 20, bs);
    }
    plat.ndisks = nfound;

    let st = fw::stage();
    let ram = fw::plat().ram_map();
    st.layout = Layout {
        ram_pages: ram.ram_pages,
        ram_cap_pages: RAM_CAP_PAGES,
        fixed: [
            (0, 1, EXCEPTION_BLOCK),
            (1, 2, SYSTEM_PARAMETER_BLOCK),
            (PERMANENT_PAGES.0, KEPT_END, FIRMWARE_PERMANENT),
            (KEPT_END, FIRMWARE_END_PAGE, FIRMWARE_TEMPORARY),
            #[cfg(feature = "chain")]
            (chainload::ip27::STAGING_PAGES.0, chainload::ip27::STAGING_PAGES.1, FIRMWARE_PERMANENT),
            #[cfg(not(feature = "chain"))]
            (0, 0, 0),
            (0, 0, 0),
            (0, 0, 0),
            (0, 0, 0),
        ],
        nfixed: if cfg!(feature = "chain") { 5 } else { 4 },
        extra: (ram.extra_first, ram.extra_pages),
    };
    #[cfg(feature = "chain")]
    {
        let (lo, hi) = sn_low_pages(prom_range());
        if !st.layout.keep((lo, hi, FIRMWARE_PERMANENT)) {
            arcfw::p!("low memory, pages {:#x} to {:#x}, overlaps the layer's; NT may reuse it\n", lo, hi);
        }
    }
    #[cfg(feature = "origin2000")]
    for k in 2..4 {
        st.more_ram[k - 2] = node_pages(k);
    }
    #[cfg(feature = "ramdisk")]
    if nfound != 0 {
        crate::ramdisk::reserve(&mut st.layout, RAMDISK_PHYS);
    }
    // text-mode frames at the top of RAM; a board whose frame does not fit goes without one and Setup's text mode fails there
    let mut frames = shadow_refresh::Reserve::new(plat.ram_bytes.min(RAM_CAP_PAGES << 12));
    #[cfg(feature = "kona-display")]
    let pipe = pipe.map(|k| k.with_shadow(crate::shadow::place(&mut st.layout, &mut frames)));
    let mgras = mgras.map(|m| m.with_shadow(crate::shadow::place(&mut st.layout, &mut frames)));
    build_tree(st, &found[..nfound], mask, carrier_words, rad4, pipe, mgras, &slots, &ioc3s[..nioc3]);

    // the environment: the PROM's own store in the Timekeeper NVRAM
    let (ci, co) = ("multi(0)key(0)keyboard(0)console(0)", "multi(0)video(0)monitor(0)console(0)");
    NVSTORE.m().load(&mut st.env);
    fw::install(cpu_count() as usize, 0xbfc0_0380, 0xbfc0_0200);
    if st.derive_boot(fw::plat(), NVSTORE.m()) {
        pr("boot variables derived from the NT layout on disk\n");
    } else if fw::start_setup(NVSTORE.m(), ci, co) {
        pr("no NT system on disk: running Setup from the CD\n");
    }
    st.runtime_defaults(ci, co);
    if !(NvBlock { page: &mut ENV_PAGE.m().0 }).write(&st.env) {
        pr("the environment does not fit its page\n");
    }
    arcfw::p!("SPB at 0x1000, vector 35 entries at 0x1800, restart block {:#x}\n", fw::stage_restart());
    fw::dump();

    let auto = st.env.get(b"AutoLoad").is_some_and(|v| v.first().is_some_and(|c| c.eq_ignore_ascii_case(&b'y')));
    let Some(path) = st.env.first(b"OSLOADER").filter(|p| p.contains(&b'(')) else {
        pr("nothing to boot\n");
        loop {}
    };
    if !auto {
        pr("AutoLoad is off: halted\n");
        loop {}
    }
    arcfw::p!("executing {}\n", core::str::from_utf8(path).unwrap_or("?"));
    #[cfg(feature = "chain")]
    restore_vectors();
    let r = fw::boot(path);
    arcfw::p!("[arc] Execute returned {}; halted\n", r);
    loop {}
}

/// A megabyte of PCI memory for the RAD4's bus interface registers, clear of the ISPs'.
const BAR0_PCI: u32 = 0x1060_0000;

/// The card's expansion ROM, for its console font: the BAR's size comes from the probe store, and it goes after BAR0's registers in the same
/// megabyte of the device window, which `bar0` is the address of. `None`, with the ROM left disabled, when the card has none or asks for a size
/// that does not fit there.
fn place_rom(va: u32, slot: u32, device: u16, bar0: u64) -> Option<rad4::display::Rom> {
    let at = (va + cfg(slot, 0x30)) as *mut u32;
    unsafe { write_volatile(at, 0xffff_f800) };
    let size = rad4::rom::size_from_probe(unsafe { read_volatile(at) });
    let Some(off) = rad4::rom::placement(size) else {
        unsafe { write_volatile(at, 0) };
        return None;
    };
    unsafe { write_volatile(at, (BAR0_PCI + off) | 1) };
    Some(rad4::display::Rom { address: (bar0 + u64::from(off)) as u32, size, device })
}

/// The RAD4 or RAD4-KM as a PROM leaves its console display: BAR2 in the Bridge's large range behind Hub big window 1
/// (the HAL's own placement, so it keeps it), BAR0 behind the slot's device window, and the boot mode programmed by the
/// miniport's register sequence. The card sits on the Bridge at `widget` (small window mapped at `va`). Returns what the
/// display node carries.
fn bring_up_rad4(widget: u8, va: u32, slots: &[Slot; 8], mask: u32, ioc3_device: u8) -> Option<rad4::display::Config> {
    let d = slots.iter().position(|s| s.present && s.vendor == rad4::VENDOR && matches!(s.device, rad4::DEVICE | rad4::DEVICE_KM))? as u32;
    let device = slots[d as usize].device;
    let mut io = mmio::Mmio;
    let found = bridge::pci::Slots { widget, head: None, present: mask as u8, skip: None, ioc3_device, ioc3_pin: 3 };
    let big = bridge::pci::plan_big(&mut io, &found).filter(|b| b.slot == d)?;
    unsafe {
        bridge32_at(va, cfg(d, 0x10), BAR0_PCI);
        bridge32_at(va, 0x200 + 8 * d, 0x1000 | (BAR0_PCI >> 20));
        bridge32_at(va, cfg(d, 0x04), 0x6);
    }
    let bar0 = u64::from(bridge::bridge_base(widget)) + u64::from(bridge::pci::window_offset(d as usize));
    let rom = place_rom(va, d, device, bar0);
    let mut bus = rad4::display::IoBus { io, bar0, bar2: big.io_page };
    let mode = &rad4::MODES[rad4::BOOT_MODE];
    rad4::start(&mut bus, mode, rad4::DEFAULT_SYNC);
    arcfw::p!("RAD4 in slot {} of the Bridge at widget {}: {}x{}, frame buffer at I/O address {:#x}\n", d, widget, mode.width, mode.height, big.io_page);
    if rom.is_none() {
        pr("RAD4: no expansion ROM; the HAL's console takes the loader's font\n");
    }
    Some(rad4::display::Config { rom, ..rad4::display::Config::for_mode(big.io_page as u32, rad4::BOOT_MODE) })
}

/// The configuration tree, from what probing found. Without a `PCI` node NT's scsiport never asks a
/// PCI miniport for its adapter. `rad4` is the display card's node data and the PCI bus it is on; a carrier's Bridge is a
/// second `PCI` node (key 1), which is how videoprt comes to ask a miniport about bus 1.
fn build_tree(st: &mut arcfw::stage::Stage, found: &[(usize, u32, u8, [u8; 28], u32, u32)], slot_mask: u32, carrier: (u32, u32), rad4: Option<(rad4::display::Config, u32)>, pipe: Option<kona::display::Config>, mgras: Option<mgras::display::Config>, slots: &[Slot; 8], ioc3s: &[(u32, u32, u32)]) {
    let t = &mut st.tree;
    // widgets 8 to 15 as bits 0 to 7: the HAL's search for the Hub's port leaves an XIO board out
    let xio_boards = pipe.as_ref().map_or(0, |k| 1 << (k.widget - 8)) | mgras.as_ref().map_or(0, |m| 1 << (m.widget - 8));
    let cfg = platform_config(slot_mask, carrier, xio_boards, pipe.is_some());
    let (ic, dc) = cache_keys();
    let name = match prid() >> 8 & 0xff {
        0x0e => "MIPS-R12000",
        0x0f => "MIPS-R14000",
        0x10 => "MIPS-R16000",
        _ => "MIPS-R10000",
    };
    let fpu = match prid() >> 8 & 0xff {
        0x0e => "MIPS-R12000FPC",
        0x0f => "MIPS-R14000FPC",
        0x10 => "MIPS-R16000FPC",
        _ => "MIPS-R10000FPC",
    };
    let cpus = cpu_count();
    let sys = t.add_system("SGI-IP27", cpus, &cfg).expect("tree");
    t.add_cpus(sys, cpus, name, fpu, ic, dc).expect("tree");
    let ioc3 = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "IOC3", &[]).expect("tree");
    // The keyboard and mouse on the IOC3's PS/2 ports, under our identifiers: the ioc3kbd table of ip27/setup* maps them, and Setup
    // stops at a NULL string copying files for a keyboard or pointer it has no entry for.
    let kb = t.add(Some(ioc3), CONTROLLER, KEYBOARD_CONTROLLER, INPUT, 0, "IOC3-PS2", &[]).expect("tree");
    t.add(Some(kb), PERIPHERAL, KEYBOARD_PERIPHERAL, INPUT, 0, KEYBOARD_ID, &[]).expect("tree");
    let mouse = t.add(Some(ioc3), CONTROLLER, POINTER_CONTROLLER, INPUT, 0, "IOC3-PS2", &[]).expect("tree");
    t.add(Some(mouse), PERIPHERAL, POINTER_PERIPHERAL, INPUT, 0, POINTER_ID, &[]).expect("tree");
    // an XIO pipe is no PCI device: its display controller goes under the first multifunction adapter, the machine's internal bus,
    // where an Internal-bus miniport asks for bus 0. Without the feature the pipe stays unclaimed and the VGA fixture is the display.
    #[cfg(feature = "kona-display")]
    if let Some(k) = &pipe {
        let mut disp = [0u8; 96];
        let d = resource_list(&mut disp, &[], &k.words_shadow());
        t.add_display(Some(ioc3), kona::display::IDENTIFIER, &disp[..d]).expect("tree");
    }
    // an IMPACT board is no PCI device either: its display controller goes beside the pipe's
    if let Some(m) = &mgras {
        let mut disp = [0u8; 96];
        let d = resource_list(&mut disp, &[], &m.words_shadow());
        t.add_display(Some(ioc3), mgras::display::IDENTIFIER, &disp[..d]).expect("tree");
    }
    let pci = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "PCI", &[]).expect("tree");
    let pci1 = (carrier.0 != 0).then(|| t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 1, "PCI", &[]).expect("tree"));
    if let Some((c, bus)) = rad4 {
        let mut disp = [0u8; 80];
        let (w, n) = c.node_words();
        let d = resource_list(&mut disp, &[], &w[..n]);
        // Setup picks the loader's display driver by [Map.Display]; the ip27/setup-rad4* tables map this identifier to rad4.sys.
        t.add_display(Some(if bus == 1 { pci1.unwrap_or(pci) } else { pci }), rad4::display::IDENTIFIER, &disp[..d]).expect("tree");
    } else if slots.iter().any(|s| s.present && s.class >> 16 == 3) {
        t.add_vga_card(sys, if cfg!(feature = "probe-vga-id") { "SGI-PROBE-VGA" } else { "S3" }).expect("tree");
    }
    let mut card_node = [usize::MAX; 2];
    for (i, f) in found.iter().enumerate() {
        let (card, target, typ, id, _, _) = *f;
        if card_node[card] == usize::MAX {
            card_node[card] = t.add(Some(sys), ADAPTER, SCSI_ADAPTER, 0, card as u32, "QL10WNT", &[]).expect("tree");
        }
        let parent = card_node[card];
        let node = if typ == 5 {
            let c = t.add(Some(parent), CONTROLLER, CDROM_CONTROLLER, 0, target, "", &[]).expect("tree");
            t.add(Some(c), PERIPHERAL, FLOPPY_PERIPHERAL, READ_ONLY | REMOVABLE | INPUT, 0, trim(&id), &[]).expect("tree")
        } else {
            let c = t.add(Some(parent), CONTROLLER, DISK_CONTROLLER, 0, target, "", &[]).expect("tree");
            t.add(Some(c), PERIPHERAL, DISK_PERIPHERAL, INPUT | OUTPUT, 0, trim(&id), &[]).expect("tree")
        };
        t.set_disk(node, i);
    }
    // Every IOC3 port, under the PCI bus its card is on, as a PCI memory port at BAR0 + offset: the range `ioc3ser` claims and the
    // HAL reports, and what HalTranslateBusAddress takes for that bus, with the card's interrupt. The BaseIO's port A is the console.
    // Unknown: the UART's clock, so no baud clock is listed. Last, so a full tree costs ports and not a disk.
    let mut next_key = [0u32; 2];
    for &(bus, bar0, level) in ioc3s {
        let Some(parent) = (if bus == 0 { Some(pci) } else { pci1 }) else { continue };
        for (offset, console) in [(serial_nodes::PORT_A, bus == 0 && bar0 == IOC3_PCI), (serial_nodes::PORT_B, false)] {
            let mut res = [0u8; serial_nodes::NODE_BYTES];
            let n = serial_nodes::node_list(bar0, offset, level, &mut res);
            let flags = INPUT | OUTPUT | if console { CONSOLE_IN | CONSOLE_OUT } else { 0 };
            if t.add(Some(parent), CONTROLLER, SERIAL_CONTROLLER, flags, next_key[bus as usize % 2], "IOC3-UART", &res[..n]).is_none() {
                arcfw::p!("tree full: no node for the IOC3 port at PCI {:#x}\n", bar0 + offset);
            }
            next_key[bus as usize % 2] += 1;
        }
    }
}
