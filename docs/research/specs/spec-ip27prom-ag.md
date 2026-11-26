# IP27 CPU PROM 6.156, work package ag: the memory bank tests (flash 0x4caec)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 5 stock request trace as for [package aa](spec-ip27prom-aa.md), whose grades it uses. `blk` is a node's discovery table (`0xa800000001b00000` plus `node << 32`, count at +8, 512-byte entries from +32: the kind byte at +32 of an entry's own base, a flag word at +36, 1 hub and 2 router).

| Address | Behaviour | Grade |
|---|---|---|
| 0x4caec | `(nasid, local, list, extra)`: for each bank 0 to 7 prints a dot, skips a bank `list` names unless bit 56 of the control word is set, asks the bank's base and size (0x55e9c) and tests it (0x47668; its name is `bank %d`, or `bank %d after 32 MB` for the local node's bank). On the local node with `local` set the bank at half the Hub's memory-field count loses 32 MB. A 256 MB bank is tested in four pieces (the base and 0x0c000000 less its size, then 0x4000000 at the end less 0x8000000, at the end and 0x8000000 after it), except on a node whose clock reads 180 or 195 MHz: that bank prints the `256 MB dimm banks not allowed` lines (0x54ecc, 0x57844) and counts as failed. A failed bank's digit is appended to `list`. Gives -1 when any failed, else 0 | observed |

The harness (`scenarios_ag.py`, 120 seeded scenarios) compares both builds. The rebuild is 1,124 bytes, exactly SGI's range. Its frame is 944 bytes against SGI's 896: the 632-byte record 0x58438 fills and the compiler's spills leave 48 bytes too many, and a callee that reads a stale stack word on a path the stock run does not take would see a different one (not shown either way).
