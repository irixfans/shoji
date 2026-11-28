# IP27 CPU PROM 6.156, work package ao: the decompressor of slice 6 (flash 0x28a48, 0x28f78, 0x298b4, 0x29f70, 0x2a220)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 6 stock request trace, as for [package al](spec-ip27prom-al.md), whose grades it uses. Each routine is SGI's instruction sequence in assembly, laid at SGI's address, so the rebuilt bytes equal SGI's and callers, frames and delay slots are SGI's. Rust was tried only for 0x4afd0: it came out 32 bytes over its 536-byte range, and the flash has no hole that size (472 bytes at most). The others were not tried in Rust.

| Address | Behaviour | Grade |
|---|---|---|
| 0x28a48 | Inflate: the literal/length and distance decoding loop of a block, using the PROM's input routine and the window flush 0x29ef4. Its calls are the flush 0x29ef4 (twice) and the input routine through the pointer at +28752 of the decompressor's state; it reads the length and distance base tables of the PROM's data. | inferred |
| 0x28f78 | Inflate: builds a Huffman decoding table from a list of code lengths. Calls no routine (0x298b4 calls it three times); it takes seven or more arguments, so it is the table builder. | inferred |
| 0x298b4 | Inflate: a dynamic-Huffman block: builds the tables with 0x28f78 (three calls) and decodes with 0x28a48. Called by 0x29f70 for block type 2; calls the table builder three times and the decoding loop once, and reads input through the pointer at +28752. | inferred |
| 0x29f70 | Inflate: reads a block's last-block bit and two type bits and runs a stored (0x296c8), fixed (0x295a4) or dynamic (0x298b4) block. Refills the bit buffer (+28772, count at +28776) through the input routine, stores the last-block bit through its argument and dispatches on the type: 0 to 0x296c8, 1 to 0x295a4, 2 to 0x298b4, and 3 gives -2. | inferred |
| 0x2a220 | The decompressor's entry, called by the program loader (0x2a718): runs the block loop (0x2a0f4) and the running checksum (0x2a144). Calls 0x2a0f4 once and 0x2a144 twice; the package al spec describes its caller. | inferred |

Paths read in the disassembly: 0x29f70.
Outline only (the callees, strings and the shape of the loops were read, not every path): 0x28a48, 0x28f78, 0x298b4, 0x2a220. Their descriptions say what the callees and messages show, not more.
The stock run executes every one (executed.d/s6.txt) with no RAM stores in its slice 6 trace. The harness (`scenarios_ao.py`, seeded random inputs chosen so that both runs finish) compares both builds; with equal bytes it can only show that the rebuild keeps SGI's code at SGI's addresses and that the scenarios reach the routine. Not run against stock: any path the stock slice 6 does not take.
