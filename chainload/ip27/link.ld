/* A big-endian ELF64 the PROM loads at physical 0x400000 (xkphys). The image is small: it stays well
   under the staging area. The staging area (the saved-data record at 0x410000 and the layer at
   0x411000, chainload::ip27), the shim's 16 MiB heap (a full reflash holds the image, the old area, the new one and
   two reads of the saved copy, each up to 2 MiB) and its stack are plain RAM past the image, not part of it: a
   loader that is asked for a large zero-filled segment times out on the Origin's SCSI path. */
ENTRY(_start)
SECTIONS {
  . = 0xa800000000400000;
  .text : AT(0x400000) { *(.text._start) *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  .data : { *(.data .data.* .sdata .sdata.*) }
  .bss : { *(.sbss .sbss.* .scommon .bss .bss.* COMMON) }
  __arena_start = 0xa800000000450000;
  __arena_end = 0xa800000001450000;
  __stack_top = 0xa800000001460000;
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.MIPS.options) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) }
}
ASSERT(. < 0xa800000000410000, "the shim runs into the staging area")
