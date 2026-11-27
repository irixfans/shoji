ENTRY(_start)
SECTIONS {
  . = 0x88100000;
  .text : { *(.text._start) *(.text .text.*) *(.rodata .rodata.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.MIPS.options) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}
