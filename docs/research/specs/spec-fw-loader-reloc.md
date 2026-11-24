# O2 PROM `firmware` segment (4.18): the relocatable-object loader

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the thirteen routines at `0x810217f0` to `0x81022a20` do, in our words: loading a COFF object that was linked for
no fixed address, by placing its sections, reading its relocation records and external symbols, and patching every
reference. Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, addresses are run-time
addresses) and from running the stock routines under an emulator on generated objects, with the firmware around them
replaced by scripted stand-ins. Grades: **established** = read in the instructions and reproduced by running the stock
routine against generated inputs, compared with the Rust line by line; **inferred** = what a name, field or value
means; **not run** = read in the instructions, no input reached it.

Rebuilt in `windo2/prom/firmware/src/loader_reloc.rs` (layouts in `loader_reloc_regs.rs`); its host test replays
`tests/loader_reloc_stock.txt`, recorded by `tests/record/loader_reloc.py`.

## Who calls what (established, by call sites)

The boot loader's COFF path (`0x81015818`, reached from `loadbin` at `0x81015430`) is the only caller of the entry
(`0x81022414`). It refuses the file first when the header's symbol-table pointer is zero (it prints "Cannot load and
relocate %s.", "Relocation entries found, but symbol table missing." and "File has probably been stripped." and
returns 8), picks an address range from the section sizes it read, and passes: the open file, the text address, the data
address (the text address plus the text size), the header block and the address of a word for the error code. A nonzero
return is the relocated entry address and is stored for the caller; zero makes the caller free its range and return 7.

The loader calls the ARCS Seek and Read, the DMA-aligned allocator and its free, `strcmp`, `memset` (zeroing),
`memmove`, the 32-bit byte swap, `printf` and the instruction-cache flush. Nothing here writes the console otherwise.

`VERBOSE` (word `0x810720d4`, the mirrored environment variable) turns on a running size per read. The byte-order flag
`0x81060d20` is owned by the boot loader's header reader and means "the file is of the opposite byte order from the
PROM's"; this loader only reads it, to swap the symbolic header.

## What the caller hands over (established)

The header block is the file header, the a.out header after it and a pointer to the section headers, all in memory:

| Offset | Field | Used for |
|---|---|---|
| 0x02 | number of sections (halfword) | every loop |
| 0x08, 0x0c | symbol table file pointer, symbol count | both nonzero means symbols are read |
| 0x24 | entry address | the return value, see below |
| 0x28 | text start (link address) | the return value |
| 0x4c | pointer to the section headers | all section reads |

A section header is 40 bytes: name (8), physical and virtual address (virtual at 0x0c, the link address), size (0x10),
file offset of the contents (0x14), file offset of the relocation records (0x18), relocation count (halfword, 0x20) and
flags (0x24). The loader keeps no copy; it reads the caller's memory throughout.

The return value is the text address given, plus entry, less text start (all unsigned, wrapping).

## Order of work (established)

1. The first section must be named `.text` (a string compare: a longer name such as `.text2` fails) and have a nonzero
   size. Otherwise fail with code 2. The flags of that section are not looked at here.
2. Allocate a table of one word per section (the address each was placed at), then place the sections in file order.
3. Add up the relocation counts of all sections. When the total is nonzero, allocate eight bytes a record and read them
   all in one read from the first section's relocation offset: the records of every section are expected to follow one
   another from there, in section order.
4. If the header's symbol pointer and count are both nonzero, read the symbolic header (see below) and, when it counts
   external symbols, the string table and the symbols.
5. Make every relocation record's address the address its section was placed at, then apply the records.
6. Flush the caches, free the tables, store 0 as the error code and return the entry.

A failure at any step prints the error line, stores the code, frees the tables and returns 0. Sections already placed
and relocations already applied stay in memory.

## Placing sections (`0x810218e8`; established)

The flags of each section, with bit 29 (relocation count overflow) cleared, pick what happens:

| Flags | Kind | Where it goes |
|---|---|---|
| 0x20 | text | read at the text cursor; the cursor moves on by the size |
| 0x100 or 0x40 | read-only data, data | read at the data cursor; the cursor moves on |
| 0x80 | bss | the data cursor, cleared for its size; the cursor moves on |
| anything else | | print `\nUnexpected section "`, the name of the type, `"\n`, fail with 8 |

The data cursor is shared by all three data kinds, so they follow one another in section order. Each read seeks to the
section's file offset first (a 64-bit position that is the offset sign-extended: an offset with the top bit set seeks
with a high word of all ones). With `VERBOSE`, the size is printed before each of the four kinds, as `%d+`.

The index of the last section of each kind (text, read-only data, data, bss) is kept in four halfwords that outlive the
load. A file with no section of a kind leaves the index the previous load set (zero at start), and a later relocation
to that kind uses it: stock then reads table slots the file has no section for. Kept as stock does. The index is read
back sign-extended from the halfword.

The names of section types are printed for the error above by `0x81022850`: the values 0, 1, 2, 4, 8, 0x10, 0x20,
0x40, 0x80, 0x100, 0x200, 0x400, 0x800, `0x08000000`, `0x10000000`, `0x20000000`, `0x40000000` and `0x80000000` have
a name of the form `STYP_...` (`S_NRELOC_OVFL` for bit 29); every other value, a combination included, prints `UNKNOWN
SECTION TYPE`. Recorded for every value 0 to 69, every power of two and a set of larger values.

## Symbols (`0x81021b48`; established)

The symbolic header is 96 bytes read at the header's symbol pointer. A buffer for it is allocated and never freed (kept:
the log of every scenario with symbols shows the allocation with no matching free). Four of its words matter, by byte
offset: 0x40 the size of the external string table, 0x44 its file offset, 0x58 the number of external symbols, 0x5c the
offset of the symbols. With the byte-order flag set the four are byte-swapped first. A count of zero ends the symbol
work, with no allocation.

Otherwise it allocates 20 bytes a symbol (a symbol is 16 bytes in the file) and the string size, reads the strings then
the symbols (verbose prints the string size as `%d+` and the symbol bytes as `%d`).

A symbol is four words. The second is the offset of its name in the string table, the third its value and the fourth
holds the storage class in bits 25 to 21. The first is not used.

## Relocation records (`0x810222d8`, `0x81021d88`; established)

A record is two words: the address of the field to patch, then a word whose bit 0 is the external flag, bits 5 to 1 the
type and bits 31 to 8 an index (bits 7 and 6 are ignored). The address in the file is the link address; the first
step subtracts, from every record of a section, how far that section moved (link address less the address it was
placed at), so records then hold real addresses. Records are walked in file order, section by section.

For each record the loader first works out an adjustment, then applies it:

- **External flag clear:** the index names a kind of section, and the adjustment is how far that kind moved. 1 is text,
  2 read-only data, 3 data, 6 bss, through the kind indexes above; 0 and anything of 10 or more adjust by nothing. 7
  (the init section) fails with 3 and 4, 5, 8 and 9 (the small-data and literal sections) fail with 4.
- **External flag set:** the index names a symbol. With no symbol table loaded the loader prints `\nUndefined external
  symbol, binary is stripped.\n` and fails with 18. Otherwise the storage class decides: class 0 adjusts by nothing,
  1, 2, 3 and 15 (text, data, bss, read-only data) by the symbol's value plus how far that kind moved, class 5 by the
  value alone. Class 6 (undefined) prints `\nUndefined external symbol "%s"\n` with the name and fails with 18; 13 and
  14 print `\nUnexpected storage class scSData or scSBss\n` and fail with 17. Every other class (4, 7 to 12, 16 to
  31) prints `\nUnexpected storage class `, the class name, ` \n` and fails with 17. Names are printed for classes 0 to
  23 and `Unknown` above that. A symbol index past the table reads whatever follows it.

An adjustment of zero ends the record, before its type is looked at: a global-pointer reference to an unmoved
section is not an error. Otherwise by type:

| Type | Effect on the field at the record's address |
|---|---|
| 1 half | add the adjustment to the halfword |
| 2 word | add to the word |
| 3 jump | see below |
| 4 high half | see below |
| 5 low half | add to the halfword at offset 2 (a plain add; no carry into the high half) |
| 6, 7 | fail with 15 (global-pointer relative) |
| 0 and 8 to 31 | nothing |

**Jump.** The 26-bit target field of the instruction, shifted left two, gives a byte target. For a record with the
external flag clear, its 256 MiB region comes from the record's address less the adjustment (the link-time address);
for an external one the region is zero. The adjustment is added. The result must be word aligned and in the same 256 MiB
region as the record's address plus four, otherwise fail with 11. The target is stored back, shifted, into the field with
the opcode kept. The stock comparison uses the record's address plus four, not the address itself: no test input has a
record within four bytes of a region boundary, so the `+ 4` is read from the instructions and not run.

**High half.** The record after this one is required to be a low-half (type 5) record, and this record must not be the
last of its section's records: otherwise fail with 1. Nothing checks that the second record names the same symbol, and
the next record may belong to the next section's records or be whatever follows the table (the stock checks only that
the current record is before the section's end). The loader forms the 32-bit value (high half of the field at this
record's address, shifted up) plus the sign-extended low half of the field at the *next* record's address, plus the
adjustment, and stores back its high half rounded: one more when bit 15 of the sum is set. The low-half record is
then applied on its own, with its own adjustment.

## Errors (established)

The failure line is `Relocation error: "`, the text of the code, then `" \n`; the code is then stored for the caller. The text is looked up by `0x8102272c` in a table of 18, one for each code 1 to 18, and `unknown error message`
otherwise. Codes the loader produces: 1 (high/low pairing), 2 (no `.text`), 3 (init section), 4 (small-data sections),
6 (seek), 8 (unexpected section type), 9 (allocation), 10 (read, or fewer bytes than asked), 11 (jump), 15 (global
pointer), 17 (storage class), 18 (undefined). The table also has texts for 5, 7, 12, 13, 14 and 16 that no path prints:
code 7 is reported by the cleanup if a word of the load record (never written) is positive. Printing is recorded for
each text by calling the routine directly.

Stock leaves a failed step by a long jump to a `setjmp` at the top of the entry routine; the jump never leaves this
module's frames, so the Rust returns the failure. Allocation, read and seek failures each fail the load with their code.

## Quirks kept (established unless noted)

- `.text` is matched by name only; the flags then decide how it is placed.
- The kind indexes persist across loads (above).
- The symbolic-header buffer leaks.
- Relocation counts of all sections are summed and read in one block from the first section's offset.
- Zero adjustment short-circuits the type, so unsupported types do nothing to an unmoved reference, and a high-half
  record with no adjustment is not paired.
- A high-half record reads the next record without checking it is in the table.
- A word read as a seek position is sign-extended: offsets of 2 GiB and up seek with a high word of `0xffffffff`.
- Not reproduced: the 0xe8-byte record the stock keeps on its stack (the Rust holds the same fields as variables) and
  the word in it that the cleanup tests for a pending error, which nothing writes. A table of 32 words at `0x810623e8` that the stock reads for classes with no jump-table entry
  (the default case above) is never written by any instruction (a scan of the segment for stores and address
  constants found none), so it reads as zero and the Rust takes the default without it. Software expectation: the
  zero-filled memory after the segment's data.

## What was run

`tests/record/loader_reloc.py` runs stock `0x81022414` under Unicorn (a MIPS64 core, big-endian) on 142 scenarios,
each a generated object plus the scripted firmware around it; `strcmp`, `memset`, `memmove`, the byte swap, the sign
extension and `setjmp`/`longjmp` are the segment's own code. The stand-ins (ARCS read and seek, allocator and free,
`printf`, the cache flush) log every call. The scenarios cover: every section kind, and 17 flag values for a second section that the loader refuses or accepts; a section order where data comes first; both layouts of where sections are placed (moved and already in place);
relocation types 0 to 9, 15, 16 and 31; internal indexes 0 to 10 and 0xffff; the external
classes 0 to 31 one by one; the jump region, alignment and external forms; paired and unpaired high halves, with a
carry, with the pair split by other records, at the end of a section and with the next section's record; global-pointer
types with and without an adjustment; a missing symbol pointer, a zero symbol count and an index past the table; the
byte-order flag; `VERBOSE`; a failure of each of the first seven allocations, each of the first eight reads, short
reads and seeks; a negative file offset; a header with no sections; two loads in a row, with and without a failure. The
three print routines were also called directly, for every error code, class and section type up to a little past
their tables and a set of larger values.

The host test replays each scenario on the Rust with the same stand-ins and compares the return value, the error word,
the log, the placed memory and the kind indexes. Changing the carry of the high half, the storage class a kind comes
from, the order tables are freed in, the byte swap or a failure code makes it fail.

## Not run, read only

- The `+ 4` in the jump region check (above).
- Section counts that need the kind index to be negative as a signed halfword (more than 32767 sections).
- Class 4, 7 to 12 and 16 to 31 with the table of 32 words above nonzero.
- The cleanup's pending-error path (code 7).
- Real files: nothing here was run on an object a toolchain produced.
