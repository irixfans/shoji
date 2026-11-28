# IP35 CPU PROM 6.210, work package f: the remaining leaves and routines that make one call

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the slice 2 stock trace ([notebook](../../notebooks/prom.md)). Grades and
conventions as in [package a](spec-ip35prom-a.md), [c](spec-ip35prom-c.md), [d](spec-ip35prom-d.md) and [e](spec-ip35prom-e.md): established (the instructions were read), observed (the
stock run executed the routine on the model). Every routine runs between reset and `Testing/Initializing memory ... DONE`. What the registers and records are for is not read
here. `local` is `0x9200000001000000`, `node(n)` is `0x9200000001c00000 + (n << 33)`; "the table at X" is the PROM's own data at flash offset X, which the routine only reads.
A routine that "calls F" passes the argument registers it was given on, except those named. Arguments are in `a0` upward in SGI's order.

Leaves (no call):

| Address | Behaviour | Grade |
|---|---|---|
| 0x1284 | returns 1 when bit 0 of `local + 0x20` is clear or `local + 0x40` is 0; with bit 1 of `local + 0x20` set it first needs `local + 0x800040` and `local + 0x800048` to be 0, else returns 0 | established; observed |
| 0x295c | `(flag)`: returns when `flag` is 0; else jumps to flash offset `0x27f4` through the cached alias (`0x9800000000000000` plus the address) | established; observed |
| 0x3c40 | `(n)`: jumps into the table of eight-byte pairs `jr ra; dmfc0 v0, $i` that starts at 0x3c68 and returns coprocessor 0 register `n` (the pairs for 13, 15 and 30 are 0x3cd0, 0x3ce0, 0x3d58) | established; observed |
| 0x4ec80 | `(c)`: for `c` from 38 to 89 jumps through a table of 52 addresses at 0x6e868; each goes to 0x4ecc4 (returns 61), 0x4ecc8 (returns `c`) or one of the five stubs of 0x4ecd0; else returns `c` | established; observed |
| 0x4ecd0 | five stubs of two instructions: each sets `v0` to 73, 88, 35, 86 or 78 and branches to the epilogue at 0x4ecc8 | established; observed |
| 0x2c0fc | `(dst, src)`: sets `src + 4` \|= 6 and `src + 12` = 0xff00. When the word at `src` is `0x000310a9` stores `0x7ae5e` at `dst + 40`, 0 at `dst + 60`, `0x300c0` at `dst + 52`; when it is `0x100a10a9` stores 15 at `dst + 32`, 0 at `dst + 56`, `0x1000f0` at `dst + 48` | established; observed |
| 0x49bc0 | `(a, b)`: reads the word at `0x9200000000000004 + (a << 33) + (b << 24)`; its bits 27:12 are an id and bits 11:1 a field. Returns 1 for ids 0xd000 and 0xd100 with field 0, and ids 0xd002, 0xd102 and 0xd112 with field 36; else 0 | established; observed |
| 0x4ba5c | `(key)`: searches 14 rows of 16 bytes at 0x163ad8 for a first word, taken as signed, equal to `key`; returns the row's address (in the mapped alias) or 0 | established; observed |
| 0x69728 | `(key)`: searches 143 rows of 16 bytes at 0x160bd8 for a first byte equal to `key`; returns the doubleword at row + 8, or the address of flash offset `0x7dc30` when none | established; observed |
| 0x4e2c8 | `(n, k, c)`: -1 when `n` is 200 or more, `k` is 64 or more, or the letter is not among the 16 bytes at 0x151ed8. The letter is `c`, with codes 37, 35 and 69 mapped to `P`, 61 and 86 to `I`, and 48, 52, 54 to 57, 65 and 81 to `C`, then lower-cased. Else a sign-extended 16-bit value built from fields of `n / 100` and `n % 100`, `k` and the letter's index in bits 15:12 | established; observed |
| 0x6244 | `(dst, v, digits)`: the decimal digits of `v` from a table at 0x7df30 written to `dst`, padded with zeros to `digits`, and a zero byte | established; observed |
| 0x1c7b8 | `(dst, v)`: the sixteen hex digits of `v`, most significant first, from a 17-byte table at 0x84468, and a zero byte | established; observed |
| 0x64be8 | `(dst, src, n)`: copies `n` bytes with overlap handled (forward, or backward when `dst` is above `src` and the regions overlap), by bytes to alignment, doublewords, 64-byte blocks, then the rest; returns `dst` | established; observed |
| 0x683b8 | `(s, endp, base)`: skips blanks and tabs, takes a sign, a `0`, `0x` or `0b` prefix (`0x` for base 0 or 16, `0b` for base 0 or 2, a leading `0` for base 8 when `base` is 0) and digits below the base, and returns the value (negated for `-`); stores the end pointer to `*endp` when `endp` is not null | established; observed |
| 0x676c8 | a fixed sequence of doubleword stores to registers from `0x9200000001600000` to `0x9200000001704000` (among them the values 358, `0xc800` and all ones), one read and a zero store | established; observed |
| 0x67868 | `(n)`: a fixed sequence of doubleword stores to the registers of node `n` (`0x9200000000000000 + (n << 33)` plus offsets from 0x180000 to 0x1f0000), two read-modify-write loops over 16 and 8 words and a clearing loop | established; observed |

Routines that call one other:

| Address | Behaviour | Grade |
|---|---|---|
| 0x5ff0c | `()`: calls 0x6b530 (the processor number). Returns 1 for 0 and 2; for 1 returns 1 when bit 4 of the doubleword at the pointer `gp[-32072]` is clear, for 3 when bit 6 is clear; else 0 | established; observed |
| 0xd748 | `(obj, out, status)`: calls (`jalr`) the function pointer at `obj + 32` with the same arguments; stores its result (a word) to `*out`. Result -3 sets `*status` = -4 and returns 0; any other negative result sets -5 and returns 0; else sets 0 and returns 1 | established; observed |
| 0x142d8 | `(rec)`: while the word at `rec + 180` is below the word at `rec + 168`, calls 0x13d8c with `a1` = 1; a negative result is returned; bits 31:28 of the word at `rec + 184` equal to 15 return 0; else the word at `+180` is raised by 64. Returns -5 when the limit is reached | established; observed |
| 0x4bd30 | `(base, port)`: for the 64-byte slot of `port & 7`: stores 0x80000 at +268 and 0 at +284 and +292, then up to 100 times: ends when bit 31 of the word at +276 is set, else calls 0x4d61c with 10 | established; observed |
| 0x4bdec | `(base, first)`: -1 when `first` is 16 or above; else the first `p` from `first` up to 15, 8 or above, for which 0x4f3ec(`base`, `p`) is non-zero; -1 when none | established; observed |
| 0x4c440 | `(base)`: scans ports 8 to 15 for bit 2 of the word at +284 of the slot of `port & 7`; for the first one calls 0x67d4c with `a0` = the address of flash offset `0x88718` (data) and `a1` = the port, and returns the port; else returns 0 | established; observed |
| 0x4f3ec | `(base, port)`: returns 1 when bit 31 of the word at +276 and bit 5 of the word at +316 of the slot of `port & 7` are both set; or, for id 0xd100 in bits 27:12 of the word at `base + 4`, when `port` is 15; else 0. A set bit 5 with bit 31 clear calls 0x680cc first | established; observed |
| 0x4d20c | `(word, port, value)`: with `x` = `(value & ~15) \| port`, stores `x` at +36 of the record at `word` (bits 27:24 replaced by `port & 15` when `word` bits 31:24 differ from `port`), and at +0x80024 when the id word at `word + 4` is 0xd100 (the record read back after); for ports 10 and 11 and id 0xd000 asks 0x4ea30 and stores `x` at +0x80024 when it reports id 0xd102 | established; observed |
| 0x45c2c | `(word, sel)`: calls 0x47b04 with bits 39:33, 31:24 and 23 of `word` and `sel`; builds the returned value from fields of the result (bits 34:32 less bits 38:37, and the others) | established; observed |
| 0x62818 | `(mask, value)`: reads Cause through 0x3c40(13) up to 64 times until `Cause & mask` equals `value`; then returns 0 when `Cause & 0x3c00` equals `value` too, else -1; -1 when no read matches | established; observed |
| 0x628a4, 0x62660 | `(n)`: calls 0x6b530 for the processor number; bit 0 picks the pair at `local + 0xa8` and `+0xb0` (even) or `+0xb8` and `+0xc0` (odd); bit `n` of the 128-bit mask (`n` from 64 in the second word) is set (0x628a4) or cleared (0x62660) | established; observed |
| 0x675f4 | `(dst, fmt, a2 ... a7)`: spills its arguments to its frame, calls 0x29548 with `a0` = `0xc00000001fc4c914`, `a1` = the address of the slot holding `dst`, `a2` = `fmt`, `a3` = the address of the spilled `a2` to `a7`; then stores a zero byte where the slot points; returns 0 | established; observed |
| 0x67660 | `()`: calls 0x63008 with three word slots; a negative result is returned; else the first word times 1,000,000 plus the second times 1,000 plus the third (32-bit) | established; observed |
| 0x2aa04 | `(rec, id, family, check)`: calls 0x2a3d8 with `rec`; a non-zero result is returned. Else gathers bit 0 of the 64 bytes at `rec + 32` into eight bytes (first bit lowest), runs a table-driven CRC over them (the 256 bytes at flash 0x163bb8, reached as `gp[-31480] + 0xd9260`, are the standard Dallas CRC-8 table), returns 3 when the result is not 0, and stores bytes 6 down to 1 to `id[0]` up to `id[5]`, byte 0 to `*family` and byte 7 to `*check`, each only when the pointer is not null | established; observed |
| 0x4eea0 | `(n)`: loads and stores in the four register blocks at `node(n)`, +0x10000, +0x20000 and +0x30000, with clearing loops, a call to 0x4e838 in the middle and a copy loop of up to 16 words after it | established; observed |
| 0x5c54 | `()`: jumps to its own tail through the uncached alias, sets the page mask to `0x1fe000` and coprocessor 0 register 21 to 0, calls 0x5b30 with (62, 1, `0xc00000001fc00000`, `0x7f0012`, `0x7f4012`), and returns to its caller through the mapped alias | established; observed |
| 0x2ef0, 0x2f80, 0x2ffc | clear the tags of the instruction, data and secondary caches: they call the size routine (0x2b10, 0x2b34, 0x2af0) and write TagLo, TagHi and ErrCtl zero (data TagHi `0x20000000`), then `cache` ops 0x8, 0x9 or 0xb by index over every line and ops 0x1c, 0x1d or 0x1f over the data. 0x2ef0 also clears bit 6 of `$f6` and sets `$f7` to 0 | established; observed |
| 0x2b54, 0x2d30 | write synthetic tag values from four 24-byte records (flash 0x8a130 and 0x8a190) through every line and way and read them back (instruction and data cache); a second pass with the records' other fields. Return 0, or 11 or 12 (tag, way 0 or 1) and 9 or 10 (second pass) for 0x2b54, 3 or 4 and 1 or 2 for 0x2d30 | established; observed |
| 0x27cc | calls 0x4980 with `a0` = `0xc00000001fc028cc`, writes coprocessor 0 register 25 selects 0 to 3, 6 and 7 (the performance counters), runs 100,001 rounds of `cache` ops 0xb and 0x1f on index `0xa800000000000000`, clears two counters and returns its own address | established; observed |

All 39 are SGI's instruction sequences in `naked_asm` ([pk_f.rs](../../../ip35/prom/src/pk_f.rs)) and assemble to SGI's bytes, with the same registers, frame and delay slots, so each retires SGI's
instruction count and the hybrid's trace equals the previous hybrid's. Rust was not tried for any of them: the branching leaves (the formatters, parser, copy, searches) are 40 to 880 instructions of
SGI's own scheduling, whose count the model needs, and the callers' argument set-up and delay slots are the content. Branches and `j` instructions inside a function are labels; the stubs of
0x4ecd0 branch to an address inside 0x4ec80, written as that function's symbol plus 72.

The differential harness (`tools/ip27prom-diff/scenarios_ip35.py`) covers each routine, and scenarios patch the flash tables where the data is synthetic (the tag records, the row tables). Unverified:
what the registers, records and tables are for, and the table at 0x151ed8 and the letter substitutions of 0x4e2c8, which are read only through scenarios that pass whatever the table holds.
