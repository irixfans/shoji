# Indy and Indigo2 PROM (IP24 5.3 Rev B10), work package b: the next small routines of the first slice

Written from the shipped IP24 5.3 Rev B10 image (sha256 `333a0b2e...`) and the first-slice stock trace on iris ([notebook](../../notebooks/prom.md)). Grades and address
conventions are [package a's](spec-ip24prom-a.md): established means the instructions were read, and addresses are flash offsets. All 19 routines run in the first slice.
What the values mean beyond the routine (which cache a range is, what the words at `0xa87c7ad8` hold) is not read here.

| Address | Behaviour | Grade |
|---|---|---|
| 0x0dc14 | frame of 40 bytes; calls `0x0d360` with the address of a local, then returns the word at `0xa8741330` | established |
| 0x0be10 | `(c)`: stores `c` in its caller's argument slot, calls `0x20388` with `c & 0xff`, returns its result | established |
| 0x34d9c | `(c)`: stores `c` in the caller's slot, calls `0x0cf58(c)`. Nonzero: returns `0x2ca38(address of the stored low byte, 1)`. Zero: returns `0x0be10(the stored low byte)` | established |
| 0x0e5e8, 0x0e618 | `(size, step)`: zeroes CP0 TagLo and TagHi, then issues cache op `0x8` (`0x9`) at every `step` bytes from `0x88000000` while the address is below `0x88000000 + size`, at least once (index-store-tag, instruction and data cache) | established |
| 0x01e00 | no arguments: size and step are the words at `0xa87c7ad8` and `0xa87c7adc`; issues cache op `0x14` (fill, instruction cache) over the range as above | established |
| 0x01e34, 0x01e68 | the same walk with the words at `0xa87c7ae0`/`ae4` and `0xa87c7ae8`/`aec`, loading one word into `zero` at each step | established |
| 0x02830 | frame of 24 bytes: calls `0x0e69c`; calls `0x01e68` only if the word at `0xa87c7ae8` is nonzero; calls `0x01e34`, `0x01e00`, `0x0e69c` | established |
| 0x42030, 0x42064 | save and restore of `ra`, `sp`, `s8` and `s0` to `s7` in a 44-byte buffer at `a0`. The save returns 0. The restore returns through the saved `ra` with `v0` = `a1`, or 1 when `a1` is 0 | established |
| 0x04798, 0x047d8 | reads Config, replaces bits 2:0 with 3 (4798) or 2 (47d8), writes it back, then eight `nop`s (the CPU's write-to-use hazard) before returning | established |
| 0x01984 | `(bank, half)`: the write counterpart of package a's `0x019d4`: selects the register pair half as that routine does (banks 0 and 1 at `0xbfa000c4`, 2 and 3 at `0xbfa000cc`), replaces the high half (even bank) with `half << 16` or the low half (odd bank) with `half` as given (not masked to 16 bits), stores it, then reads CPUCTRL0 (`0xbfa00004`) | established |
| 0x01860 | `(bank, size)`: with `size <= 0`, calls `0x01984(bank, 0)` and returns 0. Otherwise builds `((size - 1) << 8) \| (0x4000 if size & 0x2a else 0)`, calls `0x01984(bank, value \| 0xff)` and returns `value`. The return address is kept in `t9`. `size - 1` is an overflow-trapping subtract that cannot trap for a positive size | established |
| 0x1ff90 | `(n)`: `(16 n + 0x3807c0) / (32 n) - 2`, signed. SGI's code traps on a zero divisor (`break 7`) and on `0x80000000 / -1` (`break 6`) | established |
| 0x0b028 | reads the word at `0xbfbd9858` (the strapping word of package a's `0x0afcc`): 0 unless bits 7:5 are `001`; else 2 if bit 0 is set, else 1 if bits 4:1 are below 2, else 2 | established |
| 0x132d0 | frame of 24 bytes: block base is `0x1fbd9880` when `0x0b028` returns nonzero, else `0x1fbd9000`; reads the byte at offset `0x13` through the uncached window and returns its bit 1 | established |
| 0x44100 | `(dst, src)`: appends the string at `src` to the one at `dst`, one byte at a time with the NUL last, and returns `dst` | established |

The rebuild ([windy/prom/src/pk_b.rs](../../../windy/prom/src/pk_b.rs)) writes 17 of the 19 as SGI's instruction sequences in assembly, because a frame, a hazard slot, a delay slot, the
`t9` return or a trapping divide is the behaviour; each is byte-identical to SGI's. `0x0b028` and `0x44100` are Rust and shorter than SGI's (52 and 48 bytes of 80). The differential harness
(`tools/ip27prom-diff/scenarios_ip24.py`) gained 159 scenarios, 41 of them on the two Rust routines; the 118 on byte-identical routines show only that the scenario takes its path. The harness
cannot compare a run that ends in `break`, so the two trapping cases of `0x1ff90` are not scenarios.
