# IP27 CPU PROM 6.156, work package bc: functions no slice runs (flash 0x18a8c to 0x1c3f8)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`, payload `c2c69bf3...`) by reading the disassembly of each routine. None of the 27 runs in any stock capture, so every grade is inferred from the instructions alone. Callers are other SGI routines the reading did not follow, so the arguments below are what the registers are used as, not SGI's names. Names are ours. gp slots are the doublewords at `gp + offset` in SGI's data (`gp` is 0xc00000001fce5028 once the PROM has set it); they hold flash addresses, so a slot plus a constant is an address in SGI's image.

| Address | Behaviour | Grade |
|---|---|---|
| 0x18a8c | Returns `gp[-32744] + 0x67f0`. | inferred |
| 0x18a98 | As 0x18a8c, plus 0x6810. | inferred |
| 0x18aa4 | As 0x18a8c, plus 0x6830. | inferred |
| 0x18ab0 | As 0x18a8c, plus 0x6858. | inferred |
| 0x18abc | As 0x18a8c, plus 0x6878. | inferred |
| 0x18e78 | `(base, n)`: 1 when bit 5 of the word at `base + (n & 7) * 64 + 316` is set, else 0. | inferred |
| 0x18eb4 | `(node, key)`: the node's hub window is at `gp[-30888] + (node << 32)`. For each of eight slots, the doubleword at +776 + 8 * slot: when bit 56 is set and bits 31:24 equal `key`, writes zero to the slot, writes `slot | 0x10` at +904 and waits until bit 4 of +904 reads clear. | inferred |
| 0x18f44 | `(rec)`: 0 unless byte 5 of `rec` is `'1'`. Takes the table 0x50320 gives for `rec` (kind 9), 0 when there is none. For links 1, 2, 3 and 6 (entries 8 bytes apart, link 1 first): skips an entry whose halfword at +80 is -1; otherwise the node address is `0x9600000000000000 | ((sign-extended word at +84) + (halfword << 32)) & 0xffffffffff`, and the link counts when byte 5 there is 17. Gives 1 for the first that counts, else 0. | inferred |
| 0x18ff4 | `(rec, out, mask)`: the same table and entries as 0x18f44, for each of links 1 to 6 whose bit is set in `mask`; stores the address of each link that counts at `out` in turn and returns how many; -1 when there is no table. | inferred |
| 0x1957c | `(rec, buf)`: returns 0x3d2a8's answer for `rec` when it is negative. Otherwise stores a zero byte at `buf + 4`, then returns what 0x3d138 gives for (`rec`, 0x701, `buf`, 4): four characters at 0x701 read into `buf`. | inferred |
| 0x1a35c | `(ctx)`: one step of a line reader on a record with two 128-byte rings (indexes at +132 and +404, the second ring's bytes from +276, the first's from +4). Formats into +440 with a string from SGI's data, asks 0x541c0 (`ctx`, 1) and gives its answer when negative. Compares the four bytes at +536 with a string in SGI's data through 0x3726c. On a match it copies the string at +542 into the first ring, one byte at a time with the index wrapped to 7 bits, and gives 0. Otherwise it calls the function at +416 with (the doubleword at +424, +536) when set and gives 0; when not set it copies the string at +536 into the second ring, or gives -120 when 0x54e20's length does not fit between the two indexes. | inferred |
| 0x1a554 | 1 when 0x54794 (no arguments) returns a value of 0 or more, else 0. | inferred |
| 0x1a59c | Returns 0x19e08's answer for 0x4010's result. | inferred |
| 0x1a7f4 | `(n)`: the doubleword at `gp[-32704] + 0x60000 + (n & 7) * 8 + 0x2750`, or at +0x2770 when bit 12 of `n` is set. | inferred |
| 0x1a828 | `(buf, v)`: with `m = v >> 2` (arithmetic, 32 bits), stores 'E' at `buf + 9`, `'0' + (v & 3)` at +10, then for bits 8 down to 0 of `m` the byte at `gp[-32696] + 11088 + bit` (or `'-'` when the bit is clear) at `buf + bit`, and a zero at +11. | inferred |
| 0x1b444 | `(w, brief)`: prints the bit fields of `w` through printf (0x57844, each with a format string from SGI's data): bits 2:0, 4:3, 5, 6 and 8:7, bits 12:9 with a name from a table in SGI's data, bit 13 with 16 or 32 chosen by it, bits 14 and 15, bits 18:16 with the power of two one below, bits 21:19 with a table name, and bit 23. When `brief` is zero it also prints bits 28:25 with bit 22 as bit 4, bit 30 and bit 31. | inferred |
| 0x1bb4c | `(list)`: a list of a count (word at +0) and 112-byte records from +8, each with a key doubleword at its start. Calls 0x5ad4c for a reference value, finds the record with the largest key among the first count records, calls 0x5ad88 with the difference when the reference is below it, copies that record's 104 bytes (from +16) to a stack buffer through 0x549dc, moves the records after it down one place, decrements the count and calls 0x5aea4 (buffer, 1). | inferred |
| 0x1c09c | `(n)`: for `n` + 7 below 8 (unsigned) jumps to the entry of a table of eight addresses at `gp[-32728] + 144` (0x1c120, 0x1c114, 0x1c108, 0x1c0fc, 0x1c0f0, 0x1c0d0, 0x1c0e4, 0x1c0d8) with `v0` set to `gp[-32688] + 0x31d8`. Otherwise returns `gp[-32744] + 0x6c78`. | inferred |
| 0x1c0d8 | Returns `gp[-32720] + 0x7e50`. | inferred |
| 0x1c0e4 | Returns `gp[-32688] + 0x31c0`. | inferred |
| 0x1c0f0 | As 0x1c0e4, plus 0x31f8. | inferred |
| 0x1c0fc | As 0x1c0e4, plus 0x3218. | inferred |
| 0x1c108 | As 0x1c0e4, plus 0x3230. | inferred |
| 0x1c114 | As 0x1c0e4, plus 0x3250. | inferred |
| 0x1c120 | As 0x1c0e4, plus 0x3270. | inferred |
| 0x1c294 | `(s)`: 32-bit arithmetic: `0x55590(s) * 1000000`, plus, for the text after the first '.' (0x5566c(s, 46)) when it is not empty, each digit times a scale that starts at 100000 and falls by a tenth per digit. Returns the sum sign-extended. | inferred |
| 0x1c3f8 | `(p)`: stores a zero word at `p`. | inferred |

## How they are built

0x18e78 is Rust. The other 26 are SGI's instruction sequences in assembly (`ip27/prom/src/pk_bc.rs`), laid at SGI's addresses: the overlay's output equals the payload over all 26 (a byte compare of each function's range). Rust was tried for each of the larger ones and measured against SGI's range; none fit, and overflow flash is nearly spent (see the PROM README):

| Function | Rust bytes | SGI bytes | Why |
|---|---|---|---|
| 0x18f44 | 200 | 176 | not examined |
| 0x18ff4 | 240 | 196 | not examined |
| 0x1957c | 80 | 76 | two callee-saved registers saved for values SGI spills |
| 0x1a7f4 | 56 | 52 | the 0x60000 offset is not folded into the load |
| 0x1a828 | 108 | 104 | the loop branches around its load |
| 0x1c294 | 176 | 152 | `/ 10` becomes a multiply by a reciprocal; SGI divides |

The gp-relative address returns are 12 bytes with the add in the return's delay slot, and Rust would not place it there. 0x1a35c, 0x1b444 and 0x1bb4c keep SGI's frames (32, 32 and 144 bytes) and the call sequences their callees see.

## Harness

`scenarios_bc.py`: 211 scenarios, each function's every instruction reached (`run.py --cover` reports 0 words missed for each). The gp slots are read from the payload, so no scenario sets them. The callees are stubbed at their argument counts (0x50320 returns a table in RAM or 0; 0x5566c is a C `strchr` over the scenario's string; the others draw small values). 0x18eb4 scripts the hub window by its slots (valid and not, key and other, busy reads before the flush clears). The 26 assembly functions end `identical` and the Rust 0x18e78 `pass`; its mutation check noticed 1 of 2 immediates, the same count as the other small Rust routines (`MUTATION_FUNCTIONS` gains 0x18e78).

Frames follow SGI's: 16 bytes for 0x18f44, 0x1a554 and 0x1a59c, 32 for 0x18ff4, 0x1957c, 0x1a35c, 0x1b444 and 0x1c294, 144 for 0x1bb4c, none for the rest. 0x18e78's 16-byte frame is not built in Rust: it calls nothing, so nothing reads it. No stock run reaches any of the 27, so no comparer capture was made.
