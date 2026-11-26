# IP27 CPU PROM 6.156, work package af: the routing tables (flash 0x4dd10)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 5 stock request trace as for [package aa](spec-ip27prom-aa.md), whose grades it uses. `blk` is a node's discovery table (`0xa800000001b00000` plus `node << 32`, count at +8, 512-byte entries from +32: the kind byte at +32 of an entry's own base, a flag word at +36, 1 hub and 2 router).

| Address | Behaviour | Grade |
|---|---|---|
| 0x4dd10 | `(blk)`: `Calculating routes`. Resets the PROM's bump allocator and takes 1 MB from it, prints a line when the flag at `0xc00000001fcdddd0` is set, and returns 0 for a table of fewer than three entries or -1 (after a message, 0x1ff40) for more than 512. Runs the four stages 0x1fe10, 0x1fb4c, 0x1f978 and 0x1f884, each of which gives -1 on failure. With bit 63 of the control word set, each router entry gives the six port records before it a halfword at +144 of -1 where bit 5 of byte +147 is set, from its own halfword +48 | observed |

The harness (`scenarios_af.py`, 80 seeded scenarios) compares both builds. Frame 32 bytes, as SGI's. 0x4d8a8 (Distributing routing tables), which follows, is still SGI's bytes: its Rust is 1,320 bytes against SGI's 1,128 and no hole of the
free flash below the RAM copy's end is that large once the other overflow functions are placed (see the README).
