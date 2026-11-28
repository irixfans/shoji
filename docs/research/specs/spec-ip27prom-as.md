# IP27 CPU PROM 6.156, work package as: the node's configuration build of slices 5 and 6 (flash 0x4bccc)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 6 stock request trace, as for [package al](spec-ip27prom-al.md), whose grades it uses. Each routine is SGI's instruction sequence in assembly, laid at SGI's address, so the rebuilt bytes equal SGI's and callers, frames and delay slots are SGI's. Rust was tried only for 0x4afd0: it came out 32 bytes over its 536-byte range, and the flash has no hole that size (472 bytes at most). The others were not tried in Rust.

| Address | Behaviour | Grade |
|---|---|---|
| 0x4bccc | Builds a node's configuration: LastModule, Origin200Module, PartitionID, DisableA and DisableB, the bank swap on a headless node, and the node's component builders. Over forty callees (the partition and NUMAlink settings, the KLCONFIG builders and the memory settings); prints "Cannot not init klconfig for node %d", "Swapping bank 0 with bank 1 on headless node nasid %d" and "Slot n%d, nasid %d : Module ID %d". | inferred |

Outline only (the callees, strings and the shape of the loops were read, not every path): 0x4bccc. Their descriptions say what the callees and messages show, not more.
The stock run executes every one (executed.d/s6.txt) with no RAM stores in its slice 6 trace. The harness (`scenarios_as.py`, seeded random inputs chosen so that both runs finish) compares both builds; with equal bytes it can only show that the rebuild keeps SGI's code at SGI's addresses and that the scenarios reach the routine. Not run against stock: any path the stock slice 6 does not take.
