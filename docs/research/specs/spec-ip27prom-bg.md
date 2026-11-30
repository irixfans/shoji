# IP27 CPU PROM 6.156, work package bg: functions no slice runs (flash 0x187b8-0x18a18)

Written from the shipped 6.156 payload (sha256 of the payload `c2c69bf3...`) by reading the disassembly of each routine. No stock capture runs any of these three routines, so every grade is inferred from the instructions alone. Argument names are ours.

| Address | Behaviour | Grade |
|---|---|---|
| 0x187b8 | `(node, flag)`: with `flag` zero takes a node from 0x5ac1c and prints a message of it and a global doubleword plus 65. Otherwise it has 0x32560 read a reply byte into its frame, takes a node from 0x32cbc (`flag` 2) or 0x5ac1c, and asks 0x5ac1c again; when the two agree and 0x1878c returns below 2 it prints a message and returns. Otherwise the reply folded to upper case must be `A` or `B`: then it prints the node and reply, calls 0x5b30 and 0x4034, the code at 0xbfc00038 with the reply less 65 and 0x4034's result, then 0x4884; any other reply prints a refusal. | inferred |
| 0x1891c | `(a, set)`: with `set` zero prints one of two texts by bit 29 of a global doubleword, and that bit as 0 or 1; otherwise pops a word with 0x32cbc and sets the bit when it is zero, clears it when not. | inferred |
| 0x189b8 | `(a, set)`: with `set` zero prints one of two texts by whether a global doubleword is zero; otherwise pops a word with 0x32cbc and stores 63 when it is zero, 0 when not. | inferred |

## Notes

0x187b8 was one entry in `functions.txt`, 0x260 bytes. The routine ends at 0x1891c and two more begin at 0x1891c and 0x189b8, each with its own frame and return, so the list now has them as three. Nothing in the image jumps into any of the three by `jal` or `j`: they are reached through pointers, which this package did not trace.

No routine is Rust: all three are SGI's instructions in assembly, and no attempt was made to shrink any. The overlay's output equals the payload byte for byte over the 3 ranges.
