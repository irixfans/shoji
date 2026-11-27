/* The PROM image's free area: 1536 bytes of 0xff at offset 0x7fa00 (IP24 5.3). */
ENTRY(hook)
SECTIONS {
  . = 0xbfc7fa00;
  .text : { *(.text .text.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.MIPS.options) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.rodata*) }
}
ASSERT(SIZEOF(.text) <= 1536, "hook does not fit the PROM's free area")
