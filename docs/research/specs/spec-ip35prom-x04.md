# IP35 CPU PROM 6.210, work package x04: coprocessor 0 accessors reached by register number

Written from the shipped 6.210 payload (segment sha256 `55492438...`). Grades as in [package a](spec-ip35prom-a.md): established (the instructions were read),
observed (the stock run executed it). Nothing here is executed in slices 1 to 4, so the differential harness alone reaches it.

The code at `0x3c40` (read, in package f) and `0x3d68` (write) turns a register number into a jump: entry `n` of a table of two-instruction routines
(`jr $ra`, then the move in its delay slot) is `n * 8` bytes past the table start, `0x3c68` for reads and `0x3d90` for writes. Each entry is also a call
target of its own, so each is a function. This package covers the read entries 16 to 29 and 31 (30 is package e's `0x3d58`), the write entries 1 to 4
and the write dispatcher; entry 0 of the write table is the last two words of the dispatcher's span.

| Address | Behaviour | Grade |
|---|---|---|
| 0x03ce8 + 8(n-16), n = 16 to 29, 31 | returns coprocessor 0 register `n` as a doubleword (`dmfc0`, select 0): Config, LLAddr, WatchLo, WatchHi, XContext, registers 21 to 24, PerfCnt, ECC, CacheErr, TagLo, TagHi, register 31 (`0x3ce8` to `0x3d50`, `0x3d60`) | established |
| 0x03d98, 0x03da0, 0x03da8, 0x03db0 | `(n, value)`: coprocessor 0 register 1, 2, 3, 4 (Random, EntryLo0, EntryLo1, Context) = `value` (the second argument; `dmtc0` in the return's delay slot) | established |
| 0x03d68 | `(n, value)`: writes coprocessor 0 register `n` by jumping to `0x3d90 + 8n`, whose `jr $ra; dmtc0 $a1, $n` returns to the caller. `$ra` is preserved; `$v0` (`n * 8`), `$k0` and `$k1` are scratch. 10 instructions run before the entry. The last two words of its span are entry 0 (`dmtc0 $a1, $0`, Index). A number past 31 runs whatever follows the table | established |

**Rebuild.** Each routine is a coprocessor 0 move, which Rust cannot express, so each is a `naked` function with the move in the return's delay slot
([pk_x04.rs](../../../ip35/prom/src/pk_x04.rs)): QEMU schedules the two processors by instruction count and a compiled body would add a word. The dispatcher
is assembly for the same reason: the register is named inside the instruction, so a Rust `match` would need 32 arms, far past the 48 bytes of the span, and
the jump goes to fixed flash addresses that other routines occupy. The sequence is the minimum that builds a PC-relative address and keeps `$ra`, and it matches SGI's in length because the instruction count must. Open: once every table entry is rebuilt, a dispatcher that is one indexed call replaces it.

The harness (`tools/ip27prom-diff/scenarios_ip35_x04.py`, 186 scenarios) reads each of the 15 registers on six doublewords (zero, one, all ones, bit 63,
two mixed), writes registers 1 to 4 through their own entries on the same six, and drives the dispatcher with 24 register numbers (0 to 6, 8 to 11, 13 to 20, 25 to 29;
the numbers above 4 run SGI's bytes on both sides) and three values. All are identical to stock with SGI's instruction count. Changing `dmfc0 $v0, $17` to `$18` in the ELF is caught
by all six of its scenarios. Unverified: what the callers pass, and what the writes do to the real R14000 (the harness scripts the registers).
