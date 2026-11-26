# IP27 CPU PROM 6.156, work package ac: the partition checks and the memory-bank settings (flash 0x4b438, 0x4b5fc, 0x4b70c, 0x4b778)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 5 stock request trace as for [package aa](spec-ip27prom-aa.md), whose grades it uses. `blk` is a node's discovery table (`0xa800000001b00000` plus `node << 32`, count at +8, 512-byte entries from +32: the kind byte at +32 of an entry's own base, a flag word at +36, 1 hub and 2 router). Offsets below are from the entry's base unless the table is named.

| Address | Behaviour | Grade |
|---|---|---|
| 0x4b438 | `(blk)`: prints `Checking partitioning information`. Two routers (kind 2, bit 0 of the halfword at +38 clear) whose +144 halfword names a mate must carry the same partition byte (+161): a mismatch prints both NICs and gives 1. Then each hub (kind 1, flag bits 16 and 28 clear, byte +40) and router (bits 0 and 2 of +38 clear, byte +161) with a partition number above zero must pass 0x3cf7c: a failure prints the number and gives 1. Otherwise prints `DONE` and gives 0 | observed (the stock run stops at the heading) |
| 0x4b5fc | `(blk)`: for each router entry: zero in +161 when bit 0 of +38 is set, else the answer of 0x3d04c for the entry, or for the entry its +144 halfword names when that fails, or a warning with the NIC and the byte unchanged. Gives 0 | observed |
| 0x4b70c | `(blk)`: 0 when some hub entry without flag bit 16 has a byte +41 below 6, else 1 (the compiler's output equals SGI's instructions) | observed |
| 0x4b778 | `(nasid)`: settles the CPU and bank variables of a node against the Hub. `CpuMask` gets the two processor slots' presence ('1' or '2' each, from the PI registers at `0x9200000001800040` to `+58`), a difference from the old value is reported (0x3d0b4 and a line, with the texts 0x3d0f0 gives). Then `MemMask` is built from the Hub's three-bit bank fields at `0x1a00018` ('2' when set, '1' when `DisableMemMask` lists the bank, else '0'), compared and stored, and `MemorySize` likewise from the field or `DisableMemSz`, each difference reported with the sizes in MB (4 shifted by the digit) | observed |

The harness (`tools/ip27prom-diff/scenarios_ac.py`; 120, 100, 40 and 120 seeded scenarios) compares both builds with every callee stubbed. Frames are SGI's 64, 48, none and 272 bytes. 0x4b5fc, 0x4b438 and 0x4b70c sit in
their own flash range; 0x4b778 is 96 bytes over SGI's and runs as an overflow function.
