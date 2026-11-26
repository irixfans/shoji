# IP27 CPU PROM 6.156, work package ad: the partition variables and the NUMAlink port settings (flash 0x4c61c, 0x4c980, 0x4d320, 0x4d3bc, 0x4d6a4)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 5 stock request trace as for [package aa](spec-ip27prom-aa.md), whose grades it uses. `blk` is a node's discovery table (`0xa800000001b00000` plus `node << 32`, count at +8, 512-byte entries from +32: the kind byte at +32 of an entry's own base, a flag word at +36, 1 hub and 2 router).

| Address | Behaviour | Grade |
|---|---|---|
| 0x4c61c | `(nasid)`: the partition variables. On an Origin 200 (the machine word at flash `0x10000090` non-zero) `DomainID`, `ClusterID` and `CellID` are set to the value of `PartitionID` (default "0") when unset. Otherwise the node's record is built (0x58438) and each of the three ids that 0x3d37c, 0x3d334 and 0x3d2ec give (when not negative) is stored as a decimal string | observed |
| 0x4c980 | `(nasid)`: drops from `DisableMemMask` the banks whose character in `DisableMemSz` is '0'. A list that lost characters is stored with 0x55220 (message `Enabling empty bank(s)`) and that answer is the result; 0 otherwise | observed |
| 0x4d320 | `(x)`: three writes of the network interface's port register at `0x9200000001600000` (the old value twice, then the old value with `x` in bits 15:8 and bit 16 clear), each between two barriers (0x45d4) and followed by a 20 microsecond wait (0x45bc) | observed |
| 0x4d3bc | the coarse protection mode (variable `force_coarse`): reads the neighbours' port registers (0x5a7a0, register 0x600000) of the hub entries from index 1 whose flag bit 28 is clear, puts the halfword +34 in bits 15:8 when flag bit 16 is set, clears bit 17 and writes back (0x5a854). Gives 0 or -1; every exit but the early 0 prints the closing line | observed |
| 0x4d6a4 | `Distributing NASIDs`: the network interface's low halfword from the local table's +34, then for each hub entry from index 1 the neighbour's register 0x600000 (with flag bit 16: halfword +34 in bits 15:8) or 0x600108 (halfword in the low 16 bits). Gives 0 or -1 | observed |

The harness (`scenarios_ad.py`; 40, 60, 10, 100 and 100 seeded scenarios) compares both builds. Frames are SGI's 688, 144, 48, 144 and 80 bytes. The record 0x58438 builds (632 bytes, from +8 of the first frame)
fills 0x4c61c's frame to its saved registers, so the rebuild's array is that size. 0x4d3bc fits its range exactly (608 bytes) after its three failing exits were folded into one.
