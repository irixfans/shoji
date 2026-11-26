# IP27 CPU PROM 6.156, work package x: the NUMAlink link wait, the discovery records and the Hub's link and BTE diagnostics

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200` with one
processor, from the DONE after `Discovering local IO` to the DONE after `Discovering NUMAlink connectivity` (the slice 4 capture,
18,549,569 records, twice and byte-identical). Grades as in [package w](spec-ip27prom-w.md): **established** = read in the instructions
and seen in the trace; **observed** = ran, its calls and device requests are in the trace but not its RAM stores; **inferred** = read in the instructions only.
Trace results are model behaviour, not hardware. Addresses are flash offsets. The Hub's network interface (NI) is at `0x9200000001600000`
(uncached, node 0): the status at +0, the link register at +0x100 and the port register at +0x108.

## The link and its record

| Address | Behaviour | Grade |
|---|---|---|
| 0x2df18 | the link-up bit: bit 29 of the NI status. The wait loops poll it; the rebuild is the same five instructions | established |
| 0x47308 | `(a, b, len)`: compares `len` bytes of 64-bit words of two arrays as unsigned numbers, one word at a time, the second array's word read first: 0 when equal or `len` is under 8, -1 when a word of the first is the smaller, 1 when larger | observed |
| 0x23504 | `(rec, w)`: the NI port status word `w` into the record: bytes 56:63 to +12, 32:39 to +10, 24:31 to +9, 40:43 to +11, and the bits 16, 21, 18, 19, 23, 48, 51 and 52 of `w` each or-ed as a flag into the word at +4 (0x100000, 0x200000, 0x800000, 0x1000000, 0x400000, 0x8000000, 0x10000000, 0x20000000), and bit 53 as 0x40010000 when `0x3f80` has bit 56 clear | observed |
| 0x23664 | `(tbl, v)`: appends a 512-byte entry to the table (capacity at +4, count at +8, entries from +32): clears 232 bytes, 0xffff at +2 and +16, kind 1, 255 at +18, the value `v` at +32 (a zero value sets 0x10000 in +4), 0xf in each of the 48 words from +40. Gives the index, or -1 when the table is full | observed |
| 0x50320 | `(rec, kind)`: the first entry of a record's table of that kind (0x474a8 with no starting entry) | observed |
| 0x23740 | `(rec, v, flags)`: starts a discovery record: clears it, adds the first entry (0x23664), takes the chip ID (bits 7:4 of the NI status) and port (bits 63:48 of the link register) into +33 and +40, decodes the port register (0x23504) and, when the link is up (0x2df18) and discovery is not switched off (bit 62 of 0x3f80), clears a 6 KB workspace (0x234f8) and discovers the neighbours (0x23388, 0x2326c). +8 is 1 when a step failed. Gives the last step's result, -1 when the first entry could not be added or 0 with the link down or discovery off (each printing a line) | observed |
| 0x47174 | `(flags)`: waits up to a second (1,000,000 counter ticks) for the link to come up, printing `Local hub NUMAlink is down.` when it does not; builds the discovery block at node RAM `0xa8000000_01b00000` (magic `PCFG`, 0x67f at +4), runs 0x23740 on it with the link register's low 48 bits and prints how many objects, hubs and routers it found and the time. A failure prints through 0x58a40 and gives the code | observed |

## The records of a node and the diagnostics

| Address | Behaviour | Grade |
|---|---|---|
| 0x4fe4c | `(blk, flags)`: the connectivity discovery. Prints the heading, then runs 0x47174 and ORs the object count and 0x400000 into the NI port register; every hub entry (kind 1, neither of bits 16 and 28 set) must then report in its own port register (0x5a7a0, the register at +0x600108 of its window) the ready bit 0x400000 and the same object count. A hub that cannot be read, reports a different count, or is not ready (waits 2 s) makes it print a line, wait 8 s and run again; a peer Hub on the Xbow with no NUMAlink connection (0x470a0) does the same. It gives up after 120,000,000 counter ticks or when the check of the link registers finds the same hub in error on a third run (result 2), and prints the hub, its NIC and a reason otherwise. The second piece reads each hub's link register (+0x600100) and port register and, for a hub with a link error, reports it and asks for a rerun while the run count is under three, then lists the hubs that still show a problem. Result 0, 1 (a link problem was seen on the way) or 2 | observed |
| 0x50910 | `(node)`: copies the local node's configuration blocks (node RAM `0x1bd0000`) to the target node's: a word saying whether the source starts with zero, then 80, 80, 192, 32 and 192 bytes at +8, +88, +168, +360 and +392. Prints and returns when the node has no table | observed |
| 0x507f4 | `(nasid, slot)`: finds the node's board record (kind 17) in its list and the CPU entry of that slot, and fills its clock fields (0x456c4). Gives 0 or -1 with a line for a missing board or CPU. `nasid` -1 is this node | inferred |
| 0x50340 | `(mode)`: the local link diagnostic. Mode 2 does nothing. With the link up it reads 32 times through 0x53954 and checks the link status register (`+0x8008` of the NI block): a value of zero or with its second byte under 6 is the diagnostic passing; another is a failure (150). A failing read gives the code 0x2de9c names. With the link down mode 3 prints why (0x2dab8). A failure is reported with the time and processor (0x53744) and the code's text (0x58a40) | observed |
| 0x504f4 | `(mode)`: the block transfer engine diagnostic: fills four 512 KB blocks with 0xc3c3, 0xa5a5, 0xdead and 0xdead patterns, programs the engine's two copy channels (registers at +0x1410000 and +0x1420000 of the NI block), waits up to 30,000,000 ticks for bit 63 of the engine status (160 on a timeout), clears the engine's reset bits (writes 63 then 62 to `0x9200000001000090` when bit 62 is set) and compares each pair (0x47308; 159 on a mismatch) | observed |

## The wait is timed by the instruction count

The real-time counter is a function of the instruction count on the model (about 100 instructions a tick). The link-up wait of the discovery
runs until a deadline measured from a stamp taken before the discovery started, so a build that ran fewer instructions before the stamp waits
more polls. Slice 4 shows it: the rebuild of slices 2 and 3 runs 1.88 million instructions fewer before `Discovering local IO` ends (the
rebuilt routines are shorter than SGI's), and the wait polls 4,193,167 times against stock's 4,175,517. The comparison counts the NI status as
one of the timed registers (`IP27_TIME` in `tools/compare/promtrace.py`), so the polls of a wait are one wait whose elapsed time must reach stock's.
