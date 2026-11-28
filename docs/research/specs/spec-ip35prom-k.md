# IP35 CPU PROM 6.210, work package k: the reset slot, the reset handler and the routines that make six or more calls

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the slice 2 stock trace ([notebook](../../notebooks/prom.md)). Grades and
conventions as in [package a](spec-ip35prom-a.md) and [package j](spec-ip35prom-j.md): established (the instructions were read), observed (the stock run executed the routine on the model).
Every routine runs between reset and `Testing/Initializing memory ... DONE`. Arguments are in `a0` upward in SGI's order, and a routine that "calls F" passes on what its row says.
`0x1580`, `0x680cc`, `0x6b934` and `0x6b99c` are the routines of earlier packages: the processor's reset-time set-up, the report routine and the floating-point register swap and its release.

**What these rows are.** These are the 56 routines of slice 2 that were still SGI's bytes after package j: the 8-byte reset slot, the reset handler and 54 routines that make six or more calls, the biggest 7,244 bytes. The routines of the earlier packages were read through to their
behaviour; these were not. 42 of the rows below end with "Behaviour not decoded": they give what the instructions show without reading the paths, namely the size, the frame, the
callees in order of first call (addresses; earlier packages' routines are named in [their specs](spec-ip35prom-j.md)) and the constants the routine puts in `v0`. The other rows
(the reset slot, the reset handler, the NMI routine, the crossbar, bridge and interrupt diagnostics, the node masters report, the log writer, the board information reader, the memory sizing routine, the main routine) say what the
PROM's own message strings and the calls show; what a diagnostic checks, and what the registers and records are for, is not read. Several of the routines are two or more routines in one function
(a function start found from the call graph covers a routine entered only through a pointer or a branch): the harness enters each at its own start.

| Address | Behaviour | Grade |
|---|---|---|
| 0x0 | `()`: The reset vector's first slot: jumps to the reset handler at 0x400. | established; observed |
| 0x400 | `()`: The reset handler: sets up the processor (0x1580), calls the soft reset and NMI routine 0x1a24, starts the timer, checks and clears the instruction, data and secondary cache tags, writes data cache lines, then calls the main routine 0x698dc. | established; observed |
| 0x1a24 | `()`: The soft reset and NMI handler: reports one of six messages (soft reset, a second NMI, an NMI in the PROM, or in the kernel with its vector corrupt, missing or unreachable), then "Taking over pod mode". | established; observed |
| 0xc434 | `(a)`: 539 instructions, 16-byte frame; calls 0x680cc, 0x6b934, 0x462c8, 0x46298, 0x46268, 0x6967c, 0x6b99c, 0x45c2c; loads -4, -3, 89, 253 into v0. Behaviour not decoded | established; observed |
| 0xcca0 | `()`: 194 instructions, 16-byte frame; calls 0x12788, 0xcca0, 0x1663c, 0x6b73c, 0x163a4, 0xeefc, 0x6b54c; loads -3, -2, -1 into v0. Behaviour not decoded | established; observed |
| 0xd3b4 | `(a, b)`: 167 instructions, 48-byte frame; calls 0xf2e8, 0x675f4, 0xd228; loads -1, 10 into v0. Behaviour not decoded | established; observed |
| 0xded0 | `(a)`: 845 instructions, 96-byte frame; calls 0xd7b8, 0xd748, 0xd700, 0x5fef0, 0x5fd98, 0x6b73c; loads -8, -4, 1 into v0. Behaviour not decoded | established; observed |
| 0xf308 | `(a, b, c)`: 206 instructions, 80-byte frame; calls 0x64198, 0xef18, 0x68724, 0x28d04, 0xf2e8, 0x5fef0, 0x5fd98, 0xf160; loads 255 into v0. Behaviour not decoded | established; observed |
| 0x12938 | `(a, b, c, d)`: 118 instructions, 80-byte frame; calls 0x128a8, 0x128f4, 0x12f1c. Behaviour not decoded | established; observed |
| 0x13ac0 | `(a, b)`: 179 instructions, 48-byte frame; calls 0x13d8c, 0x3c7a4, 0x3d28c, 0x3336c, 0x186d8, 0x185fc, 0x18558, 0x680cc. Behaviour not decoded | established; observed |
| 0x1cfac | `(a, b, c, d)`: 199 instructions, 1520-byte frame; calls 0x6b5d0, 0x4ecf8, 0x3ad4, 0x503bc, 0x68ba0, 0x640f4, 0x63e18, 0x500a8; loads 1, 6, 15 into v0. Behaviour not decoded | established; observed |
| 0x24cc8 | `(a, b, c, d, e)`: 130 instructions, 192-byte frame; calls 0x64198, 0x640f4, 0x63e78, 0x63d38, 0x63e18, 0x63b24, 0xee08; loads -112, -103, -100 into v0. Behaviour not decoded | established; observed |
| 0x28d04 | `(a, b, c)`: 212 instructions, 176-byte frame; calls 0x64198, 0x640f4, 0x63e78, 0x63d38, 0x63e18, 0x63b24, 0x680cc, 0x68964; loads -112, -103, -100 into v0. Behaviour not decoded | established; observed |
| 0x29548 | `(a, b, c, d)`: 449 instructions, 192-byte frame; calls indirect, 0x64f48, 0x6624, 0x64d8, 0x66a8, 0x675c8, 0x62d90, 0x63dc. Behaviour not decoded | established; observed |
| 0x2a3d8 | `(a)`: 121 instructions, 32-byte frame; calls 0x2ab6c, 0x2a358, 0x2a2ec, 0x2a32c; loads 1, 2, 4 into v0. Behaviour not decoded | established; observed |
| 0x2ab98 | `(a, b)`: 178 instructions, 112-byte frame; calls 0x675a0, 0x2aa04, 0x2a734, 0x675c8, 0x674d8, 0x2a5bc, 0x2a63c; loads 6 into v0. Behaviour not decoded | established; observed |
| 0x2b0d4 | `(a, b, c)`: 586 instructions, 416-byte frame; calls 0x6b934, 0x680cc, 0x462c8, 0x46298, 0x46268, 0x6967c, 0x6b99c, 0x45f7c; loads -17, 52, 55, 56, 84 into v0. Behaviour not decoded | established; observed |
| 0x2b9fc | `(a, b, c)`: 439 instructions, 304-byte frame; calls 0x6b934, 0x680cc, 0x462c8, 0x46298, 0x46268, 0x6967c, 0x6b99c, 0x45f7c; loads 52, 54, 83 into v0. Behaviour not decoded | established; observed |
| 0x2d18c | `(a, b)`: 230 instructions, 64-byte frame; calls 0x6b5d0, 0x697ec, 0x680cc; loads 5 into v0. Behaviour not decoded | established; observed |
| 0x2d524 | `(a, b)`: 222 instructions, 608-byte frame; calls 0x6b5d0, 0x309cc, 0x3ad4, 0x30ccc, 0x680cc; loads 49 into v0. Behaviour not decoded | established; observed |
| 0x2d8cc | `(a, b, c)`: 187 instructions, 48-byte frame; calls 0x2cfdc, 0x38ba8, 0x660b8, 0x3d28c, 0x6b934, 0x680cc, 0x6b99c; loads 1 into v0. Behaviour not decoded | established; observed |
| 0x309cc | `(a, b, c, d, e, f)`: 192 instructions, 160-byte frame; calls 0x6b54c, 0x6b73c, 0x680cc. Behaviour not decoded | established; observed |
| 0x3336c | `(a, b, c)`: 139 instructions, 192-byte frame; calls 0x1371c, 0x1edec, 0x1edd0, 0x680cc, 0x6b530, 0x1364c, 0x134d8, 0x33190. Behaviour not decoded | established; observed |
| 0x4223c | `(a, b, c, d, e, f)`: 144 instructions, 160-byte frame; calls 0x46d20, 0x47d44, 0x680cc, 0x2c39c, 0x46dcc, 0x47b04. Behaviour not decoded | established; observed |
| 0x4247c | `(a, b)`: 583 instructions, 496-byte frame; calls 0x6b934, 0x680cc, 0x462c8, 0x46298, 0x46268, 0x6967c, 0x6b99c, 0x47d44; loads 2, 53, 82 into v0. Behaviour not decoded | established; observed |
| 0x43194 | `(a, b, c, d, e, f)`: 257 instructions, 1200-byte frame; calls 0x4ca98, 0x4ca14, 0x680cc, 0x49bc0, 0x62fe8, 0x494a0, 0x45238, 0x6b5d0; loads 1 into v0. Behaviour not decoded | established; observed |
| 0x45d10 | `(a, b, c, d, e, f)`: 155 instructions, 80-byte frame; calls 0x45c2c, 0x680cc, 0x6967c; loads 52 into v0. Behaviour not decoded | established; observed |
| 0x45f7c | `(a, b, c, d, e)`: 187 instructions, 80-byte frame; calls 0x45c2c, 0x680cc, 0x6967c; loads 52 into v0. Behaviour not decoded | established; observed |
| 0x4662c | `(a, b, c, d, e, f)`: 246 instructions, 96-byte frame; calls 0x2c0d8, 0x2b9fc, 0x4ca14, 0x680cc, 0x2b0d4, 0x6b5d0; loads 112 into v0. Behaviour not decoded | established; observed |
| 0x4bb40 | `(a, b, c)`: 124 instructions, 64-byte frame; calls 0x4bab4, 0x4ba5c, 0x4d61c, 0x680cc, 0x4c81c, 0x4dc44; loads -55 into v0. Behaviour not decoded | established; observed |
| 0x4be6c | `(a, b)`: The crossbar diagnostic: reports "Running ... diag (Xbow address = ...)" and an exception message, claims a busy bit and checks node nibbles under the guard. | established; observed |
| 0x4c5e4 | `(a, b)`: 142 instructions, 80-byte frame; calls 0x53208, 0x4c440, 0x4be6c, 0x697ec, 0x67518, 0x680cc, 0x4bdec, 0x4bdd4. Behaviour not decoded | established; observed |
| 0x4ca98 | `(a, b)`: The bridge diagnostic: reports "Running ... diag (Bridge base = ...)", checks the device id and the interrupt bits under the guard and reports bad reset values. | established; observed |
| 0x4d65c | `(a, b, c)`: Prints the master of each port in three formats (the PROM's strings) from a 1,568-byte frame. | established; observed |
| 0x4dcd8 | `(a)`: Reports links without a NUMAlink connection ("Skipping"), calls 0x4d65c and polls the microsecond timer. | established; observed |
| 0x4e494 | `(a, b, c, d, e)`: 142 instructions, 192-byte frame; calls 0x68ba0, 0x640f4, 0x64198, 0x63e78, 0x63d38, 0x63e18, 0x63b24; loads -112, -103, -100 into v0. Behaviour not decoded | established; observed |
| 0x4fd80 | `(a, b, c)`: 202 instructions, 96-byte frame; calls 0x68ba0, 0x697ec, 0x683b8, 0x640f4, 0x63e18, 0x500a8, 0x1d504, 0x502d8; loads 1, 6, 16384 into v0. Behaviour not decoded | established; observed |
| 0x500a8 | `(a, b, c, d)`: 140 instructions, 576-byte frame; calls 0x64198, 0x1ce6c, 0x1cd7c, 0x1cce0, 0x1cc2c, 0x1cba0, 0x64be8, 0x680cc; loads 1, 3 into v0. Behaviour not decoded | established; observed |
| 0x503d8 | `(a, b, c)`: Reads the board information area: copies the printable text of five fields, hashes and prints them, and reports one of five format errors. | established; observed |
| 0x55bb0 | `(a, b, c, d)`: 428 instructions, 672-byte frame; calls 0x556d4, 0x554f8, 0x5539c; loads 1, 64 into v0. Behaviour not decoded | established; observed |
| 0x56260 | `(a, b, c, d)`: 421 instructions, 480-byte frame; calls 0x55a04; loads 8, 32 into v0. Behaviour not decoded | established; observed |
| 0x568f4 | `(a, b, c, d, e)`: 296 instructions, 560-byte frame; calls 0x6b5d0, 0x309cc, 0x305f4, 0x3ad4, 0x30ccc; loads 1, 2 into v0. Behaviour not decoded | established; observed |
| 0x56e98 | `(a, b, c, d)`: 210 instructions, 320-byte frame; calls 0x571e0, 0x56260, 0x568f4, 0x55bb0, 0x680cc, 0x6967c, 0x55b34; loads 2 into v0. Behaviour not decoded | established; observed |
| 0x62418 | `(a, b, c, d)`: Formats a log entry into a buffer, takes a bit lock, writes it (0x3336c) and reports "ip35log: write failed" on failure. | established; observed |
| 0x63e78 | `(a, b, c, d, e, f, g, h)`: 159 instructions, 160-byte frame; calls 0x64be8, 0x675a0, 0x675c8; loads -1, 6 into v0. Behaviour not decoded | established; observed |
| 0x64300 | `(a, b, c, d, e, f)`: 306 instructions, 288-byte frame; calls 0x667f0, 0x675c8, 0x697ec, 0x67518, 0x675f4, 0x64f90, 0x53220, 0x675a0. Behaviour not decoded | established; observed |
| 0x6587c | `(a, b, c, d)`: Walks banks, finds their bytes and prints; "Disabling the failed bank" for a failure; returns -1. | established; observed |
| 0x65bbc | `(a)`: The interrupt diagnostic: sets and clears interrupt bits and waits for the cause to match, per processor, reporting two levels. | established; observed |
| 0x660b8 | `(a, b, c)`: Sizes memory banks and reports pairs of banks whose sizes differ and a sizing failure; has a 2,288-byte frame. | established; observed |
| 0x66b08 | `(a, b, c)`: 141 instructions, 176-byte frame; calls 0x6b934, 0x680cc, 0x6b99c, 0x4c5e4, 0x4c4c0, 0x4ca98, 0x4ca14, 0x4c830; loads -1 into v0. Behaviour not decoded | established; observed |
| 0x66d8c | `(a)`: Reads named values (a CPU's disable and PLL entries among them), formats a manufacturing report line for the C-brick and returns 0x4000; what the entries mean is not decoded. | established; observed |
| 0x671ec | `(a)`: 187 instructions, 64-byte frame; calls 0x3ad4, 0x4eea0, 0x4ee60, 0x62ae8, 0x40e0, 0x58218, 0x680cc, 0x57554. Behaviour not decoded | established; observed |
| 0x6813c | `(a, b, c, d)`: 157 instructions, 128-byte frame; calls 0x697bc, 0x3a20, 0x3a14, 0x3ad4, 0x6b5d0, 0x68f48, 0x68964, 0x6b54c. Behaviour not decoded | established; observed |
| 0x68fe0 | `()`: 149 instructions, 16-byte frame; calls 0x445c0, 0x6b530, 0x5ff0c, 0x5fef0, 0x5fd98. Behaviour not decoded | established; observed |
| 0x69234 | `()`: 129 instructions, 32-byte frame; calls 0x6b54c, 0x6b530, 0x69438, 0x641d4, 0x641b8, 0x6b79c. Behaviour not decoded | established; observed |
| 0x698dc | `()`: The main routine the reset handler calls: processor handshakes, the table fetches 0x100a and 0x100c, a node state snapshot and the banner text and the L1 raw mode notice. | established; observed |

All 56 are SGI's instruction sequences in `naked_asm`, with SGI's registers, frame and delay slots, so each retires SGI's instruction count (the model schedules the two processors by it) and the hybrid image is the one of the
previous package. Rust was not tried: the routines are long branching code whose callers' argument set-up and delay slots are the content. `0x0` and `0x400` are placed at their addresses through the mapped alias like the rest;
their jumps and calls name the target by its symbol and offset, and the hybrid is byte for byte SGI's there.

The differential harness (`tools/ip27prom-diff/scenarios_ip35.py`) runs each routine on seeds picked for the instructions they reach (callees are stubs that log their arguments), with pinned scenarios for 0x69234's claim word
and 0x29548's format strings. Reach on SGI's bytes is in [the notebook](../../notebooks/prom.md). Unverified: what the registers, records, tables and strings are for; the paths of the routines in the notebook's list of unreached instructions.
