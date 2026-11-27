# IP30 PROM 4.17, work package e: Bridge and HEART set-up, UART routines, lookup and slot helpers, cache sweeps

Written from the shipped 4.17 image (sha256 `ee4722ca...`, see [work package a](spec-ip30prom-a.md)) and the first-slice stock trace on QEMU's `octane`.
Grades: established (the instructions were read), observed (the stock run did it on the model). Addresses are flash offsets. RAM addresses
`0xa800_0000_20f2_xxxx` are the PROM's own variables (the cached window over physical `0x20f2xxxx`); `0x9000_0000_...` addresses are the uncached
xkphys view of a physical address. Callee names (`fn_6b280`) are the function's flash offset: nothing is known of what they are for beyond what they do here.

These 35 functions are the second group the first slice runs that were still SGI's bytes. Each is a leaf or a short call chain, and in each the
instruction sequence is the behaviour: the stack stores a frame makes are part of the compared RAM stores, and a delay slot holds a store or a
move that Rust leaves empty. So 32 are SGI's own instructions in assembly (they assemble to SGI's bytes, with the call targets as symbols) and
only the three register-and-RAM leaves that fit are Rust (`0x33838`, `0x6c760`, `0x6abac`). Rust's version of `0x52c68` is two words over the function.

| Address | Behaviour | Grade |
|---|---|---|
| 0x31d70 | Zeroes CP0 registers 28, 29 and 26, then issues cache operation `0x1d` at 16 byte offsets of each 32 bytes over half of `fn_4ae14()` bytes from `0xa800_0000_2000_0000`. | established; observed |
| 0x31e00 | The same with cache operation `0x1f`, 16 offsets of each 128 bytes and half of `fn_4add0()` bytes. | established; observed |
| 0x33838 | Fills the block at physical `0x400` (through the `0xa800...` window): the word at `+0x404` and the doublewords at `+0x408` and `+0x430` zero, the doubleword at `+0x410` the sign-extended word at `0xa800_0000_20f2_518c`, and last the word `XFER` (`0x58464552`) at `+0x400` | established; observed |
| 0x34944 | 1 unless the first byte of the value `fn_6b41c(120, 1)` leaves is `1` or `y`. | established; observed |
| 0x4d298 | 0 when the words at `0xa800_0000_20f3_18f8` and `0xa800_0000_20f2_406c` are both zero, else `fn_8061c(1)`. | established; observed |
| 0x50d48 | Runs `fn_52c68(0x9000_0000_1f00_0000, 6, 41)` and sets bit 41 of the doubleword at `0xaff10000 + 8 * (word at 0xa800_0000_20f2_518c)`; a `fn_5c09c()` of 2 or more also runs `fn_52c68(..., 7, 57)`; then `fn_58100` and `fn_53f60(fn_53f50() \| 0x1000)`. | established; observed |
| 0x50dfc | Runs `fn_53f60(fn_53f50() & ~0x1000)` and `fn_52cac(0x9000_0000_1f00_0000, 6)`, clears bit 41 of the doubleword at `0xaff10000 + 8 * (word at 0xa800_0000_20f2_518c)` and runs `fn_58100`. | established; observed |
| 0x50e80 | Runs `fn_51288`, `fn_5b67c(0xaff00000, 0x9000_0000_1800_0000)` and `fn_50d48`, writes 3 to the word at physical `0x1f600034`, runs `fn_50ff0(1)` and `fn_62d3c`. | established; observed |
| 0x50ff0 | `(a0)`: writes the words at physical `0x1f600040` and `0x1f600044` as `0, 0` for `a0 == 0`, `1, 0` for 1 (the second word first) and `0, 1` otherwise, then runs `fn_58100`. | established; observed |
| 0x529e4 | Adds 1 to the word at `0xa800_0000_20f2_5228`, calling `fn_52a38` first when it is zero. | established; observed |
| 0x52c68 | `(base, n, v)`: clears bit `n` of the word at `base + 268`, replaces the low byte of the word at `base + 308 + 8n` with `v` (not masked), then sets bit `n` again. SGI's instructions: Rust's version is two words over the function. | established; observed |
| 0x52ea8 | `(p, q)`: sets bit 11 of the word at `p + 268` around `fn_71270(q, 4, &w)`; returns `w` if that returned 0, else 0; the word at `p + 268` is put back. | established; observed |
| 0x53a00 | Calls `fn_539d4` on each doubleword of the table at `0xa800_0000_20f2_5230`, as many as the word at `0xa800_0000_20f2_5270` says. | established; observed |
| 0x5c030 | If bit 16 of the doubleword at `0xaff10040` is set, reads the doubleword at physical `0x18000060`, zeroes the word at `0x18000044` and writes the doubleword back; then, when the doubleword at `0xaff10030` is nonzero, rewrites `0xaff10040` with its own value, copies it to `0xaff10028` and runs `fn_58100`. | established; observed |
| 0x5e4f8 | `(a0)`: 0 when `a0` is 0; `a0` when `fn_8eb20(a0)` equals one of the eight words from `0x9fcc73e8` (full-register compare); otherwise the address `0x9fc9a2b8`. | established; observed |
| 0x5e800 | `(c)`: waits for bit 5 of the status byte at +5 of the UART the pointer at `0x9fcc73d8` names, then stores `c` at +0; runs `fn_5dc04(0)` first when the word at `0xa800_0000_20f2_6898` is zero. | established; observed |
| 0x5e890 | `(n)`: waits for bit 6 of UART `n`'s status, sets the divisor from `fn_5e494` of the table entry's word at +8, 8 data bits and the FIFO, and records the entry's address plus 40 in two fields of the entry. | established; observed |
| 0x6167c | Takes `fn_88230()` and returns 1 if it lies in `0xa800_0000_0000_0000..0xa800_0100_0000_0000` or in kseg0 (`0xffff_ffff_8000_0000..0xffff_ffff_a000_0000`), else 0. | established; observed |
| 0x618e4 | Calls `fn_6137c(0x9090, window \| 0x9000_0000_0000_0000, a0, a1, 0)`, `window` the doubleword at +2120 of the block at `0xa800_0000_20f2_68a8`. | established; observed |
| 0x61934 | Reads two halfwords through `fn_618e4`; 1 when they are `0xb0` and `0x66a8`, else 0. | established; observed |
| 0x62d3c | Stores `0x1fc00000` in the doubleword at `0xa800_0000_20f2_68a8 + 2120` and runs `fn_61934`; on failure stores `0x1fe00000` and tries again, then calls `fn_8bab0`. Returns 1 for a success, else 0. | established; observed |
| 0x6aaf8 | `(p, f, q)`: rewrites bits 15:12 and 3:0 of word 9 of `q` with `f \| 0x3000` or `f \| 0x4000` by whether `p`'s word 1 (bits 31:28 plus 16 times bits 27:12) is under 3; then by bits 27:12 of `q`'s word 1, `0xc001` calls `fn_6aac4(p, f, 4)` and `0xc002` calls `fn_6aac4(p, f, 3)` and `fn_529e4(q)`. | established; observed |
| 0x6abac | `(p)`: sets words 9, 13 and 15 of `p` to `36`, `0x3a080000` and `128`, then for each of eight slots 64 bytes apart rewrites word 67 (`+268`) from bit 31 of word 75 (`+300`): set ORs in `0x301e2`, clear clears bits 17:16, 8:5 and 1 and sets bit 31; words 71 and 73 are zeroed | established; observed |
| 0x6b0d4 | `(p, slot)`: 0 when `fn_6b098` says the slot is not ready; else probes `fn_71414` at offsets 4, 0x4c and 0x24 of the slot's window and, if one answers, clears bits 17:16, 8:5 and 1 of the slot's word 67 and returns 0; 1 if none answers. | established; observed |
| 0x6b200 | Folds the 240 bytes at `0xa800_0000_20f2_be62` (acc starts `0xa5`; each step rotates `acc ^ byte` left by one in 8 bits) and returns it; calls `fn_6b280(1, 1, &w)` first when the word at `0xa800_0000_20f2_be60 + 248` is zero. | established; observed |
| 0x6b41c | Calls `fn_6b280(a0, a1, buf)` with `buf` the PROM's buffer at `0xa800_0000_20f2_bf60` (256 bytes into its block) and returns `buf`. | established; observed |
| 0x6b760 | Stores `fn_61d6c(0)`, `fn_61d6c(3)`, `fn_61d6c(15)` and 0, one at a time through a local word, with `fn_6b45c(104, 4, &w)`, then 108, 112 and 116. | established; observed |
| 0x6c760 | `(b, p)`: one step of the reflected CRC-16 (polynomial `0xa001`): folds byte `b` into the halfword at `p`. The halfword is stored three times at most (shifted, xored with `0xc001` when the two nibbles of `(b ^ crc) & 0xff` have different parity words in the table at `0x9fcd5428`, then the final value) | established; observed |
| 0x6c874 | Calls `fn_6c808(a0, a1 & (1 << i) & 0xff)` for `i = 0..8` and returns the first negative result, else 0. | established; observed |
| 0x6c8f0 | Calls `fn_6c848(a0)` eight times and returns the results as one value (call `i` shifted left by `i`), or the first negative result. | established; observed |
| 0x6d28c | `(dst, v)`: stores the two hexadecimal digit characters of `v`, high nibble first, at `dst`; the digits are the 16 bytes at `0x9fc9d6b0`, which SGI's copies to its frame first. | established; observed |
| 0x6d320 | `(dst, src, n)`: appends `n` bytes of `src` to the string at `dst` as two hex digits each (`fn_6d28c`), then a NUL. | established; observed |
| 0x6dd44 | `(a0, a1, out)`: clears the byte at `out`, calls `fn_6cb40(frame, a0, a1)` and, unless that is negative, `fn_6d868(frame, out)` until it returns nonzero; returns the last result. | established; observed |
| 0x74aa8 | Clears the 800 bytes at `0xa800_0000_20f2_d7d0` with `fn_87f08`, zeroes words 0, 1, 2 and 200, sets word 3 to 1 and runs `fn_58100`. | established; observed |
| 0x86034 | `(a0)`: walks the doublewords at the pointer stored at `0xa800_0000_20f3_09c0` until one is zero, calling `fn_860d0(a0, entry)` and returning the first nonzero result; 0 if none. | established; observed |

The harness (`tools/ip27prom-diff/scenarios_ip30.py`, group `e`) has 175 scenarios: each function's paths with scripted device reads, RAM and callee results.
The 32 assembly functions are byte-identical to SGI's, so their scenarios show that each path is reached; the three Rust ones differ and pass, and changing
any one immediate of `0x33838` or `0x6abac` is caught (10 of 10, 12 of 12), of `0x6c760` five of six.
