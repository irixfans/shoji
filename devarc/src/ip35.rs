//! Origin 300 (IP35 software platform, IP45 board) on QEMU's `origin300`, started little-endian at
//! the reset vector by the flash image's mode word (`flash-conf.py`). The console is the IOC3 UART on the IO-8 behind XBridge
//! head F (widget 15), reached through a TLB entry with the uncached I/O attribute (KSEG1 cannot
//! reach it). Disks are found by probing head E's option slots and the SCSI targets behind each ISP1040.
//!
//! With `chain` it is the chain loader's layer: the stock PROM and the shim ran first, the CPUs came up little-endian
//! from the flash word, and the boot block's stub restored the memory configuration and copied this image to RAM.
use core::arch::{asm, global_asm};
use core::ptr::{read_volatile, write_volatile};

use mmio::Io;
use arcfw::devsvc::{DevServices, RamMap};
use arcfw::disk::Disk;
use arcfw::status::EIO;
use arcfw::env::{ByteMem, Ip27Nvram, NvAndPage, NvBlock, Store};
use arcfw::fw::{self, Global};
use arcfw::memdesc::*;
use arcfw::restart;
use arcfw::stage::{Exit, Layout, Platform, Time};
use arcfw::tree::*;

use crate::isp::{Isp, IspDisk, Rings};
#[cfg(feature = "isp12160")]
use crate::isp12160::{Chip, Mem, QDisk, Win};

/// The way back to IRIX: the stage's menu entry and `OSMODE=irix` at a restart.
#[cfg(feature = "irix")]
#[path = "ip35_irix.rs"]
mod irix;
#[cfg(not(feature = "irix"))]
mod irix {
    pub fn if_asked(_: &mut super::Ip35) {}
    pub fn menu() -> ! {
        loop {}
    }
    pub fn entry() -> u32 {
        0
    }
    pub fn load_log(_: &mut arcfw::env::Env) {}
}

/// Whether NT has called the way back to IRIX (the panic handler halts silently then).
#[cfg(feature = "irix")]
pub fn serving() -> bool {
    irix::serving()
}

/// The Origin 350's front-end: the PIC and the IOC4 in place of the two XBridge heads.
#[cfg(feature = "pic")]
#[path = "ip53.rs"]
mod ip53;

/// The names the tree gives a display card and the IOC3's serial ports, defined with the HAL's host tests.
#[path = "../../ip35/hal/src/stage_nodes.rs"]
mod stage_nodes;

#[cfg(not(feature = "pic"))]
const NAME: &str = if cfg!(feature = "fuel") { "Fuel (IP34)" } else { "Origin 300 (IP35)" };
/// The CPU's Count rate in Hz, measured against the Bedrock's real-time counter once the hub window is mapped (`calibrate_count`).
static COUNT_RATE: Global<u32> = Global::new(0);

fn count_hz() -> u32 {
    *COUNT_RATE.m()
}

/// The stage's own reads of the two clocks `bedrock::rate` compares; the RT register is byte-reversed to a little-endian processor.
struct StageClocks;

impl bedrock::rate::Clocks for StageClocks {
    fn rt_ticks(&mut self) -> u64 {
        let at = VA_HUB + (bedrock::PI + bedrock::pi::RT_COUNT) as u32 - HUB_PHYS;
        unsafe { ld64(at) }.swap_bytes() & bedrock::rate::RT_MASK
    }
    fn count_ticks(&mut self) -> u32 {
        count()
    }
}

/// Measures the Count rate for the stage's delays and timeouts. A counter that does not run leaves nothing to time with, so the stage
/// stops and says so instead of guessing a rate.
fn calibrate_count() {
    let rate = bedrock::rate::measure_count_rate(&mut StageClocks);
    *COUNT_RATE.m() = rate;
    if rate == 0 {
        arcfw::p!("Count rate not measured: the Bedrock's real-time counter does not run; stopping\n");
        loop {}
    }
    arcfw::p!("Count clock {} Hz, measured against the Bedrock's real-time counter\n", rate);
}
/// The Bedrock memory configuration the reset code writes, enough to run the stage: bank 0 only, 256 MiB.
const RAM_BYTES: u32 = 256 << 20;
/// What the stage's own pointers reach: the KSEG0 and KSEG1 views cover 512 MiB. RAM past it is described to NT but read through xkphys.
const KSEG_BYTES: u32 = 512 << 20;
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
/// The way back to IRIX's own firmware-permanent memory, a stack and then the arena `nodeflash` takes its sector images from (a
/// peak near 400 KB on the host model), so NT's HAL can run the service after NT has taken every other page.
#[cfg(feature = "irix")]
const SWITCH_PHYS: u32 = 0x0045_0000;
#[cfg(feature = "irix")]
const SWITCH_BYTES: u32 = 0x9_0000;

/// The memory list's fixed descriptors, `(first page, end page, type)`: what must outlive NT's loader block is firmware-permanent.
const FIXED: ([(u32, u32, u32); 8], usize) = {
    let mut f = [(0, 0, 0); 8];
    f[0] = (0, 1, EXCEPTION_BLOCK);
    f[1] = (1, 2, SYSTEM_PARAMETER_BLOCK);
    f[2] = (PERMANENT_PAGES.0, KEPT_END, FIRMWARE_PERMANENT);
    f[3] = (KEPT_END, FIRMWARE_END_PAGE, FIRMWARE_TEMPORARY);
    #[allow(unused_mut)]
    let mut n = 4;
    #[cfg(feature = "chain")]
    {
        f[n] = (chainload::ip35::STAGING_PAGES.0, chainload::ip35::STAGING_PAGES.1, FIRMWARE_PERMANENT);
        n += 1;
    }
    #[cfg(feature = "irix")]
    {
        f[n] = (SWITCH_PHYS >> 12, (SWITCH_PHYS + SWITCH_BYTES) >> 12, FIRMWARE_PERMANENT);
        n += 1;
    }
    (f, n)
};

const fn permanent(lo: u32, hi: u32) -> bool {
    let mut i = 0;
    while i < FIXED.1 {
        if FIXED.0[i].2 == FIRMWARE_PERMANENT && FIXED.0[i].0 <= lo && hi <= FIXED.0[i].1 {
            return true;
        }
        i += 1;
    }
    false
}

// Checked when the stage is built: sorted, inside RAM, and the environment page, the staged image and the switch region
// all sit in firmware-permanent descriptors that do not overlap.
const _: () = {
    assert!(RAM_BYTES <= KSEG_BYTES, "the reset code's RAM is addressed through KSEG0 and KSEG1");
    let mut i = 0;
    while i < FIXED.1 {
        assert!(FIXED.0[i].0 < FIXED.0[i].1 && FIXED.0[i].1 <= RAM_BYTES >> 12, "a fixed descriptor is empty or past RAM");
        assert!(i == 0 || FIXED.0[i - 1].1 <= FIXED.0[i].0, "the fixed descriptors overlap or are out of order");
        i += 1;
    }
    assert!(ENV_BYTES <= (PERMANENT_PAGES.1 - PERMANENT_PAGES.0) << 12 && permanent(PERMANENT_PAGES.0, PERMANENT_PAGES.1));
    #[cfg(feature = "chain")]
    assert!(permanent(chainload::ip35::STAGING_PAGES.0, chainload::ip35::STAGING_PAGES.1), "the staged image is not permanent");
    #[cfg(feature = "irix")]
    assert!(SWITCH_PHYS % 4096 == 0 && permanent(SWITCH_PHYS >> 12, (SWITCH_PHYS + SWITCH_BYTES) >> 12), "the switch region is not permanent");
};

/// XBridge head E (widget 14) and head F (widget 15) sit in adjacent 16 MiB small windows: one
/// even-odd TLB pair maps both.
const HEAD_E_PHYS: u32 = 0x0e00_0000;
const HEAD_F_PHYS: u32 = 0x0f00_0000;
const VA_HEAD_E: u32 = 0xc200_0000;
const VA_HEAD_F: u32 = VA_HEAD_E + 0x100_0000;
/// The Bedrock's own 16 MiB window; the node-named register block (`0x0180_0000`) holds each processor
/// interface's presence registers, which say how many processors the node has.
const HUB_PHYS: u32 = 0x0100_0000;
const VA_HUB: u32 = 0xc400_0000;
/// Hub special space holds the L1's UART, a page of its own at physical 0x3000_0000 (`bedrock::l1`).
const L1_PHYS: u32 = 0x3000_0000;
const VA_L1: u32 = 0xcc00_0000;
const L1_TLB: u32 = 5;
/// The VPro's crossbar widget: 13 on the Fuel, 12 on the Tezro and Onyx 350 (chips platforms/ip35/graphics-widget-attach.md; observed on the Onyx 350, inferred for the Tezro).
/// Its small window is one 16 MiB page of its own, the even page of a pair whose odd page is left invalid.
#[cfg(feature = "vpro")]
const VPRO_WIDGET: u8 = if cfg!(feature = "pic") { 12 } else { 13 };
#[cfg(feature = "vpro")]
const VPRO_PHYS: u32 = (VPRO_WIDGET as u32) << 24;
#[cfg(feature = "vpro")]
const VA_VPRO: u32 = 0xc800_0000;
/// An Onyx 350's InfiniteReality4 pipe at widget 10, which the stage attaches (`ip53::attach_ir4`).
#[cfg(feature = "pic")]
const IR4_WIDGET: u32 = 10;
#[cfg(feature = "pic")]
const IR4_PHYS: u32 = IR4_WIDGET << 24;
#[cfg(feature = "pic")]
const VA_IR4: u32 = 0xca00_0000;
/// Widget 0, the PIC's crossbar face, whose identity word sets the pipe's credits.
#[cfg(feature = "pic")]
const VA_XBOW: u32 = 0xce00_0000;
/// A Tezro's second PIC at widget 11, mapped on its own so the widget need not pair with a neighbour.
#[cfg(feature = "pic")]
const SECOND_PHYS: u32 = (pic::SECOND_WIDGET as u32) << 24;
#[cfg(feature = "pic")]
const VA_SECOND: u32 = 0xc600_0000;
const NODE_NAMED: u32 = 0x0180_0000;
const PI1_OFFSET: u32 = 0x20_0000;
const CPU_PRESENT_A: u32 = 0x40;
/// The IO-8's IOC3 is device 4 of head F, reached through window 2.
const IOC3_DEV: u32 = 4;
const IOC3_WIN: u32 = 0x60_0000;
const UART: u32 = VA_HEAD_F + IOC3_WIN + 0x20178; // byte registers, stride 1
/// Where the first IOC3 card's BAR0 goes on head E, past the display's and the ISP1040s'.
const IOC3_CARD_PCI: u32 = 0x1100_0000;
/// The Bedrock's I/O interface widget control register through the hub window (chips devices/bedrock_ii, `widget_control`):
/// bits 3:0 are its own crossbar widget, the port the bridges' packets name.
const II_WIDGET_CONTROL: u32 = 0x0140_0020;
/// The widget `read_bedrock_widget` read and whether it can be the Bedrock's; zero, unread, is not usable.
static BEDROCK: Global<(u32, bool)> = Global::new((0, false));

fn bedrock_widget() -> u32 {
    BEDROCK.m().0
}

/// Reads the Bedrock's widget through the mapped hub window. Below 8 is no crossbar port, and a bridge's own widget in `bridges`
/// cannot be the Bedrock's; neither falls back to a default.
fn read_bedrock_widget(bridges: &[u32]) {
    let w = (unsafe { ld64(VA_HUB + (II_WIDGET_CONTROL - HUB_PHYS)) }.swap_bytes() & 0xf) as u32;
    *BEDROCK.m() = (w, w >= 8 && !bridges.contains(&w));
}

/// Stops with the reason when the register gave no usable widget; the heads were left as the PROM had them.
fn require_bedrock_widget() {
    let (w, ok) = *BEDROCK.m();
    if !ok {
        arcfw::p!("Bedrock widget control register reads widget {:#x}: below 8 or a bridge's own, so no port; stopping\n", w);
        loop {}
    }
}

/// PCI class code of an OpenHCI controller (serial bus, USB, OpenHCI), and where its BAR0 goes on
/// head F: a megabyte clear of the IOC3's.
const CLASS_OHCI: u32 = 0x000c_0310;
const OHCI_BAR: u32 = 0x1010_0000;
/// IRIX raises the bridge's PCI retry hold to 4 (bus timeout register 0xc0, bits 20:16) for a Lucent
/// 11c1:5801 or 5802 on it; OpenBSD says the USS-302 and USS-312 need a longer one. Software expectation.
const LUCENT_VENDOR: u16 = 0x11c1;
const BUS_TIMEOUT: u32 = 0xc0;
const RETRY_HOLD_MASK: u32 = 0x1f_0000;
const RETRY_HOLD: u32 = 4 << 16;
/// Where the onboard ISP12160's BAR1 goes on head F, a megabyte pair clear of the IOC3's and the OHCI's.
#[cfg(feature = "fuel")]
const ISP12160_PCI: u32 = 0x1020_0000;
/// Bridge pin of the IOC3's SuperIO interrupt on the IO-8 (the model's wiring).
const IOC3_PIN: u32 = 0;
/// Where the stage puts the IO-8's IOC3's BAR0 on head F.
const IOC3_BAR0: u32 = 0x1000_0000;
/// The controller, keyboard and pointer identifiers of the board's own PS/2 chip, mapped by the `[[driver]]` table of its `ip35/setup-*`
/// directory: the Fuel's IOC3 and the PIC boards' IOC4, none with `usb-input`. The Origin 300 has none on board.
const ONBOARD_PS2: Option<(&str, &str, &str)> = if cfg!(feature = "usb-input") {
    None
} else if cfg!(feature = "pic") {
    Some(("IOC4-PS2", "SGI-IOC4-KEYB", "SGI-IOC4M"))
} else if cfg!(feature = "fuel") {
    Some(("IOC3-PS2", "SGI-IOC3-KEYB", "SGI-IOC3M"))
} else {
    None
};

// ---- reset, exceptions and the probe guard

// Status.BEV set, ERL clear, CU1 on for the loaders' FPU probe; exceptions land in flash. The
// stack sits at the top of the firmware's RAM, which .bss leaves free below it.
#[cfg(not(feature = "chain"))]
const STATUS_HI: u32 = 0x2040;
// Chained behind the PROM, BEV is clear: exceptions land in RAM, not in the stock PROM's vectors.
#[cfg(feature = "chain")]
const STATUS_HI: u32 = 0x2000;
const CHAIN: u32 = cfg!(feature = "chain") as u32;
/// Count ticks a parked processor spins before it marks its block ready (feature `park-delay`): 8 s at the model's 315.59 MHz.
const PARK_DELAY: u32 = if cfg!(feature = "park-delay") { 2_524_748_600 } else { 0 };
/// Count ticks the boot processor waits after the memory answers, before it clears its data (feature `slow-start`): 4 s.
const SLOW_START: u32 = if cfg!(feature = "slow-start") { 1_262_374_300 } else { 0 };

global_asm!(
    ".set noreorder",
    ".section .text.reset,\"ax\"",
    ".globl _start",
    "_start:",
    // The PROM's configuration block, 0x50 bytes at offset 0x60, holds our mode word (flash-conf.py)
    // and QEMU patches the rest (processor clock, machine type, checksum), so the code moves out of
    // the way to .text, which also clears the exception vectors at 0x200.
    "  j start_ip35",
    "  nop",
    "  .section .text.ip35start,\"ax\"",
    "start_ip35:",
    "  mtc0 $zero, $13",
    "  lui $8, {status}",
    "  mtc0 $8, $12",
    // A processor whose PI_CPU_NUM is not 0 parks instead of running the stage (the Bedrock register
    // is read through the KX window, 0x9200_0000_0000_0000 | pa). Processor 0 then writes the
    // memory configuration (MD offset 0x8, a big-endian doubleword, so 0x31 byte-reversed): bank 0
    // enabled, 256 MiB. Until then no RAM answers, and the other processor waits for it.
    "  .set mips3",
    "  lui $9, 0x2040",
    "  ori $9, $9, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  lui $10, 0x9200",
    "  dsll32 $10, $10, 0",
    "  lui $11, 0x0100",
    "  ori $11, $11, 0x20",
    "  or $10, $10, $11",
    "  ld $12, 0($10)",
    "  dsrl32 $2, $12, 24",
    "  andi $3, $12, 0xff",
    "  bnez $12, secondary_wait",
    "  or $2, $2, $3",
    // Chained, the boot block's stub already restored the memory configuration.
    ".if {chain} == 0",
    "  lui $10, 0x9200",
    "  dsll32 $10, $10, 0",
    "  lui $11, 0x0178",
    "  ori $11, $11, 0x8",
    "  or $10, $10, $11",
    "  lui $9, 0x3100",
    "  dsll32 $9, $9, 0",
    "  sd $9, 0($10)",
    "  sync",
    "  ld $9, 0($10)",
    ".endif",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    ".if {slow_start}",
    "  mfc0 $9, $9",
    "  li $15, {slow_start}",
    "7: mfc0 $24, $9",
    "  subu $24, $24, $9",
    "  sltu $24, $24, $15",
    "  bnez $24, 7b",
    "  nop",
    ".endif",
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
    "2: j fw_main",
    "  nop",
    // Wait for the SPB's restart blocks, take the one for this processor's place among the fitted, mark it
    // ready and wait for the HAL to set ProcessorStart (bit 8 of BootStatus). It then loads a0 and the entry
    // address from the save area and jumps there with interrupts off, in kernel mode with the FPU on.
    // $2 is PI_CPU_NUM, the position, from whichever end of the doubleword holds the byte (the model reads it byte-reversed);
    // one past 3 takes position 1. The rank counts the fitted positions below it, as `arcfw::restart::rank` does.
    "secondary_wait:",
    "  lui $10, 0x9200",
    "  dsll32 $10, $10, 0",
    "  lui $11, 0x0178",
    "  ori $11, $11, 0x8",
    "  or $10, $10, $11",
    "6: ld $12, 0($10)",
    "  beqz $12, 6b",
    "  nop",
    // KX stays on: the rank loop below reads the other positions' PI registers with `ld`.
    "  ori $9, $8, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  sltiu $13, $2, 4",
    "  bnez $13, 9f",
    "  nop",
    "  li $2, 1",
    "9:",
    "  move $13, $zero",
    "  move $14, $zero",
    "5: beq $13, $2, secondary",
    "  nop",
    "  srl $15, $13, 1",
    "  sll $15, $15, 21",
    "  andi $24, $13, 1",
    "  sll $24, $24, 3",
    "  addu $15, $15, $24",
    "  lui $24, 0x0180",
    "  ori $24, $24, 0x40",
    "  addu $15, $15, $24",
    "  lui $24, 0x9200",
    "  dsll32 $24, $24, 0",
    "  or $15, $15, $24",
    "  ld $15, 0($15)",
    "  dsrl32 $15, $15, 24",
    "  andi $15, $15, 1",
    "  addu $14, $14, $15",
    "  b 5b",
    "  addiu $13, $13, 1",
    "secondary:",
    // Node-named uncached: a slice's KSEG1 reaches the first 128 KiB with bits 16:15 flipped.
    "  lui $25, 0x9600",
    "  dsll32 $25, $25, 0",
    "  ori $9, $25, 0x1000",
    "  lw $10, 0($9)",
    "  lui $11, 0x5343",
    "  ori $11, $11, 0x5241",
    "  bne $10, $11, secondary",
    "  nop",
    "  lw $10, 12($9)",
    "  beqz $10, secondary",
    "  nop",
    "  move $13, $14",
    "4: dsll32 $10, $10, 3",
    "  dsrl32 $10, $10, 3",
    "  or $10, $10, $25",
    "  beqz $13, 3f",
    "  nop",
    "  lw $10, 12($10)",
    "  beqz $10, secondary",
    "  addiu $13, $13, -1",
    "  b 4b",
    "  nop",
    "3:",
    ".if {park_delay}",
    "  mfc0 $9, $9",
    "  li $15, {park_delay}",
    "7: mfc0 $24, $9",
    "  subu $24, $24, $9",
    "  sltu $24, $24, $15",
    "  bnez $24, 7b",
    "  nop",
    ".endif",
    // ProcessorStart only answers ProcessorReady, so a stale one from a restart that left the dead boot's blocks is
    // cleared; and a block the new stage rebuilds loses Ready, which sends this processor back to park on it again.
    "  lw $11, 28($10)",
    "  addiu $12, $zero, -257",
    "  and $11, $11, $12",
    "  ori $11, $11, 0x40",
    "  sw $11, 28($10)",
    "8: lw $11, 28($10)",
    "  andi $12, $11, 0x100",
    "  bnez $12, secondary_go",
    "  nop",
    "  andi $12, $11, 0x40",
    "  beqz $12, secondary",
    "  nop",
    "  b 8b",
    "  nop",
    "secondary_go:",
    "  lw $4, 40($10)",
    "  lw $9, 44($10)",
    "  lui $8, 0x2000",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $9",
    "  nop",
    // The vectors jump to `fw_exc`, which recovers from one guarded load: a bus error at `probe_lw` resumes
    // at `probe_fail`, as the PROM and the kernels treat a fault on an empty slot as "absent".
    ".if {chain}",
    ".text",
    ".globl fw_exc",
    "fw_exc:",
    ".else",
    ".section .text.exc200,\"ax\"",
    "  j fw_exception",
    "  lui $29, {exc_stack}",
    ".section .text.exc280,\"ax\"",
    "  j fw_exception",
    "  lui $29, {exc_stack}",
    ".section .text.exc300,\"ax\"",
    "  j fw_exception",
    "  lui $29, {exc_stack}",
    ".section .text.exc380,\"ax\"",
    ".endif",
    "  mfc0 $26, $14",
    "  lui $27, %hi(probe_lw)",
    "  addiu $27, $27, %lo(probe_lw)",
    "  beq $26, $27, 7f",
    "  nop",
    "  lui $27, %hi(probe_ld)",
    "  addiu $27, $27, %lo(probe_ld)",
    "  beq $26, $27, 7f",
    "  nop",
    "  lui $27, %hi(probe_xk_lw)",
    "  addiu $27, $27, %lo(probe_xk_lw)",
    "  bne $26, $27, 6f",
    "  nop",
    "  lui $26, %hi(probe_xk_fail)",
    "  addiu $26, $26, %lo(probe_xk_fail)",
    "  b 8f",
    "  nop",
    "7: lui $26, %hi(probe_fail)",
    "  addiu $26, $26, %lo(probe_fail)",
    "8: mtc0 $26, $14",
    "  nop", "  nop",
    "  eret",
    "  nop",
    "6: j fw_exception",
    "  lui $29, {exc_stack}",
    ".text",
    ".globl probe_read",
    "probe_read:",
    "probe_lw:",
    "  lw $2, 0($4)",
    "  jr $31",
    "  move $3, $0",
    // the same for the doubleword a PIC register takes: `(addr, out)`, zero when it stored to `out`, else the fault's -1
    ".globl probe_read64",
    "probe_read64:",
    "  .set push",
    "  .set mips3",
    "probe_ld:",
    "  ld $2, 0($4)",
    "  sd $2, 0($5)",
    "  .set pop",
    "  jr $31",
    "  move $2, $0",
    "probe_fail:",
    "  li $2, -1",
    "  jr $31",
    "  li $3, 1",
    // stores through a 64-bit address (a0 high, a1 low, a2): a word, or a2 in the high half of a doubleword
    ".globl write_xk",
    "write_xk:",
    "  .set push",
    "  .set mips3",
    "  mfc0 $8, $12",
    "  ori $9, $8, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  dsll32 $10, $4, 0",
    "  dsll32 $11, $5, 0",
    "  dsrl32 $11, $11, 0",
    "  or $10, $10, $11",
    "  bnez $7, 1f",
    "  nop",
    "  sw $6, 0($10)",
    "  b 2f",
    "  nop",
    "1: dsll32 $11, $6, 0",
    "  sd $11, 0($10)",
    "2: sync",
    "  .set pop",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $31",
    "  nop",
    // a word load through a 64-bit address (a0 high, a1 low) with Status.KX on; $8 keeps Status for both ways out
    ".globl probe_read_xk",
    "probe_read_xk:",
    "  .set push",
    "  .set mips3",
    "  mfc0 $8, $12",
    "  ori $9, $8, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  dsll32 $10, $4, 0",
    "  dsll32 $11, $5, 0",
    "  dsrl32 $11, $11, 0",
    "  or $10, $10, $11",
    "probe_xk_lw:",
    "  lw $2, 0($10)",
    "  .set pop",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $31",
    "  move $3, $0",
    "probe_xk_fail:",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  li $2, -1",
    "  jr $31",
    "  li $3, 1",
    status = const STATUS_HI,
    stack = const STACK_HI,
    exc_stack = const EXC_STACK_HI,
    chain = const CHAIN,
    park_delay = const PARK_DELAY,
    slow_start = const SLOW_START,
);

unsafe extern "C" {
    /// A 32-bit load that survives a bus error: `(value, 0)`, or `(!0, 1)` when it faulted.
    fn probe_read(addr: u32) -> u64;
    /// The same through a 64-bit address, the high and low words given, with Status.KX on around it.
    fn probe_read_xk(hi: u32, lo: u32) -> u64;
    fn write_xk(hi: u32, lo: u32, value: u32, double: u32);
    fn probe_read64(addr: u32, out: *mut u64) -> u32;
}

/// A doubleword load at `addr`, `None` if the access takes a bus error.
fn guarded_read64(addr: u32) -> Option<u64> {
    let mut v = 0u64;
    (unsafe { probe_read64(addr, &mut v) } == 0).then_some(v)
}

/// Whether the last word of the first `bytes` of RAM reads: through KSEG1 while that is in reach, else through xkphys.
fn top_answers(bytes: u64) -> bool {
    let at = bytes - 4;
    if bytes <= u64::from(KSEG_BYTES) {
        return guarded_read(0xa000_0000 + at as u32).is_some();
    }
    // the node-memory window (uncached attribute 3): attribute 0 is not answered for RAM
    let r = unsafe { probe_read_xk(0x9600_0000 | (at >> 32) as u32, at as u32) };
    (r >> 32) as u32 == 0
}

/// Node memory through the uncached attribute 3 window, for sizing the banks.
#[cfg(not(feature = "chain"))]
struct NodeMemory;

#[cfg(not(feature = "chain"))]
impl chainload::ip35::BankMemory for NodeMemory {
    fn read(&mut self, pa: u64) -> Option<u32> {
        let r = unsafe { probe_read_xk(0x9600_0000 | (pa >> 32) as u32, pa as u32) };
        ((r >> 32) as u32 == 0).then_some(r as u32)
    }
    fn write(&mut self, pa: u64, value: u32) {
        unsafe { write_xk(0x9600_0000 | (pa >> 32) as u32, pa as u32, value, 0) }
    }
}

/// The memory configuration register takes a big-endian doubleword.
#[cfg(not(feature = "chain"))]
fn write_memory_config(word: u64) {
    unsafe { write_xk(0x9200_0000, chainload::ip35::MD_MEMORY_CONFIG, (word as u32).swap_bytes(), 1) }
}

/// Sizes the node's eight banks and programs the word that maps them.
#[cfg(not(feature = "chain"))]
fn size_banks() -> u64 {
    write_memory_config(chainload::ip35::SIZING_CONFIG);
    let codes = core::array::from_fn(|b| chainload::ip35::bank_code(&mut NodeMemory, (b as u64) << 30));
    let word = chainload::ip35::config_for(codes);
    write_memory_config(word);
    word
}

/// Describes the RAM `saved` (bytes from physical 0) and the banks `further` up, as far as NT takes; a guarded read at each
/// bank's top checks it.
fn describe_ram(plat: &mut Ip35, banks_past_gap: &mut [(u32, u32); 3], saved: u64, further: impl Iterator<Item = (u32, u32)>, source: &str) {
    let answered = core::cell::Cell::new(false);
    let bytes = described_ram(saved, NT_RAM_BYTES, u64::from(plat.ram_bytes), |top| {
        answered.set(top_answers(top));
        answered.get()
    });
    if answered.get() {
        arcfw::p!("RAM {} MiB from {} (its top answers)\n", bytes >> 20, source);
    } else {
        arcfw::p!("RAM: {} gives {} MiB and its top does not answer; keeping {} MiB\n", source, saved >> 20, bytes >> 20);
    }
    plat.ram_pages = (bytes >> 12) as u32;
    plat.ram_bytes = bytes.min(u64::from(KSEG_BYTES)) as u32;
    let mut answering = [(0u32, 0u32); 3];
    for (slot, bank) in answering.iter_mut().zip(further.filter(|&(first, pages)| top_answers(u64::from(first + pages) << 12))) {
        *slot = bank;
    }
    let left = ((NT_RAM_BYTES - bytes) >> 12) as u32;
    for (slot, bank) in banks_past_gap.iter_mut().zip(banks_within(answering.into_iter(), left)) {
        arcfw::p!("RAM {} MiB more at {} MiB\n", bank.1 >> 8, bank.0 >> 8);
        *slot = bank;
    }
    let (end, pages) = ram_following(saved, bytes, answering.into_iter());
    if pages != 0 && top_answers(u64::from(end + pages) << 12) {
        plat.ram_following = (end, pages);
        arcfw::p!("RAM {} MiB more for the HAL to add\n", pages >> 8);
    }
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
    let (c, e, b): (u32, u32, u32);
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $13", "mfc0 {1}, $14", "mfc0 {2}, $8", ".set pop", out(reg) c, out(reg) e, out(reg) b, options(nomem, nostack)) };
    arcfw::p!("\ndevarc: exception cause={:#x} epc={:#x} badvaddr={:#x}\n", c, e, b);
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

/// One 32 MiB even-odd pair of 16 MiB I/O pages with the uncached I/O attribute (EntryLo bits 63:62
/// and cache algorithm 2); `pa1` 0 leaves the odd page invalid. `dmtc0` works with KX clear.
unsafe fn map_io_pair(index: u32, va: u32, pa0: u32, pa1: u32) {
    let (lo0, lo1) = ((pa0 >> 6) | 0x17, if pa1 == 0 { 1 } else { (pa1 >> 6) | 0x17 });
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "mtc0 {pm}, $5",
            "mtc0 {va}, $10",
            "lui {t}, 0x4000",
            "dsll32 {t}, {t}, 0",
            "or {u}, {t}, {lo0}",
            "dmtc0 {u}, $2",
            "or {u}, {t}, {lo1}",
            "dmtc0 {u}, $3",
            "mtc0 {ix}, $0",
            "nop", "nop", "nop", "nop",
            "tlbwi",
            "nop", "nop", "nop", "nop",
            ".set pop",
            pm = in(reg) 0x01ff_e000u32, va = in(reg) va, lo0 = in(reg) lo0, lo1 = in(reg) lo1, ix = in(reg) index,
            t = out(reg) _, u = out(reg) _,
            options(nostack),
        );
    }
}

/// One 16 MiB page of Hub special space (uncached, not the I/O attribute) at `pa`; the odd page of the pair is left invalid.
unsafe fn map_special_page(index: u32, va: u32, pa: u32) {
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "mtc0 {pm}, $5",
            "mtc0 {va}, $10",
            "mtc0 {lo0}, $2",
            "li {t}, 1",
            "mtc0 {t}, $3",
            "mtc0 {ix}, $0",
            "nop", "nop", "nop", "nop",
            "tlbwi",
            "nop", "nop", "nop", "nop",
            ".set pop",
            pm = in(reg) 0x01ff_e000u32, va = in(reg) va, lo0 = in(reg) (pa >> 6) | 0x17, ix = in(reg) index,
            t = out(reg) _,
            options(nostack),
        );
    }
}

/// The L1's UART in the node's remote register window of Hub special space, one doubleword per register with the byte in its
/// low lane (a little-endian processor reads it reversed). A faulting read answers 0, which the client takes for a silent UART.
struct StageL1;

impl bedrock::l1::Uart for StageL1 {
    fn read(&mut self, reg: u8) -> u8 {
        guarded_read64(VA_L1 + bedrock::l1::UART_BASE_OFFSET + u32::from(reg) * 8).map_or(0, |v| v.swap_bytes() as u8)
    }
    fn write(&mut self, reg: u8, v: u8) {
        unsafe { sd64(VA_L1 + bedrock::l1::UART_BASE_OFFSET + u32::from(reg) * 8, u64::from(v).swap_bytes()) }
    }
    fn ticks(&mut self) -> u64 {
        bedrock::rate::Clocks::rt_ticks(&mut StageClocks)
    }
}

/// Puts the station address the board's controller holds into the environment as `eaddr`, as the PROM does. The Fuel's L1 serves it as
/// request 8's text, the Origin 300's is in the IO-8's board record (request 6). Neither has a fallback: with no answer there is no
/// `eaddr`, and the HAL says not found.
#[cfg(not(feature = "pic"))]
fn publish_station_address(env: &mut arcfw::env::Env) {
    use bedrock::l1;
    unsafe { map_special_page(L1_TLB, VA_L1, L1_PHYS) };
    let mut area = [0u8; l1::AREA_MAX];
    let got = if cfg!(feature = "fuel") {
        l1::fuel_station_address(&mut StageL1).map_err(l1::Error::reason)
    } else {
        l1::read_io8_board_area(&mut StageL1, &mut area)
            .map_err(l1::Error::reason)
            .and_then(|n| l1::bia_station_address(&area[..n]).map_err(l1::Bia::reason))
    };
    match got {
        Ok(mac) => {
            let text = l1::colon_form(&mac);
            env.set(b"eaddr", &text);
            arcfw::p!("station address {} from the L1\n", core::str::from_utf8(&text).unwrap_or(""));
        }
        Err(why) => arcfw::p!("no station address: {}\n", why),
    }
}

/// A 64-bit load, as the low and high words.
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

/// A 64-bit store, the PIC's registers taking nothing narrower.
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
            a = in(reg) addr, hi = in(reg) hi, lo = in(reg) lo, t = out(reg) _, u = out(reg) _,
            options(nostack),
        );
    }
}

/// Processors the HAL can start: those fitted in the node's four positions (two interfaces, slots A and
/// B; a little-endian processor reads the registers byte-reversed), one restart block each.
fn cpu_count() -> u32 {
    restart::fitted(core::array::from_fn(|n| {
        let reg = NODE_NAMED + (n as u32 >> 1) * PI1_OFFSET + CPU_PRESENT_A + 8 * (n as u32 & 1);
        unsafe { ld64(VA_HUB + (reg - HUB_PHYS)) }
    }))
}

/// Where a device-space physical address is mapped: the two heads' small windows at `VA_HEAD_E`, a second PIC's at `VA_SECOND`.
fn io_va(pa: u32) -> u32 {
    #[cfg(feature = "pic")]
    for (phys, va) in [(IR4_PHYS, VA_IR4), (HUB_PHYS, VA_HUB), (0, VA_XBOW)] {
        if (phys..phys + (1 << 24)).contains(&pa) {
            return pa - phys + va;
        }
    }
    #[cfg(feature = "vpro")]
    if (VPRO_PHYS..VPRO_PHYS + (1 << 24)).contains(&pa) {
        return pa - VPRO_PHYS + VA_VPRO;
    }
    #[cfg(feature = "pic")]
    if (SECOND_PHYS..SECOND_PHYS + (1 << 24)).contains(&pa) {
        return pa - SECOND_PHYS + VA_SECOND;
    }
    pa.wrapping_sub(HEAD_E_PHYS).wrapping_add(VA_HEAD_E)
}

/// Device space as `mmio::Io` for the chip crates, through `io_va`.
struct Bus;
impl Io for Bus {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let va = io_va(pa as u32);
        unsafe {
            match bytes {
                1 => u64::from(read_volatile(va as *const u8)),
                2 => u64::from(read_volatile(va as *const u16)),
                8 => ld64(va),
                _ => u64::from(read_volatile(va as *const u32)),
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let va = io_va(pa as u32);
        unsafe {
            match bytes {
                1 => write_volatile(va as *mut u8, v as u8),
                2 => write_volatile(va as *mut u16, v as u16),
                8 => sd64(va, v),
                _ => write_volatile(va as *mut u32, v as u32),
            }
        }
    }
    fn sync(&mut self) {
        unsafe { asm!("sync", options(nostack)) };
    }
}

/// The VPro's FIFO waits and the pipe's attach polls are bounded by their poll counts and stall on the Count register.
#[cfg(any(feature = "vpro", feature = "pic"))]
fn spin_us(us: u32) {
    let ticks = us * (count_hz() / 1_000_000);
    let t0 = count();
    while count().wrapping_sub(t0) < ticks {}
}

#[cfg(all(feature = "vpro", not(feature = "pic")))]
impl odsy::Stall for Bus {
    fn stall_us(&mut self, us: u32) {
        spin_us(us)
    }
}

#[cfg(feature = "pic")]
impl kona::Stall for Bus {
    fn stall_us(&mut self, us: u32) {
        spin_us(us)
    }
}

/// The start-up a boot PROM gives a graphics console, so the driver inherits a board that has a command FIFO and a scan-out;
/// the board's display node for the HAL's console when it started.
#[cfg(feature = "vpro")]
fn start_vpro() -> Option<odsy::display::Config> {
    use odsy::{probe, startup, Window};
    let mut bus = Bus;
    // A PIC board may have no VPro, and an empty crossbar port takes a bus error.
    if guarded_read(io_va(VPRO_PHYS)).is_none() {
        arcfw::p!("VPro: nothing answers at widget {}; no display node\n", VPRO_WIDGET);
        return None;
    }
    let lane = match probe::probe_lane(&mut bus, u64::from(VPRO_PHYS)) {
        Ok(l) => l,
        Err(e) => {
            arcfw::p!("VPro: no board at widget {} ({:?})\n", VPRO_WIDGET, e);
            return None;
        }
    };
    let win = Window { base: u64::from(VPRO_PHYS), lane };
    match startup::start(&mut bus, &win, bedrock_widget(), None) {
        Ok(b) => {
            arcfw::p!("VPro: rev {}, {} MB, lane {:?}; started without microcode or timing tables\n", b.revision, b.memory_mb, lane);
            let irq = vpro_allocation();
            if let Some(i) = &irq {
                arcfw::p!("VPro: interrupt levels {:?} on the Bedrock, widget {}; the HAL maps level {} (vector {:#x})\n", i.route.vectors, i.route.target, i.level, i.vector);
            }
            Some(odsy::display::Config { irq, ..odsy::display::Config::on_node(VPRO_WIDGET, lane) })
        }
        Err(e) => {
            arcfw::p!("VPro: start-up failed ({:?})\n", e);
            None
        }
    }
}

/// The interrupt allocation the display node carries (version 2): the Bedrock's allocator gives a node's first five requests levels
/// 10 to 14, after the ten the kernel keeps (software expectation), and each source writes the node's `PI_INT_PEND_MOD` through
/// its widget. The board's driver takes the flags source, so the HAL is told that source's level and its vector.
#[cfg(feature = "vpro")]
fn vpro_allocation() -> Option<odsy::display::Irq> {
    let (vectors, _) = odsy::intr::bedrock_levels(0)?;
    let addr = bedrock::int_pend_mod_xio(0);
    let level = u32::from(vectors[odsy::intr::source::FLAGS]);
    let route = odsy::intr::Route { target: bedrock_widget() as u8, vectors, error_addr: addr, flags_addr: addr };
    Some(odsy::display::Irq { level, vector: 0x20 + level, route })
}

/// Words a display node's device-specific block holds at most: version 3, the allocation and the frame.
const DISPLAY_WORDS: usize = 17;

/// The device-specific words of a display node: version 3 with a text-mode frame, else version 1, or version 2 when the board has an allocation.
#[cfg(feature = "vpro")]
fn display_words(c: &odsy::display::Config) -> ([u32; DISPLAY_WORDS], usize) {
    let mut w = [0u32; DISPLAY_WORDS];
    if c.shadow != odsy::display::Shadow::NONE {
        w.copy_from_slice(&c.words_shadow());
        return (w, DISPLAY_WORDS);
    }
    w[..6].copy_from_slice(&c.words());
    let Some(irq) = &c.irq else { return (w, 6) };
    w[0] = odsy::display::VERSION_2;
    w[6..].copy_from_slice(&irq.words());
    (w, 15)
}

// ---- the XBridge heads

/// With the XBridge in little-endian system mode the model answers 32-bit registers at the slot's
/// own offset in natural byte order.
unsafe fn bridge32(head: u32, off: u32, v: u32) {
    unsafe { write_volatile((head + off) as *mut u32, v) };
}

/// What the hand-off stage owes the HAL: the head in default system mode (Control bit 9, SYS_END,
/// clear) and no device swapping bytes (Device register bits 20, 19 and 13). The chip comes out of
/// reset in big-endian system mode, so this runs first and with the big-endian lanes (registers at
/// slot offset 4, byte-swapped); once SYS_END is clear the model answers at the slot offset. Swap
/// bits first, SYS_END last.
unsafe fn hand_off_bridge(head: u32) {
    const SYS_END: u32 = 1 << 9;
    const DEV_SWAPS: u32 = (1 << 20) | (1 << 19) | (1 << 13);
    let rd = |at: u32| unsafe { read_volatile((head + at + 4) as *const u32).swap_bytes() };
    let wr = |at: u32, v: u32| unsafe { write_volatile((head + at + 4) as *mut u32, v.swap_bytes()) };
    for dev in 0..8 {
        let at = 0x200 + 8 * dev;
        let v = rd(at);
        if v & DEV_SWAPS != 0 {
            wr(at, v & !DEV_SWAPS);
        }
    }
    wr(0x20, rd(0x20) & !SYS_END);
}

const fn cfg(dev: u32, reg: u32) -> u32 {
    0x2_0000 + dev * 0x1000 + reg
}

/// What a head's slot holds, from its configuration header.
#[derive(Clone, Copy, Default)]
struct Slot {
    present: bool,
    vendor: u16,
    device: u16,
    class: u32,
}

/// Read every slot's identity on the head at `va` with the bus-error guard; an empty slot answers
/// with a fault.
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

// ---- the platform

struct Ip35 {
    last: u32,
    ticks: u64,
    /// The RAM the stage's own pointers reach (KSEG0 and KSEG1), and every page NT is offered.
    ram_bytes: u32,
    ram_pages: u32,
    /// `(end page, pages)` of RAM left out past the last described one, for the HAL (`ram_following`).
    ram_following: (u32, u32),
    disks: [Dev; 8],
    ndisks: usize,
    /// An IOC3 card (a Cad Duo) and a display card sit in head E's slots: the tree names their devices for Setup.
    cad_duo: bool,
    /// The display card's PCI vendor and device ids, which pick the `[Map.Display]` name the tree gives it.
    vga: Option<(u16, u16)>,
    /// An OpenHCI controller on the IOC3 head: the Origin 300's keyboard and pointer are USB.
    ohci: bool,
}

/// A disk behind the ISP1040 of an option slot or, on the Fuel, the onboard ISP12160. `Absent` comes first so a
/// zeroed static is all absent: the image has no initialised data.
enum Dev {
    Absent,
    Isp(IspDisk),
    #[cfg(feature = "isp12160")]
    Q(QDisk),
}

impl Disk for Dev {
    fn sector_size(&self) -> u32 {
        match self {
            Dev::Absent => 512,
            Dev::Isp(d) => d.sector_size(),
            #[cfg(feature = "isp12160")]
            Dev::Q(d) => d.sector_size(),
        }
    }
    fn sectors(&self) -> u64 {
        match self {
            Dev::Absent => 0,
            Dev::Isp(d) => d.sectors(),
            #[cfg(feature = "isp12160")]
            Dev::Q(d) => d.sectors(),
        }
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        match self {
            Dev::Absent => Err(EIO),
            Dev::Isp(d) => d.read(lba, buf),
            #[cfg(feature = "isp12160")]
            Dev::Q(d) => d.read(lba, buf),
        }
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), u32> {
        match self {
            Dev::Absent => Err(EIO),
            Dev::Isp(d) => d.write(lba, buf),
            #[cfg(feature = "isp12160")]
            Dev::Q(d) => d.write(lba, buf),
        }
    }
}

static PLAT: Global<Ip35> = Global::new(Ip35 { last: 0, ticks: 0, ram_bytes: 0, ram_pages: 0, ram_following: (0, 0), disks: [const { Dev::Absent }; 8], ndisks: 0, cad_duo: false, vga: None, ohci: false });
static STORE: Global<Option<NvAndPage<'static, Nvram>>> = Global::new(None);

fn store() -> &'static mut NvAndPage<'static, Nvram> {
    STORE.m().as_mut().expect("set in boot")
}

/// The base I/O's Timekeeper NVRAM, where the PROM keeps its environment; each byte sits at its offset XOR 3, as the UART's do.
struct Nvram;

impl Nvram {
    fn at(off: u32) -> u32 {
        #[cfg(not(feature = "pic"))]
        let base = VA_HEAD_F + IOC3_WIN + 0x8_0000;
        #[cfg(feature = "pic")]
        let base = ip53::uart() - ioc4::UART_0 as u32 + 0x8_0000;
        base + (off ^ 3)
    }
}

impl ByteMem for Nvram {
    fn rd(&mut self, off: u32) -> u8 {
        unsafe { read_volatile(Self::at(off) as *const u8) }
    }
    fn wr(&mut self, off: u32, v: u8) {
        unsafe { write_volatile(Self::at(off) as *mut u8, v) }
    }
}

/// The environment NT's HAL reads and writes. In the section the linker script places in the permanent pages, so NT keeps it
/// (the stage's own data pages are firmware-temporary).
#[repr(C, align(4096))]
struct EnvPage([u8; 4096]);
#[unsafe(link_section = ".bss.perm")]
static ENV_PAGE: Global<EnvPage> = Global::new(EnvPage([0; 4096]));
static RINGS: Global<[Rings; 2]> = Global::new([Rings::new(), Rings::new()]);
static ISPS: Global<[Option<Isp>; 2]> = Global::new([None, None]);
#[cfg(feature = "isp12160")]
static ONBOARD_MEM: Global<Mem> = Global::new(Mem::new());
#[cfg(feature = "isp12160")]
static ONBOARD: Global<core::mem::MaybeUninit<Chip>> = Global::new(core::mem::MaybeUninit::zeroed());
/// Set once `ONBOARD` holds a started chip. (An `Option` would put a niche value in initialised data, which this image forbids.)
#[cfg(feature = "isp12160")]
static ONBOARD_UP: Global<bool> = Global::new(false);

/// The model's IOC3 byte registers sit at the address XOR 3 once the XBridge is little-endian
/// (measured: a store at UART+3 reached register 0); the IOC4's follow the same rule.
fn reg(n: u32) -> u32 {
    uart() + (n ^ 3)
}

#[cfg(not(feature = "pic"))]
fn uart() -> u32 {
    UART
}
#[cfg(feature = "pic")]
fn uart() -> u32 {
    ip53::uart()
}

impl Platform for Ip35 {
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
        self.ticks / (u64::from(count_hz()) / 1000)
    }
    fn ndisks(&self) -> usize {
        self.ndisks
    }
    fn disk(&mut self, i: usize) -> &mut dyn Disk {
        &mut self.disks[i]
    }
    fn ram_map(&mut self) -> RamMap {
        RamMap { ram_pages: self.ram_pages, extra_first: 0, extra_pages: 0 }
    }
    fn ram(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
        (u64::from(phys) + u64::from(len) <= u64::from(self.ram_bytes))
            .then(|| unsafe { core::slice::from_raw_parts_mut((0xa000_0000 | phys) as *mut u8, len as usize) })
    }
    #[cfg(feature = "pic")]
    fn rtc(&mut self) -> Option<Time> {
        None
    }
    #[cfg(not(feature = "pic"))]
    fn rtc(&mut self) -> Option<Time> {
        let t = m48t35::read_time_with(&mut m48t35::Lanes(&mut Bus, 3), u64::from(HEAD_F_PHYS + IOC3_WIN + 0x80000 + 0x7ff8), m48t35::Years::Base(1968))?;
        Some(Time { year: t.year, month: u16::from(t.month), day: u16::from(t.day), hour: u16::from(t.hour), minute: u16::from(t.minute), second: u16::from(t.second) })
    }
    fn exit(&mut self, why: Exit) -> ! {
        if matches!(why, Exit::Restart | Exit::Reboot) {
            irix::if_asked(self);
        }
        arcfw::p!("[arc] {:?}: halted\n", why);
        loop {}
    }
}

fn pr(s: &str) {
    arcfw::p!("{}", s);
}

/// CPU name from the processor id.
fn cpu_name() -> &'static str {
    bedrock::cpu::r10k_name(prid())
}

/// Primary cache keys. The R10000 family's primary caches are fixed by the architecture, 32 KiB
/// two-way with 64-byte instruction lines and 32-byte data lines (R10000 manual); QEMU's Config
/// register does not carry the size fields, so they are not decoded.
fn cache_keys() -> (u32, u32) {
    (cache_key(32 << 10, 64), cache_key(32 << 10, 32))
}

/// The platform block the HAL reads from the system node: a partial resource list with one
/// device-specific descriptor holding these words: layout version 4, board kind (3 Origin 300, 5 Fuel),
/// the head whose slots NT sees as PCI bus 0 and the head holding the IOC3 (PCI bus 1), the
/// Bedrock's crossbar widget, nasid, CPU slice count, the IOC3's pin and device, and the masks
/// of the two heads' slots holding a card, and last the HAL's three words: the environment page's physical address and size and
/// the KSEG1 address of the way back to IRIX (zero when this build has none).
#[cfg(not(feature = "pic"))]
fn platform_config(slots: u32, io_slots: u32) -> ([u8; 88], usize) {
    let (page, entry) = hal_words();
    let words: [u32; 20] = [0x0002_0001, 1, 0x0000_0005, 56, 0, 0, 4, BOARD_KIND, 14, 15, bedrock_widget(), 0, 1, IOC3_PIN, IOC3_DEV, slots, io_slots, page, ENV_BYTES, entry];
    let mut b = [0u8; 88];
    for (i, w) in words.iter().enumerate() {
        b[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    (b, 80)
}

/// The PIC machines' block (`pic::block`): version 5 for one PIC, version 6 with a Tezro's second one, version 7 with its PCI-to-PCI bridge, version 8 with the functions that answered, then the HAL's three words.
#[cfg(feature = "pic")]
fn platform_config(slots: u32, io_slots: u32) -> ([u8; 4 * (11 + pic::block::WORDS_4)], usize) {
    let (page, entry) = hal_words();
    let block = pic::block::Block {
        widget: pic::WIDGET,
        bedrock_widget: bedrock_widget() as u8,
        nasid: 0,
        cpu_slices: 1,
        ioc4_pin: ip53::IOC4_PIN as u8,
        ioc4_device: ioc4::DEVICE,
        present: [slots as u8, io_slots as u8],
        second: ip53::second(),
        behind: ip53::behind(),
        functions: ip53::functions(),
    };
    let (w, n) = block.words();
    let mut words = [0u32; 9 + pic::block::WORDS_4];
    words[..6].copy_from_slice(&[0x0002_0001, 1, 0x0000_0005, 4 * (n as u32 + 3), 0, 0]);
    words[6..6 + n].copy_from_slice(&w[..n]);
    words[6 + n..9 + n].copy_from_slice(&[page, ENV_BYTES, entry]);
    let mut b = [0u8; 4 * (11 + pic::block::WORDS_4)];
    for (i, w) in words[..9 + n].iter().enumerate() {
        b[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    (b, 4 * (9 + n))
}

const ENV_BYTES: u32 = 4096;

/// The environment page's physical address (it must sit in the permanent pages) and the way back to IRIX's entry.
fn hal_words() -> (u32, u32) {
    let phys = ENV_PAGE.m() as *mut EnvPage as u32 & 0x1fff_ffff;
    assert!(phys >> 12 >= PERMANENT_PAGES.0 && (phys + ENV_BYTES) >> 12 <= PERMANENT_PAGES.1, "the environment page is outside the permanent pages");
    (phys, irix::entry())
}

/// Platform block board kind: 3 Origin 300, 5 Fuel, 6 Origin 350.
const BOARD_KIND: u32 = if cfg!(feature = "pic") { 6 } else if cfg!(feature = "fuel") { 5 } else { 3 };

fn trim(id: &[u8]) -> &str {
    let s = core::str::from_utf8(id).unwrap_or("");
    s.trim_end_matches(|c: char| c == ' ' || c == '\0')
}

// ---- entered from the chain loader's boot block

/// The flash vectors are the stock PROM's big-endian code, so BEV is clear and each RAM vector jumps to `fw_exc`.
/// Behind the little-endian PROM they are only for the guarded probes: `restore_vectors` gives its own back.
#[cfg(feature = "chain")]
fn install_vectors() {
    unsafe extern "C" {
        fn fw_exc();
    }
    let target = fw_exc as *const () as usize as u32;
    // lui k0, hi; ori k0, k0, lo; jr k0; nop
    fw::borrow_vectors([0x3c1a_0000 | target >> 16, 0x375a_0000 | target & 0xffff, 0x0340_0008, 0]);
}

/// Behind the little-endian PROM its vectors go back before NT's loader runs, as they are when IRIX's kernel starts.
/// After the chain loader's reset nothing of the PROM runs, so the layer's stay.
#[cfg(feature = "chain")]
fn restore_vectors(prom_runs: bool) {
    if prom_runs {
        pr(if fw::return_vectors() { "vectors: the PROM's words back, BEV on\n" } else { "vectors: the PROM's did not come back\n" });
    }
}

/// The saved-data record the stub copied to RAM, read a byte at a time so either order's reader agrees.
#[cfg(feature = "chain")]
fn saved_record() -> Option<chainload::saved::Record<'static>> {
    let base = 0xa000_0000 | chainload::ip35::RECORD_PHYS;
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

/// The XBridge heads, the IO-8's IOC3 and the console.
#[cfg(not(feature = "pic"))]
fn setup_xbridge() {
    unsafe {
        map_io_pair(0, VA_HEAD_E, HEAD_E_PHYS, HEAD_F_PHYS);
        map_io_pair(1, VA_HUB, HUB_PHYS, 0);
        // the Fuel's VPro is widget 13
        read_bedrock_widget(if cfg!(feature = "vpro") { &[14, 15, 13] } else { &[14, 15] });
        #[cfg(feature = "vpro")]
        map_io_pair(3, VA_VPRO, VPRO_PHYS, 0);
        hand_off_bridge(VA_HEAD_E);
        hand_off_bridge(VA_HEAD_F);
        // both heads' direct maps aim at the Bedrock's crossbar widget; `boot` stops before any DMA if there is none
        if BEDROCK.m().1 {
            bridge32(VA_HEAD_E, 0x80, bedrock_widget() << 20);
            bridge32(VA_HEAD_F, 0x80, bedrock_widget() << 20);
        }
        // the IO-8's IOC3 on head F: BAR0, memory and bus master, a device window, chip control, 8N1
        bridge32(VA_HEAD_F, cfg(IOC3_DEV, 0x10), IOC3_BAR0);
        bridge32(VA_HEAD_F, cfg(IOC3_DEV, 0x04), 0x6);
        bridge32(VA_HEAD_F, 0x200 + 8 * 2, 0x1100);
        bridge32(VA_HEAD_F, IOC3_WIN + 0x28, 0x0007_ae5e);
        write_volatile(reg(3) as *mut u8, 0x03);
    }
}

/// The disks a front-end found, each as (card, target, type, id, last block, block size).
type Probed0 = [(usize, u32, u8, [u8; 28], u32, u32); 8];
/// The disks, how many, and the occupied-slot masks of the option head and the IOC3 head.
type Probed = (Probed0, usize, u32, u32);

/// Starts the ISP12160 whose registers are at `win` and lists the disks on both its buses (its card numbers are the bus numbers).
#[cfg(feature = "isp12160")]
fn start_onboard(win: u32, found: &mut Probed0, nfound: &mut usize) -> bool {
    let mem: &'static mut Mem = unsafe { &mut *(ONBOARD_MEM.m() as *mut Mem) };
    let w = Win { regs: win, ticks_us: count_hz() / 1_000_000, count };
    let Some(chip) = Chip::start(w, mem) else { return false };
    let chip = ONBOARD.m().write(chip);
    *ONBOARD_UP.m() = true;
    for bus in 0..2u8 {
        for target in 0..8u8 {
            let Some((typ, id)) = chip.inquiry(bus, target) else { continue };
            if (typ == 0 || typ == 5) && *nfound < found.len() {
                let cap = chip.capacity(bus, target).unwrap_or((0, 512));
                found[*nfound] = (usize::from(bus), u32::from(target), typ, id, cap.0, cap.1);
                *nfound += 1;
            }
        }
    }
    true
}

/// The stage's view of what was found.
fn publish_disks(plat: &mut Ip35, found: &Probed0, nfound: usize) {
    for (i, f) in found[..nfound].iter().enumerate() {
        let (card, target, _, id, last, bs) = *f;
        // the onboard chip's buses are the first numbers; option cards (ISPS) follow them on a Fuel
        #[cfg(feature = "isp12160")]
        let onboard = *ONBOARD_UP.m() && card < stage_nodes::ONBOARD_BUSES;
        #[cfg(not(feature = "isp12160"))]
        let onboard = false;
        plat.disks[i] = if onboard {
            #[cfg(feature = "isp12160")]
            {
                Dev::Q(QDisk { chip: ONBOARD.m().as_mut_ptr(), bus: card as u8, target: target as u8, ss: bs, sectors: u64::from(last) + 1 })
            }
            #[cfg(not(feature = "isp12160"))]
            unreachable!()
        } else {
            Dev::Isp(IspDisk {
                isp: ISPS.m()[card - stage_nodes::option_card_number(cfg!(feature = "fuel"), 0)].as_mut().expect("a started card") as *mut Isp,
                target,
                ss: bs,
                sectors: u64::from(last) + 1,
            })
        };
        arcfw::p!("scsi({}) target {}: {} {} MiB, {}-byte blocks\n", card, target, trim(&id), (u64::from(last) + 1) * u64::from(bs) >> 20, bs);
    }
    plat.ndisks = nfound;
}


/// The slots of both heads, the cards and the disks behind them.
#[cfg(not(feature = "pic"))]
fn probe_xbridge(plat: &mut Ip35) -> Probed {
    let io_slots = probe_slots(VA_HEAD_F);
    for (d, s) in io_slots.iter().enumerate() {
        if s.present {
            arcfw::p!("head F slot {}: {:04x}:{:04x} class {:06x}\n", d, s.vendor, s.device, s.class);
        }
    }
    // the IO-8's OpenHCI controller: BAR0 in a megabyte of its own, memory decode and bus mastering,
    // as a PROM leaves a device its own drivers use; `usbohci.sys` takes it from there
    for (d, s) in io_slots.iter().enumerate() {
        if s.present && s.class == CLASS_OHCI {
            plat.ohci = true;
            unsafe {
                bridge32(VA_HEAD_F, cfg(d as u32, 0x10), OHCI_BAR);
                bridge32(VA_HEAD_F, cfg(d as u32, 0x04), 0x6);
                // INTA reaches the Bridge input of its own device number, and the HAL reads the line byte back as that input plus one
                let line = read_volatile((VA_HEAD_F + cfg(d as u32, 0x3c)) as *const u32);
                if line >> 8 & 0xff == 1 {
                    bridge32(VA_HEAD_F, cfg(d as u32, 0x3c), line & !0xff | d as u32 + 1);
                }
                if s.vendor == LUCENT_VENDOR && matches!(s.device, 0x5801 | 0x5802) {
                    let t = read_volatile((VA_HEAD_F + BUS_TIMEOUT) as *const u32);
                    bridge32(VA_HEAD_F, BUS_TIMEOUT, t & !RETRY_HOLD_MASK | RETRY_HOLD);
                }
            }
        }
    }
    let slots = probe_slots(VA_HEAD_E);
    let mut io_mask = 0u32;
    for (d, s) in io_slots.iter().enumerate() {
        if s.present {
            io_mask |= 1 << d;
        }
    }
    let mut mask = 0u32;
    for (d, s) in slots.iter().enumerate() {
        if s.present {
            mask |= 1 << d;
            arcfw::p!("head E slot {}: {:04x}:{:04x} class {:06x}\n", d, s.vendor, s.device, s.class);
        }
    }

    // a display card gets memory and I/O decode and free PCI memory for its BARs, as a PROM does for the console display
    for (d, s) in slots.iter().enumerate() {
        if s.present && s.class >> 16 == 3 {
            plat.vga = Some((s.vendor, s.device));
            unsafe {
                bridge32(VA_HEAD_E, cfg(d as u32, 0x10), 0x0c00_0000);
                bridge32(VA_HEAD_E, cfg(d as u32, 0x18), 0x0c40_0000);
                bridge32(VA_HEAD_E, cfg(d as u32, 0x04), 0x7);
            }
        }
    }

    // an IOC3 card (a Cad Duo's keyboard, mouse and Ethernet): BAR0 and the slot's device window at a PCI megabyte of its own
    let mut ioc3_cards = 0u32;
    for (d, s) in slots.iter().enumerate() {
        if !(s.present && s.vendor == 0x10a9 && s.device == 0x0003) {
            continue;
        }
        let pci = IOC3_CARD_PCI + 0x10_0000 * ioc3_cards;
        unsafe {
            bridge32(VA_HEAD_E, cfg(d as u32, 0x10), pci);
            bridge32(VA_HEAD_E, cfg(d as u32, 0x04), 0x6);
            bridge32(VA_HEAD_E, 0x200 + 8 * d as u32, 0x1000 | (pci >> 20));
        }
        arcfw::p!("IOC3 card in slot {} at PCI {:#x}\n", d, pci);
        ioc3_cards += 1;
        plat.cad_duo = true;
    }

    let mut found: Probed0 = [(0, 0, 0, [0; 28], 0, 0); 8];
    let mut nfound = 0;
    // the Fuel's own disk: the ISP12160 on head F, both buses, its card numbers the bus numbers, and first so an option card's disks list after them
    #[cfg(feature = "fuel")]
    for (d, s) in io_slots.iter().enumerate() {
        if !(s.present && s.vendor == 0x1077 && s.device == 0x1216) {
            continue;
        }
        unsafe {
            bridge32(VA_HEAD_F, cfg(d as u32, 0x14), ISP12160_PCI);
            bridge32(VA_HEAD_F, cfg(d as u32, 0x04), 0x6);
            bridge32(VA_HEAD_F, 0x200 + 8 * d as u32, 0x1000 | (ISP12160_PCI >> 20));
        }
        let win = VA_HEAD_F + if d < 2 { 0x20_0000 + 0x20_0000 * d as u32 } else { 0x60_0000 + 0x10_0000 * (d as u32 - 2) };
        if !start_onboard(win, &mut found, &mut nfound) {
            arcfw::p!("ISP12160 in head F slot {} did not answer\n", d);
        }
    }

    // the ISP1040s: BAR1 and the device window at a PCI megabyte of their own, then the targets behind them
    let mut cards = 0;
    for (d, s) in slots.iter().enumerate() {
        if !(s.present && s.vendor == 0x1077 && s.device == 0x1020) || cards == 2 {
            continue;
        }
        let pci = 0x1020_0000 + 0x20_0000 * cards as u32;
        unsafe {
            bridge32(VA_HEAD_E, cfg(d as u32, 0x14), pci);
            bridge32(VA_HEAD_E, cfg(d as u32, 0x04), 0x6);
            bridge32(VA_HEAD_E, 0x200 + 8 * d as u32, 0x1000 | (pci >> 20));
        }
        let win = VA_HEAD_E + if d < 2 { 0x20_0000 + 0x20_0000 * d as u32 } else { 0x60_0000 + 0x10_0000 * (d as u32 - 2) };
        let rings: &'static mut Rings = unsafe { &mut *(&mut RINGS.m()[cards] as *mut Rings) };
        match Isp::start(win, rings, count) {
            Some(isp) => {
                let number = stage_nodes::option_card_number(cfg!(feature = "fuel"), cards);
                ISPS.m()[cards] = Some(isp);
                let isp = ISPS.m()[cards].as_mut().expect("just started");
                for target in 0..8u32 {
                    if let Some((typ, id)) = isp.inquiry(target) {
                        if (typ == 0 || typ == 5) && nfound < found.len() {
                            let cap = isp.capacity(target).unwrap_or((0, 512));
                            found[nfound] = (number, target, typ, id, cap.0, cap.1);
                            nfound += 1;
                        }
                    }
                }
            }
            None => arcfw::p!("ISP1040 in slot {} did not answer\n", d),
        }
        cards += 1;
    }

    publish_disks(plat, &found, nfound);
    (found, nfound, mask, io_mask)
}

fn boot() -> ! {
    let plat = PLAT.m();
    plat.ram_bytes = RAM_BYTES;
    plat.ram_pages = RAM_BYTES >> 12;
    #[cfg(feature = "chain")]
    install_vectors();
    #[cfg(not(feature = "pic"))]
    setup_xbridge();
    #[cfg(feature = "pic")]
    ip53::setup();
    plat.last = count();
    // a node reset keeps RAM: what a run before this one left in the page is not this boot's environment
    let page = unsafe { core::slice::from_raw_parts_mut(ENV_PAGE.m() as *mut EnvPage as *mut u8, ENV_BYTES as usize) };
    page.fill(0);
    *STORE.m() = Some(NvAndPage { nv: Ip27Nvram { m: Nvram }, page: NvBlock { page } });
    fw::set_hooks(DevServices::for_platform(PLAT.m()), store());
    pr("\ndevarc: bring-up and diagnostics firmware\n");

    // the PROM's low memory, (first page, end page), when the hand-over says the PROM still runs
    #[cfg(feature = "chain")]
    let mut prom_pages = None;
    // banks past a gap in the node's RAM, `(first page, pages)`: the memory list has room for three
    let mut banks_past_gap = [(0u32, 0u32); 3];
    #[cfg(feature = "chain")]
    if let Some(r) = saved_record() {
        arcfw::p!("entered from the boot block: record for IP{}, layer {} bytes\n", r.board, r.header.layer_len);
        prom_pages = chainload::ip27::prom_pages(&r);
        let saved = r.ram_from_zero(|k| k == chainload::ip35::MEMORY_FREE_KIND);
        let further = r.ram_past_gap(|k| k == chainload::ip35::MEMORY_FREE_KIND);
        describe_ram(plat, &mut banks_past_gap, saved, further, "the PROM's memory configuration");
    }
    // at the reset vector no PROM has sized the node, so the stage does
    #[cfg(not(feature = "chain"))]
    {
        let word = size_banks();
        let saved = chainload::ip35::ram_from_zero(word);
        let further = chainload::ip35::banks(word).filter(|&(first, _)| u64::from(first) > saved >> 12);
        describe_ram(plat, &mut banks_past_gap, saved, further, "the banks sized");
    }
    // after the chain loader's reset nothing of the PROM runs, so its old directory must not send the HAL to its launch loop
    #[cfg(feature = "chain")]
    if prom_pages.is_none() {
        unsafe { write_volatile(0xa000_2000 as *mut u32, 0) };
    }
    // an IP53 board is named by what its controller says it is in; the other boards have one name
    #[cfg(feature = "pic")]
    let board = {
        unsafe { map_special_page(L1_TLB, VA_L1, L1_PHYS) };
        bedrock::l1::Ip53Board(bedrock::l1::brick_type(&mut StageL1))
    };
    #[cfg(not(feature = "pic"))]
    let board = NAME;
    let ram_pages = plat.ram_pages + banks_past_gap.iter().map(|b| b.1).sum::<u32>();
    arcfw::p!("board {}, CPU {}, RAM {} MiB\n", board, cpu_name(), ram_pages >> 8);
    require_bedrock_widget();
    calibrate_count();
    #[cfg(not(feature = "pic"))]
    arcfw::p!("Bedrock at widget {:#x} (read from its widget control register)\n", bedrock_widget());
    #[cfg(feature = "pic")]
    ip53::report();

    #[cfg(not(feature = "pic"))]
    let (found, nfound, mask, io_mask) = probe_xbridge(plat);
    #[cfg(feature = "pic")]
    let (found, nfound, mask, io_mask) = ip53::probe(plat);

    // the display node the HAL draws its console from, when a started board is there
    #[cfg(feature = "vpro")]
    // the board's text-mode frame stays under 256 MiB and is kept in the layout below: at 0x1f800000 kona's read of it bus-errored
    #[cfg(feature = "vpro")]
    let mut frames = shadow_refresh::Reserve::new(plat.ram_bytes.min(RAM_BYTES));
    #[cfg(feature = "vpro")]
    let display = start_vpro().map(|c| (odsy::display::IDENTIFIER, display_words(&c.with_shadow(frames.take(crate::shadow::GEOMETRY)))));
    #[cfg(not(feature = "vpro"))]
    let display: Option<(&str, ([u32; DISPLAY_WORDS], usize))> = None;
    // an InfiniteReality4 pipe is attached whenever fitted; it is the display only in a `kona-display` build
    #[cfg(all(feature = "pic", feature = "kona-display"))]
    let pipe = ip53::attach_ir4();
    #[cfg(all(feature = "pic", not(feature = "kona-display")))]
    ip53::attach_ir4();

    let st = fw::stage();
    st.layout = Layout { ram_pages: plat.ram_pages, ram_cap_pages: plat.ram_pages, fixed: FIXED.0, nfixed: FIXED.1, extra: banks_past_gap[0] };
    st.more_ram = [banks_past_gap[1], banks_past_gap[2]];
    #[cfg(feature = "chain")]
    {
        let (lo, hi) = sn_low_pages(prom_pages);
        if !st.layout.keep((lo, hi, FIRMWARE_PERMANENT)) {
            arcfw::p!("low memory, pages {:#x} to {:#x}, overlaps the layer's; NT may reuse it\n", lo, hi);
        }
    }
    // the pipe's text-mode frame, under 256 MiB like the others
    #[cfg(all(feature = "pic", feature = "kona-display"))]
    let display = display.or_else(|| {
        let mut frames = shadow_refresh::Reserve::new(plat.ram_bytes.min(RAM_BYTES));
        let w = pipe?.with_shadow(crate::shadow::place(&mut st.layout, &mut frames)).words_shadow();
        let mut words = [0u32; DISPLAY_WORDS];
        words[..w.len()].copy_from_slice(&w);
        Some((kona::display::IDENTIFIER, (words, w.len())))
    });
    #[cfg(feature = "vpro")]
    if !crate::shadow::keep_all(&mut st.layout, &frames) {
        pr("a text-mode frame does not fit the memory list\n");
        loop {}
    }
    build_tree(st, &found[..nfound], mask, io_mask, plat.ram_following, plat.cad_duo, plat.vga, plat.ohci, display);

    // the PROM's rows come from the base I/O NVRAM; the page holds the rest, and is where NT's HAL reads them back
    let (ci, co) = ("multi(0)key(0)keyboard(0)console(0)", "multi(0)video(0)monitor(0)console(0)");
    store().load(&mut st.env);
    // the page is empty at every start, so TimeZone here came from the PROM's table
    if st.env.get(b"TimeZone").is_some() {
        pr("boot variables read from the PROM's environment\n");
    }
    irix::load_log(&mut st.env);
    // the Origin 300's IO-8 one-wire part is unknown, so its address comes from the L1's board record only
    #[cfg(not(feature = "pic"))]
    publish_station_address(&mut st.env);
    fw::install(cpu_count() as usize, 0xbfc0_0380, 0xbfc0_0200);
    if st.derive_boot(fw::plat(), store()) {
        pr("boot variables derived from the NT layout on disk\n");
    } else if fw::start_setup(store(), ci, co) {
        pr("no NT system on disk: running Setup from the CD\n");
    }
    st.runtime_defaults(ci, co);
    if !store().save(&st.env, b"", b"") {
        pr("the environment does not fit its page\n");
    }
    arcfw::p!("SPB at 0x1000, vector 35 entries at 0x1800, restart block {:#x}\n", fw::stage_restart());
    fw::dump();

    let auto = st.env.get(b"AutoLoad").is_some_and(|v| v.first().is_some_and(|c| c.eq_ignore_ascii_case(&b'y')));
    let Some(path) = st.env.get(b"OSLOADER").filter(|p| p.contains(&b'(')) else {
        pr("nothing to boot\n");
        irix::menu()
    };
    if !auto {
        pr("AutoLoad is off: halted\n");
        irix::menu()
    }
    arcfw::p!("executing {}\n", core::str::from_utf8(path).unwrap_or("?"));
    #[cfg(feature = "chain")]
    restore_vectors(prom_pages.is_some());
    let r = fw::boot(path);
    arcfw::p!("[arc] Execute returned {}; halted\n", r);
    irix::menu()
}

/// The configuration tree, from what probing found. Without a `PCI` node NT's scsiport never asks a
/// PCI miniport for its adapter.
fn build_tree(st: &mut arcfw::stage::Stage, found: &[(usize, u32, u8, [u8; 28], u32, u32)], slot_mask: u32, io_mask: u32, following: (u32, u32), cad_duo: bool, vga: Option<(u16, u16)>, ohci: bool, display: Option<(&str, ([u32; DISPLAY_WORDS], usize))>) {
    let t = &mut st.tree;
    t.assert_empty();
    let (mut cfg, mut cfg_len) = platform_config(slot_mask, io_mask);
    // two more words for the HAL: where the described RAM ends and the pages after it
    if following.1 != 0 {
        for w in [following.0, following.1] {
            cfg[cfg_len..cfg_len + 4].copy_from_slice(&w.to_le_bytes());
            cfg_len += 4;
        }
        cfg[12..16].copy_from_slice(&(cfg_len as u32 - 24).to_le_bytes());
    }
    let cfg = &cfg[..cfg_len];
    let (ic, dc) = cache_keys();
    let (name, fpu) = match cpu_name() {
        "R12000" => ("MIPS-R12000", "MIPS-R12000FPC"),
        "R14000" => ("MIPS-R14000", "MIPS-R14000FPC"),
        "R16000" => ("MIPS-R16000", "MIPS-R16000FPC"),
        _ => ("MIPS-R10000", "MIPS-R10000FPC"),
    };
    let cpus = cpu_count();
    let sys = t.add_system("SGI-IP35", cpus, cfg).expect("tree");
    t.add_cpus(sys, cpus, name, fpu, ic, dc).expect("tree");
    // No node carries the stage's own virtual console address: stock serial.sys maps it as a physical one and takes a data bus error
    // (STOP 0x2E). The UART nodes below are at bus addresses the HAL translates.
    let chip = if cfg!(feature = "pic") { "IOC4" } else { "IOC3" };
    let io_chip = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, chip, &[]).expect("tree");
    // an XIO board is no PCI device: its controller goes under the multifunction adapter, as the Octane stage's does
    if let Some((id, (words, n))) = display {
        let mut disp = [0u8; 128];
        let d = resource_list(&mut disp, &[], &words[..n]);
        t.add_display(Some(io_chip), id, &disp[..d]).expect("tree");
    }
    // videoprt asks a PCI display miniport only for buses with a PCI node, keyed by bus number
    #[cfg(feature = "pic")]
    let pci_buses = ip53::pci_buses(slot_mask, io_mask);
    // the IOC3 head is bus 1 for NT: its serial ports are listed under it
    #[cfg(not(feature = "pic"))]
    let pci_buses = 0b11u8;
    for bus in (0..8).filter(|b| pci_buses >> b & 1 != 0) {
        let _pci = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, bus, "PCI", &[]).expect("tree");
        // The IOC4's UART 1, the port `ioc4ser` takes, with its interrupt. UART 0 is the stage's console and has no node.
        #[cfg(feature = "pic")]
        if bus == 0 {
            let mut res = [0u8; 40];
            let n = ip53::uart_node(&mut res);
            t.add(Some(_pci), CONTROLLER, SERIAL_CONTROLLER, INPUT | OUTPUT, 0, "IOC4-UART", &res[..n]).expect("tree");
        }
        // The IO-8's IOC3 ports at BAR0 + offset on PCI bus 1, with the card's interrupt: `ioc3ser` takes port B, port A is the HAL's
        // console. Unknown: the UART's clock, so none is listed.
        #[cfg(not(feature = "pic"))]
        if bus == 1 {
            for (key, (offset, console)) in [(stage_nodes::PORT_A, true), (stage_nodes::PORT_B, false)].into_iter().enumerate() {
                let mut res = [0u8; stage_nodes::NODE_BYTES];
                let n = stage_nodes::ioc3_uart_list(IOC3_BAR0, offset, IOC3_PIN + 1, &mut res);
                let flags = INPUT | OUTPUT | if console { CONSOLE_IN | CONSOLE_OUT } else { 0 };
                t.add(Some(_pci), CONTROLLER, SERIAL_CONTROLLER, flags, key as u32, "IOC3-UART", &res[..n]).expect("tree");
            }
        }
    }
    if let Some((ctl, kb_id, mouse_id)) = ONBOARD_PS2 {
        // The board's own PS/2 chip, under its multifunction adapter; same identifiers rule as the Cad Duo's below.
        let kb = t.add(Some(io_chip), CONTROLLER, KEYBOARD_CONTROLLER, INPUT, 0, ctl, &[]).expect("tree");
        t.add(Some(kb), PERIPHERAL, KEYBOARD_PERIPHERAL, INPUT, 0, kb_id, &[]).expect("tree");
        let mouse = t.add(Some(io_chip), CONTROLLER, POINTER_CONTROLLER, INPUT, 0, ctl, &[]).expect("tree");
        t.add(Some(mouse), PERIPHERAL, POINTER_PERIPHERAL, INPUT, 0, mouse_id, &[]).expect("tree");
    }
    if ohci && !cad_duo && (!cfg!(feature = "pic") || cfg!(feature = "usb-input")) {
        // The IO-8 has no PS/2 ports, and an Onyx 350 or Origin 350 built with `usb-input` takes its keyboard from the USB card: the keyboard and
        // pointer are on the OpenHCI controller, which Setup's text mode maps to usbohci.sys by these identifiers (the `[[driver]]` tables of
        // ip35/setup-origin300-usb, ip35/setup-onyx350-usb and ip35/setup-origin350-usb).
        let kb = t.add(Some(io_chip), CONTROLLER, KEYBOARD_CONTROLLER, INPUT, 0, "USB-OHCI", &[]).expect("tree");
        t.add(Some(kb), PERIPHERAL, KEYBOARD_PERIPHERAL, INPUT, 0, "SGI-USB-KEYB", &[]).expect("tree");
        let mouse = t.add(Some(io_chip), CONTROLLER, POINTER_CONTROLLER, INPUT, 0, "USB-OHCI", &[]).expect("tree");
        t.add(Some(mouse), PERIPHERAL, POINTER_PERIPHERAL, INPUT, 0, "SGI-USBM", &[]).expect("tree");
    }
    if cad_duo {
        // Our identifiers, mapped by the [[driver]] table of ip35/setup*: Setup stops at a NULL string copying files for an unmapped keyboard or pointer.
        let cad = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 1, "IOC3", &[]).expect("tree");
        let kb = t.add(Some(cad), CONTROLLER, KEYBOARD_CONTROLLER, INPUT, 0, "IOC3-PS2", &[]).expect("tree");
        t.add(Some(kb), PERIPHERAL, KEYBOARD_PERIPHERAL, INPUT, 0, "SGI-IOC3-KEYB", &[]).expect("tree");
        let mouse = t.add(Some(cad), CONTROLLER, POINTER_CONTROLLER, INPUT, 0, "IOC3-PS2", &[]).expect("tree");
        t.add(Some(mouse), PERIPHERAL, POINTER_PERIPHERAL, INPUT, 0, "SGI-IOC3M", &[]).expect("tree");
    }
    if vga.is_some() {
        // The entry that loads the CD's vga.sys: its cirrus.sys keeps no mode for the CL-GD5446, and Setup stops at a menu for an unknown display.
        let mut data = [0u8; 48];
        let n = resource_list(&mut data, &[], &[1, 800, 600, 16]);
        let bus = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "IP35-Internal Bus", &[]).expect("tree");
        t.add(Some(bus), CONTROLLER, DISPLAY_CONTROLLER, OUTPUT, 0, stage_nodes::DISPLAY_NAME, &data[..n]).expect("tree");
    }
    let mut card_node = [usize::MAX; 4];
    for (i, f) in found.iter().enumerate() {
        let (card, target, typ, id, _, _) = *f;
        if card_node[card] == usize::MAX {
            card_node[card] = t.add(Some(sys), ADAPTER, SCSI_ADAPTER, 0, card as u32, if cfg!(feature = "pic") { "QL12160" } else { stage_nodes::scsi_name(cfg!(feature = "fuel"), card) }, &[]).expect("tree");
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
}
