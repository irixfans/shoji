# O2 PROM `firmware` segment (4.18): the monitor's memory commands and the mem() device

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the twenty routines of the `memory-commands` module do, in our words: the command monitor's `get`, `put`, `dump`,
`fill` and `checksum`, the one-value access routines and number printer under them, the flash guard, and the `mem()`
file device the ARCS path resolver offers. Written from the shipped 4.18 `firmware` segment (flat image loaded at
`0x81000000`, addresses are run-time addresses) and from running the stock routines under an emulator with the console,
cache, allocator and the monitor's parsers around them recorded. Grades: **established** = read in the instructions and
reproduced by running the stock routine, compared with the Rust line by line; **inferred** = what a name, field or
value means; **not run** = read in the instructions, no input reached it.

Rebuilt in `windo2/prom/firmware/src/memory_commands.rs` and `memory_commands/device.rs` (addresses in
`memory_commands_regs.rs`); its host test replays `tests/memory_commands_stock.txt`, recorded by
`tests/record/memory_commands_stock.py`.

## Routines

| Address | Routine |
|---|---|
| `0x8100a2a0` | store one value (`set_memory`) |
| `0x8100a34c` | `fill` |
| `0x8100b530` | load one value (`get_memory`) |
| `0x8100b5b8` | `dump` |
| `0x8100b9c0`, `0x8100b9f4` | value for the signed format; columns a value takes in a format |
| `0x8100bb3c` | number printer |
| `0x8100be10`, `0x8100be40` | floor of log base 2; the error line |
| `0x81015e80` to `0x8101639c` | the `mem()` device: open, transfer, copy, region lookup, driver, path keyword |
| `0x810163a0` | call a function on a given stack, after flushing the caches |
| `0x81023ca0` | flash guard |
| `0x81024fa0`, `0x810250c0`, `0x8103dd10` | `get`, `put`, `checksum` |

Who calls them (established, by call sites): the five command handlers are entries in the monitor's command table; the
monitor's own range and number parsers (`0x8103e4c8`, `0x81046eb8`, and the unsigned-number parser `0x8103e948`) are
not part of this module and run as they are in the recording. The path resolver's keyword table (`0x81055810`)
holds the `mem` keyword handler at `0x810162cc`. The stack-switching helper is called from one routine elsewhere
(`0x81015b40`). Console output is the C library's `printf`, `puts`, `putchar` and the control-character writer; the
cache work is the write-back-and-invalidate routine `0x81004b2c` and `FlushAllCaches`; the bus sync is `0x81004dac`.

## Access routines (established)

- **Flash guard.** A range counts as flash when its end is at or above `0xbfc00000` and its start is below
  `0xbfc70001`, both compared unsigned. `set_memory` passes the address and the address plus the width, so a store that
  ends exactly at `0xbfc00000` is refused as well, and a store at `0xbfc70000` is refused while one at `0xbfc70001` is
  not. Only the uncached alias is guarded; the cached view of the same flash is not.
- **Store** (`set_memory`): if the guard hits, nothing happens, not even the cache write-back. Width 1, 2 and 4 store the
  low byte, halfword and word; width 8 stores the sign of the value's word (all ones or zero) at the address and the
  word at address plus 4, so only 32 bits of a value are ever used. Any other width prints
  `Error in memory command: set_memory: Illegal switch` and still writes back and invalidates the lines.
- **Load** (`get_memory`): 1, 2 and 4 load zero-extended; 8 is one doubleword load. Any other width prints
  `Error in memory command: get_memory: Illegal width` and returns 0. There is no guard and no memory-descriptor check
  here; the commands that check addresses do it through the monitor's range parser (module `monitor-commands`).
- None of these routines sets up fault catching. A bus error or an unmapped address reaches the trap vectors like any
  other (read in the instructions: plain loads and stores; not run).

## The number printer (established)

`print_number(high, low, format, columns, zero_pad)` prints a 64-bit value. A negative format means signed: the value is
negative when the sign bit of the **low** word is set, and the 64-bit value is then negated. Digits come from
`0123456789abcdef` in the radix `format`; format 1 is the character form below. It prints `columns - digits - sign`
pad characters (spaces, or zeros when `zero_pad`) **before** the minus sign, so a zero-padded negative is `000-5`, then
the sign, then the digits. A width too small for the value prints it all. Radix above 16 would read past the table:
not run, and the Rust masks the index.

Character form: it shows `columns / 4` bytes of the value, taken from the low end and printed most significant first.
Bytes `0x20` to `0x7e` and `0xa0` to `0xff` (the C library's printable classes, including space and backslash) are shown
as they are; backspace, tab, newline, formfeed and return as `\b \t \n \f \r`; every other byte as a backslash and three
octal digits (`\013`, `\177`, `\200`). The code also has arms for a doubled backslash and an escaped space; no byte reaches
them, as the classes above take those two first. Fewer than 4 columns are not reachable (the dump's character columns are
4 times the width); the recording shows that stock then prints a stray byte from its frame, which the Rust does not.

Columns a value takes (`0x8100b9f4`): hexadecimal `(8w+3)/4`; characters `4w`; binary `8w`; octal `(8w+2)/3`; unsigned
decimal 3, 5, 10, 20 for widths 1, 2, 4, 8; signed decimal 4, 6, 11, 21. Unsigned decimal with another width prints
`Error in memory command: bc` once and uses the octal figure; signed decimal prints it twice (the signed table fails,
then the unsigned one) and uses the octal figure; an unknown format prints it once and gives 0.
The signed form of a value (`0x8100b9c0`): a byte stays unsigned, a halfword is sign-extended, anything wider is its low
word, so a signed doubleword shows only its low 32 bits.

## `get [-b|-h|-w|-d] ADDRESS` (established)

With exactly two arguments after the command name and the first starting with `-`, the second character picks the
width: `b` 1, `h` 2, `w` 4, `d` 8; any other letter, or a wrong argument count, returns 1 (the monitor's usage). The
default width is 4. ADDRESS goes through the monitor's 64-bit number parser and must be used up completely (else 1);
the low word is the address. The line is `0x<width>:` TAB `<address as signed decimal>` TAB `0x<value in hex>` TAB `'`
the value's low byte through the control-character writer, `'` and a newline. **The first number shown is the width
and the decimal one is the address**: the format string expects the address and the value first and the code passes the
width, the address and the value, so the value appears once and in hex only. `get -b 0x80300001` therefore prints
`0x1:	2150629386	0xa	'\n'`.

## `put [-b|-h|-w|-d] ADDRESS VALUE` (established)

The same width switch with three arguments. The value is parsed first, then the address, each through the 64-bit
number parser and each to be used up completely (else 1). Only the low word of the value is stored (see the store
above), so `put -d ADDRESS 0x1ffffffff` stores `0xffffffff` sign-extended. A guarded address stores nothing and returns
0.

## `checksum RANGE` (established)

One argument, a range (address, `ADDRESS#COUNT` or `ADDRESS:END`) taken in bytes by the monitor's range parser; more
arguments are ignored and none returns 1. The sum starts at 0; for each byte the 16-bit sum is rotated right one bit and
the byte added, masked to 16 bits. The result is printed as TAB, the unsigned decimal sum and a newline. A count of zero
or less prints 0.

## `fill [-b|-h|-w|-d] [-v VALUE] RANGE` (established)

Options and the range are taken in order; the width in force when the range is read is the one the range parser
aligns and counts in, so `fill -b -v 3 ADDRESS#4` fills bytes and `fill ADDRESS#4 -b` fills words. The defaults are a
width of 4, a pattern of 0 and no range (a count of 0: no stores, returns 0). `-v` takes the next argument through the
unsigned number parser and it must be used up (else 1). Any other switch letter, a missing argument, a range the
parser refuses, or fewer than two arguments returns 1. A later range replaces an earlier one. Units of 1, 2 and 4 store
the low byte, halfword or word of the pattern; **a unit of 8 stores one word at the start of each eight bytes** and
leaves the other four bytes alone. No guard applies (a fill can write over flash addresses); nothing is flushed. The
error path for another width (`Error in memory command: fill`) cannot be reached, as only the four letters set it.

## `dump [-b|-h|-w|-d] [-B|-c|-o|-t|-u|-x] [RANGE]` (established)

State kept between runs: the format (0 until first used), the width, the address to continue from, the start of the
line being shown and a default count. The first run starts with hexadecimal, width 4, count 20 and address
`0x80000000`.

Arguments are read in order. A switch picks a width (`b d h w`) or a format (`B` binary, `c` characters, `o` octal, `t`
signed decimal, `u` unsigned decimal, `x` hexadecimal); anything else returns 1, and the format in force is stored first,
so even a refused first call leaves hexadecimal set. A range sets the address and count; when the count the parser gives
is 1 and the text has no `#`, the saved default count is used instead (so a bare address shows a screenful, and
`ADDRESS#1` shows one value). The count becomes the new default. A count of zero or less prints nothing and returns 0.

Layout: values per line is the power of two at or below `68 / (columns + 4)`. Each value is loaded with the load routine
and, for the signed form, converted. A line prints `0x`, the line's address as eight zero-padded hex digits, `:`, and for
each value three spaces and the value right-aligned in its columns, then a newline. The first line always prints. Later
lines print when any value differs from the same position on the line before; otherwise the first of a run prints
`SAME` and the rest print nothing, but the last line always prints, short if need be. Doubleword values print all 64
bits except in the signed form (see above).

## The `mem()` device (established)

A path `mem(BASE,WIDTH,REGION)` opens a window on memory. The keyword handler (`0x810162cc`) parses the bracketed list
of up to three numbers with the path resolver's list parser; the text after it must end there (else 7). It allocates a
`0x38`-byte component record, zeroes it, and fills in class 6 (the ARC memory class, inferred), type `0x28`, flags
`0x60`, version 1, revision 10 and the address of the driver (`0x81016230`) at offset `0x30`; it stores the record in the
caller's component slot and the three numbers in the file entry (base at `0x24`, width at `4`, region at `8`). An
allocation failure is `0x10`.

The driver dispatches on the entry's first word: 0 returns 0; 1 opens; 2 frees the component record and returns 0; 3
reads; 4 writes; anything else stores 7 in the entry's error word (`0x20`) and returns 7.

- **Open** (`0x81015e80`): finds the region whose key equals the third number in a table (the one table, at
  `0x81058790`, has the key 0 for all of memory from address 0 with size `0xffffffff`); none prints
  `unsupported address modifier` and returns `0x14` (also stored in the error word). A width of 0 becomes 4 and is
  stored back; other than 1, 2 or 4 prints `illegal width` and returns `0x14`. A region smaller than the base prints
  `base address outside region` and returns `0x14`. Otherwise the region's address goes in the entry's slot at `0x28`.
- **Transfer** (`0x81015f50`): the byte count at `0x10` and the file position at `0x24`; a position plus count beyond the
  region's size stores and returns 8. A read copies from region base plus position to the entry's buffer, a write the other
  way, in units of the entry's width. A positive count moved is added to the position (read again from the entry before
  the store). The result is 0.
- **Copy** (`0x81016014`): moves bytes in units of the width. With width 4 and source and destination congruent mod 4 it
  copies bytes up to a word boundary, words, then falls to the halfword and byte steps for the tail; if they are not
  congruent mod 4 it goes straight to halfwords, and if not congruent mod 2 to bytes. Width 2 follows the same ladder from
  halfwords, width 1 is bytes only, any other width copies nothing and returns 0. A bus sync (two register reads that push earlier writes out)
  follows each store. It returns the byte count.

Stack helper (`0x810163a0`): writes back and invalidates all caches, then calls `func(a0, a1, a2, func)` on the stack
ending at the fifth argument (the caller's own when 0), leaving the old stack pointer just above the new frame. It is
assembly in the Rust that follows the stock routine closely; not run.

## Quirks kept (established unless noted)

- `get` shows the width where its format expects the address, and shows the value only once, in hex.
- `fill -d` stores one word per eight bytes.
- `fill` leaves flash unguarded and `put` guards it; the guard also refuses a store that merely ends at the flash base,
  and does not cover the cached alias.
- `dump -t` on doublewords is the low word's signed value; the zero-padded negative is padded in front of the minus.
- A refused first `dump` still stores hexadecimal as the format.
- `put -d` stores only a sign-extended low word.
- The error line for a bad digit count is `bc` in all three places.

## What was run

`tests/record/memory_commands_stock.py` runs the stock routines under Unicorn on the 4.18 `firmware` segment, placed at its
run-time addresses by `tests/record/flat.py` (the segment as unpacked is 8 and `0x10` bytes off for the read-only and data
chunks, so loading it as one blob makes every string and table wrong), in 22
scenarios and 1,904 calls: the guard on 15 ranges, 39 `set_memory` and 30 `get_memory` calls over every width, bad
widths and the flash window; the column routine on every format from -12 to 18 at widths 1, 2, 4 and 8 and six formats at widths 0, 3, 5 and 16,
the signed-value and log2 routines on their edge values; the
number printer 1,133 times (19 values in seven radixes with and without zero padding, columns from -3 to 30, the
character form on all 256 byte values, the signed form on negative and sign-boundary values); 136 `get`, `put`,
`checksum` and `fill` argument lists, valid and malformed, over the flash window and the cached and uncached aliases;
83 `dump` runs in every format and width, with the defaults, repeated lines, the saved state across runs and the
refusals; for `mem()`, 21 opens over widths, regions and bases, 37 transfers in both directions, 171 copies over
widths, alignments and lengths, 8 driver operations and 14 keyword lists. The recording keeps each call's loads and
stores in the test windows, cache write-backs, bus syncs, allocations, console calls with their arguments and the
result. The console routines, the cache routines, the bus sync, `malloc`, `free` and the zeroing routine are replaced by
return stubs that log the call; SGI's own range and number parsers and the C library run as they are. The Rust replays
each call against a model of the same and compares everything; all agree. Changing the dump layout constant for the
line width, the checksum rotation, the strictness of the flash guard's end test, the column gap or one escape letter makes the test fail; changing the line width `0x44` to `0x40`
does not, and cannot: the two give the same values per line for every width and format.

Through the monitor's prompt: the 54 command lines of `tests/console_memory_commands.txt`, in two blocks, typed at the
serial console of QEMU's `o2` (R10000, console=d), on the stock PROM and on a build of the rebuilt command monitor
and these commands together. `tools/run/mem-dialogues.sh` plays them and compares the console bytes: block one (25
lines, 1,662 bytes) and block two (29 lines, 3,327 bytes) are both byte-identical to stock's. That build is a local
merge, not this branch: the command monitor module on top of this one, the temporary menu hook that reaches the
prompt, the monitor's two parser calls adapted to its real signatures, and its `hinv` table entry dropped because
the read-only data of the two modules together overruns its chunk. A `checksum` over the ARCS system parameter
block is not in the transcript: its entry-point words are each build's own routine addresses. Model behaviour,
not hardware.

## Not run, read only

- The stack helper.
- An address that faults; a radix above 16 in the printer; the `fill` width-error line.
- `mem()` copies where source and destination overlap.
