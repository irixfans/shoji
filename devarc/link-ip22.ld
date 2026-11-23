/* The stub puts this image at physical 0x20000; firmware data sits below it. */
ENTRY(_start)
MEMORY {
  img (rx) : ORIGIN = 0xa0020000, LENGTH = 128K
  ram (rw) : ORIGIN = 0xa0002000, LENGTH = 0x1e000
}

SECTIONS {
  .text.reset 0xa0020000 : { KEEP(*(.text.reset)) } > img
  .text.exc200 0xa0020200 : { KEEP(*(.text.exc200)) } > img
  .text.exc280 0xa0020280 : { KEEP(*(.text.exc280)) } > img
  .text.exc300 0xa0020300 : { KEEP(*(.text.exc300)) } > img
  .text.exc380 0xa0020380 : { KEEP(*(.text.exc380)) } > img
  .text 0xa0020400 : { *(.text .text.*) } > img
  .rodata : { *(.rodata .rodata.*) } > img
  .bss (NOLOAD) : { __bss_start = .; *(.sbss .sbss.* .scommon .bss .bss.* COMMON) __bss_end = .; } > ram
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}

ASSERT(SIZEOF(.data) == 0 && SIZEOF(.sdata) == 0, "firmware has initialised RAM data")
