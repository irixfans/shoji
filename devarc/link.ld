/* Flash at the reset vector (KSEG1), firmware data in RAM above the SPB page. */
ENTRY(_start)
MEMORY {
  flash (rx) : ORIGIN = 0xbfc00000, LENGTH = 512K
  ram (rw)   : ORIGIN = 0xa0002000, LENGTH = 0x3e000
}

SECTIONS {
  .text.reset 0xbfc00000 : { KEEP(*(.text.reset)) } > flash
  .text.exc200 0xbfc00200 : { KEEP(*(.text.exc200)) } > flash
  .text.exc280 0xbfc00280 : { KEEP(*(.text.exc280)) } > flash
  .text.exc300 0xbfc00300 : { KEEP(*(.text.exc300)) } > flash
  .text.exc380 0xbfc00380 : { KEEP(*(.text.exc380)) } > flash
  .text 0xbfc00400 : { *(.text .text.*) } > flash
  .rodata : { *(.rodata .rodata.*) } > flash
  .bss (NOLOAD) : { __bss_start = .; *(.sbss .sbss.* .scommon .bss .bss.* COMMON) __bss_end = .; } > ram
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}

/* Nothing initialises RAM from flash, so nothing may live in .data. */
ASSERT(SIZEOF(.data) == 0 && SIZEOF(.sdata) == 0, "firmware has initialised RAM data")
