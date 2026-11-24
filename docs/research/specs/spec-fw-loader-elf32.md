# O2 PROM `firmware` segment (4.18): the 32-bit ELF loader

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the sixteen routines at `0x8102bfb0` to `0x8102e30c` do, in our words: reading the rest of an ELF32 file header,
loading an executable by its program headers, loading a relocatable object by its section headers and applying its MIPS
relocations. Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, addresses are
run-time addresses) and from running the stock routines under an emulator on generated files, with the firmware around
them replaced by scripted stand-ins. Grades: **established** = read in the instructions and reproduced by running the
stock routine against generated inputs, compared with the Rust line by line; **inferred** = what a name, field or value
means; **not run** = read in the instructions, no input reached it.

Rebuilt in `windo2/prom/firmware/src/loader_elf32.rs` (layouts in `loader_elf32_regs.rs`); its host test replays
`tests/loader_elf32_stock.txt`, recorded by `tests/record/loader_elf32.py`. A near copy of this code for ELF64 sits at
`0x81032e00` and is described with that module.

## Who calls what (established, by call sites)

The boot loader's file loader (`loadbin`, `0x81014e24`) opens the file, reads five bytes, and when they are `7f 'E' 'L'
'F' <class>` hands class 1 to the entry here (`0x8102d308`: file name, descriptor, where to put the entry address, the
header buffer) and class 2 to the 64-bit loader. It frees the header buffer afterwards. Nothing else calls these
routines. The loader calls: the ARCS Open, Read, Seek and Close, the file-table lookup, the memory allocator
(DMA-aligned), `memmove`, a zeroing `memset`, `strcmp`, the 64-bit arithmetic shift, `printf`, the console `putchar`,
the loader's error line (`0x81015e2c`: file name, then a message and two arguments), the loader's list-initialisation
routine (`0x81014de0`: first and last byte of the image), the instruction cache flush, `setenv` and three memory
questions (`0x8103f830`, `0x8103f8b4`, `0x81039980`, see below).

Flags: `DEBUG` (word `0x810720d0`) turns on the progress text; `VERBOSE` (`0x810720d4`) prints a running size per
segment. Both are the mirrored environment variables.

## The file header (established)

The loader keeps the 52 bytes of the header as stored, big-endian, at the buffer the caller gave: it reads the 47 bytes
after the five already read and sets its idea of the file position to 0x34. It reads fields as big-endian words and
halfwords straight from memory. It checks only what `loadbin` checked (magic and class); it does not look at the byte
order, machine, version or header size. A little-endian file therefore reads as garbage fields (a type of `0x0200`
is refused with 15); a file for another machine loads.

| Offset | Field | Used for |
|---|---|---|
| 0x10 | type (halfword) | 2 executable, 1 relocatable, anything else: close, return 15 |
| 0x18 | entry | stored back, see below |
| 0x1c, 0x20 | program and section header table file offsets | |
| 0x2a, 0x2c | program header size and count | the table is read as size times count; the walk steps 0x20 |
| 0x2e, 0x30 | section header size and count | same |

A short read of the 47 bytes (or any failure) prints "Problem reading ELF header, err %d cnt %d." with the read's
status and count, closes the file and returns the **read's status** (0 for a short read that succeeded, which the
boot loader takes for success; established).

If the program header table is non-empty, it is read into a new buffer (error: close the file, return 16 with no
message when there is no memory; a read error closes the file, frees the buffer and returns the read's error). With
`DEBUG` the headers are listed (type, offset, vaddr, file and memory size, flags, alignment).

## Reading a structure (`0x8102bfb0`; established)

`read_at(path, fd, count, offset, dest)`: the loader's one way to get bytes. It keeps the position after its last
read (word `0x8106f8c0`, 0x34 after the header). When the file's driver is the TFTP filesystem driver
(`0x81029cd8`) and the request is before that position it cannot seek back: with `VERBOSE` off for the moment it
closes the file and opens the path again (mode 0), replaces the descriptor and zeroes the position, and failing that
says "Error reopening file in reverse seek." and returns Open's error. Any other file, or a later offset, is
sought to when the offset differs from the position ("Error seeking to %d."), then read. A read error says "Problem
reading ELF structure at offset %d." and returns the read's error; a short read says "Problem reading ELF structure.
%d read of %d." and returns 8. On success the position is offset plus count. A descriptor with no table entry returns
4 (checked before the reopen test). With `DEBUG` it prints where it loads, "got iob" and the reopen notice.

`read_alloc` (`0x8102c1c8`) allocates `count` bytes (DMA-aligned) and calls `read_at`; no memory returns 16 with the
pointer left 0.

## Executables (`0x8102c228`; established)

For each program header of type 1 (the others are skipped; the walk is by count, from the header, re-read after each
segment):

1. The address is masked to a physical one; the memory size must fit a free memory area (`0x8103f8b4`: the start is at or above a free descriptor's start and the descriptor is at least that long), else the
   message "Text start 0x%x, size 0x%x doesn't fit in a FreeMemory area.", close the file, free the headers, return 16.
2. The unmasked address and memory size must lie in a free descriptor (`0x81039980` answers non-zero when no
   descriptor holds the range or the one that does is not free; an address outside the two direct windows answers 0), else the "Range check failure" message, free the headers, close, return 16 (the two cleanups are in
   the other order).
3. With `VERBOSE` and a non-empty file part, prints the file size, a `+` before every one but the first.
4. A segment whose file offset is 0 starts with the file's own header: up to 0x34 bytes of it (fewer when the file size
   is smaller) are copied to the segment's start, and when that count equals the program header offset the table
   follows (as much as the file size allows, at most size times count bytes). The rest is read from the file at the
   offset the copied bytes make up (otherwise the segment's file offset) into the address after them.
5. Bytes from the file size up to the memory size are zeroed (`+%d` with `VERBOSE`), at file size plus the **unmasked**
   address; a negative difference (memory size below file size) is skipped.
6. Tracks the lowest physical address and the highest physical end minus one. `DEBUG` prints "loaded segment %d at %x,
   length %x".

Afterwards: `VERBOSE` prints the entry; the entry is stored to the caller's pointer; the headers are freed and the
file closed; the variable `kernname` is set to the file name; the cache flush; `DEBUG` prints "list init %x %x %x"
(lowest, highest, difference); the loader's list-initialisation routine is called with lowest and highest and its
value returned. With no loadable segment that is `0xffffffff` and 0. (The program headers' flags are not used.)

## Relocatable objects (`0x8102c714`; established)

The file must have no program headers ("Elf Program header shows some segments in a relocatable file.", 4). Then:

1. A table of 16 bytes a section, zeroed, is allocated (the static `0x81071860`; "Ran out of memory." and 16 when
   none), and the section header table is read into a new buffer. A failure here frees that buffer, closes the file
   and returns at once, without the final clean-up; the table is not freed. (`VERBOSE` prints the byte count.)
2. The image size is the sum over the allocated sections of type 1 or 8 of size plus alignment minus 1. The
   largest free memory descriptor (`0x8103f830`: the type 3 descriptor with the most pages) gives the end of the
   area; the image goes at that end minus the size, and it must fit (`0x8103f8b4`; else 16 and the usual message, or
   "No free memory descriptors available." when there is none).
3. Each allocated section in order is placed at the running address (KSEG0 form) rounded up to its alignment, with the
   rounding by `(a + align - 1) & ~(align - 1)` on the low word and the high word cleared (an alignment of 0 puts the
   section at address 0). The first executable section sets a flag and records its address (see Quirks). A no-bits
   section is cleared; others are read from the file ("Load failed from offset %d."). The table gets the address pair
   (high word at +8, low at +12); the running address advances by the section size.
4. For each relocation section (type 4 with addends, 9 without) whose target section was placed: its entries are read
   into a new buffer; the target's symbol table and the string table the symbol table names are loaded once and kept
   until another is needed (the previous one freed unless it was placed), "String table load failed." and
   "Symbol table load failed."; the entry symbol is looked for once; the entries are applied; failure prints
   "Relocation failed." with the code. The relocation buffer is freed.
5. Clean-up: `DEBUG` prints "err is 0x%x"; the section header buffer and the table are freed; the relocation, symbol
   and string buffers are freed (see Quirks for which section is consulted), the file closed, the cache flushed;
   any error is returned.
6. The entry: when the header's is non-zero, it plus the second word of the executable-section address pair (always
   0); else the entry symbol's value plus the load address of its section; else 0. `VERBOSE` prints it; it is stored to the
   caller's pointer; `DEBUG` prints "list init"; the list-initialisation routine is called with the image start and
   end minus one and its value returned.

The entry symbol is the first symbol, in symbol order, named `__start`, `startsc` or `start` (matched in that order per
symbol); found once per call and kept (words `0x8106f8c4` to `0x8106f8cc`).

## Relocation (`0x8102dc4c`, `0x8102e020` and the routines they call; established)

State (stock statics, `0x8106f8e0` to `0x8106f910`): a 16-byte field buffer (a word at +0, a halfword at +4, a
doubleword at +8), the section header table, the symbol table, a running addend, whether the symbol is local, the
address of the field being patched. For each entry of the section (the count is size over entry size; a zero entry
size traps with `break 7`):

1. A relocation whose offset equals the next entry's is a pending one: its result is carried, not stored, and the next
   entry starts from the carried addend.
2. The symbol index must be below the symbol count (else 15); a symbol in section `0xfff2` or `0xff03` (common) ends the
   section with 8; a type of `0x26` or more ends it with 7.
3. The field's bytes (0, 2, 4 or 8 by the type) are copied to the buffer.
4. The addend. The stock table at `0x8105150c` (six bytes a type for 38 types, copied into `loader_elf32_regs.rs`)
   gives each type its field size, an address choice and an addend choice; the choices are the Rust's `row[4]` and
   `row[5]`. For entries with addends, choices 1, 2, 3, 4, 6, 8 and 11 add the entry's addend and 5, 7, 9 and 10 end
   the section with 7. For entries without, the addend comes from the field: choice 1 the halfword, 2 the word, 3 the
   26-bit jump target times 4, 4 the high half plus the sign-extended low half of the paired LO16 entry (the first later
   entry of type 6 with the same symbol; 7 when there is none), 5 the same for a local symbol only, 6 and 11 the
   sign-extended low half, 8 the second word of the doubleword, 7, 9 and 10 end the section with 7; 0 and 12 or more
   do nothing.
5. The symbol's address: its section's load address, plus its value for an object or a function symbol. A symbol of a
   section with flag `0x20000000` ends the section with 7, as does an address choice of 2 to 5; choice 6 subtracts the
   section's address (the offset in the section); the others use the address as it is.
6. The offset must be below the target section's size (else 15). The address of the field is recorded.
7. By type (inferred names from the MIPS ABI numbering: 1 16-bit, 2 32-bit, 4 26-bit jump, 5 high 16, 6 low 16): 0 and 3 nothing; 1 half, with the range check (2); 2 and 32 add; 4 jump, 26 bits (4 when the field's
   address plus 4 is in another 256 MiB region than the target); 5 high half with rounding; 6 low half; 18 and 24 the
   doubleword (add and subtract; see Quirks); 28 and 29 the high-order halves by a 64-bit shift of the sum plus
   `0x80008000`; any other type returns 1. Status 1, 2 and 4 end the section with 15; otherwise the field is written
   back (an unwritable size, 7).

## Quirks kept (established unless noted)

- `loadbin` returns what this loader returns; a short header read returns 0.
- The memory-size zeroing uses the unmasked address; a header-in-segment copy of fewer than 0x34 bytes copies fewer.
- The executable-section address is stored twice to the same word (the high word's slot gets the low value, the second
  slot is never written), so a header entry of non-zero is moved by 0.
- Types 18 and 24 store a zero and then the sum to the doubleword's first word; the second word keeps what was read.
- The cleanup frees the relocation buffer by looking at the section named by the **symbol table's** index (which may be
  -1: a section header 40 bytes before the table), and the tables of an early failure are freed as they stand: the
  "program headers in a relocatable file" path frees whatever the static table pointer held from an earlier load
  (a double free, seen when the earlier load succeeded; `rel_program_headers_twice_double_free`).
- The jump check compares regions of the field and the target after adding 4 to the field's address.
- The section's relocation walk stops at the first error, leaving earlier entries patched.

## What was run

`tests/record/loader_elf32.py` runs the stock `0x8102d308` under Unicorn on 274 generated files (executables with
and without the header in a segment, bss tails, zero-size and other-type segments, overlapping, non-fitting and
truncated files, wrong type, byte order, class and machine; relocatable objects with every relocation type 0 to 0x2f in
both forms, symbol kinds and bindings, composite and paired entries, overflow and range failures, common symbols,
placed and unplaced symbol tables, table switching between relocation sections, and the allocation, read, seek, open and
descriptor failure of each step). The stand-ins for the ARCS calls, the allocator, the memory questions, the loader's
error line, list initialisation, the flush, `setenv` and `printf` log each call, and each file's final memory and
statics are dumped; the routines `memmove`, `memset`, `strcmp` and the 64-bit shift run as they are in the segment.
The Rust replays each file on a model of the same stand-ins and compares return value, the call log, memory and
statics; all agree. Verified by that replay: every routine here. Not on the console: nothing reaches this code before
the boot loader's own file loader is rebuilt (not run on QEMU; inferred reachable from AutoLoad to a disk file).

## Not run, read only

- A zero section or relocation entry size (the trap `break 7`).
- The size-selector routine's table complaint ("val_rel_size table inconsistent with number of relocation entries"):
  no table row has a size other than 0, 2, 4 or 8. Stock then copies to an uninitialised pointer; the Rust only prints.
- A relocation or symbol section header index below the table (index -1 reads): the Rust reads the same address.
- When a section header read fails before it was ever assigned, stock frees a stack word nobody wrote; the Rust frees nothing.
- The count a failed read leaves unset when the descriptor is bad prints stack garbage in stock, 0 in the Rust.
