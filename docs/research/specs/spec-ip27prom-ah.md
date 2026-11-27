# IP27 CPU PROM 6.156, work package ah: leaf routines of slice 6 (flash 0x2ac04, 0x326d0, 0x326e8, 0x3cdb4, 0x44c94, 0x46dc0, 0x478d0, 0x4b33c)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 6 stock request trace (reset to the CPU PROM's last line,
`Loading BASEIO prom` and its `DONE`: 34,896,253 records, captured twice and byte-identical). Grades as in [package aa](spec-ip27prom-aa.md).
`blk` is a node's discovery table (see [package ab](spec-ip27prom-ab.md)).

| Address | Behaviour | Grade |
|---|---|---|
| 0x2ac04 | `(rec)`: 0 when the record's doubleword at +64 equals the PROM's expected value (gp-30472), else a message and -1. Hand assembly of SGI's 14 instructions (the compiler's version is four bytes over) | observed |
| 0x326d0 | `(c)`: stores the byte at the output cursor (a doubleword of the PROM's data at gp-32352 plus 28712) and moves the cursor on | observed |
| 0x326e8 | the next byte of a stream of big-endian doublewords: the top byte of the word held at gp-32352 plus 28696, shifted up a byte, taking the next word from the stream pointer (+28688, moved on by 8) when its count (+28704) has run out and resetting the count to 8 | observed |
| 0x3cdb4 | `(blk, idx)`: sets bit 1 of byte +51 of the entry when byte +40 of the entry its halfword +48 names differs from its own | observed |
| 0x44c94 | `(nasid)`: the low nibble of the doubleword at `0x9200000001c00020` of the node | observed |
| 0x46dc0 | `(rec)`: 0x3d2a8 on the record, then 0x3d138 with 1800 and a one-byte buffer; gives that byte, or the first negative answer | observed |
| 0x478d0 | with the machine word at flash `0x10000090` non-zero, 0x2a614 on the local node's number (0x5ac1c); otherwise -1 | observed |
| 0x4b33c | `(blk)`: reads the machine word for each entry that is not a router; a router entry (kind 2) gets 0x3cdec, a hub (kind 1) on a machine whose word is non-zero 0x3cdb4. Gives 0 | observed |

The harness (`tools/ip27prom-diff/scenarios_ah.py`; 6, 6, 20, 20, 4, 12, 8 and 40 seeded scenarios) compares both builds. Frames are SGI's 16, none, none, none, none, 32, 16 and 48 bytes. 0x4b33c reads the machine word
for every entry that is not a router, hub or not, as SGI's does in a branch delay slot: those reads are requests in the trace.
