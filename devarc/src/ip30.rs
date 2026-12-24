//! Octane and Octane2 (IP30 software platform) on QEMU's `octane` and `octane2`, started little-endian
//! at the reset vector by `x-cpu-byte-order`. Every device sits inside KSEG1: HEART's registers at
//! physical `0x0ff00000`, the onboard Bridge (widget 15) at `0x1f000000`, so there is no TLB work. RAM
//! answers at physical 0 only once the stage has written HEART's bank descriptor with the wrapped
//! base (`x-heart-bank-wrap`, not hardware). Disks are found by probing the Bridge's slots and the
//! SCSI targets behind each ISP1040.
use core::arch::{asm, global_asm};
use core::ptr::{read_volatile, write_volatile};

use arcfw::devsvc::{DevServices, RamMap};
use arcfw::disk::Disk;
use arcfw::env_ip30::{Bytes, Ip30Env};
use arcfw::fw::{self, Global};
use arcfw::memdesc::*;
use arcfw::stage::{Exit, Layout, Platform, Time};
use arcfw::tree::*;

use crate::isp::{Isp, IspDisk, Rings};

const NAME: &str = "Octane (IP30)";

// The identifiers of the stock 6.5.30 PROM's configuration tree (chips `platforms/ip30/prom-arcs-tree.md`, established from the image), as far
// as NT's tree has a place for them. The PROM's class and type numbers are SGI's own enumeration, not NT's, so only the strings carry over.
const ID_ROOT: &str = "SGI-IP30";
const ID_HEART: &str = "heart";
const ID_IOC3: &str = "ioc3";
const ID_SERIAL: &str = "IP30 tty";
const ID_KEYBOARD: &str = "pckbd";
const ID_POINTER: &str = "pcms";
/// The onboard Bridge's widget is named by the "Name:" field of the Bridge's one-wire part; the system board's is IP30 (inferred: the PROM's
/// power-on test compares it with `Name:IP30`). An expansion's Bridge reports a name nobody has captured, so its node has no identifier.
const ID_ONBOARD_WIDGET: &str = "IP30";
/// What NT's setup finds in the PROM's names, and the PROM leaves unnamed: the keyboard and pointer peripherals carry no identifier on a real
/// Octane, and text-mode Setup stops at a NULL one. These are ours, and `ioc3kbd` is mapped to them. Kept as they are: the CD's Map sections require them.
const ID_KEYBOARD_PERIPHERAL: &str = "SGI-IOC3-KEYB";
const ID_POINTER_PERIPHERAL: &str = "SGI-IOC3M";
/// The PROM's SCSI adapter is `QLISP1040`, which the CD's `[Map.SCSI]` (`*QL10WNT`) does not match, so the stage keeps the name that selects the
/// stock ql10wnt.sys: kept as it is, the CD's Map section requires it.
const ID_SCSI: &str = "QL10WNT";
/// CP0 Count runs at half the processor clock: 97.5 MHz on the Octane's 195 MHz R10000, 180 MHz on the
/// Octane2's 360 MHz R12000. The HAL measures the rate against HEART's counter.
const COUNT_HZ: u32 = 97_500_000;
const COUNT_HZ_R12000: u32 = 180_000_000;
/// HEART's registers sit at physical 0x0ff00000 and answer above RAM that wrapped under them, so
/// NT is given the RAM below them.
const RAM_LIMIT: u32 = 0x0ff0_0000;
/// Firmware pages: exception block, SPB, the restart blocks (kept for the HAL), then code, data and stack.
const FIRMWARE_END_PAGE: u32 = 0x60;
const PERMANENT_PAGES: (u32, u32) = (2, 4);

/// The onboard Bridge (widget 15) small window, and the HEART processor-interface block.
const BRIDGE_PHYS: u32 = 0x1f00_0000;
const VA_BRIDGE: u32 = 0xa000_0000 | BRIDGE_PHYS;
const HEART_BANKS: u32 = 0xaff0_0020;
/// HEART's processor ID register, which reads the number of the processor making the read, and its status word.
const HEART_PRID: u32 = 0xaff5_0000;
const HEART_STATUS: u32 = 0xaff0_0080;
/// The IOC3 is device 2 of the onboard Bridge, reached through window 2.
const IOC3_DEV: u32 = 2;
const IOC3_WIN: u32 = 0x60_0000;
/// The IOC3's BAR0 as a PCI address, and its UART blocks as offsets from it (crates/ioc3: port A is the console, B is the one
/// `ioc3ser` takes). The tree's serial nodes carry BAR-relative addresses, which is what that driver compares and claims.
const IOC3_BAR: u32 = 0x1000_0000;
const UART_A_OFF: u32 = 0x2_0178;
const UART_B_OFF: u32 = 0x2_0170;
const UART_LEN: u32 = 8;
const UART: u32 = VA_BRIDGE + IOC3_WIN + UART_A_OFF; // byte registers, stride 1
/// Where the stage puts a PCI display card's frame buffer BAR (16 MiB on QEMU's VGA card) and its register BAR, clear of each other.
const VGA_BAR0: u32 = 0x0c00_0000;
const VGA_BAR2: u32 = 0x0d00_0000;
/// HEART's Crossbow widget, which the Bridge's direct map and interrupt packets name.
const HEART_WIDGET: u32 = 8;
/// Bridge pin of the IOC3's SuperIO interrupt (Linux and OpenBSD, and the model's wiring).
const IOC3_PIN: u32 = 4;
/// The Bridge direct map offset, in 2 GiB units, that reaches a wrapped bank: the model's packet
/// side keeps the unwrapped address, 2^34 plus the physical one.
const DIRECT_OFFSET_WRAPPED: u32 = 8;

// ---- reset, exceptions and the probe guard

// Status.BEV set, ERL clear, CU1 on for the loaders' FPU probe; exceptions land in flash. The
// stack sits at the top of the firmware's RAM, which .bss leaves free below it.
#[cfg(not(feature = "chain"))]
const STATUS_HI: u32 = 0x2040;
// Chained behind the PROM, BEV is clear: exceptions land in RAM vectors the stage installs, not in the PROM's flash.
#[cfg(feature = "chain")]
const STATUS_HI: u32 = 0x2000;
const CHAIN: u32 = cfg!(feature = "chain") as u32;

global_asm!(
    ".set noreorder",
    ".section .text.reset,\"ax\"",
    ".globl _start",
    "_start:",
    // Chained, the PROM's reset path has run: banks wrapped, the other processor parked, the console up. It enters with a stack in RAM
    // not yet this stage's, so the stage takes its own and clears its data.
    ".if {chain}",
    "  .set mips3",
    "  lui $8, {status}",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  lui $29, 0xa006",
    "  lui $9, %hi(__bss_start)",
    "  addiu $9, $9, %lo(__bss_start)",
    "  lui $10, %hi(__bss_end)",
    "  addiu $10, $10, %lo(__bss_end)",
    "5: sltu $11, $9, $10",
    "  beqz $11, 6f",
    "  nop",
    "  sw $zero, 0($9)",
    "  b 5b",
    "  addiu $9, $9, 4",
    "6: j fw_main",
    "  nop",
    ".else",
    "  mtc0 $zero, $13",
    "  lui $8, {status}",
    "  mtc0 $8, $12",
    // Config.K0 = 5, coherent, on every processor: NT copies it into its PTEs, and QEMU resets with 3 (noncoherent).
    "  mfc0 $9, $16",
    "  ori $9, $9, 7",
    "  xori $9, $9, 2",
    "  mtc0 $9, $16",
    // A processor whose HEART processor ID is not 0 parks instead of running the stage: the ID register reads as a
    // big-endian doubleword, so a little-endian `ld` gets the number in the top byte. 64-bit loads need Status.KX.
    // The banks below are written once, so this comes first. $24 becomes the restart block this processor takes.
    "  .set mips3",
    "  ori $9, $8, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  lui $10, {prid_hi}",
    "  ld $12, 0($10)",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  dsrl32 $24, $12, 24",
    "  bnez $24, secondary",
    "  nop",
    "boot_processor:",
    // RAM answers at physical 0 only after HEART's four bank descriptors (32-bit words at 0x20)
    // carry the wrapped base: each valid one gets 0x1f0 added to its base, 9 bits in 32 MiB units.
    // A little-endian processor reads and writes these big-endian words byte-reversed. No RAM is
    // touched before this, so it uses no stack.
    "  lui $9, {banks_hi}",
    "  ori $9, $9, {banks_lo}",
    "  li $10, 4",
    "1: lw $11, 0($9)",
    "  srl $12, $11, 24",
    "  srl $13, $11, 8",
    "  andi $13, $13, 0xff00",
    "  or $12, $12, $13",
    "  sll $13, $11, 8",
    "  lui $14, 0xff",
    "  and $13, $13, $14",
    "  or $12, $12, $13",
    "  sll $13, $11, 24",
    "  or $12, $12, $13",
    "  bgez $12, 2f",
    "  nop",
    "  andi $13, $12, 0x1ff",
    "  addiu $13, $13, 0x1f0",
    "  andi $13, $13, 0x1ff",
    "  srl $12, $12, 9",
    "  sll $12, $12, 9",
    "  or $12, $12, $13",
    "  srl $11, $12, 24",
    "  srl $13, $12, 8",
    "  andi $13, $13, 0xff00",
    "  or $11, $11, $13",
    "  sll $13, $12, 8",
    "  and $13, $13, $14",
    "  or $11, $11, $13",
    "  sll $13, $12, 24",
    "  or $11, $11, $13",
    "  sw $11, 0($9)",
    "  sync",
    "2: addiu $10, $10, -1",
    "  bnez $10, 1b",
    "  addiu $9, $9, 4",
    "  lui $29, 0xa006",
    "  lui $9, %hi(__bss_start)",
    "  addiu $9, $9, %lo(__bss_start)",
    "  lui $10, %hi(__bss_end)",
    "  addiu $10, $10, %lo(__bss_end)",
    "3: sltu $11, $9, $10",
    "  beqz $11, 4f",
    "  nop",
    "  sw $zero, 0($9)",
    "  b 3b",
    "  addiu $9, $9, 4",
    "4: j fw_main",
    "  nop",
    // Wait for the SPB's restart blocks, take the one of this processor's number ($24), mark it ready and wait for the
    // HAL to set ProcessorStart (bit 8 of BootStatus). It then loads a0 and the entry address from the save area and
    // jumps there with interrupts off, in kernel mode with the FPU on. The blocks are contiguous (`arcfw::restart::Blocks`)
    // and the link in the block before this one's (offset 12 less 64) is set once this one is built. A restart leaves the
    // SPB and the links stale until .bss is cleared and the blocks rebuilt, which loses a READY set meanwhile, so the whole
    // check repeats until START, and READY is set only while START is clear (a store over START would lose the HAL's).
    "secondary:",
    "  lui $9, 0xa000",
    "  lw $10, 0x1000($9)",
    "  lui $11, 0x5343",
    "  ori $11, $11, 0x5241",
    "  bne $10, $11, secondary",
    "  lw $10, 0x100c($9)",
    "  beqz $10, secondary",
    "  sll $11, $24, 6",
    "  addu $10, $10, $11",
    "  lw $10, -52($10)",
    "  beqz $10, secondary",
    "  nop",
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
    ".endif",
    ".if {chain}",
    ".text",
    ".globl fw_exc",
    "fw_exc:",
    ".else",
    ".section .text.exc200,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".section .text.exc280,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".section .text.exc300,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    // The general exception vector recovers from one guarded load: a bus error at `probe_lw` resumes
    // at `probe_fail`, as the PROM and the kernels treat a fault on an empty slot as "absent".
    ".section .text.exc380,\"ax\"",
    ".endif",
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
    "  lui $29, 0xa005",
    ".text",
    // heart_status() -> u64: HEART's status word through a 64-bit load, which needs Status.KX. It reads byte-reversed.
    ".globl heart_status",
    "heart_status:",
    "  lui $8, {status}",
    "  ori $9, $8, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  lui $10, {status_hi}",
    "  ld $2, {status_lo}($10)",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $31",
    "  dsrl32 $3, $2, 0",
    // heart_ld(addr) -> u64 and heart_sd(addr, value): one doubleword through KSEG1, which needs Status.KX as heart_status does.
    ".globl heart_ld",
    "heart_ld:",
    "  lui $8, {status}",
    "  ori $9, $8, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  ld $2, 0($4)",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $31",
    "  dsrl32 $3, $2, 0",
    ".globl heart_sd",
    "heart_sd:",
    "  lui $8, {status}",
    "  ori $9, $8, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  dsll32 $10, $7, 0",
    "  dsll32 $11, $6, 0",
    "  dsrl32 $11, $11, 0",
    "  or $10, $10, $11",
    "  sd $10, 0($4)",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $31",
    "  nop",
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
    chain = const CHAIN,
    prid_hi = const HEART_PRID >> 16,
    status_hi = const HEART_STATUS >> 16,
    status_lo = const HEART_STATUS & 0xffff,
    banks_hi = const HEART_BANKS >> 16,
    banks_lo = const HEART_BANKS & 0xffff,
);

unsafe extern "C" {
    /// A 32-bit load that survives a bus error: `(value, 0)`, or `(!0, 1)` when it faulted.
    fn probe_read(addr: u32) -> u64;
    /// HEART's status word as a little-endian processor reads it.
    fn heart_status() -> u64;
    fn heart_ld(addr: u32) -> u64;
    fn heart_sd(addr: u32, v: u64);
}

/// HEART's doublewords through KSEG1, for the widget-error protocol.
struct StageHeart;

impl mmio::Io for StageHeart {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert!(bytes == 8 && pa < 0x2000_0000);
        unsafe { heart_ld(0xa000_0000 | pa as u32) }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert!(bytes == 8 && pa < 0x2000_0000);
        unsafe { heart_sd(0xa000_0000 | pa as u32, v) }
    }
    fn sync(&mut self) {}
}

/// A load from a widget that may be empty: a bus error, or the error HEART latches for a read nothing answered, both mean `None`.
fn widget_read(addr: u32) -> Option<u32> {
    heart::guarded_access(&mut StageHeart, |_| guarded_read(addr))
}

/// Processors HEART found: one present bit each in status bits 7:4 (software expectation: the PROM and the IRIX kernel
/// read them), and the boot processor is always there.
fn cpus_present(status: u64) -> u32 {
    ((status >> 4) & 0xf).count_ones().max(1)
}

/// One restart block and one processor node for each.
fn cpu_count() -> u32 {
    cpus_present(unsafe { heart_status() }.swap_bytes())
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
    let (c, e): (u32, u32);
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $13", "mfc0 {1}, $14", ".set pop", out(reg) c, out(reg) e, options(nomem, nostack)) };
    arcfw::p!("\ndevarc: exception cause={:#x} epc={:#x}\n", c, e);
    loop {}
}

// ---- entered from the PROM's hand-over

/// The RAM the PROM's record describes that NT may have, and how the memory list covers it: one block with HEART's registers carved
/// out of its top (they answer in place of the RAM that wrapped under them).
#[cfg(feature = "chain")]
struct Chained {
    /// Bytes from physical 0 that the bank descriptors cover without a gap, up to the widget windows.
    total: u64,
    /// The part below HEART's registers, which the stage's own pointers reach.
    low: u32,
}

#[cfg(feature = "chain")]
impl Chained {
    /// The memory list's layout: the stage's pages, the staged image and HEART's window when RAM runs over it.
    fn layout(&self) -> Layout {
        let mut fixed = [(0, 0, 0); 8];
        fixed[0] = (0, 1, EXCEPTION_BLOCK);
        fixed[1] = (1, 2, SYSTEM_PARAMETER_BLOCK);
        fixed[2] = (PERMANENT_PAGES.0, PERMANENT_PAGES.1, FIRMWARE_PERMANENT);
        fixed[3] = (PERMANENT_PAGES.1, FIRMWARE_END_PAGE, FIRMWARE_TEMPORARY);
        fixed[4] = (chainload::ip30::STAGING_PAGES.0, chainload::ip30::STAGING_PAGES.1, FIRMWARE_PERMANENT);
        let mut nfixed = 5;
        if self.total > u64::from(RAM_LIMIT) {
            fixed[5] = (RAM_LIMIT >> 12, (self.total >> 12) as u32, FIRMWARE_PERMANENT);
            nfixed = 6;
        }
        Layout { ram_pages: (self.total >> 12) as u32, ram_cap_pages: (self.total >> 12) as u32, fixed, nfixed, extra: (0, 0) }
    }
}

/// The flash vectors are the PROM's own, so BEV is clear and each RAM vector jumps to `fw_exc`.
#[cfg(feature = "chain")]
fn install_vectors() {
    unsafe extern "C" {
        fn fw_exc();
    }
    let target = fw_exc as *const () as usize as u32;
    // lui k0, hi; ori k0, k0, lo; jr k0; nop
    let code = [0x3c1a_0000 | target >> 16, 0x375a_0000 | target & 0xffff, 0x0340_0008, 0];
    for vec in [0xa000_0000u32, 0xa000_0080, 0xa000_0100, 0xa000_0180] {
        for (i, w) in code.iter().enumerate() {
            unsafe { write_volatile((vec + 4 * i as u32) as *mut u32, *w) };
        }
    }
}

/// The saved-data record the PROM wrote, read a byte at a time so either order's reader agrees, and the RAM it describes.
#[cfg(feature = "chain")]
fn chained_ram() -> Option<Chained> {
    let base = 0xa000_0000 | chainload::ip30::RECORD_PHYS;
    static COPY: Global<[u8; chainload::saved::MAX]> = Global::new([0; chainload::saved::MAX]);
    let copy = COPY.m();
    for (i, b) in copy.iter_mut().enumerate() {
        *b = unsafe { read_volatile((base + i as u32) as *const u8) };
    }
    let r = match chainload::saved::Record::parse(copy) {
        Ok(r) if r.board == chainload::saved::Board::Ip30 as u8 => r,
        Ok(r) => {
            arcfw::p!("saved record is for board {}, not an Octane: halted\n", r.board);
            return None;
        }
        Err(e) => {
            arcfw::p!("saved record refused: {:?}\n", e);
            return None;
        }
    };
    let described = r.ram_from_zero(|k| k == chainload::ip30::MEMORY_FREE);
    arcfw::p!("entered from the PROM: layer {} bytes, RAM {} MiB from its bank descriptors\n", r.header.layer_len, described >> 20);
    let total = chainload::ip30::usable_ram(described);
    if total < described {
        arcfw::p!("RAM from {} MiB up lies under the widget windows: not offered\n", total >> 20);
    }
    // RAM that answers must reach HEART's registers, which the model puts over the wrapped first bank
    if total < (16 << 20) || guarded_read(0xa000_0000 + (total as u32).min(RAM_LIMIT) - 4).is_none() {
        pr("the record's RAM does not answer: halted\n");
        return None;
    }
    Some(Chained { total, low: total.min(u64::from(RAM_LIMIT)) as u32 })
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

// ---- the Bridge

/// With the Bridge in little-endian system mode the model answers 32-bit registers at the slot's
/// own offset in natural byte order.
unsafe fn bridge32(off: u32, v: u32) {
    unsafe { write_volatile((VA_BRIDGE + off) as *mut u32, v) };
}

/// What the hand-off stage owes the HAL: the Bridge in default system mode (Control bit 9, SYS_END,
/// clear) and no device swapping bytes (Device register bits 20, 19 and 13). The Bridge comes out of
/// reset in big-endian system mode, so this runs first and with the big-endian lanes (registers at
/// slot offset 4, byte-swapped); once SYS_END is clear the model answers at the slot offset. Swap
/// bits first, SYS_END last.
#[cfg_attr(feature = "chain", allow(dead_code))]
unsafe fn hand_off_bridge() {
    unsafe { hand_off_bridge_at(VA_BRIDGE) }
}

unsafe fn hand_off_bridge_at(base: u32) {
    const SYS_END: u32 = 1 << 9;
    const DEV_SWAPS: u32 = (1 << 20) | (1 << 19) | (1 << 13);
    let rd = |at: u32| unsafe { read_volatile((base + at + 4) as *const u32).swap_bytes() };
    let wr = |at: u32, v: u32| unsafe { write_volatile((base + at + 4) as *mut u32, v.swap_bytes()) };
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

/// What a Bridge slot holds, from its configuration header.
#[derive(Clone, Copy, Default)]
struct Slot {
    present: bool,
    vendor: u16,
    device: u16,
    class: u32,
}

/// Read every slot's identity with the bus-error guard; an empty slot answers with a fault.
fn probe_slots() -> [Slot; 8] {
    let mut s = [Slot::default(); 8];
    for (d, slot) in s.iter_mut().enumerate() {
        let Some(id) = guarded_read(VA_BRIDGE + cfg(d as u32, 0)) else { continue };
        if id == 0xffff_ffff || id == 0 {
            continue;
        }
        let class = guarded_read(VA_BRIDGE + cfg(d as u32, 8)).unwrap_or(0) >> 8;
        *slot = Slot { present: true, vendor: id as u16, device: (id >> 16) as u16, class };
    }
    s
}

// ---- the PCI module and the PCI adapter

/// The small window of Crossbow widget `w` through KSEG1.
const fn widget_va(w: u32) -> u32 {
    0xa000_0000 | 0x1000_0000 | w << 24
}

/// A Bridge or XBridge identification word: part 0xc002 / manufacturer 0x036, or 0xd002 / 0x024 (Linux `ip30-xtalk.c` takes either).
fn is_bridge(id: u32) -> bool {
    matches!((id >> 12 & 0xffff, id >> 1 & 0x7ff), (0xc002, 0x036) | (0xd002, 0x024))
}

/// The XIO slots' Crossbow widgets, highest widget first (chips `platforms/ip30/xio-slots.md`, established by five SGI installation guides): A (upper left)
/// is 12, B 11, D 10 and C 9; the PCI module is 13 and widget 14 is unassigned. A double-slot board reports at its first slot's widget (inferred for SSI and SSE).
const XIO_SLOTS: [(&str, u32); 4] = [("XIO slot A", 12), ("XIO slot B", 11), ("XIO slot D", 10), ("XIO slot C", 9)];

/// What sits behind Crossbow widget `w`'s port, for the console log.
fn port_name(w: u32) -> &'static str {
    if w == MODULE_WIDGET {
        return "the PCI module";
    }
    XIO_SLOTS.iter().find(|s| s.1 == w).map_or("an unassigned port", |s| s.0)
}

/// The module's Crossbow port, and the device slots its Bridge is known to have (software slots 1 to 3); an adapter's is device 1.
/// Devices 0 and 4 to 7 are unknown (chips `devices/octane-pci-module`): never read.
const MODULE_WIDGET: u32 = 13;
const MODULE_DEVICES: u32 = 0b1110;
const ADAPTER_DEVICES: u32 = 0b0010;

/// An expansion Bridge: its widget and the mask of device slots holding a card.
#[derive(Clone, Copy)]
struct Expansion {
    widget: u32,
    present: u32,
}

/// An expansion Bridge's configuration space and Device registers as the stage reaches them, after the hand-off: 32-bit words at the register's
/// own offset. The assignment pass is only offered slots a guarded read found a card in.
struct ExpansionBridge(u32);

impl pciprom::Bridge for ExpansionBridge {
    fn cfg_read(&mut self, slot: u32, reg: u32) -> u32 {
        unsafe { read_volatile((self.0 + cfg(slot, reg)) as *const u32) }
    }
    fn cfg_write(&mut self, slot: u32, reg: u32, v: u32) {
        unsafe { write_volatile((self.0 + cfg(slot, reg)) as *mut u32, v) }
    }
    fn set_device(&mut self, slot: u32, v: u32) {
        unsafe { write_volatile((self.0 + 0x200 + 8 * slot) as *mut u32, v) }
    }
}

/// The Bridges on Crossbow ports 13 down to 9, at most two: the PCI module and a one-slot PCI adapter. Each is handed off as the
/// onboard one is and given the direct map to HEART's wrapped bank; the HAL does the rest.
fn probe_expansions() -> [Option<Expansion>; 2] {
    let mut out = [None; 2];
    let mut n = 0;
    for widget in (9..=MODULE_WIDGET).rev() {
        let base = widget_va(widget);
        let Some(raw) = widget_read(base + 4) else { continue };
        // out of reset a Bridge is in big-endian system mode: its word at offset 4 reads byte-swapped
        if !is_bridge(raw.swap_bytes()) {
            continue;
        }
        if n == out.len() {
            arcfw::p!("PCI Bridge at widget {} ({}) left alone: the HAL serves two expansions\n", widget, port_name(widget));
            continue;
        }
        unsafe {
            hand_off_bridge_at(base);
            write_volatile((base + 0x80) as *mut u32, HEART_WIDGET << 20 | DIRECT_OFFSET_WRAPPED);
        }
        let devices = if widget == MODULE_WIDGET { MODULE_DEVICES } else { ADAPTER_DEVICES };
        let mut present = 0;
        for d in (0..8).filter(|d| devices >> d & 1 != 0) {
            let Some(id) = guarded_read(base + cfg(d, 0)) else { continue };
            if id != 0xffff_ffff && id != 0 {
                present |= 1 << d;
                arcfw::p!("PCI bus {} (widget {}, {}) slot {}: {:04x}:{:04x}\n", n + 1, widget, port_name(widget), d, id as u16, (id >> 16) as u16);
            }
        }
        // the PROM's own pass: the cards' BARs where it would put them, so NT finds them there. It runs for an XBridge and for a Bridge in PCI mode.
        let status = unsafe { read_volatile((base + 0x8) as *const u32) };
        if pciprom::runs_for(raw.swap_bytes(), status) {
            pciprom::assign(&mut ExpansionBridge(base), present, |p| match p {
                pciprom::Placed::Bar { slot, reg, addr, size, io } => {
                    arcfw::p!("PCI bus {} slot {} BAR {:#x}: {} {:#x} + {:#x}\n", n + 1, slot, reg, if io { "I/O" } else { "memory" }, addr, size)
                }
                pciprom::Placed::Rom { slot, addr, size } => arcfw::p!("PCI bus {} slot {} ROM: {:#x} + {:#x}\n", n + 1, slot, addr, size),
                pciprom::Placed::Device { slot, value } => arcfw::p!("PCI bus {} slot {} Device register {:#010x}\n", n + 1, slot, value),
            });
        }
        out[n] = Some(Expansion { widget, present });
        n += 1;
    }
    out
}

// ---- the platform

struct Ip30 {
    last: u32,
    ticks: u64,
    disks: [Option<IspDisk>; 8],
    ndisks: usize,
}

static PLAT: Global<Ip30> = Global::new(Ip30 { last: 0, ticks: 0, disks: [const { None }; 8], ndisks: 0 });
static STORE: Global<Ip30Env<Nvram, Pds>> = Global::new(Ip30Env { nvram: Nvram, pds: Pds { at: 0 } });
static RINGS: Global<[Rings; 2]> = Global::new([Rings::new(), Rings::new()]);
static ISPS: Global<[Option<Isp>; 2]> = Global::new([None, None]);

/// The PROM's NVRAM: the DS1687's 242 battery-backed bytes on the IOC3's byte bus (the HAL's `bootvars` reads the same registers through the same two
/// ports, a software expectation; a wrong lane shows as a failed checksum and no variables, never a write to the store).
struct Nvram;

const DS_ADDRESS: u32 = VA_BRIDGE + IOC3_WIN + 0x0a_0000;
const DS_DATA: u32 = VA_BRIDGE + IOC3_WIN + 0x0c_0000;
const DS_CONTROL_A: u8 = 0x0a;
const DS_BANK1: u8 = 0x10;
/// Store offset n is register 0x0e + n up to 113 (registers 0x40 and up are bank 0's); the rest is the extended RAM behind registers 0x50 and 0x53.
const DS_FIRST_REG: u8 = 0x0e;
const DS_EXT_FROM: usize = 114;

unsafe fn ds_read(reg: u8) -> u8 {
    unsafe {
        write_volatile(DS_ADDRESS as *mut u8, reg);
        read_volatile(DS_DATA as *const u8)
    }
}

unsafe fn ds_write(reg: u8, v: u8) {
    unsafe {
        write_volatile(DS_ADDRESS as *mut u8, reg);
        write_volatile(DS_DATA as *mut u8, v);
    }
}

impl Bytes for Nvram {
    fn byte(&mut self, off: usize) -> u8 {
        unsafe {
            // Control A as found, minus the read-only update-in-progress bit, is put back after the bank bit changes
            let a = ds_read(DS_CONTROL_A) & 0x7f;
            let v = if off < DS_EXT_FROM {
                ds_write(DS_CONTROL_A, a & !DS_BANK1);
                ds_read(DS_FIRST_REG + off as u8)
            } else {
                ds_write(DS_CONTROL_A, a | DS_BANK1);
                ds_write(0x50, (off - DS_EXT_FROM) as u8);
                ds_read(0x53)
            };
            ds_write(DS_CONTROL_A, a);
            v
        }
    }
}

impl Nvram {
    /// Whether the store is a revision 7 one the PROM (and the HAL) would accept.
    fn valid(&mut self) -> bool {
        let mut img = [0u8; arcfw::env_ip30::NVRAM_LEN];
        for (i, b) in img.iter_mut().enumerate() {
            *b = self.byte(i);
        }
        arcfw::env_ip30::valid(&img)
    }

    /// Writes an empty revision 7 store, the checksum last, through the same ports and bank bit the HAL's `bootvars` uses. The stage stands in
    /// for the PROM here; chained, the PROM (`ip30/prom`) reinitialises the store itself.
    #[cfg_attr(feature = "chain", allow(dead_code))]
    fn format(&mut self) {
        let img = arcfw::env_ip30::empty_image();
        unsafe {
            let a = ds_read(DS_CONTROL_A) & 0x7f;
            ds_write(DS_CONTROL_A, a & !DS_BANK1);
            for off in 2..DS_EXT_FROM {
                ds_write(DS_FIRST_REG + off as u8, img[off]);
            }
            ds_write(DS_CONTROL_A, a | DS_BANK1);
            for off in DS_EXT_FROM..img.len() {
                ds_write(0x50, (off - DS_EXT_FROM) as u8);
                ds_write(0x53, img[off]);
            }
            ds_write(DS_CONTROL_A, a & !DS_BANK1);
            ds_write(DS_FIRST_REG + 1, img[1]);
            ds_write(DS_CONTROL_A, a);
        }
    }
}

/// The PROM's flash PDS: the last 64 KiB block of the boot flash at either of the two bases the PROM tries (physical 0x1fc00000, 0x1fe00000), the first
/// one that holds a header. The window is big-endian, so a little-endian word load is reversed (the HAL's `pds` makes the same assumption for 16-bit
/// loads); a wrong guess finds no header and the block reads as absent.
struct Pds {
    /// 0 until looked for, then the block's address or `NO_PDS`: zero so the static stays out of initialised data.
    at: u32,
}

const NO_PDS: u32 = 1;
const PDS_BASES: [u32; 2] = [0xbfc0_0000 + 0xf_0000, 0xbfe0_0000 + 0xf_0000];

fn flash_word(addr: u32) -> Option<[u8; 4]> {
    guarded_read(addr).map(|w| w.swap_bytes().to_be_bytes())
}

impl Bytes for Pds {
    fn byte(&mut self, off: usize) -> u8 {
        if self.at == 0 {
            self.at = PDS_BASES.into_iter().find(|&b| flash_word(b) == Some(*b"FPDS")).unwrap_or(NO_PDS);
        }
        // anything the part cannot give reads as erased
        if self.at == NO_PDS { 0xff } else { flash_word(self.at + (off & !3) as u32).map_or(0xff, |w| w[off & 3]) }
    }
}

/// The model's IOC3 byte registers sit at the address XOR 3 once the XBridge is little-endian
/// (measured: a store at UART+3 reached register 0).
fn reg(n: u32) -> u32 {
    UART + (n ^ 3)
}

/// HEART's software reset, for the Restart and Reboot entries: the HAL calls them once the stage's state is gone, so they touch only the hardware.
extern "C" fn arc_reset() -> ! {
    heart::software_reset(&mut StageHeart);
    loop {}
}

impl Platform for Ip30 {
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
        self.disks[i].as_mut().expect("a probed disk")
    }
    fn ram_map(&mut self) -> RamMap {
        RamMap { ram_pages: plat_ram() >> 12, extra_first: 0, extra_pages: 0 }
    }
    fn ram(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
        (u64::from(phys) + u64::from(len) <= u64::from(plat_ram()))
            .then(|| unsafe { core::slice::from_raw_parts_mut((0xa000_0000 | phys) as *mut u8, len as usize) })
    }
    fn rtc(&mut self) -> Option<Time> {
        None
    }
    fn exit(&mut self, why: Exit) -> ! {
        if matches!(why, Exit::Restart | Exit::Reboot) {
            arc_reset();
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
    match prid() >> 8 & 0xff {
        0x09 => "R10000",
        0x0e => "R12000",
        0x0f => "R14000",
        0x10 => "R16000",
        _ => "unknown",
    }
}

/// The processor and floating-point identifiers the PROM builds from the implementation field of PRId (bits 15:8): `0x0e` is an R12000, `0x0f`
/// an R14000, and any other part keeps the R10000 strings (chips `prom-arcs-tree.md`: it overwrites byte 7 of the template with '2' or '4').
fn cpu_ids(implementation: u32) -> (&'static str, &'static str) {
    match implementation {
        0x0e => ("MIPS-R12000", "MIPS-R12010FPC"),
        0x0f => ("MIPS-R14000", "MIPS-R14010FPC"),
        _ => ("MIPS-R10000", "MIPS-R10010FPC"),
    }
}

/// Primary cache keys. The R10000 family's primary caches are fixed by the architecture, 32 KiB
/// two-way with 64-byte instruction lines and 32-byte data lines (R10000 manual); QEMU's Config
/// register does not carry the size fields, so they are not decoded.
fn cache_keys() -> (u32, u32) {
    (cache_key(32 << 10, 64), cache_key(32 << 10, 32))
}

/// The platform block the HAL reads from the system node: a partial resource list with one
/// device-specific descriptor holding these words: layout version 4, board kind (4, Octane), the
/// onboard Bridge's widget, HEART's widget, CPU count, the IOC3's pin and device, and the mask of
/// the Bridge's slots holding a card. With a PCI module or adapter it is version 5: a count of those Bridges after the
/// eight words, then each one's widget and mask of occupied slots. Returns the list and its length in bytes.
fn platform_config(slots: u32, cpus: u32, expansions: &[Option<Expansion>; 2]) -> ([u8; 76], usize) {
    let n = expansions.iter().flatten().count();
    let version = if n == 0 { 4 } else { 5 };
    let mut words = [0u32; 19];
    words[..14].copy_from_slice(&[0x0002_0001, 1, 0x0000_0005, 0, 0, 0, version, BOARD_KIND, 15, HEART_WIDGET, cpus, IOC3_PIN, IOC3_DEV, slots]);
    let mut len = 14;
    if n != 0 {
        words[14] = n as u32;
        for (i, e) in expansions.iter().flatten().enumerate() {
            words[15 + 2 * i] = e.widget;
            words[16 + 2 * i] = e.present;
        }
        len = 15 + 2 * n;
    }
    // the descriptor's data size: the words after its 6-word header
    words[3] = 4 * (len as u32 - 6);
    let mut b = [0u8; 76];
    for (i, w) in words[..len].iter().enumerate() {
        b[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    (b, 4 * len)
}

/// Platform block board kind: 4 Octane or Octane2.
const BOARD_KIND: u32 = 4;

fn trim(id: &[u8]) -> &str {
    let s = core::str::from_utf8(id).unwrap_or("");
    s.trim_end_matches(|c: char| c == ' ' || c == '\0')
}

/// Bytes of RAM the bank descriptors describe once wrapped, below HEART's registers: bank sizes
/// are `(field + 1) * 32 MiB` (software expectation: Linux and OpenBSD), summed over valid banks.
#[cfg_attr(feature = "chain", allow(dead_code))]
fn ram_from_banks() -> u32 {
    let mut total = 0u64;
    for i in 0..4 {
        let w = unsafe { read_volatile((HEART_BANKS + 4 * i) as *const u32) }.swap_bytes();
        if w >> 31 != 0 {
            total += (u64::from((w >> 16) & 0x3f) + 1) << 25;
        }
    }
    total.min(u64::from(RAM_LIMIT)) as u32
}

static RAM: Global<u32> = Global::new(0);

fn plat_ram() -> u32 {
    *RAM.m()
}

fn count_hz() -> u32 {
    if prid() >> 8 & 0xff == 0x09 { COUNT_HZ } else { COUNT_HZ_R12000 }
}

/// The VPro board's widget: the Octane2's V12 sits at widget 11, whose small window is at physical 0x1b000000.
#[cfg(feature = "vpro")]
const VPRO_WIDGET_PHYS: u64 = 0x1b00_0000;

/// Chained, the PROM started the board (ip30/prom, feature `vpro`): the lane rule that reads its identity and the start-up probe word a
/// start leaves are all this checks, and it writes nothing.
#[cfg(all(feature = "vpro", feature = "chain"))]
fn start_vpro() -> Option<odsy::display::Config> {
    use odsy::{probe, Window};
    let lane = match probe::probe_lane(&mut mmio::Mmio, VPRO_WIDGET_PHYS) {
        Ok(l) => l,
        Err(e) => {
            arcfw::p!("VPro: no board at widget 11 ({:?})\n", e);
            return None;
        }
    };
    let win = Window { base: VPRO_WIDGET_PHYS, lane };
    let b = match probe::probe(&mut mmio::Mmio, &win) {
        Ok(b) => b,
        Err(e) => {
            arcfw::p!("VPro: no board at widget 11 ({:?})\n", e);
            return None;
        }
    };
    if !probe::microcode_ready(&mut mmio::Mmio, &win) {
        pr("VPro: the PROM did not start the board; no console\n");
        return None;
    }
    arcfw::p!("VPro: rev {}, {} MB, lane {:?}; started by the PROM\n", b.revision, b.memory_mb, lane);
    Some(odsy::display::Config::new(11, lane))
}

/// The start-up a boot PROM gives a graphics console, so the driver inherits a board that has a command FIFO and a scan-out.
#[cfg(all(feature = "vpro", not(feature = "chain")))]
fn start_vpro() -> Option<odsy::display::Config> {
    use mmio::Mmio;
    use odsy::{probe, startup, Window};
    struct Bus(Mmio);
    impl mmio::Io for Bus {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            self.0.io_read(pa, bytes)
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            self.0.io_write(pa, bytes, v)
        }
        fn sync(&mut self) {
            self.0.sync()
        }
    }
    impl odsy::Stall for Bus {
        fn stall_us(&mut self, us: u32) {
            // CP0 Count ticks at half the processor clock
            let ticks = us * (count_hz() / 1_000_000);
            let t0 = count();
            while count().wrapping_sub(t0) < ticks {}
        }
    }
    let mut bus = Bus(Mmio);
    let lane = match probe::probe_lane(&mut bus, VPRO_WIDGET_PHYS) {
        Ok(l) => l,
        Err(e) => {
            arcfw::p!("VPro: no board at widget 11 ({:?})\n", e);
            return None;
        }
    };
    let win = Window { base: VPRO_WIDGET_PHYS, lane };
    match startup::start(&mut bus, &win, HEART_WIDGET, None) {
        Ok(b) => {
            arcfw::p!("VPro: rev {}, {} MB, lane {:?}; started without microcode or timing tables\n", b.revision, b.memory_mb, lane);
            Some(odsy::display::Config::new(11, lane))
        }
        Err(e) => {
            arcfw::p!("VPro: start-up failed ({:?})\n", e);
            None
        }
    }
}

/// The host's interrupt allocation for the VPro board, as IRIX's HEART allocator would give it: five level 0 vectors, the lowest free (3 to 7
/// first from revision 3), clear of the ones the HAL routes Bridge pins to. Only the flags source is serviced and the HAL serves level 0
/// alone, so it must land there. Both are software expectation; the packet address is the one the Bridge's pins use (inferred).
#[cfg(feature = "vpro")]
fn vpro_irq(expansion_pins: u32) -> Option<odsy::display::Irq> {
    let rev = heart::revision(heart::heart64(&mut StageHeart, heart::WIDGET_ID) as u32);
    let free = odsy::intr::HEART_FREE_AT_BOOT & !heart::pin_vectors(expansion_pins);
    let Some((vectors, _)) = odsy::intr::heart_vectors(free, rev) else {
        pr("VPro: no free HEART vectors; the driver takes no interrupt\n");
        return None;
    };
    let flags = vectors[odsy::intr::source::FLAGS];
    if flags >= 16 {
        // unknown: nothing serves HEART's level 1
        arcfw::p!("VPro: its flags vector would be {}, beyond level 0; the driver takes no interrupt\n", flags);
        return None;
    }
    let addr = u64::from(heart::INT_DEST_ADDRESS);
    let route = odsy::intr::Route { target: odsy::intr::HEART_WIDGET, vectors, error_addr: addr, flags_addr: addr };
    arcfw::p!("VPro: HEART vectors {:?}, flags {}\n", vectors, flags);
    Some(odsy::display::Irq { level: u32::from(flags), vector: u32::from(flags), route })
}

/// An IMPACT board on one of the Crossbow's graphics ports (widgets 12 down to 9, slots A, B, D, C, so a primary in A wins over a second head): the first whose widget identification word (offset 4)
/// names the IMPACT part and manufacturer, with the byte-lane rule that makes its identity word at offset 0 read as one. Reads only:
/// the miniport sets the board up, as on the Origin 2000. The small window is physical `0x10000000 + (widget << 24)`, in KSEG1 here.
#[cfg(feature = "impact")]
fn find_impact() -> Option<mgras::display::Config> {
    for (_, widget) in XIO_SLOTS {
        let phys = 0x1000_0000 + (widget << 24);
        let Some(raw) = widget_read(0xa000_0000 | phys | 4) else { continue };
        if !(mgras::Identity::decode(raw).is_impact() || mgras::Identity::decode(raw.swap_bytes()).is_impact()) {
            continue;
        }
        match mgras::probe_lane(&mut mmio::Mmio, u64::from(phys)) {
            Ok((lane, id)) => {
                match mgras::read_variant(&mut mmio::Mmio, mgras::Host::Xio, lane, u64::from(phys)) {
                    Ok(v) => arcfw::p!("IMPACT at widget {}: identity {:#010x}, HQ revision {}, lane rule {:?}, {}\n", widget, id.raw, id.hq_revision, lane, v),
                    Err(e) => arcfw::p!("IMPACT at widget {}: identity {:#010x}, HQ revision {}, lane rule {:?}, variant refused ({:?})\n", widget, id.raw, id.hq_revision, lane, e),
                }
                return Some(mgras::display::Config::octane(widget as u8, lane));
            }
            Err(e) => arcfw::p!("IMPACT at widget {} (id word {:#010x}): no byte-lane rule fits its identity word ({:?})\n", widget, raw, e),
        }
    }
    None
}

fn boot() -> ! {
    let plat = PLAT.m();
    // Chained, the PROM did the Bridge hand-off, the direct map and the IOC3's set-up (a second hand-off would misread the Bridge).
    #[cfg(feature = "chain")]
    install_vectors();
    #[cfg(not(feature = "chain"))]
    unsafe {
        hand_off_bridge();
        // the direct map: HEART's widget, offset the wrapped bank
        bridge32(0x80, HEART_WIDGET << 20 | DIRECT_OFFSET_WRAPPED);
        // the IOC3: BAR0, memory and bus master, a device window, chip control, 8N1
        bridge32(cfg(IOC3_DEV, 0x10), IOC3_BAR);
        bridge32(cfg(IOC3_DEV, 0x04), 0x6);
        bridge32(0x200 + 8 * IOC3_DEV, 0x1100);
        bridge32(IOC3_WIN + 0x28, 0x0007_ae5e);
        write_volatile(reg(3) as *mut u8, 0x03);
    }
    plat.last = count();
    fw::set_hooks(DevServices::for_platform(PLAT.m()), STORE.m());
    pr("\ndevarc: bring-up and diagnostics firmware\n");

    #[cfg(not(feature = "chain"))]
    {
        *RAM.m() = ram_from_banks();
    }
    #[cfg(feature = "chain")]
    let chained = {
        let Some(c) = chained_ram() else { loop {} };
        *RAM.m() = c.low;
        c
    };
    arcfw::p!("board {}, CPU {}, RAM {} MiB\n", NAME, cpu_name(), plat_ram() >> 20);
    arcfw::p!("HEART: {} processor(s)\n", cpu_count());
    if guarded_read(0xa000_0000 + plat_ram().saturating_sub(4)).is_none() || plat_ram() < (16 << 20) {
        pr("no RAM answers where the bank descriptors say: x-heart-bank-wrap off?\n");
        loop {}
    }

    // the display node the HAL draws its console from, when a started board is there
    let expansions = probe_expansions();
    let mut display_words = [0u32; 24];
    // text-mode frames at the top of RAM, kept in the layout below
    #[cfg(any(feature = "vpro", feature = "impact"))]
    let mut frames = shadow_refresh::Reserve::new(plat_ram());
    #[allow(unused_mut)]
    let mut display: Option<(&str, usize)> = None;
    #[cfg(feature = "vpro")]
    if let Some(c) = start_vpro() {
        let pins = expansions.iter().flatten().map(|e| heart::module_pins(e.present as u8).count_ones()).sum();
        let mut c = c.with_shadow(frames.take(crate::shadow::GEOMETRY));
        c.irq = vpro_irq(pins);
        let w = c.words_shadow();
        display_words[..w.len()].copy_from_slice(&w);
        display = Some((odsy::display::IDENTIFIER, w.len()));
    }
    #[cfg(feature = "impact")]
    if let Some(c) = find_impact() {
        let w = c.with_shadow(frames.take(crate::shadow::GEOMETRY)).words_shadow();
        display_words[..w.len()].copy_from_slice(&w);
        display = Some((mgras::display::IDENTIFIER, w.len()));
    }
    let display = display.map(|(id, n)| (id, &display_words[..n]));

    let slots = probe_slots();
    let vga = slots.iter().any(|s| s.present && s.class >> 16 == 3);
    let mut mask = 0u32;
    for (d, s) in slots.iter().enumerate() {
        if s.present {
            mask |= 1 << d;
            arcfw::p!("PCI slot {}: {:04x}:{:04x} class {:06x}\n", d, s.vendor, s.device, s.class);
        }
    }

    // a display card gets memory and I/O decode and free PCI memory for its BARs, as a PROM does for the console display;
    // the HAL moves a 16 MiB frame buffer BAR (QEMU's VGA card) to its own range once it starts, so the two BARs just must not overlap until then
    for (d, s) in slots.iter().enumerate() {
        if s.present && s.class >> 16 == 3 {
            unsafe {
                bridge32(cfg(d as u32, 0x10), VGA_BAR0);
                bridge32(cfg(d as u32, 0x18), VGA_BAR2);
                bridge32(cfg(d as u32, 0x04), 0x7);
            }
        }
    }

    // the RAD1: BAR0 at a PCI megabyte of its own, as a PROM places it; the HAL's packer starts where the display card sits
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
        if !(s.present && s.vendor == 0x1077 && s.device == 0x1020) || cards == 2 {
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

    // the stage's view of what was found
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
    #[cfg(not(feature = "chain"))]
    {
        let ram = fw::plat().ram_map();
        st.layout = Layout {
            ram_pages: ram.ram_pages,
            ram_cap_pages: RAM_CAP_PAGES,
            fixed: [
                (0, 1, EXCEPTION_BLOCK),
                (1, 2, SYSTEM_PARAMETER_BLOCK),
                (PERMANENT_PAGES.0, PERMANENT_PAGES.1, FIRMWARE_PERMANENT),
                (PERMANENT_PAGES.1, FIRMWARE_END_PAGE, FIRMWARE_TEMPORARY),
                (0, 0, 0),
                (0, 0, 0),
                (0, 0, 0),
                (0, 0, 0),
            ],
            nfixed: 4,
            extra: (0, 0),
        };
    }
    #[cfg(feature = "chain")]
    {
        st.layout = chained.layout();
    }
    #[cfg(any(feature = "vpro", feature = "impact"))]
    if !crate::shadow::keep_all(&mut st.layout, &frames) {
        pr("a text-mode frame does not fit the memory list\n");
        loop {}
    }
    build_tree(st, &found[..nfound], mask, &expansions, display, vga);

    // the PROM's own variables: the DS1687 NVRAM (layout revision 7) and the flash PDS; what NT writes through the HAL is there at the next start
    let (ci, co) = ("multi(0)key(0)keyboard(0)console(0)", "multi(0)video(0)monitor(0)console(0)");
    #[cfg(not(feature = "chain"))]
    if !STORE.m().nvram.valid() {
        STORE.m().nvram.format();
        pr("NVRAM was not a revision 7 store: wrote an empty one\n");
    }
    let env = STORE.m().read(&mut st.env);
    arcfw::p!("environment: NVRAM {} ({} variables), flash PDS {} entries\n", if env.nvram_valid { "valid" } else { "not a revision 7 store" }, env.nvram, env.pds);
    fw::install(cpu_count() as usize, 0xbfc0_0380, 0xbfc0_0200);
    fw::set_exit_entries(arc_reset, arc_reset);
    if st.derive_boot(fw::plat(), STORE.m()) {
        pr("boot variables derived from the NT layout on disk\n");
    } else if fw::start_setup(STORE.m(), ci, co) {
        pr("no NT system on disk: running Setup from the CD\n");
    }
    st.runtime_defaults(ci, co);
    arcfw::p!("SPB at 0x1000, vector 35 entries at 0x1800, restart block {:#x}\n", fw::stage_restart());
    fw::dump();

    let auto = st.env.get(b"AutoLoad").is_some_and(|v| v.first().is_some_and(|c| c.eq_ignore_ascii_case(&b'y')));
    let Some(path) = st.env.get(b"OSLOADER").filter(|p| p.contains(&b'(')) else {
        pr("nothing to boot\n");
        loop {}
    };
    if !auto {
        pr("AutoLoad is off: halted\n");
        loop {}
    }
    arcfw::p!("executing {}\n", core::str::from_utf8(path).unwrap_or("?"));
    let r = fw::boot(path);
    arcfw::p!("[arc] Execute returned {}; halted\n", r);
    loop {}
}

/// The configuration tree, from what probing found. Without a `PCI` node NT's scsiport never asks a
/// PCI miniport for its adapter.
fn build_tree(
    st: &mut arcfw::stage::Stage, found: &[(usize, u32, u8, [u8; 28], u32, u32)], slot_mask: u32, expansions: &[Option<Expansion>; 2], display: Option<(&str, &[u32])>, vga: bool,
) {
    let t = &mut st.tree;
    let cpus = cpu_count();
    let (cfg, cfg_len) = platform_config(slot_mask, cpus, expansions);
    let (ic, dc) = cache_keys();
    let (name, fpu) = cpu_ids(prid() >> 8 & 0xff);
    let sys = t.add_system(ID_ROOT, cpus, &cfg[..cfg_len]).expect("tree");
    t.add_cpus(sys, cpus, name, fpu, ic, dc).expect("tree");
    let ioc3 = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, ID_IOC3, &[]).expect("tree");
    // Port A is the console and debugger port (the HAL's), B the one a serial driver takes. Both share the SuperIO interrupt, at the bus level NT sees for its Bridge pin (the pin plus one).
    for (key, off, flags) in [(0, UART_A_OFF, INPUT | OUTPUT | CONSOLE_IN | CONSOLE_OUT), (1, UART_B_OFF, INPUT | OUTPUT)] {
        let mut res = [0u8; 64];
        let n = resource_list(&mut res, &[(1, [IOC3_BAR + off, 0, UART_LEN]), (2, [IOC3_PIN + 1, IOC3_PIN + 1, 0xffff_ffff])], &[0x0002_0001, 0x0040_9980]);
        t.add(Some(ioc3), CONTROLLER, SERIAL_CONTROLLER, flags, key, ID_SERIAL, &res[..n]).expect("tree");
    }
    // The IOC3's PS/2 ports: the PROM's controller names, and peripheral names for the OEM CD's [Map.Keyboard] and [Map.Mouse] lines (Setup stops at a NULL string copying files without them).
    let kb = t.add(Some(ioc3), CONTROLLER, KEYBOARD_CONTROLLER, INPUT, 0, ID_KEYBOARD, &[]).expect("tree");
    t.add(Some(kb), PERIPHERAL, KEYBOARD_PERIPHERAL, INPUT, 0, ID_KEYBOARD_PERIPHERAL, &[]).expect("tree");
    let mouse = t.add(Some(ioc3), CONTROLLER, POINTER_CONTROLLER, INPUT, 0, ID_POINTER, &[]).expect("tree");
    t.add(Some(mouse), PERIPHERAL, POINTER_PERIPHERAL, INPUT, 0, ID_POINTER_PERIPHERAL, &[]).expect("tree");
    // an XIO board is no PCI device: its controller goes under the multifunction adapter, as the Origin's boards do, under the head's own identifier
    if let Some((id, words)) = display {
        let mut disp = [0u8; 128];
        let d = resource_list(&mut disp, &[], words);
        t.add(Some(ioc3), CONTROLLER, DISPLAY_CONTROLLER, CONSOLE_OUT | OUTPUT, 0, id, &disp[..d]).expect("tree");
    }
    // one PCI node a bus, keyed by its number: the onboard Bridge, then the PCI module and the adapter, as the HAL numbers them
    for bus in 0..1 + expansions.iter().flatten().count() as u32 {
        t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, bus, "PCI", &[]).expect("tree");
    }
    // HEART and the widgets behind it, as the PROM lists them: the onboard Bridge's and each expansion's, keyed by Crossbow widget number. They
    // come after the nodes NT's drivers count from, so those keep their registry numbers.
    let heart = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, ID_HEART, &[]).expect("tree");
    let onboard = t.add(Some(heart), ADAPTER, MULTI_ADAPTER, 0, 15, ID_ONBOARD_WIDGET, &[]).expect("tree");
    for e in expansions.iter().flatten() {
        t.add(Some(heart), ADAPTER, MULTI_ADAPTER, 0, e.widget, "", &[]).expect("tree");
    }
    // a VGA card (QEMU's fixture; no Octane has one) is a real display: the retail identifier TXTSETUP.SIF maps to stock vga.sys. It sits behind the onboard Bridge.
    if vga && display.is_none() {
        let mut data = [0u8; 48];
        let n = resource_list(&mut data, &[], &[1, 800, 600, 16]);
        t.add(Some(onboard), CONTROLLER, DISPLAY_CONTROLLER, OUTPUT, 0, "S3", &data[..n]).expect("tree");
    }
    let mut card_node = [usize::MAX; 2];
    for (i, f) in found.iter().enumerate() {
        let (card, target, typ, id, _, _) = *f;
        if card_node[card] == usize::MAX {
            card_node[card] = t.add(Some(sys), ADAPTER, SCSI_ADAPTER, 0, card as u32, ID_SCSI, &[]).expect("tree");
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
