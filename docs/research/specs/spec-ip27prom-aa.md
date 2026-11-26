# IP27 CPU PROM 6.156, work package aa: the memory-disable list and the routing lookup cache (flash 0x46790, 0x46b84)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 5 stock request trace on QEMU's `origin200` with one
processor (reset to the line `Checking partitioning information`). Grades as in [package y](spec-ip27prom-y.md): **established** = read in the
instructions and seen in the trace; **observed** = ran, with its calls and device requests in the trace but no RAM stores; **inferred** = read
in the instructions only. Trace results are model behaviour, not hardware. Addresses are flash offsets.

| Address | Behaviour | Grade |
|---|---|---|
| 0x46790 | `(nasid, list)`: settles the memory-disable variables of a node. Looks up `DisableMemSz` and `MemDisReason` (eight characters each, default `00000000`), has 0x55fd8 fill eight size codes, reads bits 33:32 of the Hub register at `0x1a00018` and the node's clock at `0x9000000030000070` (divided by 1,000,000). For each bank digit '0' to '7': a digit `list` does not name sets both characters to '0'; a named one takes the size code plus '0' into the size string unless `DisableMemMask` names it too, and sets the reason to '1' when it was '0' or to '4' when the code is 6 and the clock is 180 or 195. A non-empty list is checked against the mask (0x4669c), and a failing check stores `DisableMemMask` with message 43 (0x55220); the size and reason strings are stored (0x55104). An empty list removes the three variables (0x55030). A Hub field above 1 stores it as `SwapBank` | observed (the stock run takes the empty-list path only) |
| 0x46b84 | `(blk, from, to, flag)`: the routing lookup 0x1dad4, with the answers for `from` and `flag` both zero kept in 1,024 doublewords at `0x96000000_01c00000 + node << 32` (all ones is unknown). The first call fills them and stores their address in the PROM's data (at `0xc00000001fcc4cc8 + 28728`), and each call stores it again. Index 0 gives -1; an index of 1,024 or more prints `vector %d->%d exceeds table lookup space` and asks 0x1dad4 without caching | observed (the first call, with index 0) |

The stock run executes 0x46790 once (empty list) and 0x46b84 once (the first call). The differential harness
(`tools/ip27prom-diff/scenarios_aa.py`, 120 and 80 seeded scenarios and one scenario of each stock path) runs both on SGI's bytes and the rebuild's with every callee
stubbed. The rebuild's 0x46790 reuses the size string's buffer for the `SwapBank` text, which keeps its frame at SGI's 208 bytes; the stack bytes after its NUL are not
SGI's, and the harness compares the string only.

The timed waits follow both: the fill loop of 0x46b84 is hand-written as SGI's three instructions (store in the branch's delay slot), because the Rust loop's four
shifted the Hub's counter by about ten ticks and slice 5's first wait ran 20 polls short. On the stock paths the harness counts 242 instructions of SGI's 0x46790 against
225 of the rebuild's, and 3,145 against 3,132 for 0x46b84.
