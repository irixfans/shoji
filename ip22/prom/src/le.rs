//! The little-endian reset path of the Indy and Indigo2 (feature `nt-handover`): it brings the memory controller up from reset
//! (`mcinit.rs`), places the RAM banks at physical 0 and hands over to the layer (`handover.rs`).
use core::arch::{asm, global_asm};
use core::ptr::{read_volatile, write_volatile};

use crate::{env, mcinit, newport};

/// Uncached RAM and flash windows.
pub const KSEG1: u32 = 0xa000_0000;
const FLASH: u32 = 0xbfc0_0000;
/// The MC's CPU control register and the memory configuration registers, at the even word a little-endian CPU uses.
const MC: u32 = 0xbfa0_0000;
const MEMCFG0: u32 = 0xc0;
const MEMCFG1: u32 = 0xc8;
/// Status.CU1 and BEV: exceptions land in this flash, which the handlers below fill.
const STATUS_HI: u32 = 0x2040;
/// The console's SCC channel B: command at +0, data at +4.
const SCC_B: u32 = 0xbfbd_9830;
/// The hand-off block the layer writes once it runs, the environment seed page after it and the Express file descriptor
/// (`chainload::ip22`).
const HANDOFF: u32 = 0x6_0000;
const HANDOFF_MAGIC: u32 = 0x1e11_f00d;
const SEED_PHYS: u32 = HANDOFF + 0x2000;
const SEED_SIZE: u32 = 0x1c00;
const EXPRESS_PHYS: u32 = 0x6_4000;
const EXPRESS_MAGIC: u32 = 0x4752_3246;
/// A bank word's valid bit (13), in both halves of a configuration register.
const BANK_VALID_BITS: u32 = 0x2000_2000;

// `place`'s rule (`chainload::ip22::place`) in units of 4 MiB: banks packed from 0 in order, one that would cross the devices at 0x7c
// moved to 0x80. It uses no RAM: the banks it moves are the RAM. The sizes and the other bits stay.
global_asm!(
    ".set noreorder",
    ".macro PLACE",
    "  andi $15, $14, 0x2000",
    "  beqz $15, 9f",
    "  srl $15, $14, 8",
    "  andi $15, $15, 0x1f",
    "  addiu $15, $15, 1",
    "  sltiu $24, $10, 0x7c",
    "  beqz $24, 8f",
    "  addu $25, $10, $15",
    "  sltiu $25, $25, 0x7d",
    "  bnez $25, 8f",
    "  nop",
    "  addiu $10, $zero, 0x80",
    "8: srl $14, $14, 8",
    "  sll $14, $14, 8",
    "  or $14, $14, $10",
    "  addu $10, $10, $15",
    "9:",
    ".endm",
    ".section .text.reset,\"ax\"",
    ".globl _start",
    "_start:",
    // The vector at 0xbfc00200 is 512 bytes on, so the path itself lives behind the vectors.
    "  j reset_main",
    "  nop",
    ".text",
    "reset_main:",
    "  mtc0 $zero, $13",
    "  lui $8, {status}",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    // A CPU that left reset big-endian (Config.BE) switches the machine first; this code runs in either order.
    "  mfc0 $8, $16",
    "  andi $8, $8, 0x8000",
    "  bnez $8, be_start",
    "  nop",
    // The MC steers the HPC3's byte registers, and so the console, only once LITTLE is set (`mc::with_little`).
    "  lui $4, 0xbfa0",
    "  lw $10, 0($4)",
    "  li $11, {requests}",
    "  nor $11, $11, $zero",
    "  and $10, $10, $11",
    "  lui $11, 4",
    "  or $10, $10, $11",
    "  sw $10, 0($4)",
    "  sync",
    // The MC up from reset, one leaf phase per call (no stack yet; mcinit::bring_up is the same sequence). State lives in $16-$23
    // and $30; a failed DMA clear restarts the probe.
    "  jal mc_init",
    "  nop",
    // A restart that kept its banks and the layer's marker keeps its RAM too: only the CPU side (caches, TLB, refresh burst) is set again.
    "  jal mc_warm",
    "  nop",
    "  beqz $2, mc_again",
    "  andi $16, $2, 0xf",
    "  jal mc_finish",
    "  move $4, $16",
    "  b mc_finished",
    "  nop",
    "mc_again:",
    "  jal mc_start",
    "  nop",
    "  move $16, $2",
    "  move $17, $zero",
    "  move $20, $zero",
    "mc_bank:",
    "  move $4, $20",
    "  jal mc_lane",
    "  move $5, $16",
    "  bnez $2, mc_bank_next",
    "  move $30, $2",
    "  jal mc_wrap",
    "  move $4, $16",
    "  move $30, $3",
    "  move $4, $20",
    "  move $5, $16",
    "  jal mc_sub_bank",
    "  move $6, $2",
    "  move $21, $2",
    "  srl $22, $21, 1",
    "  move $23, $zero",
    "mc_pass:",
    "  move $4, $23",
    "  jal mc_data_fill",
    "  move $5, $22",
    "  move $18, $22",
    "mc_group:",
    "  addiu $19, $zero, 4",
    "mc_word:",
    "  addiu $19, $19, -1",
    "  move $4, $18",
    "  move $5, $19",
    "  move $6, $23",
    "  jal mc_data_word",
    "  move $7, $22",
    "  bnez $2, mc_data_failed",
    "  nop",
    "  bnez $19, mc_word",
    "  nop",
    "  beqz $18, mc_group_end",
    "  nop",
    "  b mc_group",
    "  move $18, $zero",
    "mc_group_end:",
    "  bnez $23, mc_data_passed",
    "  nop",
    "  b mc_pass",
    "  nor $23, $zero, $zero",
    "mc_data_passed:",
    "  b mc_bank_end",
    "  addiu $5, $zero, 1",
    "mc_data_failed:",
    "  move $5, $zero",
    "mc_bank_end:",
    "  jal mc_bank_done",
    "  move $4, $20",
    "mc_bank_next:",
    "  srl $2, $30, 12",
    "  sll $3, $20, 2",
    "  sllv $2, $2, $3",
    "  or $17, $17, $2",
    "  addiu $20, $20, 1",
    "  sltiu $2, $20, 4",
    "  bnez $2, mc_bank",
    "  nop",
    "  jal mc_place_start",
    "  move $4, $16",
    "  move $22, $2",
    "  addiu $21, $zero, 32",
    "mc_count:",
    "  move $20, $zero",
    "mc_place:",
    "  move $4, $20",
    "  move $5, $21",
    "  move $6, $16",
    "  jal mc_place_bank",
    "  move $7, $22",
    "  move $22, $2",
    "  addiu $20, $20, 1",
    "  sltiu $2, $20, 4",
    "  bnez $2, mc_place",
    "  nop",
    "  srl $21, $21, 1",
    "  bnez $21, mc_count",
    "  nop",
    "  move $4, $16",
    "  jal mc_place_totals",
    "  move $5, $22",
    "  move $18, $2",
    "  move $19, $3",
    "  move $4, $16",
    "  move $5, $18",
    "  move $6, $19",
    "  jal mc_check",
    "  move $7, $17",
    "  bnez $2, halt",
    "  nop",
    "  jal mc_address_test",
    "  move $4, $18",
    "  bnez $2, halt",
    "  nop",
    "  move $4, $18",
    "  jal mc_clear",
    "  move $5, $19",
    "  bnez $2, mc_again",
    "  nop",
    "  jal mc_finish",
    "  move $4, $16",
    "mc_finished:",
    // The hand-over places and records banks in 4 MiB units; revision 5 and later count 16 MiB (never seen on an Indy).
    "  sltiu $2, $16, 5",
    "  beqz $2, refuse_units",
    "  lui $4, 0xbfa0",
    "  lw $5, {memcfg0}($4)",
    "  lw $6, {memcfg1}($4)",
    "  move $10, $zero",
    "  srl $14, $5, 16",
    "  PLACE",
    "  move $16, $14",
    "  andi $14, $5, 0xffff",
    "  PLACE",
    "  move $17, $14",
    "  srl $14, $6, 16",
    "  PLACE",
    "  move $18, $14",
    "  andi $14, $6, 0xffff",
    "  PLACE",
    "  move $19, $14",
    "  sll $5, $16, 16",
    "  or $5, $5, $17",
    "  sll $6, $18, 16",
    "  or $6, $6, $19",
    "  sw $5, {memcfg0}($4)",
    "  sw $6, {memcfg1}($4)",
    "  sync",
    // Inferred: the base field is writable. A controller that keeps the old one would leave RAM off physical 0, so say so.
    "  lw $7, {memcfg0}($4)",
    "  bne $7, $5, refuse_base",
    "  lw $7, {memcfg1}($4)",
    "  bne $7, $6, refuse_base",
    "  nop",
    "  lui $29, 0xa006",
    "  j nt_boot",
    "  nop",
    "halt:",
    "  b halt",
    "  nop",
    // This refusal prints from flash with registers only: the banks it moves are the RAM, so there is no stack.
    "refuse_units:",
    "  lui $4, %hi(units_text)",
    "  b refuse",
    "  addiu $4, $4, %lo(units_text)",
    "refuse_base:",
    "  lui $4, %hi(base_text)",
    "  addiu $4, $4, %lo(base_text)",
    "refuse:",
    "  lui $9, 0xbfbd",
    "  ori $9, $9, 0x9830",
    "  li $10, 5",
    "  sb $10, 0($9)",
    "  li $10, 0x68",
    "  sb $10, 0($9)",
    "1: lbu $11, 0($4)",
    "  beqz $11, 3f",
    "  nop",
    "2: lbu $12, 0($9)",
    "  andi $12, $12, 4",
    "  beqz $12, 2b",
    "  nop",
    "  sb $11, 4($9)",
    "  b 1b",
    "  addiu $4, $4, 1",
    "3: b 3b",
    "  nop",
    ".section .rodata",
    "units_text:",
    "  .asciz \"\\nshoji PROM: memory controller revision 5 or later: its 16 MiB bank units are not handed over, halted\\n\"",
    "base_text:",
    "  .asciz \"\\nshoji PROM: the memory controller kept its bank bases: RAM is not at physical 0, halted\\n\"",
    ".section .text.exc200,\"ax\"",
    "  j nt_exception",
    "  lui $29, 0xa005",
    ".section .text.exc280,\"ax\"",
    "  j nt_exception",
    "  lui $29, 0xa005",
    ".section .text.exc300,\"ax\"",
    "  j nt_exception",
    "  lui $29, 0xa005",
    ".section .text.exc380,\"ax\"",
    "  j nt_exception",
    "  lui $29, 0xa005",
    status = const STATUS_HI,
    requests = const 0x9_0200,
    memcfg0 = const MEMCFG0,
    memcfg1 = const MEMCFG1,
);

/// The board as `mcinit` reaches it: every access one volatile word, the TLB and caches through CP0 and `cache`.
struct Cpu;

impl mcinit::Hw for Cpu {
    #[inline(always)]
    fn config(&mut self) -> u32 {
        let v: u32;
        unsafe { asm!("mfc0 {0}, $16", out(reg) v, options(nomem, nostack)) };
        v
    }
    #[inline(always)]
    fn sysid(&mut self) -> u8 {
        unsafe { read_volatile(IOC_ID as *const u8) }
    }
    #[inline(always)]
    fn mc_read(&mut self, off: u32) -> u32 {
        unsafe { read_volatile((MC + off) as *const u32) }
    }
    #[inline(always)]
    fn mc_write(&mut self, off: u32, v: u32) {
        unsafe { write_volatile((MC + off) as *mut u32, v) }
    }
    #[inline(always)]
    fn hpc3_load(&mut self) {
        unsafe { read_volatile(0xbfbb_0000 as *const u32) };
    }
    #[inline(always)]
    fn map_window(&mut self, entries: u32) {
        // Uncached (C = 2), dirty, valid, global; two 16 MiB pages a pair. PageMask 16 MiB.
        let mut i = 0;
        while i < entries {
            let hi = WINDOW + i * 0x200_0000;
            let lo0 = (hi >> 6) | 0x17;
            tlb_write(i, 0x01ff_e000, hi, lo0, lo0 + 0x4_0000);
            i += 1;
        }
    }
    #[inline(always)]
    fn unmap_window(&mut self, entries: u32) {
        let mut i = 0;
        while i < entries {
            tlb_write(i, 0, 0x8000_0000 + i * 0x2000, 0, 0);
            i += 1;
        }
    }
    #[inline(always)]
    fn win_read(&mut self, off: u32) -> u32 {
        unsafe { read_volatile((WINDOW + off) as *const u32) }
    }
    #[inline(always)]
    fn win_write(&mut self, off: u32, v: u32) {
        unsafe { write_volatile((WINDOW + off) as *mut u32, v) }
    }
    #[inline(always)]
    fn low_read(&mut self, off: u32) -> u32 {
        unsafe { read_volatile((KSEG1 + LOW + off) as *const u32) }
    }
    #[inline(always)]
    fn low_write(&mut self, off: u32, v: u32) {
        unsafe { write_volatile((KSEG1 + LOW + off) as *mut u32, v) }
    }
    #[inline(always)]
    fn tag_caches(&mut self) {
        // Index Store Tag with zero tags: primary data, primary instruction and secondary at 0x88020000, then the secondary alone at each
        // doubled offset to 0x88400000.
        unsafe {
            asm!(".set push", ".set noreorder", ".set noat", "mtc0 $zero, $28", "mtc0 $zero, $29", "nop", "nop", "nop", ".set pop", options(nostack));
            let a = 0x8802_0000u32;
            asm!(".set push", ".set noreorder", ".set noat", "cache 0x09, 0({a})", "cache 0x08, 0({a})", "cache 0x0b, 0({a})", ".set pop", a = in(reg) a, options(nostack));
            let mut o = 0x4_0000u32;
            while o <= 0x40_0000 {
                asm!(".set push", ".set noreorder", ".set noat", "cache 0x0b, 0({a})", ".set pop", a = in(reg) 0x8800_0000 + o, options(nostack));
                o <<= 1;
            }
        }
    }
    #[inline(always)]
    fn say(&mut self, text: &str) {
        console_ready();
        for b in text.bytes() {
            put(b);
        }
    }
    #[inline(always)]
    fn say_hex(&mut self, v: u32) {
        console_ready();
        hex(v);
    }
}

/// Newport is the first REX3 (physical 0x1f0f0000) and the IOC's system ID register sits beside the console's SCC.
const REX3: u32 = 0xbf0f_0000;
const IOC_ID: u32 = 0xbfbd_9858;
/// The Indigo2's INT2 `PORT_CONFIG` byte, at the little-endian CPU's address (0x1fbd901f for a big-endian one).
const PORT_CONFIG: u32 = 0xbfbd_901c;
/// The Indy's battery RAM (DS1386): the settings table, one byte in the low byte of each word.
const BATTERY_RAM: u32 = 0xbfbe_0100;
/// The Indigo2's settings store, a 93CS56 behind the HPC3's EEPROM register.
const HPC3_EEPROM: u32 = 0xbfbb_0008;

impl newport::Hw for Cpu {
    fn mc_read(&mut self, off: u32) -> u32 {
        unsafe { read_volatile((MC + off) as *const u32) }
    }
    fn mc_write(&mut self, off: u32, v: u32) {
        unsafe { write_volatile((MC + off) as *mut u32, v) }
    }
    fn ioc_id(&mut self) -> u8 {
        unsafe { read_volatile(IOC_ID as *const u8) }
    }
    fn port_config(&mut self) -> u8 {
        unsafe { read_volatile(PORT_CONFIG as *const u8) }
    }
    fn set_port_config(&mut self, v: u8) {
        unsafe { write_volatile(PORT_CONFIG as *mut u8, v) }
    }
    fn rex_read(&mut self, off: u32) -> u32 {
        unsafe { read_volatile((REX3 + off) as *const u32) }
    }
    fn rex_write(&mut self, off: u32, v: u32) {
        unsafe { write_volatile((REX3 + off) as *mut u32, v) }
    }
    fn flash_byte(&mut self, off: u32) -> u8 {
        flash_byte(off)
    }
    fn say(&mut self, text: &str) {
        console_ready();
        for b in text.bytes() {
            put(b);
        }
    }
    fn say_hex(&mut self, v: u32) {
        console_ready();
        hex(v);
    }
    fn say_dec(&mut self, mut v: u32) {
        let mut digits = [0u8; 10];
        let mut i = digits.len();
        loop {
            i -= 1;
            digits[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        console_ready();
        for d in &digits[i..] {
            put(*d);
        }
    }
}

/// The uncached window the bank probe uses, mapped by TLB from physical 0x20000000, and the low RAM window's physical base.
const WINDOW: u32 = 0x2000_0000;
const LOW: u32 = 0x0800_0000;

/// One TLB entry through CP0, with the hazard cycles a R4000 needs around `tlbwi`.
#[inline(always)]
fn tlb_write(index: u32, mask: u32, hi: u32, lo0: u32, lo1: u32) {
    unsafe {
        asm!(
            ".set push", ".set noreorder", ".set noat",
            "mtc0 {index}, $0", "mtc0 {mask}, $5", "mtc0 {hi}, $10", "mtc0 {lo0}, $2", "mtc0 {lo1}, $3",
            "nop", "nop", "nop", "tlbwi", "nop", "nop", "nop",
            ".set pop",
            index = in(reg) index, mask = in(reg) mask, hi = in(reg) hi, lo0 = in(reg) lo0, lo1 = in(reg) lo1,
            options(nostack)
        )
    };
}

/// The console channel's transmitter on, as the old refusal path did it.
#[inline(always)]
fn console_ready() {
    unsafe {
        write_volatile(SCC_B as *mut u8, 5);
        write_volatile(SCC_B as *mut u8, 0x68);
    }
}

// The bring-up phases `reset_main` calls in the page's order, state in its saved registers. Each is a leaf with no stack, since there
// is no RAM until the DMA clear has run; the smoke test runs the reset path with SP at zero, so a phase that spills fails there.
#[unsafe(no_mangle)]
extern "C" fn mc_init() {
    mcinit::init(&mut Cpu)
}

/// Nonzero (the revision with bit 4 set) when the MC still holds a valid bank and the layer's marker is in RAM: a `WR_ST` restart that
/// left both alone. Iris keeps both; that hardware does is unknown (the MC specification keeps "most of MC"), and if it does not this
/// reads as a cold start and the RAM is cleared as before.
#[unsafe(no_mangle)]
extern "C" fn mc_warm() -> u32 {
    let banks = mcinit::Hw::mc_read(&mut Cpu, mcinit::reg::MEMCFG0) | mcinit::Hw::mc_read(&mut Cpu, mcinit::reg::MEMCFG1);
    // RAM is read only when a bank decodes it: with none, the access would leave the bus.
    if banks & BANK_VALID_BITS != 0 && unsafe { read_volatile((KSEG1 + HANDOFF) as *const u32) } == HANDOFF_MAGIC {
        mcinit::Hw::mc_read(&mut Cpu, mcinit::reg::SYSID) & 0xf | 0x10
    } else {
        0
    }
}

#[unsafe(no_mangle)]
extern "C" fn mc_start() -> u32 {
    mcinit::start(&mut Cpu)
}

#[unsafe(no_mangle)]
extern "C" fn mc_lane(bank: u32, rev: u32) -> u32 {
    mcinit::lane_test(&mut Cpu, bank, rev)
}

/// The wrap distance in `$2` and the lane flags a partial wrap found in `$3`.
#[unsafe(no_mangle)]
extern "C" fn mc_wrap(rev: u32) -> u64 {
    let (dist, flags) = mcinit::wrap(&mut Cpu, rev);
    u64::from(dist) | u64::from(flags) << 32
}

#[unsafe(no_mangle)]
extern "C" fn mc_sub_bank(bank: u32, rev: u32, dist: u32) -> u32 {
    mcinit::sub_bank(&mut Cpu, bank, rev, dist)
}

#[unsafe(no_mangle)]
extern "C" fn mc_data_fill(fill: u32, mid: u32) {
    mcinit::data_fill(&mut Cpu, fill, mid)
}

#[unsafe(no_mangle)]
extern "C" fn mc_data_word(at: u32, word: u32, fill: u32, mid: u32) -> u32 {
    mcinit::data_word(&mut Cpu, at, word, fill, mid)
}

#[unsafe(no_mangle)]
extern "C" fn mc_bank_done(bank: u32, passed: u32) {
    mcinit::bank_done(&mut Cpu, bank, passed)
}

#[unsafe(no_mangle)]
extern "C" fn mc_place_start(rev: u32) -> u32 {
    mcinit::place_start(rev)
}

#[unsafe(no_mangle)]
extern "C" fn mc_place_bank(bank: u32, count: u32, rev: u32, next: u32) -> u32 {
    mcinit::place_bank(&mut Cpu, bank, count, rev, next)
}

/// The low window's bytes in `$2` and the high window's in `$3`.
#[unsafe(no_mangle)]
extern "C" fn mc_place_totals(rev: u32, next: u32) -> u64 {
    let (low, high) = mcinit::place_totals(rev, next);
    u64::from(low) | u64::from(high) << 32
}

#[unsafe(no_mangle)]
extern "C" fn mc_check(rev: u32, low: u32, high: u32, lanes: u32) -> u32 {
    mcinit::check(&mut Cpu, rev, low, high, lanes)
}

#[unsafe(no_mangle)]
extern "C" fn mc_address_test(low: u32) -> u32 {
    mcinit::address_test(&mut Cpu, low)
}

#[unsafe(no_mangle)]
extern "C" fn mc_clear(low: u32, high: u32) -> u32 {
    mcinit::clear(&mut Cpu, low, high)
}

#[unsafe(no_mangle)]
extern "C" fn mc_finish(rev: u32) {
    mcinit::finish(&mut Cpu, rev)
}

/// The four bank words as the reset path left them, in bank order.
pub fn bank_words() -> [u16; 4] {
    let (m0, m1) = unsafe { (read_volatile((MC + MEMCFG0) as *const u32), read_volatile((MC + MEMCFG1) as *const u32)) };
    [(m0 >> 16) as u16, m0 as u16, (m1 >> 16) as u16, m1 as u16]
}

pub fn flash_byte(off: u32) -> u8 {
    // In the one-image flash the user's Newport tables stay as SGI stored them, for the big-endian half; a little-endian byte load of a
    // word sees the lanes the other way round.
    let off = if cfg!(feature = "dual-image") && crate::newport::in_stock_tables(off) { off ^ 3 } else { off };
    unsafe { read_volatile((FLASH + off) as *const u8) }
}

fn put(b: u8) {
    unsafe {
        while read_volatile(SCC_B as *const u8) & 4 == 0 {}
        write_volatile((SCC_B + 4) as *mut u8, b);
    }
}

/// A NUL-ended line of the hand-over, or a plain byte string.
pub fn say(text: &[u8]) {
    for b in text.iter().take_while(|b| **b != 0) {
        put(*b);
    }
}

/// Whether this is an Indigo2: bit 0 of the IOC's system ID.
pub fn indigo2() -> bool {
    let id = unsafe { read_volatile(IOC_ID as *const u8) };
    id & 1 != 0
}

/// The settings table: the Indy's battery RAM, read as the stock PROM does (`lw`, low byte), or the Indigo2's 93CS56.
pub fn environment() -> env::Env {
    if indigo2() {
        return env::read_eeprom(|v| unsafe {
            match v {
                Some(v) => {
                    write_volatile(HPC3_EEPROM as *mut u32, v);
                    0
                }
                None => read_volatile(HPC3_EEPROM as *const u32),
            }
        });
    }
    env::read(|i| unsafe { read_volatile((BATTERY_RAM + 4 * i) as *const u32) as u8 })
}

/// The pages the layer reads at entry: on a restart its own marker is there and everything stays, the environment block included. On
/// a first entry the host id is the table's `scsihostid` and the environment seed and Express descriptor are zero.
pub fn prepare_pages() {
    let word = |phys: u32| (KSEG1 + phys) as *mut u32;
    unsafe {
        if read_volatile(word(HANDOFF)) == HANDOFF_MAGIC {
            return;
        }
        write_volatile(word(HANDOFF), HANDOFF_MAGIC);
        for i in 1..9 {
            write_volatile(word(HANDOFF).add(i), 0);
        }
        write_volatile(word(HANDOFF).add(8), u32::from(environment().host_id));
        for i in 0..SEED_SIZE / 4 {
            write_volatile(word(SEED_PHYS).add(i as usize), 0);
        }
        for i in 0..5 {
            write_volatile(word(EXPRESS_PHYS).add(i), 0);
        }
    }
    stage_express();
}

/// Express file `k`'s length from the slot's head of big-endian lengths, 0 when the head is short.
fn express_len(slot: &crate::handover::Slot, k: u32) -> u32 {
    let mut b = [0u8; 4];
    if slot.copy(&mut flash_byte, 4 * k, &mut b) { u32::from_be_bytes(b) } else { 0 }
}

/// An Express board's files, when the packer put them in the flash: each to its place for the HAL's text head, then the descriptor the layer
/// reads (the lengths, then a magic). Nothing is staged, and the head stays dark, unless the slot is whole.
fn stage_express() {
    use crate::handover::{express_place, Slot, EXPRESS_TABLE};
    let mut slot = Slot::new();
    if !slot.read(&mut flash_byte, EXPRESS_TABLE) {
        return;
    }
    let mut total = 16u32;
    for k in 0..4 {
        let len = express_len(&slot, k as u32);
        if express_place(k, len).is_none() {
            return;
        }
        total = total.saturating_add(len);
    }
    if slot.total() < total {
        return;
    }
    let mut from = 16u32;
    for k in 0..4 {
        let len = express_len(&slot, k as u32);
        let Some(phys) = express_place(k, len) else { return };
        let dst = unsafe { core::slice::from_raw_parts_mut((KSEG1 + phys) as *mut u8, len as usize) };
        if !slot.copy(&mut flash_byte, from, dst) {
            return;
        }
        unsafe { write_volatile(((KSEG1 + EXPRESS_PHYS) as *mut u32).add(1 + k), len) };
        from += len;
    }
    unsafe { write_volatile((KSEG1 + EXPRESS_PHYS) as *mut u32, EXPRESS_MAGIC) };
}

/// Leaves the PROM for `entry`. The layer sets its own Status and stack.
pub fn jump(entry: u32, arg: u32) -> ! {
    unsafe { asm!(".set noreorder", "jr $25", "nop", in("$4") arg, in("$25") entry, options(noreturn)) }
}

#[cfg(feature = "dual-image")]
struct Console;

#[cfg(feature = "dual-image")]
impl crate::ostype::board::Console for Console {
    fn say(&mut self, text: &'static [u8]) {
        say(text)
    }
}

/// The reset path ends here, with the banks placed and a stack in RAM.
#[unsafe(no_mangle)]
extern "C" fn nt_boot() -> ! {
    unsafe {
        write_volatile(SCC_B as *mut u8, 5);
        write_volatile(SCC_B as *mut u8, 0x68);
    }
    // Indigo2 only: the main routine's arbitration word replaces the reset-time one before the board is probed.
    let sysid = mcinit::Hw::sysid(&mut Cpu);
    if sysid & 1 != 0 {
        mcinit::Hw::mc_write(&mut Cpu, mcinit::reg::GIO64_ARB, mcinit::gio64_arb_settled(sysid));
    }
    let settings = environment();
    say(if sysid & 1 != 0 { b"\nshoji PROM: 93CS56 settings table \0" } else { b"\nshoji PROM: battery RAM settings table \0" });
    say(if settings.valid { b"valid\n\0" } else { b"invalid, defaults used\n\0" });
    // os_type irix sends the CPU back to the big-endian half (the one-image flash has one).
    #[cfg(feature = "dual-image")]
    crate::ostype::early_check(&mut crate::ostype::board::Ip22::new(Console, sysid & 1 != 0));
    newport::init(&mut Cpu, settings.monitor);
    say(if sysid & 1 != 0 {
        b"\nshoji PROM (Indigo2, little-endian): handing over to the ARC layer\n\0"
    } else {
        b"\nshoji PROM (Indy, little-endian): handing over to the ARC layer\n\0"
    });
    crate::handover::enter_layer();
    say(b"halted\n\0");
    loop {}
}

#[unsafe(no_mangle)]
extern "C" fn nt_exception() -> ! {
    let (c, e): (u32, u32);
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $13", "mfc0 {1}, $14", ".set pop", out(reg) c, out(reg) e, options(nomem, nostack)) };
    say(b"\nshoji PROM: exception, Cause \0");
    hex(c);
    say(b" EPC \0");
    hex(e);
    say(b"\n\0");
    loop {}
}

fn hex(v: u32) {
    for i in (0..8).rev() {
        let n = (v >> (4 * i) & 0xf) as u8;
        put(if n < 10 { b'0' + n } else { b'a' + n - 10 });
    }
}
