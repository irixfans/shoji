# IP27 CPU PROM 6.156, work package aq: the BASEIO PROM load and the hub passes of slices 5 and 6 (flash 0x47c9c, 0x482f0, 0x484c0, 0x48634, 0x4899c, 0x48b08, 0x491e8, 0x492d0)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 6 stock request trace, as for [package al](spec-ip27prom-al.md), whose grades it uses. Each routine is SGI's instruction sequence in assembly, laid at SGI's address, so the rebuilt bytes equal SGI's and callers, frames and delay slots are SGI's. Rust was tried only for 0x4afd0: it came out 32 bytes over its 536-byte range, and the flash has no hole that size (472 bytes at most). The others were not tried in Rust.

| Address | Behaviour | Grade |
|---|---|---|
| 0x47c9c | Loads the BASEIO PROM: transfers its segment from the board's PROM, uncompresses it (0x2a718) and enters it (0x2a674). Prints "Transferring contents of BASEIO PROM to memory", reads under the bus-error catcher (0x5aee4, 0x5af4c), and names its failures with messages: unknown type, invalid magic, segment not found, load failed, checksum incorrect, "Retrying using the IP27 PROM internal copy". | inferred |
| 0x482f0 | If bit 35 of the register at 0x9200_0000_0140_0150 is set, records the board of kind 17 of the local node and of each hub with bit 16 set and bits 28 and 31 clear (0x45884, 0x393cc). Walks the node's table at its 0xa800_0000_01b0_0000 window. | inferred |
| 0x484c0 | With the word at 0x9000_0000_1000_0090 set, finds among the hubs of the first entry's group the one that passes 0x50fc0 (after 0x39508), else keeps the default, and records it on the group with 0x394bc. Two passes over the group, by the byte at +40. | inferred |
| 0x48634 | The memory-disable settings and master announcement: DisableMemSz, DisableMemMask, and "No other nodes present; becoming %s master". Callees 0x3952c, 0x3d0b4, 0x45884, 0x474a8, 0x5566c, 0x58b60 and 0x5ac1c. | inferred |
| 0x4899c | "Entering ust_change" and "Error in ust_change": the Hub's USTAT change. Callees 0x04010, 0x39bac, 0x39c14, 0x3ab30, 0x569cc, 0x57844 and 0x5ac1c. | inferred |
| 0x48b08 | Checks the CPU, Hub and backplane frequencies and prints the mixed-frequency, illegal-combination and "does not know the backplane frequency" warnings. Reads the BackPlane variable; callees include 0x46b84, 0x54ecc, 0x55104, 0x55590 and 0x58b60. | inferred |
| 0x491e8 | For each hub of the group `key` with bit 31 of its flags set, calls 0x39ff0 on its 0x9200_0000_0180_0000 window with the local node's number. One pass over the table. | inferred |
| 0x492d0 | Tests the node's CPUs under the bus-error catcher and prints "One or both CPUs might be bad. Disabling both." when they fault. Callees 0x45884, 0x474a8, 0x4a90c, 0x50320, 0x55220, 0x57844, 0x581b4, 0x58ac4, 0x5aee4 and 0x5af4c. | inferred |

Paths read in the disassembly: 0x482f0, 0x484c0, 0x491e8.
Outline only (the callees, strings and the shape of the loops were read, not every path): 0x47c9c, 0x48634, 0x4899c, 0x48b08, 0x492d0. Their descriptions say what the callees and messages show, not more.
The stock run executes every one (executed.d/s6.txt) with no RAM stores in its slice 6 trace. The harness (`scenarios_aq.py`, seeded random inputs chosen so that both runs finish) compares both builds; with equal bytes it can only show that the rebuild keeps SGI's code at SGI's addresses and that the scenarios reach the routine. Not run against stock: any path the stock slice 6 does not take.
