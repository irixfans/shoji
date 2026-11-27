# Indy and Indigo2 PROM (IP24 5.3 Rev B10), work package c: more routines of the first slice

Written from the shipped IP24 5.3 Rev B10 image (sha256 `333a0b2e...`) and the first-slice stock trace on iris ([notebook](../../notebooks/prom.md)). Grades and address
conventions are [package a's](spec-ip24prom-a.md): established means the instructions were read, and addresses are flash offsets. All 21 routines run in the first slice. What
the values mean beyond the routine (what the window at `0xbfbe0100` holds, what the words at `0xa87c7ad8` are) is not read here.

| Address | Behaviour | Grade |
|---|---|---|
| 0x1111c | `(index, count)`: calls `0x110b0(index, count, 0xa87416f8)` and returns `0xa87416f8` | established |
| 0x110b0 | `(index, count, dst)`: copies the low byte of `count` words from `0xbfbe0100 + 4 * index` to `dst`, then reads the same words again and drops them, and stores a zero byte after the copy. A count of 0 or less copies and reads nothing | established |
| 0x11050 | no arguments: byte `v = 0xa5`; for `i` from 0 to 255, `v ^= low byte of the word at 0xbfbe0100 + 4 * i` (not for `i` = 0), then `v` rotated left one bit when `i` is odd; returns `v` | established |
| 0x116e8 | frame of 32: reads byte 0 with `0x1111c(0, 1)`, returns 0 unless it equals `0x11050()`; then reads byte 1 the same way and returns 1 when its low six bits are 8, else 0 | established |
| 0x041d4 | frame of 24: clears bit 10 of the word at `0xbfa00004`, calls `0x0ea90`, calls `0x10ab8(5)`, sets bit 10 and calls `0x0ea90` again | established |
| 0x0e590 | `(addr, len)`: for each 128-byte line from `addr & ~0x7f` below `addr + len`: loads it, forms `line ^ 0x400000` (or-ed with `0x88000000` when below it), loads that and issues cache op `0x13` there | established |
| 0x0e648 | `(size, step)`: reads Config and returns at once when bit 17 is set; else zeroes TagLo and TagHi and issues cache op `0xb` at each `step` from `0x88000000` below `0x88000000 + size`, at least once | established |
| 0x0e69c | frame of 40: runs `0x0e5e8`, `0x0e618`, `0x0e648` with the (size, step) word pairs at `0xa87c7ad8`, `0xa87c7ae0`, `0xa87c7ae8` | established |
| 0x15c40 | `(base)`: frame of 24; returns 1 when `0x30fc0(base + 0x6a07c, 4)` is zero and the word at `base + 0x6a07c` is `0xdeadbeef`, else 0 | established |
| 0x2ce34 | frame of 24: with `p = 0x3e400(0x9fc50d20)`, returns 0 when `p` is nonzero and the byte at `p` is `v`; otherwise `0x0cf58() != 0` | established |
| 0x426b0 | `(c)`: with `t` the byte at `0x9fc7eef0 + (c & 0xff) + 1`: `c - 48` when bit 2 of `t` is set; 999999 when bits 1:0 are clear; else `c - 87`, with `c` first replaced by the byte at `0x9fc7eef0 + (c & 0xff) + 0x102` when bit 0 is set | established |
| 0x43404 | `(a0, a1, a2)`: frame of 112; clears the first byte of a local buffer, calls `0x43484(a0, a2, buffer)`, then returns `0x43764(buffer if its first byte is now nonzero else a0, a1, a2)` | established |
| 0x009d4 | stores `0xfeeddead` and HI at `0xa87c7ad0`; sets `sp` to `0x087ffff0` in `ra`'s top three address bits (kept in `0xa8740e40`) less 4096, so the caller runs on that stack; stores `0x01a5c()` at `0xa8740dbc` | established |
| 0x0c54c | frame of 24: stores into `0xa8740db0` the word at `0x9fc6dd18` when `0x0afe4()` is zero, else the word at `0x9fc6dd10` when `0x0afcc() < 2`, else the one at `0x9fc6dd14` | established |
| 0x11684 | `(a0, a1)`: frame of 32; with the word at `0x9fc556d0` zero returns 0; else `r = 0x0f568(a0, a1)`, then `0x1130c(a0)` unless `a1` is nonzero and points to a nonzero byte; returns `r` | established |
| 0x31418 | `(slot)`: frame of 32; `0x311e0(slot)` is doubled and divided by 1,000,000 (signed); when the byte at `0xa8745dc8 + 4 * slot` is zero, calls `0x3ce24(that address, 0x9fc513d0, the quotient)`; returns the address | established |
| 0x3e400 | `(a0)`: frame of 32; walks the zero-ended list of words at the address held in `0xa8746d60` (none when that is zero), calling `0x3e46c(a0, entry)` until one result is nonzero; returns it, or 0 | established |
| 0x046f0 | `(base, size)`: no frame, uses `s1` to `s3` and `k1` (return address) without saving them. Stores each address into itself at `base + 4`, `+ 8`, `+ 16` and so on while below `min(size, 0x1000000)`; reads them back, calling `0x03cd4(address, address)` for each mismatch; returns 1 if any mismatched, else 0 | established |
| 0x0db04 | no arguments: returns 0 when the word at `0xa8741338` is nonzero; else reads the low byte of `0xbfbe0000` once, then up to 1,000,000 more times; if one differs, stores 1 at `0xa8741338` and returns 0; otherwise returns 1 | established |
| 0x00d58 | no frame: zeroes bytes `0x07`, `0x0f`, `0x17`, `0x1b` of the block at `0xbfbd9880`; when bit 5 of `0xbfbd9858` is clear, writes bytes `2`, `0x42`, `0x82` to offset `0x3f` and `3` to offset `0x23`; then writes words `0x30` to `0xbfbd9878` and `0xf3` to `0xbfbd9850` | established |
| 0x00dcc | no frame: writes word 0 to `0xbfb91004`, byte `0x17` to `0xbfbc0003`, reads the byte at `0xbfbc0007`, and after a run of `nop`s writes a zero byte there | established |

The rebuild ([windy/prom/src/pk_c.rs](../../../windy/prom/src/pk_c.rs)) writes 20 of the 21 as SGI's instruction sequences in assembly, because a frame, a hazard slot, a delay slot, a
`k1` return, or the padding `nop`s between register accesses are the behaviour; each is byte-identical to SGI's. `0x11050` is Rust and
shorter (84 bytes of 96). The differential harness (`tools/ip27prom-diff/scenarios_ip24.py`) gained 139 scenarios, 6 of them on `0x11050`; `--mutate` on one of those catches 9 of 10 immediates. The
other 133 show only that the scenario takes its path. `0x009d4` moves the stack pointer for its caller, so its scenarios compare the stores and the return only.
