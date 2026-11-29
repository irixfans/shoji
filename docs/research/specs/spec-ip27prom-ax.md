# IP27 CPU PROM 6.156, work package ax: the floating-point register accessors beside the context routines (flash 0x4444-0x4554)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`), as for [package al](spec-ip27prom-al.md), whose grades it uses. Slice 6's stock trace never reaches these thirty routines. Each is SGI's instruction sequence in assembly at SGI's address, so the rebuilt bytes equal SGI's. Rust was tried for the getters and the setters: the inline move stays out of the `jr ra` delay slot, so each routine came out 12 bytes against 8 and the next one starts there (the link fails on the overlap).

| Address | Behaviour | Grade |
|---|---|---|
| 0x4444, 0x444c, 0x4454, 0x445c, 0x4464, 0x446c, 0x4474, 0x447c, 0x4484, 0x448c | Each returns in v0 the 64 bits of one FP register, `$f22` at 0x4444 to `$f31` at 0x448c (`dmfc1 v0, $fN` in the delay slot of `jr ra`). | established |
| 0x44c4 to 0x4554, every 8 bytes | Each stores a1 (64 bits) in one FP register, `$f1` at 0x44c4 to `$f19` at 0x4554 (`dmtc1 a1, $fN` in the delay slot of `jr ra`); a0 is not read. | established |
| 0x4494 | `(idx, v)`: with k1 holding the return address, `bal` to the next word to read the pc, adds `idx * 8` to 0x44bc and jumps there: the `jr ra` of the pair that stores a1 in FP register `idx`. The pairs run 0x44bc (`$f0`, the last two words of this function) to 0x45b4 (`$f31`). Clobbers k0 and k1, returns nothing, no bounds check: an index of 32 or more runs the code at 0x45bc and after. | established |

Paths read in the disassembly: all thirty. The only call into the range in the image is a `jal 0x4494` at 0x314a4; no word in the image holds the address of one of the others. No routine touches RAM or a device.
The harness (`scenarios_ax.py`) runs each getter on seven register values, each setter on seven values of a1, and the dispatcher on all 32 indices with the table's entries run for real, comparing the return value and all 32 FP registers, which start distinct so a store to the wrong register or to two shows. With equal bytes it shows reach, not behaviour: the overlay's output equals the payload over every one of the thirty. Against a payload with one word changed in a getter, a setter and the dispatcher the same scenarios diverge in all three. Not run against stock: any path the stock boot takes (none reaches these), and an index of 32 or more.
