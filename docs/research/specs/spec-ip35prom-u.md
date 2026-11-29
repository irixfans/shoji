# IP35 CPU PROM 6.210, work package u: small routines at the start of the flash code

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the executed-block lists of slices 1 to 4 (`ip35/prom/executed.d`). Grades and
conventions as in [package a](spec-ip35prom-a.md) and [package b](spec-ip35prom-b.md): established (the instructions were read), observed (the stock run
executed the routine on the model). These 23 routines (the 24th in the range, `0x3ad4`, is in package n) lie between `0x39a8` and `0x3b50`, among the four package b already rebuilt (`0x3a2c`, `0x3a38`,
`0x3a70`, `0x3a80`). All but one are leaves of two to four instructions; none touches memory or a device. None is executed in slices 1 to 4 (the one routine that is, `0x3ad4`, is in package n);
they are reached by the differential harness alone, so their callers are not read and what the floating-point registers hold is unknown.

| Address | Behaviour | Grade |
|---|---|---|
| 0x039a8 | `(a, b)`: greatest common divisor by Euclid's algorithm, 20 instructions. A zero `a` returns `b`, a zero `b` returns `a`. Otherwise one unsigned remainder (`ddivu`, the remainder read from `HI`) replaces the larger by its remainder on the smaller, chosen by a signed compare, and the loop repeats. A value with bit 63 set can make the signed compare pick the wrong order and loop for ever (`a` = -1, `b` = 5 never ends) | established |
| 0x039f8 | returns coprocessor 0 register 15 (PRId) | established |
| 0x03a04 | returns floating-point control register 0 (FIR); the `nop` after the read is SGI's, not a delay slot | established |
| 0x03a14 | `(value)`: moves `value` to floating-point register 0 | established |
| 0x03a20 | returns floating-point register 0 | established |
| 0x03a44 | `(flag)`: sets bit 16 of floating-point register 0 when `flag` is non-zero and clears it otherwise, leaving the other 63 bits; the new value stays in `v0` | established |
| 0x03a8c, 0x03ab0 | return floating-point register 4 (two copies) | established |
| 0x03a98, 0x03abc | return 9600 (`0x2580`) (two copies) | established |
| 0x03aa4 | `(value)`: moves `value` to floating-point register 4 (a second copy of `0x3a80`) | established |
| 0x03ac8 | `(value)`: moves `value` to floating-point register 5 | established |
| 0x03ae0 | returns floating-point register 6 | established |
| 0x03aec | `(value)`: moves `value` to floating-point register 6 | established |
| 0x03af8 | returns floating-point register 7 | established |
| 0x03b04 | `(value)`: moves `value` to floating-point register 7 | established |
| 0x03b10 | `(value)`: returns with `$sp` = `value` (the move is in the delay slot of the return) | established |
| 0x03b18 | returns `$sp` | established |
| 0x03b20 | `(value)`: returns with `$gp` = `value` | established |
| 0x03b28 | returns `$gp` | established |
| 0x03b30 | returns `$ra`, the caller's return address | established |
| 0x03b38 | `(value)`: moves `value` to floating-point register 14 | established |
| 0x03b44 | `(value)`: moves `value` to floating-point register 15 | established |

**Rebuild.** All 23 are SGI's instruction sequences in `naked_asm` ([pk_u.rs](../../../ip35/prom/src/pk_u.rs)) and assemble to SGI's bytes. Rust was not tried:
the routines are two to twenty instructions, and QEMU schedules the two processors by the instruction count, which a different body moves. The harness (`tools/ip27prom-diff/scenarios_ip35.py`, 140 scenarios, all identical) runs each routine on
values that reach every instruction (both orders and both zero returns of the greatest common divisor, both branches of `0x3a44` over bit 16 set and clear, every
register on six doublewords) and the one scenario of `0x3a04` reads the model's own FIR. Mutating an immediate of `0x3a44` (two) and of the 9600 routines (one
each) is caught. The harness leaves out the bit-63 case of `0x39a8`, which loops for ever by the instructions (not run). Unverified: what the callers do with the routines, and the FIR and
PRId values of the real R14000 (the harness reads the model's).
