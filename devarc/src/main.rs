#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

use core::arch::global_asm;

// Status.BEV set, ERL clear, CU1 on for the loaders' FPU probe; exceptions land
// in flash. The Indy has no flash: BEV stays clear and the board code puts the
// handlers in RAM. The stack sits at the top of the firmware's RAM, which .bss
// leaves free below it.
#[cfg(feature = "ip22")]
const STATUS_HI: u32 = 0x2000;
#[cfg(not(feature = "ip22"))]
const STATUS_HI: u32 = 0x2040;

global_asm!(
    ".set noreorder",
    ".section .text.reset,\"ax\"",
    ".globl _start",
    "_start:",
    "  mtc0 $zero, $13",
    "  lui $8, {status}",
    "  mtc0 $8, $12",
    "  lui $29, 0xa006",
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
    ".section .text.exc200,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".section .text.exc280,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".section .text.exc300,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".section .text.exc380,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".text",
    status = const STATUS_HI,
);

#[unsafe(no_mangle)]
extern "C" fn fw_main() -> ! {
    devarc::boot()
}

#[unsafe(no_mangle)]
extern "C" fn fw_exception() -> ! {
    let (cause, epc) = devarc::cpu::cause_epc();
    devarc::p!("\ndevarc: exception cause={:#x} epc={:#x}\n", cause, epc);
    loop {}
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    devarc::panic(info)
}
