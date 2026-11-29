# IP27 CPU PROM 6.156, work package at: routines no slice runs (flash 0x2174, 0x3af0-0x40b0)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) as for [package an](spec-ip27prom-an.md). The stock slices 2 to 6 never execute these 30 routines, so nothing in a stock trace grades them: every behaviour below is read from the instructions and rated inferred.

| Address | Behaviour | Built as |
|---|---|---|
| 0x2174 | stores 10, 11, 12 in turn to a Hub register picked by the flash word at `0x1000_0090`, calling 0x3470, 0x34ec, 0x356c after each; returns through s0. Runs at the reset alias | assembly (`.text.k1`) |
| 0x3af0 | reads doublewords from a0 while a1 is nonzero, 8 bytes at a time; v0 keeps the last one read | assembly (returns a stale v0 when a1 is 0) |
| 0x3c40, 0x3c88 | read a primary cache line word by word through CP0 register 28 into a buffer (16 and 8 words), then return registers 29:28 | assembly |
| 0x3cd4 | secondary cache tag store, line index (v1, through the size from 0x3070) and 17-pair tag copy | assembly (v1 is not compared by the harness) |
| 0x3d74 | the 14 check bits of a data word: one parity per word of the table at flash 0x74bf0 | Rust |
| 0x3df4, 0x3e04, 0x3e08, 0x3e2c | cache tag writers and hit op. 0x3df4's delay slot is the first word of 0x3e04, which falls into 0x3e08; 0x3e2c is a padding word | assembly |
| 0x3e68, 0x3e8c | bit count; index of the lowest set bit (64 for zero) | Rust |
| 0x3f08 | greatest common divisor, signed compare and unsigned remainder, so an operand with the top bit set never terminates | assembly (the Rust is 4 bytes over the range) |
| 0x3f64, 0x3ff8 | read floating-point control register 0; the constant 9600 | Rust |
| 0x401c, 0x4024, 0x402c, 0x4034, 0x403c | set and get the stack pointer and global pointer; get the return address | assembly |
| 0x4044-0x40a4, 0x40b0 | store a0 in FP registers 14 to 22; read FP register 14 | Rust (the bytes equal SGI's) |

The harness (`scenarios_at.py`) runs each on SGI's bytes and the rebuild with seeded inputs and CP0, device and callee scripts: all reached, no divergence, and the mutation check catches every changed immediate of the Rust routines. Not covered: 0x3df4 itself (Unicorn faults on the `mtc0` in its delay slot, on both builds; 0x3e04 and 0x3e08 run the same operations), and the unobserved v1 of 0x3cd4. No stock capture runs any of these routines.
