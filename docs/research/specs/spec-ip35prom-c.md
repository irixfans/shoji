# IP35 CPU PROM 6.210, work package c: leaf routines of slice 2

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the slice 2 stock trace ([notebook](../../notebooks/prom.md)). Grades and
conventions as in [package a](spec-ip35prom-a.md): established (the instructions were read), observed (the stock run did it on the model).
Every routine here is a leaf (no calls, no coprocessor 0) that the stock run executes between reset and `Testing/Initializing memory ... DONE`;
what the fields and registers are for is not read here. "Node window" is `0x9200000000000000` plus the register offset, and `node(n)` below is
`0x9200000001c00000 + (n << 33)`, the stride the per-node routines use.

| Address | Behaviour | Grade |
|---|---|---|
| 0x29ebc, 0x683b0 | return 1 | established; observed |
| 0x30ccc | returns 0 | established; observed |
| 0x4c81c | `(rec)`: 1 when bits 5:4 of the word at `rec + 36` are zero, else 0 | established; observed |
| 0x132b8 | `(table, index, value)`: stores `value` as a doubleword at `*table + 4 * s`, where `s` is `index * 2` taken as a signed 32-bit number | established |
| 0x4bdd4 | `(base, n)`: returns bit 0 of the word at `base + 64 * (n & 7) + 284` | established; observed |
| 0x4d5d4 | `(base, n, flags)`: sets bit 0 of that word, and bit 1 as well when bit 1 of `flags` is set; keeps a 32-byte frame and reloads `base` from it | established |
| 0x2c7a4 | `(rec)`: with `p = *(rec + 8)`, sets bits 2:1 of the word at `p + 4` and stores `0xff00` in the word at `p + 12` | established; observed |
| 0x641b8 | stores a zero doubleword at node window `+0x1608018` (the same register `0x066dc` clears) | established; observed |
| 0x0125c | stores `0x07f80000` as a doubleword at node window `+0x1608008` | established; observed |
| 0x1c9b4 | `(p)`: the 24-bit number whose bytes at `p`, `p + 1`, `p + 2` are least significant first | established; observed |
| 0x29df0 | `(base, offset)`: 0 when `base` is null, else the byte at `base + (offset & 0xffffffff)` | established; observed |
| 0x2afc0 | `(base, value, flag)`: stores byte `value` at `base + 0x20000 + 368` when `flag` is nonzero, else at `+ 376` | established; observed |
| 0x2c0d8 | `(a, b)`: with `t = 2a + 2` (32-bit) when the 64-bit `a` is below 3, else `a + 4`, returns `(t + 16 * b) << 20` as a signed 32-bit number | established; observed |
| 0x67d28 | `(rec)`: when the word at `rec + 320` is zero, stores 1 there and zero in the words at `+ 432` and `+ 424`; returns 1 either way | established; observed |
| 0x0d7b8 | `(base, index)`: 0 when the word at `base + 24 * index + 328` is -1, else 1 | established; observed |
| 0x13280 | `(rec)`: with `b = *(rec + 152) << 16` (32-bit), stores `b + 0x20000`, `b + 0x10100`, `b + 0x10000`, `b + 0x100` in the words at `rec + 176`, `172`, `168`, `164`, in that order | established; observed |
| 0x038a0 | `(x)`: the parity of the 64-bit argument (1 for an odd number of set bits) | established; observed |
| 0x2b094 | `(rec)`: word stores to `rec + 40` (1, then 0), a read-modify-write of `rec + 44` clearing bit 30, then `rec + 40` = `0x7ae5e`, `rec + 60` = 0 and `rec + 52` = `0x3000c0` | established; observed |
| 0x4e878 | `(n, v)`: replaces bits 5:0 of the doubleword at `node(n) + 0x128` with those of `v` | established; observed |
| 0x4ee60 | `(n)`: stores all ones at `node(n) + 0x100` and at `0x9200000001800000 + (n << 33) + 0x10`, and `0xff01` at `node(n) + 0x110` and `+ 0x118` | established; observed |
| 0x4e838 | `(n)`: clears the sixty doublewords at `node(n) + 0x400` to `+ 0x5df` in four-doubleword steps | established; observed |
| 0x4dbec | `(n)`: stores `0xff01` at `node(n) + 0x118` | established; observed |
| 0x53208 | `(n)`: with `g` the doubleword at `gp - 32432` (the global pointer table), returns the low nibble of the doubleword at `g + (n << 33) + 32` | established; observed |
| 0x17268 | the processor interface's CPU number register (`+0x1000020`) sign-extended from 16 bits | established; observed |
| 0x6b5d0 | bits 39:32 of the doubleword at node window `+0x1600000` | established; observed |
| 0x2c768 | `(x)`: 1 when `x` equals, as a signed 64-bit number, one of the six words at `*(gp - 31480) + 0xb0000 - 3104`, else 0 | established; observed |
| 0x6b54c | `(value)`: stores `value` at `0x9000000010000000 + 0xc0 + 8 * cpu`, where `cpu` is the CPU number register; uses `k0` and `k1` | established; observed (`0xd` to `...c0` for processor 0, to `...d0` for processor 2) |
| 0x0d700 | `(a, b)`: `halfword(entry) ^ (a >> 8)` in 16 bits, where `entry` is the flash halfword at `0x1fc00000 + 0x153558 + 2 * ((a ^ b) & 0xff)`; a table-driven 16-bit checksum step | established; observed |
| 0x675a0 | `(s)`: the length of the zero-terminated string at `s` | established; observed |
| 0x675c8 | `(dst, src)`: copies the string and its terminator, returns `dst` | established; observed |
| 0x18514 | `(dst, src, n)`: copies at most `n` bytes of the string, stopping after the terminator, returns `dst` | established; observed |
| 0x6b8c0 | `(buf)`: stores `ra`, `sp`, `s8` and `s0` to `s7` as eleven doublewords at `buf`; returns 0 | established; observed |

The rebuild ([pk_c.rs](../../../ip35/prom/src/pk_c.rs)) writes `0x1c9b4` and `0x641b8` in Rust and the other 31 as SGI's instruction sequences. The Rust compiler leaves a
return's delay slot empty and does not fill a branch's, so a function whose SGI schedule uses them comes out a word longer than SGI's (the overlay refuses a function over
SGI's size) or retires a different count, and QEMU schedules the two processors by that count. Tried and refused for this reason: `0x4c81c`, `0x4bdd4`, `0x29df0` (too long),
`0x67d28` (9 instructions against 7), `0x0d7b8` (11 against 10). All 33 assemble to SGI's bytes except the two Rust ones.

The differential harness (`tools/ip27prom-diff/scenarios_ip35.py`) has 144 scenarios of this package; 138 are of routines whose bytes equal SGI's, so they show only that the
scripted inputs reach the path. Unverified: the table entry `0x0d700` reads (the flash offset above is read from the instructions, not checked against a use), and which structure
the record routines (`0x4c81c`, `0x2c7a4`, `0x67d28`, `0x13280`, `0x2b094`) belong to.
