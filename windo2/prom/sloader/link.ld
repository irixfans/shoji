/* The 16 KiB first-stage segment at the reset vector. Everything the firmware,
   post1 and the exception hardware depend on sits where SGI's does. */
ENTRY(_start)
MEMORY { flash (rx) : ORIGIN = 0xbfc00000, LENGTH = 0x4000 }

SECTIONS {
  .text.start 0xbfc00000 : { KEEP(*(.text.start)) } > flash
  .text.reset 0xbfc00400 : { KEEP(*(.text.reset)) } > flash
  .text.slots 0xbfc015f0 : { KEEP(*(.text.slots)) } > flash
  .text 0xbfc01700 : { *(.text .text.*) } > flash
  .rodata : { *(.rodata .rodata.*) } > flash
  /* The segment's last word balances the body sum; the packer fills it. */
  .tail 0xbfc03ffc : { LONG(0) } > flash
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) }
}

ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "the first stage has no RAM data")
ASSERT(SIZEOF(.text.reset) <= 0x11f0, "reset code runs into the flash routines")
