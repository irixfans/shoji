/* For size measurement only: where the unpacker of ip27/prom/unpack sits. */
ENTRY(elite_enter)
SECTIONS {
  .text 0xc00000001fc5b200 : { *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  .data : { *(.data .data.*) }
  .bss : { *(.bss .bss.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
