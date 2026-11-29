/* The 0x5fffc-byte firmware segment. post1 copies three chunks of it to RAM
   and jumps to the start of the first, so the chunk lengths and the 8- and
   0x10-byte shifts of the file offsets are SGI's: a chunk's file offset is its
   address less 0x81000000, plus 8 (read-only data) or 0x10 (data). The record
   words {address, length} sit in front of each chunk; the packer fills the
   header balance word and the last word. */
ENTRY(fw_start)

SECTIONS {
  .text.header 0x81000000 : AT(0x81000000) { KEEP(*(.text.header)) }
  .text.entry 0x81000048 : AT(0x81000048) { KEEP(*(.text.entry)) }
/*LE_LOW*/
  /* The cache routines sit where SGI's do: one `cache` operand is the address of the flush loop. */
  .text.cacheops 0x81006518 : AT(0x81006518) { KEEP(*(.text.cacheops)) }
  /* Only the `fixture` build has these: the second platform file does not fit the first chunk. */
  .text.altcopy 0x810a0000 : AT(0x810a0000) { *(.text.*ip32_alt_copy*) }
  .text 0x81006a50 : AT(0x81006a50) { *(.text .text.*) }

  /* The records are file bytes only: the loader reads them from the segment and
     never copies them, so their addresses are parked out of the way. */
  .rodata.record 0x81070000 : AT(0x81048e70) {
    BYTE((0x81048e70) >> 24) BYTE(((0x81048e70) >> 16) & 0xff) BYTE(((0x81048e70) >> 8) & 0xff) BYTE((0x81048e70) & 0xff) BYTE((0xb290) >> 24) BYTE(((0xb290) >> 16) & 0xff) BYTE(((0xb290) >> 8) & 0xff) BYTE((0xb290) & 0xff)
  }
  .rodata 0x81048e70 : AT(0x81048e78) { *(.rodata .rodata.*) }

  .data.record 0x81070010 : AT(0x81054108) {
    BYTE((0x81054100) >> 24) BYTE(((0x81054100) >> 16) & 0xff) BYTE(((0x81054100) >> 8) & 0xff) BYTE((0x81054100) & 0xff) BYTE((0xbee0) >> 24) BYTE(((0xbee0) >> 16) & 0xff) BYTE(((0xbee0) >> 8) & 0xff) BYTE((0xbee0) & 0xff)
  }
  .data 0x81054100 : AT(0x81054110) { *(.data .data.*) }

  .tail 0x81070020 : AT(0x8105fff0) { BYTE((0x81000000) >> 24) BYTE(((0x81000000) >> 16) & 0xff) BYTE(((0x81000000) >> 8) & 0xff) BYTE((0x81000000) & 0xff) LONG(0) LONG(0) }

  /* Zeroed at entry, not part of the segment. */
  /* The CPU record and register frame, where SGI's are: the report prints the addresses. */
  .gpda 0x81061838 (NOLOAD) : { KEEP(*(.gpda)) }
  .exc_save 0x81061d20 (NOLOAD) : { KEEP(*(.exc_save)) }
  /* Statics too big to fit below .exc_save: the display record. */
  .bss.late 0x81061d28 (NOLOAD) : { *(.bss.late) }
  .bss 0x81060000 (NOLOAD) : { *(.bss .bss.* COMMON) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.gnu.attributes) *(.comment) *(.pdr) *(.mdebug*) *(.got) }
}

ASSERT(ADDR(.text.entry) + SIZEOF(.text.entry) <= 0x81006518, "entry code runs into the cache routines")
ASSERT(ADDR(.text.cacheops) + SIZEOF(.text.cacheops) <= 0x81006a50, "cache routines outgrew their range")
ASSERT(ADDR(.text) + SIZEOF(.text) <= 0x81048e70, "code runs past the first chunk")
ASSERT(ADDR(.rodata) + SIZEOF(.rodata) <= 0x81054100, "read-only data runs past its chunk")
ASSERT(ADDR(.data) + SIZEOF(.data) <= 0x8105ffe0, "initialised data runs past its chunk")
ASSERT(ADDR(.gpda) + SIZEOF(.gpda) <= 0x81061d20, "the exception record runs into the save word")
ASSERT(ADDR(.bss) + SIZEOF(.bss) <= 0x81061838, "RAM statics run into the exception record")
ASSERT(ADDR(.bss) + SIZEOF(.bss) <= 0x81072120, "RAM statics run into the heap's fixed addresses")
ASSERT(ADDR(.bss.late) + SIZEOF(.bss.late) <= 0x81072120, "late RAM statics run into the heap's fixed addresses")
