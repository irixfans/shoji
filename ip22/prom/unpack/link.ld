/* The unpacker sits in flash behind its 0x40-byte descriptor, at the uncached alias the reset path runs at. */
ENTRY(_start)
SECTIONS {
  .text DESC_AT + 0x40 : { KEEP(*(.text.start)) *(.text .text.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.MIPS.options) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
ASSERT(SIZEOF(.rodata) == 0 && SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "the unpacker is code only")
ASSERT(SIZEOF(.text) <= 0x1800, "the unpacker outgrew its room before the end of the PROM's code")
