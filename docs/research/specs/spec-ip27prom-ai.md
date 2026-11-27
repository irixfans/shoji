# IP27 CPU PROM 6.156, work package ai: the network interface's table set-up (flash 0x4d8a8)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 5 stock request trace as for [package aa](spec-ip27prom-aa.md), whose grades it uses. `blk` is the local node's
discovery table (`0xa800000001b00000` plus `nasid << 32`, count at +8, a limit word at +16, 512-byte entries: entry `i` has its kind byte at `blk + 512 i + 32`, a halfword at +34 and a flag byte at +36,
doublewords at +40 and +64, and words from +72, +136, +164 and +228). A kind of 1 is a hub and 2 a router.

| Address | Behaviour | Grade |
|---|---|---|
| 0x4d8a8 | `()`: "Distributing routing tables". Prints a line (pool +576), then copies 16 words from `blk + 72` to the network interface's registers `0x9200000001638100 + 8 i` and 32 words from `blk + 136` to `0x9200000001638000 + 8 i` (each a 64-bit write of the zero-extended word). With fewer than two entries gives 0. Otherwise for each entry from index 1 (the count is read again after each hub or router): a hub prints a line (pool +608: index, doubleword +64, halfword +34) and writes 16 words from the entry's +72 to the neighbour's register `0x638100 + 8 i` and 32 words from its +136 to `0x638000 + 8 i` (0x5a854). A router prints a line (pool +656) and sets its neighbour up in steps (below). Any other kind is skipped. Gives 0 at the end, or `ret` at the first failing call | observed (the table copies and the exit for a node with one entry); the hub and router paths inferred |

A router entry's steps, each stopping the function when its call fails (the answer is `ret`, below):

1. Reads the neighbour's register 24 (0x5a7a0), sets bits for the limit (`blk + 16` below 65: bits 35:28 cleared and bit 33 set; otherwise bits 47:36 replaced by 0x57f shifted left one, bits 35:28 cleared, bits 35:29 set to 127 and bit 0 cleared) and writes it back (0x5a854).
2. Looks the neighbour up (0x46b84, from 0 to the entry's index); -1 ends the function. Waits for it (0x3c5cc, 10,000 and 3,000,000).
3. Reads register 32, sets bit 60 and the entry's halfword's low nibble in bits 59:56 and writes it back; then 0x3c5a8 on the lookup. A failure of the read or the write runs 0x3c5a8 on the lookup before the function ends, and so does a failure of that first 0x3c5a8 (a second call).
4. Reads register 16, ORs in the flag byte shifted left 12 and 0x800; a negative halfword prints a line (pool +712) and is stored back as zero. The halfword shifted right 4 and left 6 replaces bits 10:6, and the register is written back.
5. Writes 16 words from the entry's +164 to the neighbour's registers `0x70100 + 8 i` and 32 words from its +228 to `0x70000 + 8 i`.

`ret` is the function's answer when a call fails, and it is not always -1: it starts at -1, takes the answer of 0x3c5cc, of the register 32 read and write and of the first 0x3c5a8 as they come, so a failure after those (the register 16 read, or any write
of step 4 or 5, or a hub of a later entry) gives the last of them (the first 0x3c5a8's, which is not negative). The rebuild keeps this. The stock run executes only the table copies and the exit for one entry
(executed.d/s5.txt), so the rest is not in the trace.

The harness (`scenarios_ai.py`; 150 seeded scenarios, a failure chosen for each call in turn) compares both builds. The frame is SGI's 128 bytes. The rebuild is an overflow function of 1,104 bytes in the function's own range, with the register
writes of one entry in a second piece of 168 bytes, `.text.ovf.fn_4d8a8.push`: with those four loops inlined the function is 1,316 bytes against SGI's 1,128, and no hole that size is left once the other overflow functions are placed.
