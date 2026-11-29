# IP27 CPU PROM 6.156, work package au: the floating-point and CP0 register readers slice 6 does not run (flash 0x40bc-0x4110, 0x414c-0x4204)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`), read in the instructions. Grades as in [package aa](spec-ip27prom-aa.md): **established** = read in the instructions. No stock capture runs any of these thirty functions (`executed.d/s6.txt`), so none is observed.
Addresses are flash offsets. The dispatcher that enters the CP0 readers is `0x411c`, in [package c2](spec-ip27prom-c2.md).

| Address | Behaviour | Grade |
|---|---|---|
| 0x40bc, 0x40c8, 0x40d4, 0x40e0, 0x40ec, 0x40f8, 0x4104, 0x4110 | `()`: returns in `v0` the whole doubleword of floating-point register 15, 16, 17, 18, 19, 20, 21 and 22 (`dmfc1`, then `jr ra` and a `nop`). 12 bytes each, no frame, no other register touched. | established |
| 0x414c to 0x41a4 (twelve), 0x41b4, 0x41c4 to 0x4204 (nine) | `()`: returns in `v0` the whole doubleword of CP0 register 1 to 12, 14, and 16 to 24 (`jr ra`, with `dmfc0` in the delay slot). 8 bytes each: reader `n` sits at `0x4144 + 8 n`, where the dispatcher's computed jump lands. Register 13 (`0x41ac`) and 15 (`0x41bc`) are in package c2. Registers 7 and 21 to 24 name no R10000 register; the readers are there because the table has one entry per number | established |

Nothing in the image calls any of the thirty with `jal` or `j`, so the FP readers are reached only through a stored code pointer or not at all, and the CP0 readers only through the dispatcher.

The rebuild (`pk_au.rs`) is SGI's instructions in assembly, one naked function each, that assemble to SGI's bytes, with no frame. A compiler picks the delay slot and the size, and the dispatcher's computed jump needs the move in the slot and 8 bytes. The harness (`scenarios_au.py`, six values of the register for each: 0, 1, a sign bit in each half, all ones and a mixed pattern) runs each reader on both images and reports `identical`; register 7 needed a harness change, because Unicorn raises on a move of CP0 register 7. Entry through `0x411c` is not run: the harness stubs a jump into any function start as a call.
A changed register number in a reader is caught: moving `0x40c8` to `$f17` and `0x418c` to CP0 register 10 made 11 of their 12 scenarios diverge (the twelfth reads zero from both registers).
