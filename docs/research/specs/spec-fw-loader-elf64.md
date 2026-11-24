# O2 PROM `firmware` segment (4.18): the 64-bit ELF loader (module loader-elf64)

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, run-time addresses) and from running the
stock routines under an instruction-level emulator (Unicorn, MIPS IV) on synthetic ELF64 files against the rebuild. Grades:
**established** = read in the instructions and reproduced by the stock-versus-rebuild comparison; **inferred** = what a
name or value means; **not run** = read in the instructions, not reached by the comparison. The stock boot to the first
`Option? ` never reaches this code: it runs only when a program is booted from a file whose class byte is 2. The console
run that compares the rebuilt segment with stock against the serial console cannot reach it until the ARCS loader that
calls it is rebuilt, so no console comparison exists (not run).

Rebuilt in `windo2/prom/firmware/src/{loader_elf64,loader_elf64_regs}.rs`. The address map is
`windo2/prom/firmware/address-map.d/loader-elf64.txt`. The module map's names are placeholders; what the 17 routines do:

| Stock routine | Rebuilt item | What it does |
|---|---|---|
| `0x81032e00` | `read_file_range` | read `size` bytes at a file offset into memory |
| `0x81033018` | `read_file_range_alloc` | allocate a buffer, then the same read |
| `0x81033078` | `load_executable` | place the program segments of an ET_EXEC file |
| `0x810335e0` | `find_start_symbol` | find the entry symbol in a symbol table |
| `0x81033728` | `load_relocatable` | lay out, read and relocate an ET_REL file |
| `0x810343c4` | `load_elf64` (map name `loader_elf64_fn_0343c4`) | the entry: finish the header, read the program headers, choose |
| `0x810346d0` | folded into `fail` | give up a relocation (a long jump to the relocator's set-jump) |
| `0x810346f8` | `find_lo16` | the next LO16 entry of the same symbol |
| `0x81034818` | `region_mismatch` | whether a jump target is outside the 256 MB region of the jump |
| `0x81034870` | `fetch_operand` | copy the operand bytes into the work area |
| `0x81034974` | `store_operand` | copy the work area back |
| `0x81034a70` | `symbol_value` | the 64-bit value of a symbol |
| `0x81034ba8` | `rela_accumulate` | add a RELA entry's addend to the running value |
| `0x81034c30` | `rel_accumulate` | the same for a REL entry, reading the addend from the operand |
| `0x81034e90` | `apply_relocs` (the loop is `relocate`) | apply one relocation section |
| `0x810353a8` | `apply_reloc_op` | combine the value and the running value by relocation type |
| `0x81035810` | `unlisted_return_stub_035810` | returns 1 |

Callers: `loadbin` (`0x81014e24`) calls `0x810343c4` when the file's class byte is 2, with the program name, the open file's
number, the address that receives the entry address and a buffer holding the first five header bytes it read. Nothing else
reaches the module; `0x81035810` is only named by a pointer in a table at `0x810542f8`. The routines the module calls in other
stages are named by their map names: the ARCS `Open`, `Read`, `Close` and `Seek`, the file entry lookup, `printf`, the
single-character output, the memory descriptor searches (`hinv_fn_03f830`, `hinv_fn_03f8b4`,
`monitor_command_helper_39980`), the load list (`arcs_loader_fn_014de0`), the error report with the program's name
(`arcs_loader_fn_015e2c`), `setenv`, the cache flush, `strcmp`, the memory routines, the allocator and the 64-bit divide and
shift helpers.

## The file read (`0x81032e00`, `0x81033018`; established)

One word, `position` (`0x81071820`), says where the file's read position stands. A read at an offset below it on a file whose
entry names the network filesystem driver (the function at `0x81029cd8`) closes the file, opens it again by name with
`VERBOSE` forced to 0 for the open, and starts from position 0; the new descriptor replaces the caller's (descriptors travel
as a pointer to a local copy for this). An offset other than the position is a seek to it (64-bit, high word 0). Then the
read; a short count is an error. Errors: no entry for the descriptor returns 4; a failed reopen, seek or read returns that
call's code after an error report (`Error reopening file in reverse seek.`, `Error seeking to %d.`, `Problem reading ELF
structure at offset %d.`); a short count reports `Problem reading ELF structure. %d read of %d.` and returns 8. A successful
read sets the position to offset plus size; a failed one leaves it, as a failed reopen leaves it 0.

## The entry (`0x810343c4`; established)

Reads the remaining `0x3b` bytes of the `0x40`-byte header at `+5` and sets `position` to `0x40`. Any error code, or a count
other than `0x3b`, reports `Problem reading ELF header, err %d cnt %d.`, closes the file and returns the code, which is 0
for a short read that raised no error (stock, kept). Then, if the product of program header size (`+0x36`) and count
(`+0x38`) is not 0, allocates a buffer for the table (a failed allocation closes and returns 16), reads it at `e_phoff` and
(under `DEBUG`) prints it. `e_type` (`+0x10`): 2 goes to the executable loader with the table; 1 frees the table and goes to
the relocatable loader; anything else closes the file and returns 15.

## Executables (`0x81033078`; established)

For each program header of type 1: the virtual address's low 29 bits are put in the cached window (`0x80000000`) in the
header itself (high word all ones). The memory descriptor search for the physical start and the memory size must find a free
descriptor, else `Text start 0x%x, size 0x%x doesn't fit in a FreeMemory area.` is reported, the file closed, the table freed
and 16 returned; the range check (`monitor_command_helper_39980`) must answer 0, else `Range check failure...` is reported,
the table freed, the file closed and 16 returned. Stock's reports print a second number from a register it never set; the
rebuild passes a marker (`STALE`) there, and the host model shows `*`.

A segment at file offset 0 starts with the file's own header: the first `0x40` bytes (fewer when the file size is smaller) are
copied from the buffer, and when the program header table follows the header at exactly that offset it is copied too (the
whole table when it fits in the file size, else what is left); the rest is read from the offset after the copied bytes. Other
segments are read at their offset. A failed read frees the table, closes the file and returns the code. The bytes after the
file size up to the memory size are cleared. The lowest start and the highest end minus one (as 32-bit words) are kept. The
entry address is moved to the cached window, or to the uncached one (`0xa0000000`) when the high word has both of the bits
of `0x90000000`; the low word is stored through the caller's pointer. The table is freed, the file closed, `kernname` set to
the program's name, the caches flushed and the range given to `arcs_loader_fn_014de0`, whose result is the result.

`VERBOSE` prints the file sizes joined by `+`, then `+%d` for each clear; `DEBUG` prints the segment and the list line. Both
use a doubleword print format whose first argument register is a pad; the file-size print is correct.

## Relocatable objects (`0x81033728`; established)

A relocatable file with program headers is an error (reported, return 4). A table of 16 bytes per section (the load records;
the raw address, as high and low words, at `+8`) is allocated (failure: 16) and cleared; the section headers are read at
`e_shoff` into an allocated buffer (any error returns at once, with no clean-up of the records). The image size is the sum
over the allocated sections of type 1 or 8 (bits, bss) of size plus alignment minus 1. The largest free memory descriptor
(`hinv_fn_03f830`; none: report and 16) gives the top address; the image goes at the top minus the size, which must pass
`hinv_fn_03f8b4` (else report and 16). The raw address of each section is built at `0xa8000000:start`; each allocated
section rounds it up to its alignment (a 64-bit add of the alignment less one and a mask; read, not run: an alignment of 0
gives address 0), is loaded at
the low word in the cached window (type 8 cleared, type 1 read: failure reports `Load failed from offset %d.` with the
offset's high word) and recorded in its load record; the first section with the execute flag (4) puts its address in
`first_exec`. Then each relocation section (type 4 RELA or 9 REL) whose target is an allocated bits or bss section is
processed: its entries are read into a buffer; the string and symbol tables it names (the symbol table's link and the
relocation section's link) are kept while the next relocation section names the same ones, else freed and read again (a
table that is itself an allocated section is used in place); `find_start_symbol` runs; `apply_relocs` runs with the target's
raw address; its failure reports `Relocation failed.`. The clean-up prints `err is 0x%x` under `DEBUG`, frees the headers,
the records and the three buffers (which of them, see below), closes the file, flushes the caches and, on success, forms the
entry address (see below) and registers `[start, start + size - 1]` through `arcs_loader_fn_014de0`.

The entry address is the header's entry plus `first_exec` when the header's entry is not 0; else the record address of the
entry symbol's section plus the symbol's value when `find_start_symbol` found one (`__start`, `startsc`, `start`, tried for
each symbol in this order); else `first_exec` swapped. It is then moved to a window as for executables.

## The relocator (`0x81034e90` and its helpers; established)

Entries are 16-byte REL or 24-byte RELA records of the MIPS 64-bit layout: offset (8 bytes), symbol (4), then bytes for the
special symbol (`+0xc`), the third, second and first relocation types (`+0xd`, `+0xe`, `+0xf`), RELA's addend at `+0x10`.
The loop sets a jump point and ends with 0, or with the code of the first of these: a symbol out of range or a first type of
`0x26` or more or an offset at or past the target size returns 15; a symbol in a common section (`0xfff2`, `0xff03`) 8; the
helpers give up with 7 (a table code that is not allowed, an unpaired HI16, an operand size the table does not give); a
result of 1, 2 or 4 from `apply_reloc_op` returns 15.

Per entry: the operand (size from the type's table row, `0x81052180`, six bytes a row, columns size, three unused here, symbol
mode, accumulate code) is fetched into the work area; the accumulate code adds the addend (RELA) or reads it from the work
area (REL: a halfword, a word, the 26-bit jump field times 4, the HI16 combined with the next LO16 of the same symbol, a signed
halfword, a doubleword, the low half signed); `symbol_value` gives the symbol's section address (plus the symbol's value for
objects and functions, minus the address again in mode 6); `apply_reloc_op` combines the value and the accumulated value by the
first type and stores the result in the work area unless the entry chains: a non-zero second type applies a second operation
(the third type is its flag), and a third type a third, and an entry followed by one with the same offset leaves its value as
the next's starting point and stores nothing. The work area goes back to the operand by `store_operand`.

`apply_reloc_op`: types 0 and 3 do nothing; 2 and 32 add the accumulator's low word; 4 adds it signed and checks the 256 MB
region (status 4) before keeping 26 bits; 5 and 6 are HI16 (rounded by `0x8000`) and LO16; 1 a signed 16-bit (status 2 when it
overflows); 18 and 24 add and subtract the doubleword; 28 and 29 the two high halves; any other type is status 1.

## Statics and what stock gets wrong (established; all kept)

The rebuild keeps one structure for the statics (`0x81071820` to `0x8107188c` and the two environment words):

- `position`, `start_found`, `start_value`, `start_section`, `first_exec_seen`, `first_exec`, the work area (16 bytes at
  `0x81071840`: a word, a halfword at `+4`, a doubleword at `+8`), the section header table address, the load records pointer
  (`0x81071860`), the running value (`0x81071868`), the symbol table, a flag for a local symbol (`0x81071880`) and the site
  location (`0x81071888`).
- Stock stores each 64-bit global (`first_exec`, the running value after a reset or `apply_reloc_op`, the site location) as two
  stores to the same word, so the second word is stale or never written. Kept: after `apply_reloc_op` the running value's
  first word is the result's low word and its second word is untouched; the carry into the next entry of a chain is the pair as
  it stands; the 26-bit region check compares with a site whose second word is 0; and the entry address that adds
  `first_exec` adds its low address to the entry's high word.
- A failure before the first allocation (a relocatable file with program headers, or the record table's allocation failing)
  goes to the clean-up with the section header buffer unset (read from an uninitialised stack word, 0 here) and the load
  records pointer left from the previous load, which stock frees again. The clean-up reads the freed records and headers
  (use after free), and tests the symbol table's section, not the relocation section's, to decide whether the relocation
  buffer is freed.
- Five prints take an argument from a register stock never set: `alignment is 0x%x`, the second number of the `FreeMemory`
  report of an executable and of the `Range check` report, `load pgm headers at file offset %x`, and the `%lld` after `about
  to read` under `VERBOSE`. The rebuild passes `STALE`, a fixed word, where stock prints whatever the register held.
- `fetch_operand` with a size outside 0, 2, 4 and 8 prints `val_rel_size table inconsistent with number of relocation
  entries` and copies to an uninitialised pointer; the table never gives such a size, so the rebuild prints and returns.

## How it was run

`windo2/prom/firmware/tests/record/loader_elf64_stock.py` runs `0x810343c4` and the helpers under Unicorn with the file,
descriptor, allocation and console routines replaced at their entry addresses by a model, and the string, memory, divide and
shift routines as stock code. It records 213 whole loads (`tests/loader_elf64_stock.txt`): the call log in order (file
primitives, descriptors, allocations, prints and error reports), the return value, hashes of the header buffer, the entry
pointer, the loaded memory (pre-filled with a pattern, so a clear shows) and the allocator's memory, and the statics. They are
38 executables (class 2, types, entries in each window, header-copy cases, short and failed reads, seeks forward and back on a
disk and on the network driver, a failed reopen, no descriptor, no free memory, range failures, allocation failures), 175
relocatable objects (every relocation type, REL and RELA, chains, HI16 and LO16 pairs, jumps, two symbol tables, tables that are
allocated sections, a symbol out of range, common symbols, every failure of an allocation, read and descriptor, `DEBUG` and
`VERBOSE`). It records 763 direct calls of the helpers on random and boundary operands: `apply_reloc_op` for every type and
flag, `rel_accumulate` and `rela_accumulate` for every code, `symbol_value`, `fetch_operand`, `store_operand`, `find_lo16` over
16 entries and `region_mismatch`. The host test (`loader_elf64::tests`) replays all of them against the rebuild: every call, its
order and arguments, the return value, the memory and the statics match.

Not run: the console comparison against the stock segment (nothing reaches the module before the ARCS loader is rebuilt);
real network and disk reads; the section-is-itself-loaded branch for a relocation section (the type is 4 or 9 there, so the
branch cannot run); a loaded string or symbol table of type 8 (bss); the default of `fetch_operand`; and the instructions after
a long jump, which never return.
