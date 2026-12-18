/* The hook sits in flash at the uncached alias, with its text in the same section: it runs from flash and reads its console lines there. */
ENTRY(os_type_hook)
SECTIONS {
  .text HOOK_AT : { KEEP(*(.text.start)) *(.text .text.*) *(.rodata .rodata.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.MIPS.options) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
ASSERT(SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "the hook is code and constants only")
ASSERT(SIZEOF(.text) <= 0x1800, "the hook outgrew its room in the flash")
