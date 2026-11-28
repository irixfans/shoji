/* Stage two of the dual-order firmware segment. post1 copies the segment's chunk to RAM and jumps to its thunk,
   which branches here; the packer places the big-endian build at 0x8108044c and the little-endian one at 0x81081c00. */
ENTRY(_start)
SECTIONS {
  .text UNPACK_AT : { KEEP(*(.text.start)) *(.text .text.*) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) *(.eh_frame*) }
}
ASSERT(SIZEOF(.rodata) == 0 && SIZEOF(.data) == 0 && SIZEOF(.bss) == 0, "the unpacker is code only")
ASSERT(SIZEOF(.text) <= 0x1700, "the unpacker outgrew its slot in the staging chunk")
