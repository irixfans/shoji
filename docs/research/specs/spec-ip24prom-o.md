# Indy and Indigo2 PROM (IP24 5.3 Rev B10), work package o: 25 leaf routines of slice 2's call closure

Written from the shipped IP24 5.3 Rev B10 image (sha256 `333a0b2e...`). Grades and address conventions are [package a's](spec-ip24prom-a.md): established means the
instructions were read, and addresses are flash offsets. These are 25 leaf-level functions of slice 2's call closure (what its 393 executed functions can reach by calls); only `0x3bc6c`, `0x3bd54` and `0x3dd10` run in the stock slice (`ip22/prom/executed.d/s2.txt`). What the words of the RAM block at `0xa8740000` mean is not read here, so the
routines carry descriptive names. `0x3cac0` is the formatted console print and `0x2c204` and `0x2c1f8` walk the first-child and next-sibling links of the PROM's records ([spec l](spec-ip24prom-l.md)).

| Address | Behaviour | Grade |
|---|---|---|
| 0x3b104 | `(n)`: when `n - 1` is below 18 calls `0x3cac0` with the text the table at `0x9fc53ea8` holds for it, else with the text at `0x9fc53cb8`. Jump-table dispatch with `ra` saved in a 24-byte frame. | established |
| 0x3b22c | `(n)`: calls `0x3cac0` with the text for a flag value: 0 to 32 through the table at `0x9fc53ef0`, 64 up to `0x40000000` and `0x80000000` by compare chain, else the text at `0x9fc53dac`. | established |
| 0x3b400 | `(a, b, c, f)` and a fifth argument `s`: calls `0x0e278()`, then `f(a, b, c)` with `sp` set to `s - 32` (the current `sp - 32` when `s` is 0) and the old `sp` stored at `s - 16`; returns `f`'s result with `sp` restored. SGI's instructions: `sp` is switched in the `jalr` delay slot. | established |
| 0x3bc6c | Calls `0x106d0()` for a record of six halfwords (year, month, day, hour, minute, second) and returns `year * 31,536,000 + 86,400 * (sum of the first month - 1 words of the table at 0x9fc7ec20 + day - 1) + 3,600 * hour + 60 * minute + second`, in 32 bits; no leap days, and a zero month or day adds nothing. | established |
| 0x3bd54 | With the flag word at `0xa8746d10` set returns the word at `0xa8746d14`. Else `r = 0x2c204(0)` (-1 when none, or when `r[0]` is not zero), then the records below `r` (`0x2c204(r)`, then along `0x2c1f8`): the first whose words at +0 and +4 are both 1 has its word at +16 stored at `0xa8746d14` and the flag set; returns that word, or -1 when the flag is still clear. SGI's instructions: `s0` and `s1` are saved. | established |
| 0x3dd10 | `(src, dst, n)`: a memory move that copies forward, or backward when `src < dst < src + n`, in words of 16 or 32 bytes when both are aligned alike. | established |
| 0x3e178 | `(x)`: the low halfword of `x` with its bytes exchanged. | established |
| 0x3e190 | `(x)`: `x` with its four bytes reversed. | established |
| 0x3e2c8 | Executes `break 1` and returns. | established |
| 0x3e874 | Stores 1 in the word at `0xa8747380`. | established |
| 0x3e884 | Stores 0 in the word at `0xa8747380`. | established |
| 0x3f360 | `(p, i)`: `p[24] - 12 - 8 * i`, less for each slot `k` from 0 to `i` (the words at `p + 44 + 4k`, none when `i` is negative) 75 when it is null, else the record's word at +24 less its word at +16. | established |
| 0x40860 | `(r)`: calls `0x3cac0(0x9fc5455c, r[2])`, the word at +8. | established |
| 0x4323c | Stores `a0`, `a1` and `a2` in the argument slots at `sp + 0`, `+ 4` and `+ 8` (no frame) and returns 0. | established |
| 0x435a4 | `(name, table)`: `L = 0x441d0(name)`; for each pointer `e` of `table` up to `table + 4 * [table + 772]` runs `0x4485c(e, name, L)`; the first `e` with a zero result and `e[L]` equal to `=` is returned, else 0. SGI's instructions: `s0` to `s4` are saved. | established |
| 0x43668 | `(s, table)`: -1 with the text at `0x9fc54e90` printed when `table[772]` is 31 or more. Else `L = 0x441d0(s)`; when the string (`L + 1` bytes) does not fit before `table + 768` from the pool pointer `table[768]` calls `0x439cc(table)` to compact, and prints the text at `0x9fc54ea4` and returns -1 if it still does not. Then stores the pool pointer as entry `table[772]`, a zero after it, adds 1 to the count, copies the string there with `0x4419c` and moves the pool pointer past it; returns 0. SGI's instructions: frame of 48, `s` and `L + 1` are kept in frame words across the calls. | established |
| 0x439cc | `(p)`: frame of 824; clears a table in the frame with `0x433f0`, adds each string of `p` to it with `0x43668`, clears `p` with `0x433f0` and adds each string of the frame table back to `p`. Calls and is called by `0x43668`. | established |
| 0x44150 | `(a, b)`: the byte difference of the first mismatch of two strings, 0 when both end together. | established |
| 0x44a1c | `(v, p)`: stores `v` at `p + 4` and its sign extension (0 or -1) at `p`. | established |
| 0x44bf0 | `(s, c)`: the address of the last byte of `s` (NUL included) that equals `c`, or 0. | established |
| 0x456a0 | `(s, out)`: `p = 0x42710(s, out)`; a letter K, M or P (either case) at `p` shifts `*out` left by 10, 20 or 12 and returns `p + 1`; else returns `p`. SGI's instructions: `out` is kept in a frame word. | established |
| 0x45990 | `(p, v)`: stores `v` at `p + 48`. | established |
| 0x45a30 | `(p, f)`: with `h = p[14]` as a halfword: `f` nonzero clears bits 3:2 and sets bit 1; zero clears bit 1 and sets bits 3:2. | established |
| 0x45ab8 | `(p, a, b)`: stores `a` at `p + 40` and `b` at `p + 44`. | established |
| 0x46164 | Returns the word at `0xa874771c` masked with `0x10001`. | established |

Observed: the stock run executes only the three named above; the other 22 are tested by the harness alone, with their callees stubbed, or run for real in the pair below.

All 25 are SGI's instructions in `naked_asm` and assemble back to SGI's bytes (`tools/pack/asmgen.py` wrote them from the image; `overlay.py --profile ip24` leaves them byte-equal).
Some could be Rust, but the rule of the [README](../../../ip22/prom/README.md#rules-a-rebuilt-function-lives-by) keeps the calls' offsets, the frame words and the delay slots that matter
(`0x3b400` switches `sp` in a `jalr` delay slot, `0x43668` and `0x439cc` spill `a0` to the caller's slot and call each other, `0x3f360` does its subtraction in delay slots), and the
leaves that are free of those are too short to repay a second form. `0x43668` and `0x439cc` go together: the scenarios run each with the other for real.

The differential harness (`tools/ip27prom-diff/scenarios_ip24_o.py`, registered from `scenarios_ip24.py`) has one group per routine except `0x3e2c8`: its only
instruction is a `break`, which the harness cannot run (it stops with an error for both images), so that routine's bytes are checked by the overlay alone. The print routines are driven
over every value of their tables and the compare chains, the move over 47 length and alignment pairs in both directions, and the lookups over empty, matching and missing tables.
All 298 scenarios end identical (SGI's bytes, so a scenario shows reach only).
