# IP27 CPU PROM 6.156, work package z: leaf routines of slice 5

Written from the shipped 6.156 payload and the slice 5 stock trace (see [package y](spec-ip27prom-y.md), which calls them). Grades as in
[package w](spec-ip27prom-w.md). Addresses are flash offsets. A node's discovery table has a count at +8 and 512-byte entries from +32;
below, "entry `i`" is the one at `blk + 32 + 512 * i`, so its kind byte is at `blk + 32 + 512 * i` and the offsets in the table are from the
table's start.

| Address | Behaviour | Grade |
|---|---|---|
| 0x045d4 | a memory barrier (`sync`) and return | established |
| 0x05a98 | `(node)`: as 0x05a1c. Runs its body through the uncached alias of flash and returns through the mapped window; the body is `0x057f0(59, 4, the flash base, 46 \| ((0x1a00000 \| node << 32) >> 6), 46 \| ((0x1b00000 \| node << 32) >> 6))` | inferred |
| 0x1ff64 | `(size)`: the PROM's bump allocator. The cursor is a doubleword in the PROM's data (`gp[-32608] + 28744`); adds `size`, prints a line when the sum is past 2 MB and goes on regardless, stores the sum and gives the old cursor plus the allocation base (`0xa800000001800000`) | observed |
| 0x4efcc | `(blk, all)`: for each kind-1 entry from index 1 whose flag word (+548) has bit 28 clear and bit 16 clear (`all` zero) or set (`all` non-zero): the neighbour lookup (0x46b84), then its register at 0x600100 through 0x53954; when that works, byte +552 of the entry takes bits 55:48. The table count is read again after each lookup | observed |
| 0x4fd54 | `(blk, short)`: for each kind-1 entry from index 1 with a non-zero doubleword at +576 and a byte at +553 unlike the table's byte at +41, prints a line (`short` zero: one with the table's +64; non-zero: one with the table's halfword +34, its +41 and the entry's halfword +546) and gives -1 at the end; 0 when nothing printed or the table has fewer than two entries | observed |
| 0x54d88 | `(table, list)`: calls 0x46790 on the table, then for each digit '0' to '7' that the string `list` contains (0x5566c) calls 0x46728 with that digit's index; gives 0x46790's answer | observed |

The stock run executes all six (executed.d/s5.txt); which of their paths it takes is not recorded, because the capture has no RAM stores. The
differential harness (`tools/ip27prom-diff/scenarios_z.py`, 20, 60, 60 and 30 seeded scenarios) runs them on SGI's bytes and the rebuild's. The
two the rebuild keeps as SGI's instructions (0x045d4, 0x05a98) are not in it.
