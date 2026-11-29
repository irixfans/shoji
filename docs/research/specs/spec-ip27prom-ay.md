# IP27 CPU PROM 6.156, work package ay: functions slice 6 does not run (flash 0x455c to 0x57ec)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`, payload `c2c69bf3...`) by reading the disassembly of each routine. None of the 30 runs in any stock capture, so every grade is inferred from the instructions alone; the callers of 0x4800, 0x4848, 0x4cb0, 0x4ed0, 0x4fa4, 0x50c8, 0x513c, 0x54d8 and 0x5598 are other SGI routines, and the 12 FP-register setters, 0x45cc, 0x45e0, 0x472c, 0x47a8, 0x512c, 0x5634 and 0x57ec have no direct caller (they are reached through a table, a vector or by falling through, which this reading did not settle). Names are ours and say what the instructions do, not what SGI called them.

| Address | Behaviour | Grade |
|---|---|---|
| 0x455c | `(_, v)`: moves `a1` into FP register 20 in the return's delay slot. The FP registers hold the PROM's scratch state; 0x455c to 0x45b4 are one 8-byte routine per register 20 to 31. | inferred |
| 0x4564 | as 0x455c, FP register 21. | inferred |
| 0x456c | as 0x455c, FP register 22. | inferred |
| 0x4574 | as 0x455c, FP register 23. | inferred |
| 0x457c | as 0x455c, FP register 24. | inferred |
| 0x4584 | as 0x455c, FP register 25. | inferred |
| 0x458c | as 0x455c, FP register 26. | inferred |
| 0x4594 | as 0x455c, FP register 27. | inferred |
| 0x459c | as 0x455c, FP register 28. | inferred |
| 0x45a4 | as 0x455c, FP register 29. | inferred |
| 0x45ac | as 0x455c, FP register 30. | inferred |
| 0x45b4 | as 0x455c, FP register 31. | inferred |
| 0x45cc | An endless branch to itself. | inferred |
| 0x45e0 | 1 when bit 15 of CP0 Config is clear, else 0. | inferred |
| 0x46d4 | `(buf)`: stores `s0` to `s7` and `s8` at +0 to +64 of `buf`. | inferred |
| 0x4700 | `(buf)`: loads `s0` to `s7` and `s8` from +0 to +64 of `buf`. | inferred |
| 0x472c | `(buf)`: stores `at`, `v0`, `v1`, `a1` to `t7`, `s0` to `s7`, `t8`, `t9`, `k0`, `k1`, `gp`, `sp` and `s8` at their register number times 8 in `buf`. | inferred |
| 0x47a8 | The doubleword at 0x9200000001200020 shifted right 12 and kept to 12 bits, or-ed with CP0 Random's low 6 bits shifted left 12, xor-ed with the doubleword at 0x9200000001030100. | inferred |
| 0x4800 | `(nasid, flag)`: in the block at 0x9600000000002000 of that node, the doubleword at +8, plus the one at +40 when `flag`, with the node's block bits or-ed back in; the result is an address. | inferred |
| 0x4848 | 0x4800 for the node number in bits 15:8 of the doubleword at 0x9200000001600000, with the doubleword at 0x9200000001000020 as the flag. Ends in a branch to 0x4800. | inferred |
| 0x4cb0 | SGI's instructions: a reset-path step that keeps its return address in `s6`. Calls 0x5914, writes 10, 11 and 42 to the register slot the machine word at 0x9000000010000090 selects (calling 0x3470 and 0x34ec between), calls 0x3b10 and 0x4004 on the 0xa800 window, sets bit 1 and clears bit 18 of `$f0`, and ends in 0x58438 with the node number from bits 15:8 of the doubleword at 0x9200000001600000. | inferred |
| 0x4ed0 | SGI's instructions: a reset-path step that keeps its return address in `s6`. Calls 0x59a0, builds `sp` from the node's window and 0x5ac1c, calls 0x4004 and 0x58438 (node number as for 0x4cb0), and clears bits 1 and 18 of `$f0`. | inferred |
| 0x4fa4 | SGI's instructions: as 0x4ed0 after calls to 0x5914, 0x3470, 0x34ec, 0x356c and 0x5a98 (the node number as its argument). | inferred |
| 0x50c8 | Moves `at`, `a0` to `a2`, `v0`, `v1`, `t4` to `t7`, `t0` to `t3`, `s0` to `s5`, `t8`, `t9` and `sp` into FP registers 6 to 25, 27, 28 and 29, and returns. | inferred |
| 0x512c | Sets bits 29 and 26 of CP0 Status. Ends where 0x513c starts and runs on into it. | inferred |
| 0x513c | The inverse of 0x50c8: moves FP registers 6 to 25, 27, 28 and 29 back into the same general registers, and returns. | inferred |
| 0x54d8 | `(buf)`: stores zero, the parked FP registers (0x50c8's), `a3`, `s7`, `k0`, `k1`, `gp`, `s8` and `$f31` at their register number times 8 in `buf`, then CP0 Status (+256), Cause (+264), EPC (+272), BadVAddr (+280), ErrorEPC (+288), CacheErr (+296) and LLAddr (+304). | inferred |
| 0x5598 | Calls `t0` with `gp` set to `t1`, on a 32-byte frame that keeps the caller's `gp` and `ra`. | inferred |
| 0x5634 | `(p, end, v)`: while `p` is below `end` (unsigned), stores the low word of `v` at +0, +8, +16 and +24 of `p` and steps `p` by 32. | inferred |
| 0x57ec | A single `nop` that runs on into 0x57f0. | inferred |

Why Rust is only 0x45e0 and 0x47a8: they take and clobber nothing the C calling convention does not already allow. 0x5634 in Rust is 56 bytes against a 52-byte range. The rest use `at`, `k0`, `k1`, `s6` as a return address, FP registers as storage, a stack they set themselves, or fall into the next routine, so a caller can rely on registers a compiler would reuse; they are SGI's instruction sequences in assembly (`ip27/prom/src/pk_ay.rs`), laid at SGI's addresses. The overlay's output equals the payload over all 28 (`python3 -I tools/pack/overlay.py` then a byte compare).

The harness (`scenarios_ay.py`; 73 seeded scenarios) compares both builds on 0x455c to 0x45b4, 0x45e0 to 0x5634. 0x45cc (a branch to itself) and 0x57ec (a nop that runs on into 0x57f0) never return, so the harness cannot run them and only the byte comparison covers them. Callees of the reset-path steps are stubbed; 0x513c and 0x512c compare only `v0` and the callee-saved registers of the general registers they load. The two Rust routines pass the mutation check (1 of 2 and 7 of 8 immediates noticed).

Frames are none for all 30 (0x5598 builds its own 32-byte frame as SGI does). Slice 6 does not run any of them, so no comparer capture was made.
