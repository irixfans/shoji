/* The 16 KiB first-stage segment at the reset vector (SHIFT is 0: the dual-order image moves the little-endian copy, see build.rs). Everything the firmware,
   post1 and the exception hardware depend on sits where SGI's does. build.rs
   defines ARCS_SLOTS: where the firmware patches in its five routines (4.8 and 4.18 differ). */
ENTRY(_start)
MEMORY { flash (rx) : ORIGIN = 0xbfc00000 + SHIFT, LENGTH = 0x4000 }

SECTIONS {
  .text.start 0xbfc00000 + SHIFT : { KEEP(*(.text.start)) } > flash
  .text.reset 0xbfc00400 + SHIFT : { KEEP(*(.text.reset)) } > flash
  .text.slots ARCS_SLOTS : { KEEP(*(.text.slots)) } > flash
  .text ARCS_SLOTS + 0x110 : { *(.text .text.*) } > flash
  .rodata : { *(.rodata .rodata.*) } > flash
  /* The segment's last word balances the body sum; the packer fills it. */
  .tail 0xbfc03ffc + SHIFT : { LONG(0) } > flash
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) }
}

ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "the first stage has no RAM data")
ASSERT(SIZEOF(.text.reset) <= ARCS_SLOTS - 0xbfc00400 - SHIFT, "reset code runs into the flash routines")
