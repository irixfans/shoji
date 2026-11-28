/* One 512 KiB flash part at the reset vector, KSEG1 so it runs uncached. */
ENTRY(_start)
MEMORY { flash (rx) : ORIGIN = 0xbfc00000, LENGTH = 512K }

SECTIONS {
  .text.reset 0xbfc00000 : { KEEP(*(.text.reset)) } > flash
  /* BEV general exception vector. */
  .text.exc 0xbfc00380 : { KEEP(*(.text.exc)) } > flash
  .text 0xbfc00400 : { *(.text .text.*) } > flash
  .rodata : { *(.rodata .rodata.*) } > flash
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}

/* Nothing initialises RAM, so nothing may live there. */
ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "firmware has RAM data")
