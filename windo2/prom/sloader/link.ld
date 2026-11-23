/* The 16 KiB first-stage segment at the reset vector. Everything the firmware,
   post1 and the exception hardware depend on sits where SGI's does. build.rs
   defines ARCS_SLOTS: where the firmware patches in its five routines (4.8 and 4.18 differ). */
ENTRY(_start)
MEMORY { flash (rx) : ORIGIN = 0xbfc00000, LENGTH = 0x4000 }

SECTIONS {
  .text.start 0xbfc00000 : { KEEP(*(.text.start)) } > flash
  .text.reset 0xbfc00400 : { KEEP(*(.text.reset)) } > flash
  .text.slots ARCS_SLOTS : { KEEP(*(.text.slots)) } > flash
  .text ARCS_SLOTS + 0x110 : { *(.text .text.*) } > flash
  .rodata : { *(.rodata .rodata.*) } > flash
  /* The segment's last word balances the body sum; the packer fills it. */
  .tail 0xbfc03ffc : { LONG(0) } > flash
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) }
}

ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "the first stage has no RAM data")
ASSERT(SIZEOF(.text.reset) <= ARCS_SLOTS - 0xbfc00400, "reset code runs into the flash routines")
