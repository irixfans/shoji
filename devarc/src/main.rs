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

#[cfg(feature = "ip27")]
const IP27: u32 = 1;
#[cfg(not(feature = "ip27"))]
const IP27: u32 = 0;

#[cfg(feature = "origin2000")]
const O2K: u32 = 1;
#[cfg(not(feature = "origin2000"))]
const O2K: u32 = 0;

global_asm!(
    ".set noreorder",
    ".section .text.reset,\"ax\"",
    ".globl _start",
    "_start:",
    "  mtc0 $zero, $13",
    "  lui $8, {status}",
    "  mtc0 $8, $12",
    // IP27: a processor whose PI_CPU_NUM is not 0 parks instead of running the loader
    // (the Hub register is read through the KX window, 0x9200_0000_0000_0000 | pa). On the
    // Origin 2000 every node's first processor reads 0, so only the node in slot 1 (slot
    // identity 7 in MD_SLOTID_USTAT, the eight-processor module's first slot) runs it; $14
    // says whether this processor is on another node.
    ".if {ip27}",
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
    "  move $14, $0",
    ".if {o2k}",
    "  lui $11, 0x9200",
    "  dsll32 $11, $11, 0",
    "  lui $13, 0x0122",
    "  ori $13, $13, 0x48",
    "  or $11, $11, $13",
    "  ld $13, 0($11)",
    // a little-endian processor reads a Hub doubleword byte-swapped: the low byte is the top one
    "  dsrl32 $13, $13, 24",
    "  andi $13, $13, 7",
    "  xori $14, $13, 7",
    "  or $12, $12, $14",
    ".endif",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  bnez $12, secondary",
    "  nop",
    ".endif",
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
    // Wait for the SPB's restart blocks, take the second, mark it ready and wait for the HAL to
    // set ProcessorStart (bit 8 of BootStatus). It then loads a0 and the entry address from the
    // save area and jumps there with interrupts off, in kernel mode with the FPU on.
    ".if {ip27}",
    "secondary:",
    // On another node this processor's low 64 MiB is its own node's memory until its Hub has a
    // node number (the master's vector write) and the cached alias (PI_CALIAS_SIZE) is off.
    ".if {o2k}",
    "  beqz $14, 4f",
    "  nop",
    "  lui $9, 0x2040",
    "  ori $9, $9, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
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
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  move $14, $0",
    "4:",
    ".endif",
    "  lui $9, 0xa000",
    "  ori $9, $9, 0x1000",
    "  lw $10, 0($9)",
    "  lui $11, 0x5343",
    "  ori $11, $11, 0x5241",
    "  bne $10, $11, secondary",
    "  nop",
    "  lw $10, 12($9)",
    "  beqz $10, secondary",
    "  nop",
    "  lw $10, 12($10)",
    "  beqz $10, secondary",
    "  nop",
    "  lw $11, 28($10)",
    "  ori $11, $11, 0x40",
    "  sw $11, 28($10)",
    "3: lw $11, 28($10)",
    "  andi $11, $11, 0x100",
    "  beqz $11, 3b",
    "  nop",
    "  lw $4, 40($10)",
    "  lw $9, 44($10)",
    "  lui $8, 0x2000",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $9",
    "  nop",
    ".endif",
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
    ip27 = const IP27,
    o2k = const O2K,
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
