/* Flash at the reset vector (KSEG1), firmware data in RAM above the SPB page. The restart blocks
   come first in .bss, in the two pages the memory list reports firmware-permanent. The PROM's env
   segment owns the flash from 0x4000 to 0x43ff, so the code starts after it. */
ENTRY(_start)
MEMORY {
  flash (rx) : ORIGIN = 0xbfc00000, LENGTH = 512K
  ram (rw)   : ORIGIN = 0xa0002000, LENGTH = 0x5e000
}

SECTIONS {
  .text.reset 0xbfc00000 : { KEEP(*(.text.reset)) } > flash
  .text.exc200 0xbfc00200 : { KEEP(*(.text.exc200)) } > flash
  .text.exc280 0xbfc00280 : { KEEP(*(.text.exc280)) } > flash
  .text.exc300 0xbfc00300 : { KEEP(*(.text.exc300)) } > flash
  .text.exc380 0xbfc00380 : { KEEP(*(.text.exc380)) } > flash
  .text 0xbfc04400 : { *(.text .text.*) } > flash
  .rodata : { *(.rodata .rodata.*) } > flash
  .bss (NOLOAD) : { __bss_start = .; *(.bss.perm) . = ALIGN(0x2000); *(.sbss .sbss.* .scommon .bss .bss.* COMMON) __bss_end = .; } > ram
  .ramtext ALIGN(16) : { __ramtext_start = .; KEEP(*(.ramtext)) __ramtext_end = .; } > ram AT > flash
  __ramtext_load = LOADADDR(.ramtext);
  .data : { *(.data .data.* .sdata .sdata.*) } > ram
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}

/* Nothing initialises RAM from flash, so nothing may live in .data. */
ASSERT(SIZEOF(.data) == 0, "firmware has initialised RAM data")
ASSERT(__ramtext_end < 0xa0050000, "firmware data runs into the stack")
