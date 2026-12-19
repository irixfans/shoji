# IP27 base I/O PROM 6.156, work package i: functions moved from SGI's instructions to Rust

Written from the nested copy of the monitor in the 6.156 CPU PROM (the 741,486-byte ELF at `0xc000000011c00000`). Offsets are from the load address; ratings are the six of QEMU's SGI manual pages as in [spec a](spec-io6prom-a.md). Nothing was read from a real machine or from IRIX source, and the names are ours. Every statement is rated *inferred*: it is read from the instruction sequences. The harness (`tools/promdiff/scenarios_io6.py`, groups r and s, and the groups b and h scenarios that already ran the routines as SGI's bytes) runs SGI's routine and ours on the same inputs and compares requests, RAM stores, callee calls and results.

## What is in the package

Functions that earlier packages kept as SGI's instruction sequences (`pk_c` to `pk_p`) and that this package writes in Rust (`pk_r`, and `pk_s` for the small callers), each removed from its old module. A function whose Rust does not fit SGI's range is marked `.text.ovf` and entered by a jump ([the README](../../../ip27/baseio/README.md#layout)). Routines that are tails of other functions, that keep SGI's calling convention (saving registers for a later restore), or that use floating point stay in assembly.

## The functions

| Address | Behaviour | Grade |
|---|---|---|
| 0x2a870 | word at +28 of a record, sign-extended | inferred |
| 0x7ec30 | returns at once | inferred |
| 0x6160c | the byte at a 32-bit index into a table, 0 for no table | inferred |
| 0x47f54, 0x7140c | first place a byte occurs in a string; 0x47f54 counts the end mark as part of the string (a 0 byte finds it), 0x7140c does not | inferred |
| 0x6e180, 0x6e450 | clear three and four fields of two blocks of the monitor's globals, in SGI's store order | inferred |
| 0x72e50 | sets bit (byte at +24) + 10 of a 32-bit mask (shift taken modulo 32) and stores the word where the second argument points | inferred |
| 0x7961c | clears the first two bytes of a table and the words of its 256 slots of 24 bytes (offsets +8, +16, +24 of each, the last slot's third word included) | inferred |
| 0x7e730 | the doubleword at node register `0x9200000001000020` | inferred |
| 0x7d940 | swaps CP0 Status: reads it, writes the argument | inferred |
| 0x7dfd0, 0x7dff0, 0x7e014 | the secondary, instruction and data cache sizes in bytes, from Config fields (bits 18 to 16 plus 19, bits 31 to 29 plus 12, bits 28 to 26 plus 12 as shift counts) | inferred |
| 0x7d9e0, 0x7e900, 0x7e90c, 0x7e918, 0x7e924, 0x7e930 | one CP0 move each: Count, EPC, BadVAddr, Cause, LLAddr read, LLAddr write | inferred |
| 0x3ebd4 | from the word at +104 of a record shifted left 16, stores four words at +128, +124, +120 and +116 (adding 0x20000, 0x10100, 0x10000 and 0x100) | inferred |
| 0x73960 | compares two strings and returns the difference of the first bytes that differ, 0 when equal | inferred |
| 0xb494 | index into a table of flag bytes in the globals: when bit 0 of the entry's flag is set, a second byte of the entry, else the index itself | inferred |
| 0xeadc | the list entry (list head at word 0x1018 of the boot-time pointer table, next link at +24) whose key at +48 equals the argument, or 0 | inferred |
| 0x46cf8 | entry i of a 20-entry table of doublewords in the globals, 0 for i from 20 | inferred |
| 0x7eb6c | the real-time counter shifted left 3 (bits lost) and divided by 10 | inferred |
| 0x47d80 | 0 for 0, 31 for a number that is not positive, else 31 minus the left shifts (of its low 32 bits) that make the value not positive | inferred |
| 0x513a0 | two reads through a node's register block (the address built from the node number in bits 63 to 32, a doubleword at +0x2048, a word at +16 of the address that gives) then a doubleword at that word's offset, tagged with the node number; what the node's block holds is not known | inferred |
| 0x6f6cc | 1 when the record the globals point to exists and its byte at +112 is 3 | inferred |
| 0xd04 | the position (1 to 32) of the lowest set bit of a mask, 0 for none; the scan tests against a sign-extended 1 << (n mod 32), so bits above 31 are found at position 32 | inferred |
| 0x69938 | compares at most n bytes (n as 32 bits, none for 0 or less) of two strings: the difference of the first bytes that differ, 0 at a common end mark | inferred |
| 0x2edb0 | 1 when a table of 24-byte entries in the globals holds the key at +16; an entry is followed while the next entry's first word is non-zero | inferred |
| 0x620a0 | stores at +16 of the argument a mask with bit (halfword at +40 of each of the globals' 32-byte entries) set for as many entries as a count word says | inferred |
| 0x7e18c | cache index operations (code 3) over a range from `0xa800000000000000` to half a word of the globals (in 128-byte steps, two per step, the second at an odd address); at least one step | inferred |
| 0x7b520 | follows a chain of records for the first whose byte at +5 equals the key; the link word at +0 becomes the next address by taking its 40 low bits plus the current address's bits 32 to 39 and adding the tag `0x9600000000000000` | inferred |
| 0x1c830 | finds the next free slot (1 to 7, wrapping 7 to 1) after the one a word names, in a table of 8 slots per entry (a slot is free when its doubleword is 0); stores it and returns the slot or-ed with entry << 3, or 0 when the search returns to the start | inferred |
| 0x1f6ec | reverses the bytes of n / 4 words (n as 32 bits) of a buffer in place | inferred |
| 0x6f17c | copies one global doubleword to another and sets a third to a fixed address while it is 0 | inferred |
| 0x738e8 | clears a word of one block of globals and the doublewords at +8 and +16 of each of 32 slots of 16 bytes of another | inferred |
| 0x763dc | like 0x513a0, finds a record through a node's register block, reads a size in it, rounds it up to 8 and copies a word 8 bytes up at the next record; returns that address | inferred |
| 0x49fb8 | the address of the first of five 16-byte slots in the globals with a positive first word and the halfword tag given at +4, else 0 | inferred |
| 0x749b4 | the byte at a 32-bit index of the table that a global points to, 0 when it is null | inferred |
| 0x22e50, 0x2a130, 0x35fdc, 0x6c144, 0x6eff4, 0x13670, 0xeebc, 0xea7c | each hands its four arguments to one function (0x1148, 0x70450, 0x6c784 twice, 0x6d650, 0xec4c, 0x55500, 0x771ac) and gives its answer back | inferred |
| 0x3f2d8, 0x792bc, 0xfb8, 0xb928, 0x2dcac, 0x7459c, 0x73944, 0x65444 | the same with one argument changed: 0x3f2d8 passes 0 and 240 as the second and third (to 0x3ec0c), 0x792bc moves the second to the third and puts 0 in its place (0x78224), 0xfb8 cuts the second to a signed halfword (0xf34), 0xb928 and 0x73944 pass 0 as the third (0xb144, 0x488c4), 0x2dcac and 0x7459c pass 1 (0x2dbcc, 0x488c4), 0x65444 passes 256 and 0 as the second and third (0x38568) | inferred |
| 0x448e0 | 0x4f814 with the signed halfword at +34 of the first argument in its place | inferred |
| 0x1c4e8, 0x7be04 | the low byte of 0x749b4's answer for the index 13760 and 14072 | inferred |
| 0x75b0c | 0x75780's answer plus 0x20000, or 0 when it answers 0 | inferred |
| 0x30210 | clears the fields at +88 to +111 of a record, sets the word at +104 to 2, then calls 0x1f7ec | inferred |
| 0x4ecc0 | stores the second and third arguments as the record's first two doublewords and zeroes the words at +16 and +20, then calls 0x4dc5c | inferred |
| 0x680bc | 0x70e54 on 0x7749c's answer, its low byte sign-extended | inferred |
| 0x62c80 | when 0x73654 answers a negative number, that number, else 0x76500 with it (32 bits), 32 and the first argument | inferred |
| 0x697c8 | 1 when 0x6968c answers non-zero for the first, third, fourth and fifth arguments | inferred |
| 0x52208 | calls 0x7569c with 1214, 16 and the argument, and gives the argument back | inferred |
| 0x48c1c | calls 0x73cb8 with 4, 0 and 0 and gives 0 | inferred |
| 0x634d8, 0x763ac | 0x63494 and 0x73204 with what 0x7749c gives for the argument, and the argument | inferred |
| 0x2c9cc, 0x4dc5c | calls the function the record's first word holds with the second word and three constants (6, 13, 100 and 520, 65, 500) | inferred |
| 0x555fc | 0x16c50 with the low byte of the doubleword at `0x9200000001220048`; SGI's code leaves the constant `0x1220048` in the second argument register on the way, which the callee is not read to use, so the scenario logs one argument | inferred |

Not rebuilt in this package: 0x7e960 (saves the callee-saved registers into a buffer, a `setjmp`), 0x7ea3c and 0x7e9d4 (floating-point register moves), 0x760 (a loop of TLB writes), the dispatchers that jump through a table into the middle of other functions (0x29ef0, 0x29fd0, 0x2a7f8, 0x72e08, 0x42844, 0x29ddc, 0x2a878, 0x69d64, 0x6b4fc) and the tails that the function map splits off bigger functions (0x20f5c, 0x2a028, 0x48180, 0x69e58, 0x72e6c, 0x7f518).

Unverified: the meaning of the values the routines handle (the globals' fields keep their neutral names); that the Config fields are the cache sizes of the R10000 as the manual gives them is a reading of the shifts.
