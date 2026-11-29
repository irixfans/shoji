# IP27 CPU PROM 6.156, work package aw: register accessors slice 6 does not run (flash 0x432c-0x4364, 0x436c-0x443c)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`), as for [package an](spec-ip27prom-an.md), whose grades it uses. Each routine is SGI's instruction sequence in assembly at SGI's address, so the rebuilt bytes equal SGI's. They are table entries the callers reach by offset, and the tables hold one 8-byte entry per register (`jr $31` with the move in the delay slot), so Rust's frame-free `ret` after the move would not fit.

| Address | Behaviour | Grade |
|---|---|---|
| 0x432c to 0x4364 (8 entries) | `dmtc0 $5, $24` to `$31`: write a1 to the CP0 register, in the entry at 0x426c + 8 * register | inferred |
| 0x436c | `dsll v0, a0, 3`; computed jump to 0x4394 + 8 * a0 through the return address of a `bal`; the routine's last two words are the entry for `$f0` (0x4394) | inferred |
| 0x439c to 0x443c (21 entries) | `dmfc1 $2, $f1` to `$f21`: the FP register's doubleword in v0 | inferred |

Paths read in the disassembly: all of them, straight-line. Slice 6 never executes any (executed.d/s6.txt). The harness (`scenarios_aw.py`) calls each entry with two doublewords (one with bit 63 set) and the dispatcher for registers 0 to 21 with the entries run for real; every scenario is `identical` and covers every instruction. The entries for `$f22` to `$f31` (0x4444 on) and the CP0 tables below `$24` belong to other packages, so the dispatcher is only driven to register 21 here.
