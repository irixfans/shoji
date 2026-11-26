# IP27 CPU PROM 6.156, work package v: the board record list, the memory ranges' set-up and the promlog's variable wrappers

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200` with one
processor, from reset to the DONE after `Discovering local IO` (9,500,473 records). Grades: **established** = read in the instructions and seen
in the trace; **observed** = the function ran in the trace and its effect is in the requests, but not every input was seen; **inferred** = read
in the instructions only; **unknown**. Trace results are model behaviour, not hardware. Addresses are flash offsets; the code runs through the
mapped window. The strings and globals the routines name are slots of the global-pointer table.

## The board record list

A board record's first word is the offset of the next record in the same list (0 ends it); each is in the window of the node whose bits 39:32 its address holds.

| Address | Behaviour | Grade |
|---|---|---|
| 0x45884 | `(head, kind)`: the first record of the list from `head` (0: none) whose byte at +5 is `kind`, following the chain through each record's own node window; 0 when there is none | established |
| 0x458ec | `(nasid, rec)`: appends `rec` (its low 32 bits) to the node's list: the head is the word at +20 of the node's root (the root offset is the doubleword at +72 of the node's page at +0x2000); an empty list takes it there, otherwise it goes after the last record. A record of kind 2 (byte +4) names its own node in the halfword at +150. Gives `rec` | established |

## Memory ranges

| Address | Behaviour | Grade |
|---|---|---|
| 0x51244 | `(nasid)`: 0x475d0 gives the node's memory size and shift; the size goes to the first PROM global when the word that global's enable pointer names is non-zero, the size plus 4 KB shifted left by the shift less one (nothing added for shift 0) to the second under its own enable word, and the shift to the third | established |
| 0x512d8 | `(nasid)`: fills 30 doublewords of the node's page at +0x2000 with the memory layout the PROM sets up (sizes 512, 1024, 9216, 16384, 12288, 64, 28672 and so on and the global at slot -29992 in six of them) | established |
| 0x513b0 | `(flag)`: clears three of the PROM's own ranges in the node's RAM through 0x47668: the first from the node's uncached window, the second from the text's page-aligned end, the third from a global pair; the node's I/O flag (bit 28 of the doubleword at +24 of the node's table) and `flag` are its last arguments. -1 when one fails, else 0 | observed |
| 0x54f1c | `(flag)`: as 0x513b0 for two ranges (the text from its load address and the data), each widened to whole 4 KB pages, then prints the done line. -1 when one fails | inferred |

## The promlog's variable wrappers

| Address | Behaviour | Grade |
|---|---|---|
| 0x55030 | `(nasid, name, flags)`: removes the variable `name`: opens the log of the node (0x1bc5c with `flags | 2`), finds the name (0x1642c, 0x16320) and deletes the entry (0x13010). An error is the result and, with bit 2 of `flags`, printed with the name | inferred |
| 0x55104 | `(nasid, name, value, flags)`: sets a variable under the PROM's lock (0x546b0 with 12 and 2,000,000 microseconds, released by 0x556d8): opens the log, then the three names it keeps apart (0x4791c against three strings) go through 0x13434 and every other through 0x132e8. The error is the result and, with bit 2 of `flags`, printed with the name, value and error text | inferred |

## Splits in functions.txt

`0x513b0` was listed 412 bytes long and `0x5154c` 4,944: the first function ends at 0x514c4 (276 bytes) and the second starts there and runs to 0x5289c (5,080 bytes), so 0x5154c is the middle of the I/O discovery routine, not a function. Rebuilding the first with the old size cleared the first 136 bytes of the second, which showed as the first divergence of the slice 3 run (the lost bytes made the discovery code run garbage). `functions.txt` now has `0x513b0 0x114` and `0x514c4 0x13d8`.
