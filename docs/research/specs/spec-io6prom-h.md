# IP27 base I/O PROM 6.156, work package h: `single`, `ping`, `diag_scsi` and `diag_enet`, which no capture runs

Written from the nested copy of the monitor in the 6.156 CPU PROM (the 741,486-byte ELF at `0xc000000011c00000`). Offsets are from the load address; ratings are the six of QEMU's SGI manual pages as in [spec a](spec-io6prom-a.md). Nothing was read from a real machine or from IRIX source, and the names are ours. Every statement below is rated *inferred*: it is read from the instruction sequences once, and no stock run executes them (`single` restarts the device walk and drops typed-ahead input; `ping` waits for a network; `diag_scsi` and `diag_enet` need a disk and an Ethernet part; [spec g](spec-io6prom-g.md) lists the same reasons). The harness runs them in isolation (`tools/promdiff/scenarios_io6.py`, group h).

## What is in the package

[Spec g](spec-io6prom-g.md) left four of the command table's 49 handlers without functions in our sources. This package takes all four, so every handler of the table is now source: the closure over direct calls of each handler, less the functions already rebuilt, is 46 functions and 16,680 bytes. Four are Rust (`pk_q`) and 42 are SGI's instruction sequences in assembly (`pk_p`, 16,560 bytes), as the CPU PROM's and the earlier packages' interim modules are.

| Command | Handler | Functions |
|---|---|---|
| `single` | 0x10b5c | 13 (0x10b5c, 0x10320, 0x10490, 0x10604, 0x1067c, 0x14ce8, 0x15860, 0x17054, 0x17130, 0x1860, 0x66c34, 0x66c60, 0x70328) |
| `ping` | 0x47020, in the middle of 0x46f78 | 19 |
| `diag_scsi` | 0x5be3c | 2 (0x5be3c, 0x5be78) |
| `diag_enet` | 0x5d0e0, in the middle of 0x5c1b4 | 13 (shared with `diag_scsi`'s: it branches into 0x5c1b4) |

The four share callees (the usage printers, the register dump, the pod-style fatal handler 0x6d440 and the monitor's table of slots), so the union is 46.

## The functions

| Address | Behaviour | Grade |
|---|---|---|
| 0x10b5c `single` | reinitialises the console: a formatted-output call, then either the console start through 0x70328 (when a global word is 0 and 0x703d4 answers non-zero) or 0x702e0 and 0x702a0; the console's state routines 0x6fe44, 0x6fc98(10), 0x6fb68, 0x6fb24 and a message, then restarts the device walk through the `init` handler (0x388) | inferred |
| 0x70328 | the console start: calls 0x1067c, 0x17130 and 0x7d180 | inferred |
| 0x1067c, 0x10320, 0x10490, 0x10604, 0x17054, 0x14ce8, 0x15860, 0x17130, 0x1860 | a text screen layer driven through function pointers kept in the monitor's globals (a record at global word 24024 and a list at 24008). 0x15860 draws one cell: a code below 7 indexes a glyph table directly, any other is taken from 32 (66 with bit 0x80 set) and draws nothing when that is negative; 0x14ce8 draws a string through it, a byte at a time; 0x17054 repeats two pointer calls per row over a range of rows; 0x1860 calls the function pointer at +48 of each node of the list with argument 2; 0x17130 drops that list and clears bit 2 of a halfword of the screen record. 0x1067c (1,240 bytes) calls 0x10320, 0x10490, 0x10604, 0x14ce8, 0x17054 and the two record words; what it sets up was not followed | inferred |
| 0x66c34, 0x66c60 | word 68 and word 64 of the record a global pointer names | inferred |
| 0x46f78 `ping` | 2,600 bytes: its 17 callees include the checksum 0x46afc, the two packet routines 0x46ba0 and 0x46cf8, the option and name helpers 0x739a0 and 0x73960, the device and delay helpers 0x66408, 0x66e94, 0x672b0, 0x7bb44 and 0x7ec48, and the monitor's formatted-output routine; its loop was not followed beyond that | inferred |
| 0x46afc | the Internet checksum: the 16-bit words of a buffer summed in 32 bits (an odd last byte as the high half of a final word), the carries folded in twice, the result complemented and cut to 16 bits | inferred |
| 0x46ba0, 0x4bb3c, 0x48c44 | 0x46ba0 calls 0x27040 (the slot table), 0x4bb3c, the formatted-output routine and 0x7f1b0; 0x4bb3c clears and walks that table (0x26e9c, 0x26f70) and prints a table of four-digit hexadecimal columns; 0x48c44 prints one line with a hexadecimal byte. What each decodes was not followed | inferred |
| 0x26e9c, 0x26f70, 0x27040, 0x49fb8, 0x49f2c | the table of 16-byte slots at the globals that `ping` and the diagnostics use: 0x49fb8 finds a slot by its halfword tag, 0x27040 finds it or fills a free one, 0x26e9c clears a counter word in each used slot, 0x49f2c clears one word | inferred |
| 0x18ee8 | the larger of two signed 64-bit numbers | inferred |
| 0x18f00 | calls the CPU Count read (0x7d9e0) and two console time helpers (0x771ac, 0x73b74); read as a time difference, not followed further | inferred |
| 0x1d688, 0x28134 | two print paths: 0x1d688 calls the formatted-output routines 0xf494 and 0x11ba4, 0x28134 the console byte routines 0x3460, 0x6d3d0 and 0x6d514; the fatal handler uses both | inferred |
| 0x6d440 | the monitor's fatal-error handler: it counts entries in a global word. The first prints a message, a formatted line from the arguments it saved in its frame and a line feed, then calls 0x11dc. The second prints another message and spins; a later one spins at once | inferred |
| 0x11dc | prints `Press reset or ENTER to restart` through the formatted-output routine, reads the console until a line feed or carriage return, clears the global entry count that 0x6d440 keeps and restarts the device walk (0x388); when a word at the fixed uncached address `0xa800000000001020` is non-zero it first calls 0x7f4e8 with another message | inferred |
| 0x5be3c, 0x5be78 | `diag_scsi`'s entry (0x5be3c) is a 60-byte stub that branches into 0x5be78, which calls 0x75780 and the node number routine 0x7e8cc | inferred |
| 0x5c1b4 | the body that `diag_enet`'s handler (0x5d0e0) and `diag_scsi` share: 3,944 bytes, with 24 callees including the usage printers, the failed-test message, the register dump and a table walk; it prints `Error: Did not find an IOC3 base address` on one path. Its test loops were not followed | inferred |
| 0x5bdd4, 0x5be08 | the usage lines of `diag_scsi` and `diag_enet` | inferred |
| 0x5bb3c, 0x5bc18, 0x5bcb0, 0x56960, 0x555fc, 0x5ead8, 0x7e900, 0x7e90c, 0x7e918 | 0x5bb3c prints a failed-test line and a `RSLT` line with a test name, `FAIL` and a diagnostic code; 0x5bc18 prints EPC, BadVAddr and Cause, read through 0x7e900 (`dmfc0` 14), 0x7e90c (8) and 0x7e918 (13); 0x555fc reads a doubleword at `0x9200000001220048` and passes its low byte to 0x16c50; 0x5ead8 indexes a table of words in the monitor's globals by its argument (below 8) after 0x555fc, picking one of three tables by the value read; 0x56960 and 0x5bcb0 are printers | inferred |
| 0x73be8 | splits the high word of its argument into four bytes, prints them as one formatted line into a global buffer (0x77800) and returns the buffer: the dotted form of an address | inferred |
| 0x7d9e0, 0x7f4e8 | the CP0 Count read (`mfc0 $9`) and a `break 1` | inferred |

Only the CP0 reads (0x7d9e0, 0x7e900, 0x7e90c, 0x7e918) and the `break` (0x7f4e8) cannot be Rust, and they stay in assembly with the rest of `pk_p` for now.

## What the harness runs

Seeded groups (`h.fn_<offset>`: 16 seeds each, 24 for 0x1067c; arguments, callee answers, device reads and unwritten RAM come from the seed) drive every routine of `pk_p` with its callees stubbed, over a screen record, a drawing table, a connection record, the slot table and the diagnostics' state laid out in RAM so the pointer calls land on a stub. The option parsers run on option lists: `h.diag_parse`, `h.diag_enet` (entry 0x5d0e0 of 0x5c1b4) and `h.diag_scsi` (0x5be3c) on ten lists each, and `h.ping` (entry 0x47020 of 0x46f78) on ten, with `h.ping_suffix` on the unit-suffix parser at 0x46f78's start. The Rust routines have targeted groups (`h.max_signed`, `h.clear_word`, `h.word_68`, `h.word_64`) and are compared event for event against SGI's; the `pk_p` ones are SGI's bytes, so their scenarios show only that a path is reached and ends. 694 scenarios pass or are identical, none diverge. The run leaves 1,412 of the package's 4,170 words unreached: 665 of 986 in 0x5c1b4 (the test loops behind the option parser, which need a populated IOC3 and the node's registers), 417 of 650 in 0x46f78 (the packet loop), 128 of 185 in 0x4bb3c, and smaller parts of nine more; the cover report lists them. 0x7f4e8 (`break 1`) has no scenario because the harness refuses to run a `break`. Two seeds of 0x18f00 are left out because SGI's time loop does not finish within the budget on their callee answers, on SGI's code as much as the rebuild's.

Unverified: every statement above beyond the call structure and the usage texts; what the screen layer's pointer table holds at run time (the monitor fills it at start-up, which no scenario runs); the `ping` loop's packet format; that `diag_enet` and `diag_scsi` agree with their messages on a machine that has the parts (no capture, no hardware).
