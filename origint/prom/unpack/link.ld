/* The unpacker sits in flash at 0x5b200, after the 512-byte descriptor tools/pack/ip27pack.py writes at 0x5b000. */
ENTRY(unpack)
SECTIONS {
  .text 0xc00000001fc5b200 : { KEEP(*(.text.unpack)) *(.text .text.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
ASSERT(SIZEOF(.rodata) == 0 && SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "the unpacker is code only")
