/* Entered from the chain loader's boot block: the layer is staged in RAM by the shim, after the
   4 KiB saved-data record (chainload::ip27). Firmware data sits below it, as at the reset vector. */
ENTRY(_start)
MEMORY {
  img (rx) : ORIGIN = 0xa0411000, LENGTH = 0x3f000
  ram (rw) : ORIGIN = 0xa0002000, LENGTH = 0x5e000
}

SECTIONS {
  .text.reset 0xa0411000 : { KEEP(*(.text.reset)) } > img
  .text : { *(.text .text.*) } > img
  .rodata : { *(.rodata .rodata.*) } > img
  .bss (NOLOAD) : { __bss_start = .; *(.bss.perm) . = ALIGN(0x2000); *(.sbss .sbss.* .scommon .bss .bss.* COMMON) __bss_end = .; } > ram
  .data : { *(.data .data.* .sdata .sdata.*) } > ram
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}

/* Nothing initialises RAM from the image, so nothing may live in .data. */
ASSERT(SIZEOF(.data) == 0, "firmware has initialised RAM data")
ASSERT(__bss_end < 0xa0050000, "firmware data runs into the stack")
