# IP27 base I/O PROM 6.156, work package g: `go`, `reset`, `pod` and `exit`, which no capture runs

Written from the nested copy of the monitor in the 6.156 CPU PROM (the 741,486-byte ELF at `0xc000000011c00000`). Offsets are from the load address; ratings are the six of QEMU's SGI manual pages as in [spec a](spec-io6prom-a.md). Nothing was read from a real machine or from IRIX source, and the names are ours. Every statement below is rated *inferred*: it is read from the instruction sequences, and no stock run executes them (the commands leave the monitor or restart the device walk, [spec f](spec-io6prom-f.md#what-the-capture-could-not-run)). The harness runs them in isolation (`tools/ip27prom-diff/scenarios_io6.py`, group g).

## What is in the package

The command table's eight uncaptured commands are `go`, `reset`, `pod`, `single`, `exit`, `diag_scsi`, `diag_enet` and `ping`. The package takes the four whose functions close over a small set of others, 16 functions and 4,840 bytes, all as SGI's instruction sequences in `pk_o` (none is a leaf routine, so none is Rust):

| Command | Handler | Functions |
|---|---|---|
| `reset` | 0x77500 | 1 |
| `exit` | 0x118ac, in the middle of 0x1132c | 2 (0x1132c, 0x1127c) |
| `pod` | 0x7754c | 3 (0x7754c, 0x7bc38, 0x70e9c) |
| `go` | 0xeed8 | 10 |

Left out, with the reason:

- `single` (0x10b5c): 13 unrebuilt functions (3,656 bytes); with `go`'s 10 that is past the 25 a package may hold.
- `diag_scsi` (0x5be3c, 0x5be78): its body branches into `0x5c1b4`, the 3,944-byte function that also holds `diag_enet`'s handler, so closing it takes that function and what it calls.
- `diag_enet` (handler 0x5d0e0, in 0x5c1b4) and `ping` (0x47020): the same large function, and a network wait.

## The commands

| Address | Behaviour | Grade |
|---|---|---|
| 0x77500 `reset` | prints a message (the monitor's formatted-output routine), stores 0x81 in the doubleword at `0x9200000001600008` (a register of the node's own register block) and spins on a branch to itself; the store is what resets the node | inferred |
| 0x118ac `exit` | a tail of 0x1132c: calls the `init` command's handler (0x388), which restarts the device walk, and returns its answer | inferred |
| 0x7754c `pod` | for each of 128 slots asks 0x77230 for a halfword and a word; skips a slot whose word is -1, whose lookup (0x771ac) answers the slot number itself or for which 0x7bc38 finds nothing; calls the boot ROM's entry at `0xbfc00038` for the others with the halfword, the word and `0xbfc00010`; a slot with no table entry ends the loop at once. Ends with a message and a call to the ROM's entry at `0xbfc00020`, then returns 0 | inferred |
| 0x7bc38 | the pod search's helper: for a slot number below 128 it takes the node's table (at `0x9600000000002000 + node << 32`, doubleword 208), the halfword 0x70e9c gives, a table entry at 128 plus twice that, and looks for a record whose word at +28 is the slot among the two 0x70ec8 returns for it; returns the record or 0; a slot of 128 or more prints a message and gives 0 | inferred |
| 0x70e9c | the halfword 0x77230 stores for the low 16 bits of its argument, sign-extended | inferred |
| 0xeed8 `go` | argument count 0: returns 1. Otherwise the start address is the first argument when 0x55500 (through 0xeebc) parses it whole, else a default kept in the globals; the remaining arguments, and a global option text, go through 0x39b58 and the first refusal returns 0. Then it prints the start address, calls the launcher (0x37dc4) and prints and returns its answer | inferred |
| 0xeebc | calls 0x55500 and returns its answer | inferred |
| 0x37dc4 | the launcher: an address of 0 prints a message and returns 7. The address is turned to a physical one (0xb990) and must lie in a region of a program in the loaded-program list, else a message and 7. The argument lists are run through 0x39b58, and a table of environment entries through 0x10cd0, 0x739a0 and 0x745b8; any refusal returns 16. Then 0x9c20 starts the program (a non-zero answer is returned) and 0x9a4c unloads it (a refusal returns 16), and a second list in the globals is unloaded and cleared the same way. Returns 0 | inferred |
| 0x37dc4 + 0x330 (0x380f4) | a seven-instruction routine in the same range that calls 0x37dc4 with its own arguments | inferred |
| 0x9c20 | the program start: runs 0x66408 and 0x66b3c(8), scans the 20 slots (0x9a00), calls the program through 0x7df50 with the word at +1800 of its third argument's record, then 0x66534; returns 0 | inferred |
| 0x7df50 | calls a routine on a stack of its own: the fifth argument, or the current stack pointer when it is 0, less 64, with the old pointer kept in the new stack; restores it after the call | inferred |
| 0x9a00 | asks 0x99d8 about each of 20 slots and passes the ones with a non-zero answer to 0x672b0 | inferred |
| 0x99d8 | asks 0x64914 about its argument with the selector 0x6602 and returns the word it stores | inferred |
| 0x982c | marks the region of the list at `+20816` that holds a page as in use (state 3) and merges following regions that are also in use into it (0x6c784 frees the merged record); no region holds the page: a message and 1; else 0 | inferred |
| 0x9a4c | unloads a record from the loaded-program list: releases its region through 0x982c, unlinks it (a head moves the list on, another record is bypassed) and frees it with 0x6c784; a record not in the list, or a region that cannot be released, prints a message and gives 1; else 0 | inferred |
| 0xb990 | the physical address of a monitor address: below `0xc000000000000000` and above `0xc0000fbff0000000` its low 40 bits; in between the low 24 bits with the node number (0x7e8cc) above them | inferred |
| 0x1132c | the launcher's front end for programs named on the command line and in the boot-time pointer table at `0xa800000000001000`: checks for the table's magic word `0xfeeddead`, picks the program's name apart (0x11308, 0x53aec, 0x739a0), parses the arguments (0x39b58), then calls the table's start entry (doubleword 16 of the table at `0xa800000000001040`) through a pointer, or builds a name from a device prefix, a colon, a bracket or a slash (0x7f1b0, 0x698c0, 0x71318, 0x1127c) and tries again | inferred |
| 0x1127c | calls the routine at doubleword 80 of the table at `0xa800000000001040`'s pointer with argument 0; gives 0 when it answers nothing, else the string at +48 of its answer, four bytes on when its first three bytes match a tag (0x69938) | inferred |

## What the harness runs

123 scenarios (`g.*`): `reset` and `pod` stop where the monitor leaves itself (the node's register store; the pod's two boot ROM entries, which the harness cannot fetch from, so their `lui` words are patched in both images to the image's own first words, where stubs stand); `exit` enters 0x1132c at 0x118ac; `go`, the launcher, the unload and the region list run with their callees stubbed and the lists and tables laid out in RAM; the launcher's front end runs 40 seeded scenarios and the small routine at 0x380f4 one of its own. All 123 are identical on SGI's bytes, which only shows that each path is reached and ends. The cover report leaves 8 of 359 words of 0x1132c (the path that splits a name at a slash), 7 of 211 of 0x37dc4, 2 of 81 of 0x982c, 2 of 19 of 0x77500 (the spin the harness stops) and 1 of 64 of 0x7bc38 not reached; the other eleven functions are covered whole.

Unverified: that `reset`'s register is the node's reset (read only from the store's constant); that the pod's calls reach the CPU PROM entry the way a real call would; every statement about 0x1132c's branches beyond the first two (it is large and its paths were read once).
