# IP27 CPU PROM 6.156, work package y: the start-up sequence after the memory copy (flash 0x514c4-0x53698)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200` with one
processor, reset to the line `Checking partitioning information` (slice 5, 23,316,881 records, captured twice and byte-identical). Grades as
in [package w](spec-ip27prom-w.md): **established** = read in the instructions and seen in the trace; **observed** = the step ran and its
calls and device requests are in the trace but not its RAM stores; **inferred** = read in the instructions only (a step the stock run
never takes, or a message). Trace results are model behaviour, not hardware. Addresses are flash offsets.

Until the work package was rebuilt, the file listed this routine as two functions, 0x514c4 (5,080 bytes) and 0x5289c (3,580 bytes). They
are one: 0x5289c is the middle of a loop in the routine's 0x514c4 frame (same registers, one epilogue at 0x529a8), and the compiler placed
the routine's rarely taken blocks after the loop. `functions.txt` now lists it as 0x514c4, 8,660 bytes, to the start of 0x53698.

## The routine

`(count, mode)`. It has a 368-byte frame, and its callees read stale stack words, so the rebuild keeps that frame size. `count` is
the number of nodes the caller found (the routine tests it for "more than zero"); `mode` is passed to the diagnostics and to the
discovery (2 skips the Hub diagnostics). `me` is the node number (0x5ac1c), `blk` the node's discovery block (`0xa800000001b00000` plus
`me << 32`, 512-byte entries from +32, count at +8). `master` is 0x585a8, the console-master test; `option(n)` is the master test and bit `n` of
the Hub's scratch register (`0x9200000001400150`). Most steps run only on the master; the progress code (0x57384) written before each is in
brackets.

| Step | What | Grade |
|---|---|---|
| 1 | progress 65; saves the control word (0x3f80) and the Hub's I/O status (`0x9200000001200018`, bit 28 becomes the flag the node-table step takes), then heartbeat (0x5862c), a line, progress 62 and 63 | established |
| 2 | master: 0x513b0 clears the PROM's ranges (a failure prints and reports 152); the cache invalidate (0x3aac) | established |
| 3 | master: for each of the node's tables the memory layout and page set-up (0x512d8, 0x51244, 0x51228); with `count > 0` copies a 56-byte block between two nodes' RAM (0x549dc) | established |
| 4 | progress 91; the table entry for this processor (0x511d4); control word bit 11 set | established |
| 5 | master: the node board record (0x50ff8 at the Hub's processor block); an absent board prints and reports 161; the midplane record (0x50d6c) when the board has no widget (0x50fc0); progress 79, the I/O discovery (0x50ad4, bit 4 of the flags when control word bit 50 is set), progress 90 and the configuration copy (0x50910) | established |
| 6 | the module variables (0x58b60) and the CPU clock fields for the slot the selector register (`0x9200000001000020`) names (0x507f4) | established |
| 7 | master with `mode != 2`: the block-transfer diagnostic (0x504f4), the link diagnostic (0x50340) and the connectivity discovery (0x4fe4c, then 0x4fd54); a failure prints `Discovery process encountered errors` and reports 171 | established |
| 8 | a back-plane check: a node whose second table entry is kind 2 gets its speed worked out (0x4f770, reports 181 on failure) or the I/O register's low bits set to 0x12 | inferred |
| 9 | the node count and diagnostics of the discovery table: prints the table (0x4f414), sets the link register's low halfword to the port number (0x4efcc, 0x4ee80 when the first lookup failed), stores the variable (0x55104) | established |
| 10 | the table's flags into the control word: for each kind-1 entry bits of its flag word set bits 20, 21 and 19 and clear bit 22 of the control word, then 0x57474 (0x780000) | established |
| 11 | the network-interface port register's bit 55: module voting (0x4ed34, 0x4ecb0, 0x4ec64; a failure reports 177) | inferred |
| 12 | the routing tables (0x4e888, 0x4def0, 0x4dd10, 0x4d8a8, 0x4d6a4) with the node-id adjustment from the PROM variable, and the per-router port registers (0x5a7a0, 0x5a854); each failure prints its line and reports 172 to 175 | observed |
| 13 | the post-discovery steps (progress 60 to 63, the cache and CPU set-up 0x356c, 0x34ec, 0x3470, 0x45bc, 0x4d320, the node's variables (0x4004, 0x58438, 0x3fe0), the clock lookup (0x5a98), the memory diagnostics 0x4caec, 0x4c980, 0x4c61c, 0x4bccc or 0x4bcc4, 0x4b778) | observed |
| 14 | the partition steps: 0x4b70c, then (when it gives a non-zero) 0x4efcc, 0x4b5fc and 0x4b438, whose answer 0 or 1 chooses the failure messages | observed |
| 15 | the later diagnostics, each run when the master and an option bit say so (bit 25 of the control word chooses option bit 20, otherwise bit 35): 0x4afd0, 0x4af78, 0x4add4, 0x4abb8, 0x4aa70, 0x4a90c, 0x4a82c, 0x4a5e0, 0x4a308, 0x4a008, 0x49bc4, 0x49a20, 0x4966c, 0x49634, 0x492d0, 0x491e8, 0x48b08, 0x4899c, 0x48634, 0x484c0, 0x482f0 | inferred |
| 16 | the end: the network-interface port register's byte fields from the PROM's table (flash 0x74cc8), a second discovery-table sweep that copies two flash-header words into each kind-1 entry's node, the PROM's own check word (0x58b30), the exception line (0x5340 with -2), a last line and a call to the reset vector's entry at flash 0x10 | inferred |

The stock run reaches step 14 and stops inside 0x4b438 at the line `Checking partitioning information`: the blocks it ran are 3,852 of the
routine's 8,660 bytes (executed.d/s5.txt). The rest is read from the instructions.

## Frame slots

The array in the Rust is the routine's own frame; SGI's slots it keeps are the state cell of the deadline function (0x4d61c) at +0, the buffers the
variable and format calls fill (+16, +18, +24, +32, +40, +112, +120, +136), the Hub-table outputs (+104, +152, +168, +172, +176) and the two words a
later step reads back (+160, +164). One of them is read before it is written on a path the stock run never takes: +160 (step 14), whose value the
step then tests, and the saved node-id word (+208 in SGI's frame), which the later failure lines print.

## Not run against stock

Steps 8, 11, 12 (the failing and rerun paths), 15 and 16, and the E-blocks (the failure paths) of every step. The differential harness
(`tools/ip27prom-diff/scenarios_y.py`) runs 400 seeded scenarios with every callee stubbed, drawing the master, the option bits and each
callee's answer, on SGI's bytes and the rebuild's: the call order, arguments, device requests, RAM stores and the end state agree.
Stale argument registers are not modelled by the stubs, so a call that passes only a format (SGI leaves the other argument registers as the
code before it left them) is compared by format alone.
