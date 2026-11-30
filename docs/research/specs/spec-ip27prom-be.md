# IP27 CPU PROM 6.156, work package be: 27 functions no slice runs (flash 0x2321c to 0x28820)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`, payload `c2c69bf3...`) by reading the disassembly of each routine. None of the 27 runs in any stock capture, so every grade is inferred from the instructions alone; the callers were not traced. Names are ours and say what the instructions do, not what SGI called them. `gp` is the PROM's global pointer (`0xc00000001fce5028` once set); a slot is the doubleword at `gp` plus a signed offset, and every slot used here holds an address inside the flash image or a Hub register base.

| Address | Behaviour | Grade |
|---|---|---|
| 0x2321c | `(q, out)`: the byte at `q`+1 is an index. Reads the 24-byte entry at `q`+8+24*index (word at +0, doublewords at +8 and +16), stores index+1 back to `q`+1 (twice), and copies the word and the two doublewords to `out` at +0, +8 and +16. `v0` is left holding the entry's first doubleword. The pair 0x23258 and 0x234f8 read and clear bytes `q`+0 and `q`+1, so this is the read side of a ring | inferred |
| 0x23258 | `(q)`: 1 when the bytes at `q` and `q`+1 are equal, else 0 | inferred |
| 0x234f8 | `(q)`: clears the bytes at `q` and `q`+1 | inferred |
| 0x23884 | `(w, n, v)`: `w` with nibble `n` (the index taken modulo 16) cleared and `v` shifted into its place; `v` is not masked, so bits above the nibble are or-ed in | inferred |
| 0x238a4 | `(w, n)`: nibble `n` (modulo 16) of `w` | inferred |
| 0x238b4 | `(w, n)`: 0 when `n` is 0, else the low `n` nibbles of `w`; the mask shift is taken modulo 64, so `n` of 17 and over wraps | inferred |
| 0x238dc | `(w)`: 0 when nibble 0 of `w` is 0, else the index of the first zero nibble from nibble 1 up. When all sixteen nibbles are non-zero the shift wraps at 64 and the loop never ends (read from the instructions: after nibble 15 it tests nibble 0 again, which is non-zero; no run has shown it) | inferred |
| 0x24008 | `(i)`: for the 32-bit value `i`+10 from 0 to 10 (`i` from -10 to 0) jumps to the routine the table at slot -32576 holds at that index, with `v0` already the address slot -32592 plus 27592; the table names 0x24038 (the return at the end of this routine, so index 6 gives the first object) and the ten getters below, so the answer is an object address. Any other `i` gives slot -32592 plus 27768 | inferred |
| 0x24040 | gives slot -32624 plus 32336 | inferred |
| 0x2404c | gives slot -32592 plus 27520 | inferred |
| 0x24058 | gives slot -32592 plus 27536 | inferred |
| 0x24064 | gives slot -32592 plus 27560 | inferred |
| 0x24070 | gives slot -32592 plus 27616 | inferred |
| 0x2407c | gives slot -32592 plus 27640 | inferred |
| 0x24088 | gives slot -32592 plus 27672 | inferred |
| 0x24094 | gives slot -32592 plus 27696 | inferred |
| 0x240a0 | gives slot -32592 plus 27712 | inferred |
| 0x240ac | gives slot -32592 plus 27744 | inferred |
| 0x25d0c | `(rec, a, b)`: 0x3d2a8 on `rec`; then 0x3d138 on `rec` with 1797, `a` and count 1; then with 1798, `b` and count 1. The first negative answer ends it and is returned; otherwise 0 | inferred |
| 0x25d84 | `()`: 0x580e8 with 0; then reads 0x3f80 twice (a doubleword each) and gives 0x47174 of a value whose bit 0 is bit 49 of the first reading and bit 1 is bit 48 of the second | inferred |
| 0x26268 | `()`: with 0x37e30 answering 0 prints the text at slot -32552 plus 12240 (`ELSC not responding.`) and gives the print's result; otherwise prints the text at +12216 (`Switching to ELSC UART`), calls 0x58b30 on slot -32536 plus 240, and gives 0x32740 of 10 | inferred |
| 0x262bc | `()`: as 0x26268 for 0x5aa30: with 0 prints the text at slot -32552 plus 12184 (`Junk UART driver not present.`); otherwise prints the text at +12160 (`Switching to Junk UART`), calls 0x58b30 on slot -32536 plus 96 and gives 0x32740 of 10 | inferred |
| 0x26d94 | `(s)`: when 0x41e5c finds the text at slot -32544 plus 31752 (`module/`) at `s` itself, skips it by 0x54e20 of that text. Then reads decimal digits to the end of the string, accumulating in 32 bits as `acc * 10 + digit`, and gives the low 16 bits. The first byte below `0` or above `9` gives -1 (all 64 bits) at once. The empty string gives 0 | inferred |
| 0x2702c | `(x)`: 0 when bits 7:4 of `x` are 5, else bit 0 of `x`-1 | inferred |
| 0x280f8 | `()`: 0x2b948 on the local node (0x5ac1c) with 0, then prints the text at slot -32552 plus 12056 (`Cleared memory errors.`), and gives the print's result | inferred |
| 0x2812c | `(addr, flag)`: node = bits 39:32 of `addr`. Saves the doubleword at +24 of slot -30808's block for that node (A) and the one at +1168 of slot -30856's block (B), writes A with bit 28 cleared (`flag` 0) or set, bit 29 set, and B with bits 5:0 cleared. Calls 0x4d28c with `flag` on 4 KiB at `addr` and at `addr`+64 MiB, then 0x47364 to clear both, writes 0x55 at `addr` and 0xaa at `addr`+64 MiB and gives 1 when the doubleword at `addr` is no longer 0x55 (the two addresses alias). Calls 0x2b948 on the node and puts A and B back | inferred |
| 0x28820 | `(ctx)`: `ctx` is a saved register block (register n at +8n, Cause at +264, EPC at +272). Under the fault catcher (0x5aee4, 0x5af4c) reads the instruction at EPC, or EPC+4 when Cause bit 31 is set. A fault gives 0. An opcode (bits 31:26) below 26 gives 0; any other gives register `rs` (bits 25:21) of the block plus the sign-extended low 16 bits, the address a load or store would use | inferred |

Which are Rust and which are SGI's instructions: 0x238b4, 0x238dc, 0x25d84, 0x26268, 0x262bc, 0x2702c, 0x280f8, 0x2812c and 0x28820 are Rust at SGI's frame (16, 16, 16, 16, 80 and 144 bytes where there is one; checked against the objdump of the build). Their Rust is no longer than SGI's, so none is an overflow function. The rest are SGI's instructions in assembly at SGI's addresses because Rust comes out longer than the range (0x2321c 64 against 60 bytes, 0x23258 28 against 20, 0x23884 40 against 32, 0x238a4 20 against 16, 0x25d0c 124 against 120, 0x26d94 180 against 160) or because they cannot be Rust: 0x24008 tail-jumps with `v0` set in the delay slot, and the ten getters are 12 bytes where Rust leaves the delay slot empty and comes out 16. The overlay's output equals the payload over all 18 assembly routines (a byte compare of each range).

The harness (`scenarios_be.py`; 212 scenarios) compares both builds on all 27 with every callee stubbed, except that 0x24008 runs the table's getters for real. The 0x2812c scenarios read the 0x55 back from RAM (the aliased result 0) and, at a device address, a seeded word (result 1). 0x238dc is not run on a word of sixteen non-zero nibbles, which never ends in either build; its scenarios draw words with a zero nibble and carry a 2,000-instruction budget, so a regression ends the run as an error instead of hanging it. Slice 6 does not run any of them, so no comparer capture was made.
