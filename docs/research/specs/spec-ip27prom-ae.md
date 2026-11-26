# IP27 CPU PROM 6.156, work package ae: the topology dump and the router sweep (flash 0x25b38, 0x25bd0, 0x4e888, 0x4ebb8)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 5 stock request trace as for [package aa](spec-ip27prom-aa.md), whose grades it uses. `blk` is a node's discovery table (`0xa800000001b00000` plus `node << 32`, count at +8, 512-byte entries from +32: the kind byte at +32 of an entry's own base, a flag word at +36, 1 hub and 2 router). `functions.txt` listed 0x25b38 as one function of 336 bytes; it is two, 0x25b38 (152 bytes) and 0x25bd0 (184 bytes).

| Address | Behaviour | Grade |
|---|---|---|
| 0x25b38 | `(blk, link, buf)`: writes the name of the link's far end into `buf` (`Not connected` for a negative index, `Entry %d Hub %lx`, `Entry %d Router %lx port %d`) and gives `buf` | observed |
| 0x25bd0 | `(node, flags)`: prints `SN0net Topology (node %d)` (the node from 0x5ac1c, or 0x32cbc with flag bit 0) and calls 0x4e888 on that node's table with the PROM's print routine; flag bit 1 asks 0x32560 for a text and a `v` in it selects the summary | inferred (the stock run reaches 0x25b38 only) |
| 0x4e888 | `(blk, print, summary)`: dumps a table through `print`: each hub's id, node, module, slot, flags, PROM version, route (0x46b84), module and partition and space, and (not in the summary) port 1; each router's id, numbers, route and six ports with their status; an entry of another kind prints `Bad entry` | observed (the stock run starts it) |
| 0x4ebb8 | `(blk)`: 0x3c8c8 on each router entry whose +38 halfword has bit 0 clear | observed |

The harness (`scenarios_ae.py`; 40, 40, 100 and 40 seeded scenarios) compares both builds, including a stub for the print routine that the dump reaches through a function pointer. Frames are SGI's 16, 80, 320 and 48 bytes.
