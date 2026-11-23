//! Replaces the stock PROM's call to its flip routine on the little-endian branch
//! of the reset path. It rewrites MEMCFG (a warm restart may reset it), then
//! starts the staged layer if the hand-off block is there; without it, it does
//! what the PROM did. The CPU is little-endian by now, so MC registers are
//! addressed at the even word.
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
    "  lui $8, 0xbfa0",
    "  li $9, {memcfg0}",
    "  sw $9, 0xc0($8)",
    "  li $9, {memcfg1}",
    "  sw $9, 0xc8($8)",
    "  lui $8, {handoff_hi}",
    "  lw $9, 0($8)",
    "  li $10, {magic}",
    "  bne $9, $10, 1f",
    "  nop",
    "  lw $4, 8($8)",
    "  lw $5, 12($8)",
    "  lw $6, 16($8)",
    "  lw $29, 20($8)",
    "  lw $31, 28($8)",
    "  lw $11, 24($8)",
    "  mtc0 $11, $12",
    "  lw $25, 4($8)",
    "  jr $25",
    "  nop",
    "1:",
    "  li $25, {flip}",
    "  jalr $25",
    "  nop",
    "  li $25, {cont}",
    "  jr $25",
    "  nop",
    memcfg0 = const MEMCFG0,
    memcfg1 = const MEMCFG1,
    handoff_hi = const (0xa000_0000 | HANDOFF_PHYS) >> 16,
    magic = const HANDOFF_MAGIC,
    flip = const PROM_FLIP,
    cont = const PROM_CONTINUE,
);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
