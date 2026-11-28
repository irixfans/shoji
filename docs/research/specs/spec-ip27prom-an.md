# IP27 CPU PROM 6.156, work package an: the partition fences of slice 5 (flash 0x4afd0)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 6 stock request trace, as for [package al](spec-ip27prom-al.md), whose grades it uses. Each routine is SGI's instruction sequence in assembly, laid at SGI's address, so the rebuilt bytes equal SGI's and callers, frames and delay slots are SGI's. Rust was tried only for 0x4afd0: it came out 32 bytes over its 536-byte range, and the flash has no hole that size (472 bytes at most). The others were not tried in Rust.

| Address | Behaviour | Grade |
|---|---|---|
| 0x4afd0 |  | inferred |

Paths read in the disassembly: 0x4afd0.
The stock run executes every one (executed.d/s6.txt) with no RAM stores in its slice 6 trace. The harness (`scenarios_an.py`, seeded random inputs chosen so that both runs finish) compares both builds; with equal bytes it can only show that the rebuild keeps SGI's code at SGI's addresses and that the scenarios reach the routine. Not run against stock: any path the stock slice 6 does not take.
