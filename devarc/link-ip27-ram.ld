/* The Origin stage at the reset vector, with its code copied to RAM at start: QEMU serves a little-endian CPU's flash
   fetches one instruction per translated block, and under -icount guest time follows instructions, so code run from flash
   takes hours of host time to reach a one-second timeout. Only the vectors and the reset code stay in flash. */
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
  .text.start 0xbfc00400 : { KEEP(*(.text.start)) } > flash
  .bss (NOLOAD) : { __bss_start = .; *(.bss.perm) . = ALIGN(0x2000); *(.sbss .sbss.* .scommon .bss .bss.* COMMON) __bss_end = .; } > ram
  .text ALIGN(16) : AT(0xbfc00600) { __text_start = .; *(.text .text.*) __text_end = .; } > ram
  __text_load = LOADADDR(.text);
  .rodata ALIGN(0xbfc00600 + SIZEOF(.text), 16) : { *(.rodata .rodata.*) } > flash
  .data : { *(.data .data.* .sdata .sdata.*) } > ram
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}

/* Nothing initialises RAM from flash but the copy of .text, so nothing may live in .data. */
ASSERT(SIZEOF(.data) == 0, "firmware has initialised RAM data")
ASSERT(SIZEOF(.text.start) <= 0x200, "the reset code runs into the copy of .text")
ASSERT(__text_end < 0xa0050000, "firmware code runs into the stack")
