# O2 PROM `firmware` segment (4.18): the libc core

Proposed text for the firmware pages of `platforms/ip32/`. Covers six modules of the segment loaded at
`0x81000000`: string and memory routines (`libc-string-mem`), number conversion (`libc-strtol`),
`setjmp`/`longjmp` (`libc-setjmp`), the 64-bit shift, multiply and divide helpers (`libgcc-helpers`), the
NAME=VALUE string table under the environment (`string-table`) and the heap (`malloc-heap`). Addresses are
run-time addresses of the segment (`0x81000000` + file offset) unless a data address is named. Written from
the shipped 4.18 segment (sha256 `9cfc303d...`) and from runs of its routines under an instruction emulator.

Grades: **established** = read in the instructions and reproduced by running them; **observed** = seen in the
stock boot's request trace; **inferred** = what a field means. Everything below the headings is established
unless marked. 4.8 was not compared.

## How it was checked

Every routine in the six modules was run under Unicorn (the stock instructions, nothing patched but the print
routine, which became a logged no-op) on recorded inputs: about 216,000 calls on random and edge inputs, and
about 1,500 of them kept as the committed test vectors. For each call the return words, the console messages,
the stores outside the call stack, in order and width, and the memory the call may change were recorded. The
Rust routines reproduce all of it, both as host code and as the MIPS code built from them, run under Unicorn.
`memmove` and `memset_zero` are Rust over the volatile accessors; the one partial-word load and store pair they need is
inline assembly. `setjmp` and `longjmp` stay assembly, written from the buffer layout below, because the call returns twice.
The four were run against the previous build's instruction-for-instruction copies under Unicorn (6,272 runs, no difference in
the stores outside the stack or the memory left). Stack stores (locals, saved registers) are not compared: compiled code frames differ.
The stock boot ran only part of this (the `EXEC` entries of the module map); the rest is read and emulated, not
observed on the machine model.

Observed in the stock boot trace: the first `malloc` stores the first-block pointer `0x81073040`, then the
last-block pointer `0x81073048`, and the later bump allocation moves the last-block pointer to `0x81073088`.

## Names that do not say what the routine does

The module map names these by position; callers must use what the routine does. The Rust keeps the map names.

| Stock range | Map name | What it is |
|---|---|---|
| `0x81045fe0` | `to_upper_via_table` | folds a letter to **lower** case (class bit 1, upper, selects the table byte) |
| `0x81040ae0` | `memmove` | takes **(src, dst, n)**, not (dst, src, n) |
| `0x81040d28` | `memset_zero` | `bzero(dst, n)` |
| `0x81040dc4` | `memcpy_words` | an equality test: 0 when `n` bytes match, 1 when not |
| `0x81045f28` | `divide_64` | arithmetic shift right of a 64-bit value |
| `0x81041e70` | `remainder_64_signed` | unsigned **quotient** |
| `0x81041f94` | `divide_64_unsigned` | signed **remainder** (sign of the dividend) |
| `0x8104225c` | `divide_64_unsigned_wrapper` | signed remainder moved to the divisor's sign |
| `0x8103ab0c` | `strtab_find` | **removes** the entry NAME= and can hand back its spelling |
| `0x8103acd4` | `strtab_delete` | appends a ready-made "NAME=VALUE" string |
| `0x8103aefc` | `strtab_delete_by_name` | replaces entry number `index` with a string |
| `0x8103afe4` | `unlisted_code_03afe4` | drops slot `index`, count untouched |
| `0x8103aaec` | `string_table_fn_03aaec` | `strtab_find` without the name copy |
| `0x8103b5d0` | `malloc_heap_fn_03b5d0` | `calloc` under another name |
| `0x81046d3c` | `unlisted_code_046d3c` | `strstr` |
| `0x8104747c` | `libc_string_mem_fn_04747c` | `strrchr` |
| `0x810473d4` | `libc_string_mem_fn_0473d4` | `strncat` |
| `0x81046cc4` | `strlen_046cc4` | `strlen` |

## libc-string-mem

**Character table** (data, `0x8105f200`, `0x202` bytes). Byte `c + 1` is the class of character `c` for `c` from
-1 (end of file) to 255; byte `c + 0x102` is `c` with its case swapped (letters), else `c`. Class bits: 1 upper,
2 lower, 4 digit, 8 space (tab to carriage return and the blank), `0x10` punctuation, `0x20` control, `0x40`
blank (the space and `0xa0`), `0x80` hex digit (digits and A to F, a to f). Digits are `0x84`, `A`-`F` `0x81`,
`a`-`f` `0x82`, other letters `1` or `2`. Read by `digit_value`, `strtoul_base`, the case-insensitive compares and seven other
sites (at `0x8100e47c`, `0x8100f688`, `0x8103e170`, `0x8103f6c4`, `0x81042a9c`, `0x81047200`, `0x81047754`). The rebuild keeps the
table as `libc_string_mem::CTYPE`; the other users must read that one.

**Argument order and results** (all established, all verified against the stock routines):

- `to_upper_via_table(c)`: class bit 1 set returns the swap-table byte, else `c`. A `c` outside -1..255 reads past the
  table in the stock code; the rebuild returns it unchanged.
- `strcasecmp(a, b)`, `strncasecmp(a, b, n)`: compare the folded characters; the result is the difference of the first
  differing pair, 0 at an equal NUL; `n <= 0` is 0. `strcmp`, `strncmp(a, b, n)`: the same on raw bytes.
- `strlen`, `strchr(s, c)`: `c` is compared as a whole word to each byte, the NUL included, so a `c` over 255 never
  matches. `strrchr(s, c)`: the last match, NUL included.
- `strcpy(d, s)`, `strcat(d, s)`, `strncpy(d, s, n)`: byte stores in order, the NUL included; `strcpy` and `strcat`
  return `d`. `strncpy` stops copying at the NUL and stores NULs up to `n` bytes in all; `n <= 0` stores nothing.
- `strncat(d, s, n)` (`0x810473d4`): finds the end of `d`, stores `s[0]` there, then for each further byte first counts
  `n` down: at a negative count it stores a NUL over the byte it wrote last, otherwise it stores the next byte. So it
  keeps `n` bytes of `s` and writes the byte after them before overwriting it with the NUL.
- `strdup(s)`: `malloc(strlen + 1)`, null if that fails, then `strcpy`.
- `strstr(hay, needle)`: the first match; `hay` for a null or empty needle; null when absent.
- `memcpy_words(a, b, n)`: 0 or 1 as above. The stock routine compares the head bytes of misaligned buffers through
  registers it never cleared; the callers (six-byte station address compares at `0x81026eec` and `0x8102b080`) pass
  buffers that are not affected and the rebuild does not model that case (**inferred** from the instructions; not run).
- `memmove(src, dst, n)`: returns at once for `n == 0` or `src == dst`. Copies forward when `dst < src` or
  `dst >= src + n` (signed compare of the addresses), else backward. Forward: bytes for `n < 16` or when the two
  addresses differ in the low two bits; otherwise one partial word (`lwl`/`swl`, `4 - (dst & 3)` bytes) when
  misaligned, then blocks of 16 bytes (four loads, then four stores), then bytes. Backward: bytes for `n < 16` or
  unlike alignment of the two ends; otherwise 1, 2 or 3 bytes (`lb`, `lh`) to align the end, blocks of 32 bytes
  (eight loads, eight stores, top down), blocks of 16, single words, then bytes.
- `memset_zero(dst, n)`: `n < 12` stores bytes; otherwise a partial `swl` of zero up to the word boundary, blocks of
  32 bytes (eight `sw`), words, then bytes.

**Not rebuilt**: `0x810461a0` (five arguments) and `0x8104629c` (three): both call through an object's method table
and build small cell records; they belong to the graphics console and are placed here by address only. The rebuild
stops at `crate::unreached`.

Call sites in the segment: `strcasecmp` 16, `strncasecmp` 7, `strcat` 25, `strcmp` 41, `strcpy` 39, `strlen` 45, `strdup` 4,
`strncmp` 20, `strncpy` 10, `strchr` 11, `strrchr` 3, `strncat` 2, `memmove` 77, `memset_zero` 72, `memcpy_words` 2.

## libc-strtol

A pair is two words in memory, high word first.

- `digit_value(c)`: `c & 0xff`; class bit 4 gives `c - 48`; bits 1 or 2 give the lower-case letter minus 87 (`a` is
  10); anything else 999999.
- `strtoul_base(s, out)` (`0x8103e778`), returns the end of the number:
  1. stores 0 to `*out` first, even for a null `s` (then returns null);
  2. skips space-class characters (bit 8); then a `-` flips the sign, repeated;
  3. a `0` followed by `b`/`B` means base 2, `x`/`X` base 16, anything else base 8 (the `0` is consumed, not the
     following byte); no `0` means base 10;
  4. digits are consumed while `digit_value < base`. Before each multiply it counts an overflow when
     `0xffffffff / base < acc`, multiplies modulo 2^32, counts one more when `0xffffffff - digit < acc`, then adds;
  5. an overflow count, or the value `0x80000000` with a minus sign, prints
     `WARNING: conversion overflow` plus a newline (string at `0x81052ce0`) through `printf_console`;
  6. a minus sign negates the value, which is then stored to `*out`.
  The returned pointer is the first unconverted byte; with no digits it is the byte after the prefix.
- `atoi_hex_or_dec(s)`: `strtoul_base` into a local, returns it. `libc_strtol_fn_03e948` only calls `strtoul_base`.
- `libc_strtol_fn_03ec24(s, out)` (`0x8103ec24`): if `s` starts with `0x` or `0X` it is `strtoul_base`; otherwise it
  copies `"0x"` to a stack buffer, appends `s` and converts that, so a bare string is read as hex. The stock buffer is
  16 bytes and a longer `s` writes over its own saved registers; the rebuild has 128 bytes. The pointer returned for a
  prefixed copy points into that buffer. `libc_strtol_fn_03ed54` only calls it.
- `strtoull_base(s, out)` and `libc_strtol_fn_03ecbc`: the same on 64 bits (`out` a pair: it stores the low word then
  the high word of 0 first, and the high word then the low word at the end). Overflow is tested against
  `2^64 - 1` with the divide and multiply helpers (written as plain 64-bit arithmetic here; the helpers give the same
  results, see below), and `0x8000000000000000` with a minus sign warns. The warning string (`0x81052d00`) is a second
  copy of the first.
- `add_64(a, b, out)`: stores the low word of the sum first, then re-reads both low words (so `out` may be `a` or
  `b`) to find the carry, then stores the high word. Returns 1 on signed overflow (both operands of one sign and a
  sum of the other), else 0; the signs are those of the high words read before the first store.
- `add_32_to_64(v, b)`: `b += (0, v)` through `add_64`, returns its result. `make_64_from_32(v, out)`: stores the
  high word 0 then the low word `v`. `libc_strtol_fn_03e6f0(v, out)`: the pair of `v` sign-extended, high word first.
- `empty_lock_release` returns; `libc_strtol_fn_03e608` returns 1; `libc_strtol_fn_03e610` returns 0.

## libc-setjmp

`setjmp(buf)` stores 13 words: return address, stack pointer, frame pointer, `$16` to `$23`, the frame pointer again
(word 11), then `$25` (word 12); returns 0. `longjmp(buf, v)` loads them back and returns `v`, or 1 when `v` is 0, to the
saved return address. It is assembly; the compiler does not know `setjmp` returns twice, so a caller must not
rely on locals changed between the two calls. `setjmp` has 15 call sites and `longjmp` 13 (**inferred** from the module map: the menu loop and the line input's timeout
among them); the stock boot ran `setjmp` but did not reach `longjmp`.

## libgcc-helpers

Values are 64-bit; the stock routines take and return them as register pairs, high word first, and write quotient
and remainder through two pointers.

- `shift_left_64`, `shift_right_64`, `divide_64` (arithmetic): the count is its low six bits; `a2` is unused.
- `count_leading_zeros_64`: leading zero bits; **0 for a zero value** (not 64).
- `mul_64`: the product modulo 2^64.
- `divmod_64_shift_subtract(num, den)`: the textbook loop. Shift = (leading zeros of `den`) - (leading zeros of
  `num`); `den` is shifted left by it when positive; the loop runs `shift + 1` times (none when negative): shift the
  quotient left, subtract when `num >= den`, shift `den` right by one. For a zero `den` it gives quotient 1 or 0 and
  remainder `num`, which the rebuild reproduces.
- `divmod_64_unsigned_core(num, den)`: for `den < 65536` (four 16-bit steps), or both operands under 2^32 (one divide).
  Any other divisor: quotient 0 and remainder `num` when `den > num`, else a trap (`break`) the rebuild stops on.
- `divmod_64_fp_helper(num, den)`: double-precision divide with round-toward-zero, used for operands up to 2^53; the
  quotient is exact because it is only reached with `den >= 65536` (a quotient of 2^52 or more would lose a bit).
- The dispatch (all four front routines): `den < 65536` -> core; `num` and `den` both `<= 2^53` -> fp helper; else
  shift-and-subtract. `divide_64_signed`: divides absolute values, negates when the signs differ.
  `0x81041f94` (signed remainder): negates when the dividend is negative. `0x8104225c`: takes that remainder and adds
  the divisor when the remainder's sign differs from the divisor's, **including a zero remainder with a negative
  divisor** (it returns the divisor).
- A zero divisor: the core divides in hardware with an undefined result, the fp helper traps; the stock code never
  passes one (checked on its callers: bases and powers of ten). The rebuild stops at `unreached` on those.

The stock quotient and remainder equal the true ones for every nonzero divisor tested (random and edge values around
2^16, 2^32, 2^53 and 2^63; about 105,000 calls), so the rebuild uses plain Rust division inside the same dispatch.

## string-table

A table is 1136 bytes: 47 pointer slots from offset 0 (a null slot ends the list; at most 46 entries), string
storage from offset 188, the pointer to the first free storage byte at offset 1128 and the entry count at 1132.
Entries are NUL-terminated strings, normally `NAME=VALUE`. Names match case-insensitively.

- `strtab_init(t)`: stores the free pointer (`t + 188`), the count 0 and a null in slot 0, in that order.
- `strtab_set(name, value, t)`: `strtab_find(name, t, buf)` into an 80-byte stack buffer (first byte cleared before),
  then `strtab_add(buf if it filled else name, value, t)`, so a variable keeps the spelling of its first definition.
- `strtab_find(name, t, out)`: for the first slot whose string starts with `name` (case-insensitive over `strlen(name)`
  bytes) and has `=` next: copies the first `strlen(name)` bytes to `out` plus a NUL when `out` is not null and the name is
  under 79 bytes, shifts the later slots down one (including the null slot), decrements the count and stops. The
  storage is not touched.
- `strtab_get_entry(name, t)`: the same search, returns the string.
- `strtab_delete(s, t)` (add a whole string) and `strtab_add(name, value, t)` (add NAME=VALUE, `strlen(name) +
  strlen(value) + 2` bytes): a count of 46 or more prints `too many strings` (`0x81052b20`, `0x81052b54`) and returns -1.
  Otherwise the string needs `need` bytes, and fits when `free + need < t + 1128`. If not, the table is compacted once
  (`strtab_rebuild_compact`) and tested again; still short prints `no space left in string table` (`0x81052b34`,
  `0x81052b68`, `0x81052b9c`), return -1. On success: store the slot (`free`), the count + 1, the null slot after it,
  copy the string(s) (`strcpy`, then `strcat` of `=`, then `strcat` of the value for `strtab_add`), and add `need` to the
  free pointer. Return 0.
- `strtab_delete_by_name(s, index, t)`: an `index` that is not below the count prints `no such string`
  (`0x81052b8c`), -1; otherwise as above but the slot at `index` is overwritten.
- `unlisted_code_03afe4(index, t)`: 1 for an index outside 0..count, else shifts the slots after it down (count
  untouched) and returns 0.
- `strtab_rebuild_compact(t)`: initialises a 1136-byte stack table, adds every string of `t` (walking slots until
  the null one) to it, initialises `t`, and adds them all back, so live strings are contiguous and removed or replaced
  text is gone. The calls into the table code are the ones above, so the stores into `t` are those of `strtab_init`
  plus one add per string.
- `strtab_from_list(list, t)`: initialises `t`, adds each string of a null-terminated list of pointers with
  `strtab_delete` (a null `list` adds none); returns `t`.

## malloc-heap

**State** (fixed RAM words, zero at entry): first block `0x81072120`, last block `0x81072124`, search start
(rover) `0x81072128`, next free byte of the bump area `0x8107212c`, DMA alignment mask `0x81072130`. The block area
is `0x81073040` for `HEAP_SIZE` bytes (a data word at `0x8105faf0`, `0x80000`; nothing writes it). The rebuild
puts all of them at those addresses (`malloc_heap_regs.rs`) because the pointers it returns and the stores it makes
are part of what is compared; nothing else may be linked over `0x81072120`..`0x81072134` or the block area. The CPU
set-up (the R10000 cache init) stores the alignment mask, the secondary cache line size minus one, right after it
stores the same value for its own use (stock stores at `0x81005820`, `0x81005b94`, `0x81005bec`, `0x81006390`,
`0x81006cd4`); `malloc_heap::set_dma_align_mask` does that store.

**Blocks.** A block is an 8-byte header and then its data, 8-byte aligned. Header word 0 is the address of the
next block's header; word 1 is the tag: 0 free, `0xbeefed` allocated, `0xaabbcc` the first block, `0xddeeff` the last.
The list is circular, last -> first. A block's size is the distance to the next header. The first call creates the
first and last block as two bare headers from the bump area (first -> last -> first, rover = first); they are never
merged or handed out as free blocks, since their tags are not 0. There is one pool; the bump area is where it grows.

**`heap_init`**: stores 0 to the first-block word, clears the whole block area (`memset_zero`), and if the alignment
mask is still 0 reads it from the cache description in the configuration tree: the secondary cache component
(type 7, or the primary data cache, type 4, when there is none), key bits 23:16 are the log2 of the line size, mask
`(1 << that) - 1`. The stock boot has the mask set before this, so that branch was not run.

**`malloc(n)`** (`0x8103b1e4`): `n == 0` returns null. On the first call the bump pointer is set to the block
area, two headers are taken from it (`heap_bump_alloc(8)`: first-block word stored, last-block word stored, then the
tag and next words of both and the rover). Then from the rover: for each block, `end = (block + n + 15) & ~7`. A used
block (tag != 0) is stepped over. A free block first absorbs the free blocks after it (its next word becomes theirs;
if the absorbed one was the rover, the rover becomes this block and the search counts as wrapped), then: if the next
header is at or past `end` the block is taken. When the next header is beyond `end`, a free block header is cut at `end`
(rover = `end`, its next = the old next, tag 0, this block's next = `end`); when it equals `end` the rover becomes that
next block. The tag is set to `0xbeefed` and `block + 8` returned. If the next header is before `end` the block is
too small and the search steps to the next block. The search ends on returning to the rover or once wrapped. Then
`heap_bump_alloc(n + 8)`: null returns null; otherwise the old last block becomes the allocation (tag `0xbeefed`), a
new last header is made at `(old + n + 15) & ~7` (next = first block, tag `0xddeeff`), the old last block's next
points to it, and `old + 8` is returned. The store order is: last-block word, new last header's next, its tag,
old tag, old next.

**`heap_bump_alloc(n)`**: `(n + 7) & ~7` bytes from the bump pointer, which advances; null when the result would not
be below the block area's end.

**`free(p)`**: ignores null, a pointer whose preceding word is not `0xbeefed` and a header outside the area. Otherwise
sets the tag to 0, the rover to this header, and merges the free blocks that follow into it (its next word becomes
the next live block's header). `free_alias_a`, `free_alias_b`: `free`.

**`realloc(p, n)`**: `p == 0` is `malloc(n)`; `n == 0` frees and returns null; a `p` without the tag returns null.
Otherwise it frees `p` **first**, allocates `n`, and moves `min(n, old size)` bytes (`memmove(p, new, ...)`) unless the
new block is `p` itself or null.

**`calloc(c, s)`** and its alias: `malloc(c * s)` (32-bit product), then `memset_zero` unless null.
**`memalign(size, align)`**: a non-power-of-two (`align & (align - 1)`) returns null; `align < 9` is `malloc(size)`;
otherwise it allocates `size + align`, and when the block is not aligned it makes a used block header
inside it at the aligned address (tag, next) and turns the front block free (its next is the new header, tag 0);
a tail of at least one header is split off (`end = (aligned + size + 7) & ~7`, if below the block's next: a free header
there). **`malloc_aligned_dma(size)`**: `memalign(size, mask + 1)`.

Call sites: `malloc` 49, `free` 65, `free_alias_b` 50, `malloc_aligned_dma` 23, `calloc` 6, `memalign` 1, `heap_init` 1; nothing calls
`realloc`, `free_alias_a` or the `calloc` alias by a direct call.

## Not run in the stock boot, and how it was checked

Run only under the emulator, matched call for call: `memcpy_words` (aligned only), `strncat`, `strstr`, `strrchr`,
`strtoull_base` and its wrappers, the `0x` prefix variants, `longjmp`, all divide helpers, `strtab_delete`, `strtab_delete_by_name`,
`unlisted_code_03afe4`, `strtab_rebuild_compact`, `strtab_from_list`, `realloc`, `calloc`, `memalign`,
`malloc_aligned_dma`. Not checked on any run: the misaligned `memcpy_words`, the graphics routines (not rebuilt), a
long input to the `0x` prefix routines (stock overflows its buffer), the configuration-tree branch of `heap_init`,
zero divisors, and `longjmp` returning (instruction-for-instruction identical to the stock words, not run).
