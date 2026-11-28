/* The stub puts this image at physical 0x20000; firmware data sits below it. The restart blocks
   come first in .bss, in the pages the memory list reports firmware-temporary. */
ENTRY(_start)
MEMORY {
  img (rx) : ORIGIN = 0xa0020000, LENGTH = 128K
  ram (rw) : ORIGIN = 0xa0002000, LENGTH = 0x1e000
}

SECTIONS {
  .text.reset 0xa0020000 : { KEEP(*(.text.reset)) } > img
  .text 0xa0020400 : { *(.text .text.*) } > img
  .rodata : { *(.rodata .rodata.*) } > img
  .bss (NOLOAD) : { __bss_start = .; *(.bss.perm) *(.sbss .sbss.* .scommon .bss .bss.* COMMON) __bss_end = .; } > ram
  .data : { *(.data .data.* .sdata .sdata.*) } > ram
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}

ASSERT(SIZEOF(.data) == 0, "firmware has initialised RAM data")
