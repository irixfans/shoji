/* Functions only, one after another from 0x80100000; the Unicorn harness (../decode_cost.py) calls them by symbol. */
ENTRY(lz122)
SECTIONS {
  .text 0x80100000 : { KEEP(*(.text .text.*)) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
ASSERT(SIZEOF(.rodata) == 0 && SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "code only")
