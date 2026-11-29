/* For size measurement only: a kseg0 address, where Unicorn runs it (vmcost.py). */
ENTRY(elite_enter)
SECTIONS {
  .text 0xffffffff81000000 : { *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  .data : { *(.data .data.*) }
  .bss : { *(.bss .bss.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
