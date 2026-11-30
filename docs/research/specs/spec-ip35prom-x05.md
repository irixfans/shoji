# IP35 CPU PROM 6.210, work package new-05: coprocessor 0 write routines at 0x3db8 to 0x3e50

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the executed-block lists of slices 1 to 4 (`ip35/prom/executed.d`). Grades as in
[package a](spec-ip35prom-a.md): established (the instructions were read), observed (the stock run executed the routine on the model), inferred.

The range holds 20 routines of two instructions each, 8 bytes apart, with one coprocessor 0 register number each from 5 to 24. The run continues at both ends
(`0x3d98` to `0x3db0` for registers 1 to 4, `0x3e58` onwards for 25 and up); those belong to other packages. None of the 20 is in the executed lists of slices 1
to 4, so no caller is read and what the PROM writes through them is unknown.

Every routine is the same: `(unused, value)`. It returns, and `value` (the second argument register, `$a1`) is written as a doubleword
(`dmtc0`, select 0) to coprocessor 0 register N in the delay slot of the return. The first argument is not read. Nothing else is touched: no result,
no memory, no device. Established for all 20.

| Address | Register N | Name in the R10000 numbering (inferred; the page of the register map was not re-read here) |
|---|---|---|
| 0x03db8 | 5 | PageMask |
| 0x03dc0 | 6 | Wired |
| 0x03dc8 | 7 | reserved |
| 0x03dd0 | 8 | BadVAddr (read-only; the write has no effect in the architecture) |
| 0x03dd8 | 9 | Count |
| 0x03de0 | 10 | EntryHi |
| 0x03de8 | 11 | Compare |
| 0x03df0 | 12 | Status |
| 0x03df8 | 13 | Cause |
| 0x03e00 | 14 | EPC |
| 0x03e08 | 15 | PRId (read-only) |
| 0x03e10 | 16 | Config |
| 0x03e18 | 17 | LLAddr |
| 0x03e20 | 18 | WatchLo |
| 0x03e28 | 19 | WatchHi |
| 0x03e30 | 20 | XContext |
| 0x03e38 | 21 | reserved |
| 0x03e40 | 22 | reserved |
| 0x03e48 | 23 | Debug |
| 0x03e50 | 24 | DEPC |

**Rebuild.** [pk_x05.rs](../../../ip35/prom/src/pk_x05.rs) wrote all 20 from one macro; the routines for registers 8 to 24 (`0x3dd0` to `0x3e50`) now live in the CPU subsystem module [cpu.rs](../../../ip35/prom/src/cpu.rs), under the names `ip35/prom/subsystems.tsv` gives them, and `pk_x05.rs` keeps registers 5 to 7. They stay assembly because Rust cannot write coprocessor 0;
the macro takes the register number and emits `jr $ra` then `dmtc0 $a1, $N`, which assembles to SGI's bytes and retires SGI's two instructions. The
first draft used `mtc0` (32-bit) and the harness showed the difference at once: SGI's routines write the whole doubleword (bit 32 and above reach the
register).

**Harness.** `tools/ip27prom-diff/scenarios_ip35.py` runs seven scenarios per routine (140): the value 0, 1, 0x12345678, 0x80000000, 0xffffffff, a value
with bit 32 set (0x189abcdef) and all ones, with the first argument zero, small or all ones to show it is ignored. All 140 are identical to stock. The
harness logs each move as a coprocessor 0 request, so a wrong register, source register or width diverges. The routines have no immediate for the
mutation check to change. Unverified: what the PROM's callers write through them, and what the R14000 does with the high word of a doubleword write to
a 32-bit register such as Status (the harness models the register file, not the chip).
