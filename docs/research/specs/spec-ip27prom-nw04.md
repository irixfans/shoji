# IP27 CPU PROM 6.156, work package cpu-new-04: the RAM pattern test, the error-state walkers and the prom-log commands (flash 0x10a34-0x13e58)

Written from the shipped 6.156 payload (sha256 `c2c69bf3...`) by reading the disassembly of each routine. No stock capture runs any of these, so every grade is inferred from the instructions alone. Argument names are ours. `node` values are 16-bit signed node numbers; `-1` means the current node (0x5ac1c). The PROM's own data (print mode word, hook word, tables) is read through the mapped window at `0xc00000001fc00000`.

Four of the listed ranges hold more than one routine, each with its own frame and return, and are split in `functions.txt`: 0x11f04 (0x11f04, 0x12100), 0x135a0 (0x135a0, 0x136e4, 0x139b0), 0x13b7c (0x13b7c, 0x13c08) and 0x13d64 (0x13d64, 0x13dbc).

| Address | Behaviour | Grade |
|---|---|---|
| 0x10a34 | `(lo, hi, p1, p2, mask, rep, max)`: under the fault catcher (0x5aee4) writes `p1` then `p2` to each doubleword of `lo..hi` in 64 KiB steps and reads each back. A difference under `mask` writes the report at `rep` (address +0, mask +8, expected +16, read +24, re-read +32), writes 0x11111111 to the register at `0x9200000001000020`, calls 0x2b948 and 0x2b050 and counts; the count reaching `max` (0xfea4) or a non-zero 0x4d61c ends it with -1. A fault does the same report from the catcher's saved address and gives -1. Gives 0 when the range reads back | inferred |
| 0x112c4, 0x114fc | `(node, tail, ctx)` and `(ctx)`: walk the nodes of the current node's error table (word at node window +0x2010 + 208; magic "XFER", up to 64 halfwords from +128, ended by -1) through 0x11cd8, or 0x11f04 for the second. Without a usable table: the current node, then, when the discovery table reads "PCFG", every entry of the first entry's kind that is another node (0x112c4 also skips entries with the top flag bit) | inferred |
| 0x116c0, 0x11b84, 0x117e8 | 0x116c0 sets the print mode word to 1 and calls 0xbc28, and again with mode 2 when it answered 1. 0x117e8 formats its arguments (0xadcc) and, by mode, prints through 0x54ecc ("%s", or "++\t%s" unless the text starts with `+`) or through the hook word; 0x11b84 prints two blank lines and the analysis banner in each mode | inferred |
| 0x11760 | clears byte 48 of five 168-byte records and calls 0x1173c on each | inferred |
| 0x11c50, 0x11c94 | 0x112c4 and 0x114fc on a printer record on the stack: 0x57844, word 0 and word 1 (0x11c50) or 5 (0x11c94) | inferred |
| 0x11cd8, 0x11f04 | `(node, ctx)`: walk the chain of component records that the 32-bit word at +20 of the node's memory header links to (the header word is not checked here). A record without bit 0 of byte 4 gets the printer's warning; one with bit 2 of byte 9 is skipped; byte 5's high nibble 0x10, 0x20, 0x30 and 0x40 call 0x8998, 0x8868, 0x857c, 0x845c (0x11cd8) or 0x9680, 0x9578, nothing, 0x947c (0x11f04). 0x11cd8 also prints a heading (0x8c5c) and ends with 0x8b28 | inferred |
| 0x11910 | `(node, req)`: header word 0xbeedbabe and 0xf688 must agree, else a warning or 0. Then 0xf3b4 and a walk of the chain 0x45884 returns with 0xf284 (a visit that answers other than 1 ends with that). With `req` zero it first clears the bytes a 31-pointer table lists and raises the byte at the current-pointer word to 90 when the node's limit halfword is zero (stored twice in that case); with `req` set it fills the request record. Gives 1 | inferred |
| 0x12100 | `(args)`: the forced error dump. Option 1 (0x32cbc) dumps the current node between two printed lines and ends in 0x385b4; option 2 walks every node (0x11c94, 0x11c50) and ends in 0x381f0; both first pass the mode bits to 0x55738 and 0x54f1c and print a cache-mode line when the argument block's flag word is zero. Another option prints a usage line | inferred |
| 0x129a4, 0x12bc4, 0x135a0 | list, remove and set a PROM variable on a node's log (0x1bc5c); the refusal for the running node when the argument block's flag word is zero | inferred |
| 0x12c94, 0x13010, 0x13434 | compact the log, delete the current entry, and the write that compacts when 0x12ec8 answers -8 | inferred |
| 0x136e4, 0x139b0 | clear every node's log, or one node's, after a `y` answer with a ten second wait | inferred |
| 0x13b7c, 0x13c08, 0x13d64, 0x13dbc | status register bit commands (bit 18 set with 0x5464, bit 14 clear, verbose bit 16) | inferred |

## Notes

Every routine is Rust and the harness runs each with every callee stubbed. 0x139b0 gives 0x57844 a second argument SGI's code leaves stale; its text ("Done") has no conversion, so the rebuild passes none.

The rebuilt log routines of the flash layer (0xa630, 0x12820, 0x12b14, 0x1642c, 0x1bc5c, 0x2ac3c) export their own symbols, so this package calls them at SGI's address, as the earlier flash package does.
