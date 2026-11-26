/* A segment of the O2 PROM image: the PROM copies its body to 0xa1480000, where it runs. Data is below that, above the
   PROM's heap; both are in pages the memory list reports firmware-permanent. */
ENTRY(layer_entry)
MEMORY {
  code (rx)  : ORIGIN = 0xa1480000, LENGTH = 0x40000
  ram (rw)   : ORIGIN = 0xa1400000, LENGTH = 0x100000
}

SECTIONS {
  .text : { *(.text.entry) *(.text .text.*) } > code =0
  .rodata : { *(.rodata .rodata.*) } > code
  .bss (NOLOAD) : { __bss_start = .; *(.bss.perm) . = ALIGN(8); *(.sbss .sbss.* .scommon .bss .bss.* COMMON) __bss_end = .; } > ram
  .data : { *(.data .data.* .sdata .sdata.*) } > ram
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}

/* Nothing initialises RAM from flash, so nothing may live in .data. */
ASSERT(SIZEOF(.data) == 0, "the layer has initialised RAM data")
