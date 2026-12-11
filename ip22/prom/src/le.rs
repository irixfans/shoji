//! The little-endian reset path of the Indy and Indigo2 (feature `nt-handover`): it places the RAM banks at physical 0, refuses a memory
//! controller that holds none, and hands over to the layer (`handover.rs`). It cannot bring the controller up from reset (README.md).
use core::arch::{asm, global_asm};
use core::ptr::{read_volatile, write_volatile};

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
    "  lw $5, {memcfg0}($4)",
    "  lw $6, {memcfg1}($4)",
    // No valid bank: the controller was not brought up for RAM, which this image cannot do (unknown: the sizing sequence).
    "  or $7, $5, $6",
    "  lui $8, 0x2000",
    "  ori $8, $8, 0x2000",
    "  and $7, $7, $8",
    "  beqz $7, refuse_cold",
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
    // The two refusals print from flash with registers only: with no RAM there is no stack.
    "refuse_cold:",
    "  lui $4, %hi(cold_text)",
    "  b refuse",
    "  addiu $4, $4, %lo(cold_text)",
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
    "cold_text:",
    "  .asciz \"\\nshoji PROM: the memory controller holds no RAM bank: bringing it up from reset is unknown, halted\\n\"",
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

/// The four bank words as the reset path left them, in bank order.
pub fn bank_words() -> [u16; 4] {
    let (m0, m1) = unsafe { (read_volatile((MC + MEMCFG0) as *const u32), read_volatile((MC + MEMCFG1) as *const u32)) };
    [(m0 >> 16) as u16, m0 as u16, (m1 >> 16) as u16, m1 as u16]
}

pub fn flash_byte(off: u32) -> u8 {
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

/// The pages the layer reads at entry: on a restart its own marker is there and everything stays, the environment block included. On
/// a first entry the host id is 0 (unknown: the NVRAM variable is not read) and the environment seed and Express descriptor are zero.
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
        for i in 0..SEED_SIZE / 4 {
            write_volatile(word(SEED_PHYS).add(i as usize), 0);
        }
        for i in 0..5 {
            write_volatile(word(EXPRESS_PHYS).add(i), 0);
        }
    }
}

/// Leaves the PROM for `entry`. The layer sets its own Status and stack.
pub fn jump(entry: u32, arg: u32) -> ! {
    unsafe { asm!(".set noreorder", "jr $25", "nop", in("$4") arg, in("$25") entry, options(noreturn)) }
}

/// The reset path ends here, with the banks placed and a stack in RAM.
#[unsafe(no_mangle)]
extern "C" fn nt_boot() -> ! {
    unsafe {
        write_volatile(SCC_B as *mut u8, 5);
        write_volatile(SCC_B as *mut u8, 0x68);
    }
    say(b"\nshoji PROM (Indy, little-endian): handing over to the ARC layer\n\0");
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
