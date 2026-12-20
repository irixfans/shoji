/* The unpacker sits in flash at 0x5b200, after the 512-byte descriptor tools/pack/ip27pack.py writes at 0x5b000. The gzip
   rebuild (deflate.rs) is too big to follow it before the PROM's data at 0x5e4d0, so it takes the idle run at 0x5f700
   (ip27pack.py refuses an image where pinned data is in either range). */
ENTRY(unpack)
SECTIONS {
  .text 0xc00000001fc5b200 : { KEEP(*(.text.unpack)) *(.text .text.*) }
  .deflate 0xc00000001fc5f700 : { *(.deflate .deflate.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
ASSERT(SIZEOF(.rodata) == 0 && SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "the unpacker is code only")
