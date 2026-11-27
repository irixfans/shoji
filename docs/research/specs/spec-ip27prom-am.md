# IP27 CPU PROM 6.156, work package am: the board lookup and the link walk of slice 6 (flash 0x3a2d0, 0x3b844)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 6 stock request trace as for [package aa](spec-ip27prom-aa.md), whose grades it uses. `blk` is a node's discovery table
(count at +8, 512-byte entries: entry `i` has its kind byte at `blk + 512 i + 32`, a flag word at +36, a byte at +40, a neighbour halfword at +48 and a flag byte at +51; a router's six port records lie 16 bytes apart from its base, each with a
neighbour halfword at +64 and a flag byte at +67, and its key byte is at +161). A kind of 1 is a hub and 2 a router.

| Address | Behaviour | Grade |
|---|---|---|
| 0x3a2d0 | `(nasid, out1, out2)`: reads a table pointer (the doubleword at +72 of the node's range base `0x9600000000000000 + nasid << 32` or 0x2000, 40 bits) and from it a word at +20, which names the node's board list when not zero. Looks up the board of kind 65 in that list (0x45884, an empty list when the word is 0), then its record (0x474a8 with 0 and 4). Stores the board at `*out1` and the record at `*out2` when those pointers are not null. Gives 0, or -1 when either lookup finds nothing | inferred |
| 0x3b844 | `(blk, key)`: walks the table. A hub whose byte +40 is `key`, with bit 31 of its flag word clear, a neighbour and bit 1 of its +51 clear, goes to 0x3b6d0 with its own base plus 32 and the neighbour's. A router whose +161 is `key` takes its six port records in turn: one with a neighbour and bit 1 of its +67 clear whose neighbour is a hub with bit 31 clear goes to 0x3b564, one that is a router to 0x3b094 (both with the table, the router's base plus 32, the neighbour's and the port number from 1), and another kind prints "Error: neither hub nor router on router port". Gives 0 | inferred |

The stock run executes both (executed.d/s6.txt) without RAM stores in its trace. The harness (`scenarios_am.py`; 24 and 60 seeded scenarios) compares both builds. 0x3b844's frame is SGI's 96 bytes and 0x3a2d0's is 48 against 32, because the compiler keeps one more value
in a callee-saved register. 0x3b844 is four bytes over its range and runs as an overflow function.
