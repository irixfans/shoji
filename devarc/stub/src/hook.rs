//! Replaces the stock PROM's call to its flip routine on the little-endian branch
//! of the reset path. If the hand-off block is in RAM it starts the staged layer;
//! without it, it does what the PROM did and touches nothing else. A restart keeps
//! MEMCFG in iris, so the block is where the stub left it (whether the MC's WR_ST
//! keeps it on hardware is unknown).
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

use core::arch::global_asm;

#[path = "common.rs"]
mod common;
use common::*;

global_asm!(
    ".set noreorder",
    ".set noat",
    ".text",
    ".globl hook",
    "hook:",
    "  lui $14, {handoff_hi}",
    "  lw $9, 0($14)",
    "  li $10, {magic}",
    "  bne $9, $10, 1f",
    "  nop",
    "  lw $4, 8($14)",
    "  lw $5, 12($14)",
    "  lw $6, 16($14)",
    "  lw $29, 20($14)",
    "  lw $31, 28($14)",
    "  lw $11, 24($14)",
    "  mtc0 $11, $12",
    "  lw $25, 4($14)",
    "  jr $25",
    "  nop",
    "1:",
    "  li $25, {flip}",
    "  jalr $25",
    "  nop",
    "  li $25, {cont}",
    "  jr $25",
    "  nop",
    handoff_hi = const (0xa000_0000 | HANDOFF_PHYS) >> 16,
    magic = const HANDOFF_MAGIC,
    flip = const PROM_FLIP,
    cont = const PROM_CONTINUE,
);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
