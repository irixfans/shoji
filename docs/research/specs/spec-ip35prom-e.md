# IP35 CPU PROM 6.210, work package e: cache, TLB and coprocessor 0 leaves, and routines that make one call

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the slice 2 stock trace ([notebook](../../notebooks/prom.md)). Grades and
conventions as in [package a](spec-ip35prom-a.md), [c](spec-ip35prom-c.md) and [d](spec-ip35prom-d.md): established (the instructions were read), observed (the stock run
executed the routine on the model). Every routine runs between reset and `Testing/Initializing memory ... DONE`. What the registers and records are for is
not read here. `node(n)` is `0x9200000001c00000 + (n << 33)`; "the flag word at X" is a word of the PROM's own data at flash offset X, which the routine
only reads. A routine that "calls F" passes the argument registers it was given on, except those named. Arguments are in `a0` upward in SGI's order.

Coprocessor 0 and the caches:

| Address | Behaviour | Grade |
|---|---|---|
| 0x3cd0, 0x3ce0, 0x3d58 | return Cause, PRId and ErrorEPC as 64-bit reads (`dmfc0`) | established; observed |
| 0x2af0 | returns `1 << (19 + f)`, `f` being Config bits 18:16 | established; observed |
| 0x2b10 | returns `1 << (12 + f)`, `f` being Config bits 31:29 | established; observed |
| 0x2b34 | returns `1 << (12 + f)`, `f` being Config bits 28:26 | established; observed |
| 0x5c20 | writes a TLB entry with both EntryLo words 0 and EntryHi `0xc000000000000000` at each index from 63 down to 0; returns -1 | established; observed |
| 0x5b30 | three routines, each first jumping to its own body through the uncached alias of the flash. The first `(index, hi, mask, lo0, lo1)` sets EntryHi to `hi \| (mask & ~0x7fff)`, the EntryLo words to `lo0` and `lo1` and Index to `index`, and writes that entry. The other two (at +0x50 and +0x94, not run in slice 2) read entry `index` back: the first returns its EntryHi, the second its EntryLo0 when `a1` is 0 and EntryLo1 otherwise; both restore the old EntryHi | established; observed (the first) |
| 0x28cc | walks eight 208-byte records in the PROM's data at flash offsets `0x89a20` to `0x8a0a0`. Each has a doubleword address `p`, then words `h` at +8 and `l` at +12: TagHi = `h`, TagLo = `l`, one `cache` op 0x8 at `p`. Sixteen 12-byte entries follow, each TagHi, TagLo and ECC then a `cache` op 0x1c at `p`, and `p` moves on by 4 | established; observed |
| 0x29a4 | with k0 = `0xa800000000000000`: TagLo 0 three times, `cache` ops 0xb at +0, 0x1f at +0 and +8, 0x7 at +0, 0x1b at +0 and +8; TagLo, TagHi and ECC all ones, the same ops; the three registers 0; then 512 passes over k0 stepping 128 bytes: `cache` 0xb at +0 and +1, 0x1f at +0, +1, +16, +17 and so on to +112, +113. Then stores `0xdeadbeefcafecafe` to the doubleword at node window `+0x1000020` and reads the counter at `+0x1030100` until it has passed its first reading plus `0x393870` (an unsigned compare) | established; observed |
| 0x6b99c | `(v)`: nothing when the flag word at `0x8a9d0` is not 0; else a `sync` and floating-point register 1 = `v` (`dmtc1`) | established; observed |
| 0x6b934 | `(new, old)`: returns 0 at once when the flag word at `0x8a9d0` is not 0. Else stores floating-point register 1 at `*old` when `old` is not null, sets it to `new`, and for a `new` that is not 0 continues in the routine at 0x6b8c0 (which saves registers at `new`, returns 0) | established; observed |

Routines that call one other (the call is `jal` unless said; each keeps a 16-byte frame holding `ra`):

| Address | Behaviour | Grade |
|---|---|---|
| 0x12e70 | calls 0x12758, passing nothing changed | established; observed |
| 0x1371c | calls 0x134b8 | established; observed |
| 0x1ed30 | calls 0x12de4 | established; observed |
| 0x4eaa0 | calls 0x4e080 | established; observed |
| 0x503bc | calls 0x0f308 | established; observed |
| 0x67b74 | calls 0x6b54c | established; observed |
| 0x4ea30 | calls 0x17354 with `a2` = 1 | established; observed |
| 0x68f48 | calls 0x503bc with `a2` = 15 | established; observed |
| 0x5fef0 | calls 0x33598 with `a1` = 0 | established; observed |
| 0x132d0 | calls 0x132b8 with `a1` = 85, `a2` = 152 | established; observed |
| 0x134b8 | calls 0x132b8 with `a1` = 0, `a2` = 240 | established; observed |
| 0x4bdb4 | calls 0x4d20c with `a2` = `0x0f003200` | established; observed |
| 0x62fe8 | calls 0x42020 with `a4` = `a3` and `a3` = 0 | established; observed |
| 0x667f0 | calls 0x41fb8 with `a2` = `0x7fffffff` | established; observed |
| 0x12758, 0x12908 | call 0x12788 with `a4` = `0xc00000001fc00000` plus `0xcc7c` and `0xcc88` (addresses in the PROM's data) | established; observed |
| 0x49b84 | `(a, b)`: calls 0x2ae88 with `a0` = `0xc00000001fc061fc` (an address in the PROM's data), `a1` = `a`, `a2` = `b` | established; observed |
| 0x2ae60 | `(rec, x, y)`: stores `x` as a doubleword at `rec`, `y` at `rec + 8`, words of 0 at `rec + 16` and `rec + 20`, then calls 0x2ab6c with `rec` | established; observed |
| 0x2ab6c | `(rec)`: calls (`jalr`) the function at `*rec` with `a0` = the doubleword at `rec + 8`, `a1` = 520, `a2` = 65, `a3` = 500 | established; observed |
| 0x66a8 | `(dst, v, base, digits)`: calls 0x6624 on the same; when `v` is negative it first stores `-` at `dst` and passes `dst + 1` and `-v` | established; observed |
| 0x53220 | `(n, a1, a2, a3 ... a7)`: stores `a2` to `a7` at `sp + 32` to `sp + 72` and calls 0x62418 with `a0` = the low 16 bits of `n` as a signed number, `a1`, `a2` and `a3` = `sp + 40` | established; observed |
| 0x43004 | `(x)`: calls 0x42f84 with `a0` = bits 39:33 of `x`, `a1` = the address of a stack doubleword, `a2` = 0; returns 1 when it returns non-zero, else that doubleword | established; observed |
| 0x4d61c | `(us)`: calls 0x6b79c (the microsecond wait) with `us` when the word at flash offset `0x153758` is 0; else nothing | established; observed |
| 0x674d8 | `(s)`: finds the terminator of the string `s`, calls 0x675c8 with `a0` pointing at it (the other arguments untouched), returns `s` | established; observed |
| 0x1edec | `(rec, p, q)`: words of 0 at `*p` and `*q`; the doubleword at `gp[-31600]` goes to `rec + 144`; calls 0x132f0 with `rec`, `p`, `q`. Returns its result when non-zero, else -6 when the word at `rec + 8` is below `0x200000` (signed), else 0 | established; observed |
| 0x3368c | `(buf, fmt, args)`: puts `buf` in a stack slot and calls 0x29548 with `a0` = `0xc00000001fc3c994` (the routine 0x3c994, which stores a byte where a pointer says and advances it), `a1` = the slot's address, `a2` = `fmt`, `a3` = `args`; then stores a zero byte where the slot now points; returns 0 | established; observed |
| 0x4dc98 | `(n)`: sets bit 4 of the doubleword at `node(n) + 0x20`, then calls 0x040e0 with 10000 (the store is in the call's delay slot) | established; observed |
| 0x4eabc | `(n)`: sets bit 10 of the doubleword at `node(n) + 0x128`, then 0x040e0 with 10000 | established; observed |
| 0x4dc44 | `(n, v)`: replaces bits 15:13 of `node(n) + 0x20` with `v & 7`, then 0x040e0 with 10000 | established; observed |
| 0x4ea4c | `(n, v)`: replaces bits 3:0 of `node(n) + 0x20` with `v & 15` and clears bit 4, then 0x040e0 with 10000 | established; observed |
| 0x4eafc | `(n, v)`: replaces bit 17 of `node(n) + 0x20` with `v & 1`, then 0x040e0 with 10000 | established; observed |
| 0x4eb50 | `(n, v)`: replaces bits 27:26 of `node(n) + 0x128` with `v & 3`, then 0x040e0 with 10000 | established; observed |

All 44 are SGI's instruction sequences in `naked_asm` ([pk_e.rs](../../../ip35/prom/src/pk_e.rs)) and assemble to SGI's bytes, with the same registers, frame and delay slots, so each retires
SGI's instruction count and the hybrid's trace equals the 72-function hybrid's. Rust was not tried for any of them: the leaves are one or two instructions of coprocessor 0 or
`cache` loops, and the callers' frames, delay slots and argument set-up are the content. The branch at `0x6b970` goes to another function's start (0x6b8c0); the linker takes it as a PC-relative
reference to that function's symbol. Only the first of the three routines in 0x5b30 runs in slice 2 and in the harness (`check` enters at a function's first address).

The differential harness (`tools/ip27prom-diff/scenarios_ip35.py`) has 222 scenarios of this package, all identical to SGI's bytes, so they show that the scripted inputs reach the paths. Unverified: what the
node registers, the record fields and the three PROM data words are for, and the two routines of 0x5b30 that no scenario enters.
