# IP27 CPU PROM 6.156, work package cpu-new-02: component walkers, percent lines and slot helpers (flash 0x08868-0x0c278)

Written from the shipped 6.156 payload (sha256 of the payload `c2c69bf3...`) by reading the disassembly of each routine. No stock capture runs any of these routines, so every grade is inferred from the instructions alone. Argument names are ours. `K` below is the PROM's string pool, the mapped address `0xc00000001fc6dfe8`; texts are read from the user's image at run time and are not copied here.

Component tables: a node record has a count byte at +23 and, from +36, that many 32-bit offsets. Each offset plus the node's own nasid bits (bits 32-39 of the node address, kept in place) and cut to its low 40 bits under the tag `0x96` addresses a component, whose type byte is at +0, flag byte at +24 and sub-record offset at +48, resolved the same way. A walk re-reads the count after an entry that ran a handler.

| Address | Behaviour | Grade |
|---|---|---|
| 0x0857c | `(node)`: the router error report. 0x54924 names the board (byte +10); a heading through 0x8c5c (level 2, module halfword +14, the name; its fourth printed value is a register SGI never sets, and the rebuild passes 0); a second heading line (level 3). Then for each type 9 component, for the six doublewords at +16 to +56 of its sub-record, numbered from 1: when nonzero, a status line (level 4) and one line (level 5 or 37) for each set field: bits 33 and 32 (flags), bits 28-31, 24-27, 16-23, 8-15 and 0-7 (counts, the last three at level 37). | inferred |
| 0x09680 | `(a0, node, ctx)`: for each type 1 component calls 0x9418 on its sub-record when bit 2 of the word at `ctx+12` is set; for each type 2 component calls 0x9310(a0, sub-record, ctx) and then 0x91a8 on the sub-record when that bit is set. | inferred |
| 0x0a588 | `(ctx, x, a2)`: asks 0x1be24 for 28 bytes at `(word(ctx+104) + x) << 16`, passing `a2` through. On a negative result prints the promlog header error (`x`, the text from 0x1c09c) and returns -1; else 0. | inferred |
| 0x09310 | `(nasid, blk, ctx)`: the Hub's register window of node `nasid` (-1 is the local node's window); calls 0x53d30, 0x53c2c, 0x53b14 and 0x53a70 with it and `blk+8`, `+88`, `+168`, `+360` (all +392 when bit 0 of `ctx+12` is set). Then 0x9124(nasid, 17); a result below 3 is returned. Otherwise returns 0x5399c(window, node address of `word(blk+788)` plus the nasid). | inferred |
| 0x0947c | `(a0, node, a2)`: for each component of type 4 calls 0x8ff0(a0, sub-record, a2). | inferred |
| 0x09578 | `(a0, node, a2)`: for each component of type 5 calls 0x15be8(a0, sub-record, flag byte without bit 4, a2). | inferred |
| 0x08868 | `(node, x)`: 0x54924 names the board (byte +10) into a stack buffer; one line through 0x8c5c (level 2, signed halfword +14, the name); then 0x158dc(sub-record, x) for each type 5 component. | inferred |
| 0x08998 | `(node, x)`: the same line with another label; then for each type 1 component whose sub-record has a nonzero word at +32 calls 0x817c(sub-record, flag byte, x), and for each type 2 component 0x80e4(sub-record, x, signed halfword +32). | inferred |
| 0x0ae1c | `(ctx, i, a2, a3)`: a percent line for entry `i` (code at ctx+8+8i, count at +12, percentage byte at ctx+48). Code 271: with the machine word at `0x9000000010000090` zero, a bank label line, a line naming the letter `X` (count below 4) or `Y` and the count three times, and a premium-mode line; with it nonzero, a bank-pair line (count below 4) or a plain line. Code -1 names the word at the entry's start; any other code prints the undefined text. Names come from 0xb53c. | inferred |
| 0x0b034 | `(ctx, i, a2, a3)`: the same for codes 291 (name, count, percentage), 292 (name), 288 (name), -1 (the bridge line) and a text for any other. | inferred |
| 0x0b19c | `(ctx, i, a2, a3)`: a percent line for entry `i` by its code: 266, 268 and 269 a hub name; 267 hands on to 0xae1c for entry `i+2` when the next entry's code is 270 and prints a hub name when it is -1; -1 a bare name; 293, 295 and 296 a blank line then a fixed fault text; anything else the undefined text. | inferred |
| 0x0b460 | `(ctx, i, a2, a3)`: the CPU line, letter `a` when the word at +4 is zero, else `b`; then the percentage with a name from 0xb53c, or without one for -1. | inferred |
| 0x0bf60 | `(key)`: for each of the five 168-byte slots at `0xc00000001fcddd d0 + 0xb3a0` asks 0xbf00(slot, key); on the first answer 2 copies 168 bytes from `key` into that slot as 21 doublewords and returns 1. Returns 0 when none matches. | inferred |
| 0x0c01c | `(key)`: 0 when 0xbf60 returned nonzero; else the slot whose byte at +48 is largest, the first of equals. | inferred |
| 0x0c278 | `(p)`: returns 1 when 0xc13c rejects (returns zero for) the 24-byte record indexed by `p[0]`; otherwise returns 1 only when 0xc0ac of the 12-byte record indexed by `p[1]` is 1. | inferred |
| 0x0ab68 | `(ctx, flag)`: `flag` zero asks 0x12c94(ctx) twice and returns the first negative or the second result. Otherwise reads the two promlog headers with 0xa630, takes the sequence number of the valid one (the larger when both are valid, 0 when neither), rewrites 28 bytes of 0xff with the magic `PLOG`, a 1 and the sequence plus one, has 0x1be78 flash the sectors `(1 << (w+2)) - (1 << w)` of size `1 << w` (`w` is the word at ctx+104), clears ctx+112, calls 0xa6a4, copies ctx+116 to ctx+132 and reads the header back through 0xa588. Failures return the callee's negative result, or -1 after printing the flash error. | inferred |

## Notes

The rebuilt 0xa630 (package d) is visible to the compiler and always returns 0, so a call to it in this package goes through a function pointer the compiler cannot see through, which keeps the failure checks.

Not yet rebuilt: 0x08c5c (the logger every walker prints through), 0x0992c, 0x0b598 and 0x0bc28 remain SGI's bytes; the scenarios call them as stubs.

0x0857c, 0x08868, 0x08998, 0x09578 and 0x0ab68 are overflow functions (the Rust is larger than SGI's bytes).
