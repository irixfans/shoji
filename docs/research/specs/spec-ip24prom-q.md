# Indy and Indigo2 PROM (IP24 5.3 Rev B10), work package q: the last 43 routines of the second slice

Written from the shipped IP24 5.3 Rev B10 image (sha256 `333a0b2e...`). Grades and address conventions are [package a's](spec-ip24prom-a.md); addresses are flash offsets. These are the 43 routines slice 2 runs
that no earlier package rebuilt (236 to 612 bytes, 16,332 in all), so with them every function of [slice 2](../../../ip22/prom/executed.d/s2.txt) is rebuilt. What the RAM words at `0xa8740000`-`0xa8748000` mean is not read here, so rows describe calls, words
touched and decisions only, and the names are descriptive. Grades: *established* means the whole routine was read; *inferred* means only its calls, constants, table addresses and branch structure were read, not each branch.

| Address | Size | Behaviour | Grade |
|---|---|---|---|
| 0x00624 | 416 | The start-up sequence after the reset routine: checks the return address lies in the PROM, sets the stack from the word at `0xa8740e40`, and calls the early set-up stages. | inferred |
| 0x02470 | 356 | Resets and programs the two controllers at `0x1fbd9880` and `0x1fbd9000` (as `0x06660` does), with `0x0b028`, `0x0c630` and `0x01e9c`, and clears the words at `0xbfa000ec` and `0xbfa000fc`. | inferred |
| 0x02a50 | 528 | Prompts with `>> ` and runs monitor commands; reads the `VERBOSE` and `diskless` variables, keeps state in the words at `0xa8746ce0` and `0xa8746cd4`. | inferred |
| 0x063c0 | 480 | Prints a stage message with `0x3cac0`, keeps the stage counters at `0xa8740c58`, `0xa8740c5c` and `0xa8740c60`, and drives the LED through `0x0adf4`. | inferred |
| 0x074bc | 372 | Prints one of three failure messages (bad driver status, failure, bad status) for the command record at `0xa8740cb0`. | inferred |
| 0x078ec | 396 | Prints the device kind (one of eleven names chosen from the inquiry type) and the vendor text of the target at `0xa8740c80`. | inferred |
| 0x07be0 | 444 | Runs the start-unit command on a target, retrying through `0x07b04` and waiting with `0x10ab8(0x7a120)`; prints a failure or not-ready message. | inferred |
| 0x08120 | 260 | One pass of the target scan: releases the record with `0x1b494`, scans with `0x07d9c` and reports through `0x09a98`. | inferred |
| 0x0ab00 | 612 | Programs the controllers at `0x1fbd9880` and `0x1fbd9000`, the MC words at `0xbfa00004`, `0xbfa00084` and `0xbfa0008c`, and reads the `R4600_PARITY` variable. | inferred |
| 0x0c630 | 328 | Starts the services after memory is up: reads `DEBUG`, `VERBOSE` and `UDPCKSUM`, then calls the table, console and device set-up routines in turn. | inferred |
| 0x0c874 | 436 | Opens `ConsoleIn` and `ConsoleOut` and the console device; reports a missing keyboard, a failed open and `NoAutoLoad`. | inferred |
| 0x0d018 | 516 | Builds the boot path variables `SystemPartition`, `OSLoadPartition`, `OSLoader` and `OSLoadFilename` from a volume header's `partition(n)` text. | inferred |
| 0x0fb10 | 276 | The automatic boot: reads `AutoLoad` and `NoAutoLoad`, prints the press-Esc hint, waits for a key and starts the boot; falls back to `0x00624`. | inferred |
| 0x10c14 | 300 | Looks an address up in the memory descriptor list at `0xa87416e0`; prints a message when none holds it. | inferred |
| 0x10e8c | 444 | Adds or splits an entry of the memory descriptor list at `0xa87416e0`, allocating with `0x42ce0`. | inferred |
| 0x19a44 | 528 | Adds the device-tree nodes for the graphics board (`ng1`, with its 24-bit or 8-bit text) and the `monitor` variable. | inferred |
| 0x19d70 | 236 | Adds the device-tree node for the on-board Ethernet (`net`, `SEEQ`, `NQ8003`, `ec0`). | inferred |
| 0x1b570 | 532 | Ends a host command: clears the slot words, calls `0x1da78`, `0x1f230`, `0x1c380` and `0x1d460`, with `0x10ab8` waits. | inferred |
| 0x1b7d4 | 352 | Adds a `scsi adapter` node for the host record in the table at `0xa8745af0`; prints a message when the controller is absent. | inferred |
| 0x1beec | 344 | Allocates the 336-byte host records (`0x431f0`), fills their register pointers and calls `0x1d57c`; prints a message when memory is short. | inferred |
| 0x1c1f4 | 396 | Rescans a host's targets: loops over `0x1b204`, `0x1b570` and `0x1b494` with the `0x7a120` wait between passes. | inferred |
| 0x1c3fc | 368 | Restarts a command after a bus event, through `0x1dde4`, `0x1ce00`, `0x1ce84`, `0x1c780` and `0x1df08`; keeps the host mask word at `0xa8745b00`. | inferred |
| 0x1f130 | 256 | Reports a SCSI interrupt with no connected channel, through `0x1d828` and `0x2feac`. | inferred |
| 0x1f4a0 | 428 | Checks a transfer address against the word boundary (masks `0x00fffffd` and `0x00fffffc`) and reports a misaligned or non-word-boundary disconnect. | inferred |
| 0x1fae4 | 416 | Polls the channel records at `0xa87421e0` with `0x20024`, `0x3164c`, `0x0ccf4`, `0x31820` and `0x20298`. | inferred |
| 0x20818 | 268 | Adds the `serial` and `line` device-tree nodes. | inferred |
| 0x20e84 | 248 | Runs the keyboard controller's reset and probe stages in turn (`0x20930` to `0x20c40`). | inferred |
| 0x21abc | 336 | Adds the `pckbd ctrl`, `pckbd` and `pcms ctrl` nodes (the `nogfxkbd` variable decides the keyboard). | inferred |
| 0x21c0c | 256 | Picks a keyboard map by the `keybd` variable and copies it with `0x3dd10`. | inferred |
| 0x23af8 | 336 | `(d, a, lba, n, ..)`: fills a 10-byte command block in the device record `d` (block address in bytes 2 to 5, count in bytes 7 and 8), runs it through `0x1b570` with a timeout of 1000 and checks the status with `0x23dcc`. | established |
| 0x23c48 | 388 | `(d, cmd, len, timeout, ..)`: copies a command block into the device record `d` and runs it with `0x1b570`, repeating up to six times on a status other than 1, 5 or 6; checks the status with `0x23dcc` and runs again on code 41. | established |
| 0x23dcc | 388 | `(d, status, flag)`: maps a command status to a result: 0 is 0, 8 (busy) waits with `0x31120(10)` and gives 41, 2 (check condition) runs a 6-byte sense command and prints an error with `0x246c0`, anything else prints a bad-status message and gives -1. | established |
| 0x24444 | 396 | `(d, flag)`: sends a 6-byte command block from the template at `0x9fc77fa4` (timeout 500), up to three times, checking with `0x23dcc` and `0x245d0`; returns 255 when the status never settles. | established |
| 0x2486c | 444 | `(d)`: allocates a 268-byte reply with `0x43250`, sends a 6-byte command asking for page 0x3f with `0x23c48`, reads the sign of the halfword at +2 into bit 0 of the halfword at `d + 880`, takes the block size from the reply's block descriptor or its page 3 (default 512) into the word at `d + 828`, and frees the reply. | established |
| 0x2fbd4 | 352 | Sets up the host table at `0xa8745af0`: reads `scsihostid`, programs the two host registers at `0xbfb91010` and `0xbfb93010`, and calls `0x1beec`. | inferred |
| 0x2feac | 408 | Waits for the SCSI DMA bit to clear and prints a tape notice or a never-cleared message. | inferred |
| 0x34244 | 296 | Splits a path text with `0x44bc4` and `0x44a50`, copies the pieces with `0x42ce0` and `0x44100`. | inferred |
| 0x38d98 | 484 | Matches the inquiry vendor against three CD-ROM drive names and sets the flags of the node it walks. | inferred |
| 0x3c960 | 248 | One step of the console character read: selects the line record from the word at `0xa8746d20` and reads with `0x3c2d0`. | inferred |
| 0x3cc38 | 368 | One step of the console character write through the same line records and `0x3d044`. | inferred |
| 0x3e890 | 236 | `(s)`: pads with spaces before the text `s` (half of what is left of 80 columns when the word at `0xa8747380` is 1, else the count in `0xa8747384`), then writes it with `0x3c960`. | established |
| 0x420b0 | 284 | The menu runner: calls the draw routine `0x421e0` and the selection `0x42464`, and calls the chosen handler through `jalr`. | inferred |
| 0x42464 | 576 | Reads a menu number and range-checks it (messages for an item not on the menu and for a number out of range); keeps the choice at `0xa87474e4`. | inferred |

All 43 are SGI's instructions in `naked_asm` ([ip22/prom/src/pk_q.rs](../../../ip22/prom/src/pk_q.rs)): each keeps a frame, saved registers and argument spills at SGI's offsets, calls through `jal`, `jalr` or jump-table words, or runs in the
early boot path where the stack and caches are not yet set up, and none is a small leaf the compiler could match. Every one assembles back to SGI's bytes.

## Checks

The differential harness gained seeded scenarios (`tools/promdiff/scenarios_ip24_q.py`, up to 16 seeds a routine, 688 in all) and all of them are identical, as the bytes are SGI's: inputs, callee results and RAM come from the seed. The seeds are spread over those of a pool of 96 on which
stock and rebuild both run to the end (each routine's run needs pointers that land in mapped, aligned RAM, so a seed that does not is dropped; the pool is searched with `IP24_Q_SEEDS=96`). Two routines never return, so their scenarios stop at a call: `0x00624` at `0x0276c` (or at the stray entry `0x007ec`) and `0x02a50` at `0x403b0`.
The union of the seeds does not reach every word (1,192 of the 4,083 words are not reached, from `run.py --cover`): 0x00624 37 of 104, 0x02470 2 of 89, 0x02a50 27 of 132, 0x063c0 37 of 120, 0x074bc 53 of 93, 0x078ec 60 of 99, 0x07be0 30 of 111, 0x08120 7 of 65, 0x0ab00 21 of 153, 0x0c630 0 of 82, 0x0c874 4 of 109, 0x0d018 79 of 129,
0x0fb10 43 of 69, 0x10c14 53 of 75, 0x10e8c 31 of 111, 0x19a44 7 of 132, 0x19d70 0 of 59, 0x1b570 58 of 133, 0x1b7d4 61 of 88, 0x1beec 14 of 86, 0x1c1f4 10 of 99, 0x1c3fc 63 of 92, 0x1f130 5 of 64, 0x1f4a0 28 of 107, 0x1fae4 82 of 104, 0x20818 34 of 67, 0x20e84 24 of 62, 0x21abc 6 of 84, 0x21c0c 0 of 64,
0x23af8 7 of 84, 0x23c48 17 of 97, 0x23dcc 15 of 97, 0x24444 24 of 99, 0x2486c 37 of 111, 0x2fbd4 0 of 88, 0x2feac 6 of 102, 0x34244 15 of 74, 0x38d98 57 of 121, 0x3c960 1 of 62, 0x3cc38 1 of 92, 0x3e890 24 of 59, 0x420b0 8 of 71 and 0x42464 104 of 144.
The least covered (0x42464, 0x1fae4, 0x0d018, 0x1c3fc, 0x1b7d4, 0x078ec) need records the seeds do not build, and need scenarios that build them by hand. The mutation report was not run.
`overlay.py --profile ip24` on the build writes 527 functions (112,812 bytes cleared, 112,260 written) and the 43 ranges of this package equal the stock image's bytes. A full-machine comparison on iris was not run (a proof step): a hybrid with these 43 is not yet captured, so slice 2 as a whole is checked on iris only up to the 313-function hybrid.
