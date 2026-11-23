/* The 0x4d44-byte post1 segment. The entry point, the RAM address of the
   diagnostic and its flash source are where SGI's are. */
ENTRY(post1_start)

SECTIONS {
  .text.header 0xbfc04400 : { KEEP(*(.text.header)) }
  .text.main 0xbfc04448 : { KEEP(*(.text.main)) }
  .text : {
    *(.text .text.*)
    *(.rodata .rodata.*)
  }
  /* Run from RAM; copied there from a fixed flash address by the loader. */
  .diag 0xa0004000 : AT(0xbfc06fd0) {
    KEEP(*(.diag.text.entry))
    KEEP(*(.diag.text.*))
  }
  /* The segment's last word balances the body sum; the packer fills it. */
  .tail 0xbfc09140 : AT(0xbfc09140) { LONG(0) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) }
}

ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "post1 has no RAM data")
ASSERT(SIZEOF(.diag) <= 0x2150, "the diagnostic outgrew its RAM copy")
ASSERT(LOADADDR(.diag) == 0xbfc06fd0, "the diagnostic's flash source moved")
ASSERT(ADDR(.text) + SIZEOF(.text) <= 0xbfc06fd0, "post1's flash code runs into the diagnostic's copy")
