# IP30 PROM 4.17, work package k: the first 40 functions of slice 3 (to the graphical "Running power-on diagnostics..." screen)

Written from the shipped 4.17 image (sha256 `ee4722ca...`, see [work package a](spec-ip30prom-a.md)) and the stock trace on QEMU's `octane` that slice 3's notes describe ([slice notes](../../../ip30/prom/slices.d/s3.txt)).
Grades and conventions are [work package g](spec-ip30prom-g.md)'s; callee names are flash offsets and mean no more than what the callee does here.

Slice 3 ends where the PROM, having drawn its first graphical screen, starts waiting on the real-time clock. It runs 397 functions, 175 of them not rebuilt before this package (69,032 bytes, 8 to 8,116 bytes each). This package is the 40
smallest (8 to 104 bytes, 2,128 bytes in all): 18 are Rust, 22 are SGI's instruction sequence in assembly because they call, keep frames, store to their own stack, wait on a counter or do not fit in Rust. 25 of the 40 assemble to SGI's bytes
(the 22 and the three empty routines); the other 15 are Rust and differ. Rust leaves leave other values in scratch registers than SGI's and return no result where SGI's leave whatever the last instruction produced; the scenarios do not compare a result
for a routine that has none.

| Address | Behaviour | Grade |
|---|---|---|
| 0x3a4e4, 0x43e0c, 0x84bf8 | Return at once (an empty hook each). Rust. | established; observed |
| 0x54024 | Returns the CP0 Config register. Rust. | established; observed |
| 0x53fa4 | Returns the CP0 processor ID, read twice; when its part-number field (bits 15:8 of the second read) is 40 the low byte of the first read is returned with `0x2300` in the field. Rust. | established; observed |
| 0x83210 | `(p)`: sets bit 0 of the halfword at +26. Rust. | established; observed |
| 0x34c94 | Returns `0xa800_0000_2100_0000`. Rust. | established; observed |
| 0x51a54, 0x51a74 | Return `0xffff_ffff_9fc9_7790` and `0xffff_ffff_9fc9_7798`, addresses 232 and 240 bytes into a table in the flash's data. Rust. | established; observed |
| 0x3b7d0 | Clears bits 9:8 of the 64-bit register at `0xffff_ffff_aff0_0040` (HEART's register space). The Rust version is four bytes over SGI's range, so it is assembly. | established; observed |
| 0x351c8, 0x3544c, 0x35218 | Each loads the record pointer at `0xa800_0000_20f0_00d0` and stores constants in it: word +136 = 3; word +88 = `0x4000_0001`; word +140 = 2 then word +76 = `0x0300_0000`. Rust. | established; observed |
| 0x8bf70 | `(v)`: stores `v` in the doubleword at `0xa800_0000_20f3_1900`. Rust. | established; observed |
| 0x83828, 0x83854 | Return the word at +68 and +64 of the record whose pointer is at `0xa800_0000_20f2_fb28`. Rust. | established; observed |
| 0x7fe34 | `(n)`: the number of set bits in the low 32 bits of `n`. Rust. | established; observed |
| 0x78ea0 | `(a, b, c)`: stores `c` (plus 256 when the byte at +8 is set) at +4 and `b` at +0 of the block at `0xa800_0000_20f2_e0d0`. Rust is four bytes over, so assembly. | established; observed |
| 0x4106c | `(key)`: the index of the first of two 88-byte records at `0xa800_0000_20f0_1b88` whose first doubleword is `key`, else -1. Rust. | established; observed |
| 0x82f54 | `(node)`: links `node` at the head of the list at `0xa800_0000_20f2_fb18` (sets `node+8`, `node`, the old head's +8 and the head) and clears `node+16`. Rust. | established; observed |
| 0x3b9d4 | `(base)`: stores eight words at `base + 0x61008` to `base + 0x61048`, one at `base + 0x11088` and `2` at `base + 0x60008`. Rust is 68 bytes over, so assembly. | established; observed |
| 0x392ec | `(n)`: waits until the counter at `0xaff2_0000` (HEART's) has advanced by 12 times `n`. Assembly: a timed wait counts instructions. | established; observed |
| 0x58150 | Spins until that counter has advanced 125,000 ticks and returns the CP0 Count register's advance (low 32 bits). Assembly, as above. | established; observed |
| 0x412f8, 0x41314 | One call each with the caller's arguments, to `fn_812cc` and `fn_81570`; the result is returned. | established; observed |
| 0x83798 | `(object)`: calls the pointer at +48 of the object with the object and 1. | established; observed |
| 0x62368 | Calls `fn_61ed8(15)`, stores the result at +4 of a 24-byte buffer on its frame and passes the buffer to `fn_621e4`. | established; observed |
| 0x430f4 | `(record)`: clears the doublewords at +88 and +96 and the bytes and halfword at +108 to +111, sets the word at +104 to 2 and calls `fn_41fe4`. | established; observed |
| 0x3a790 | Calls `fn_379e4(4, 0x9fc94688)`. | established; observed |
| 0x4fdd4 | Calls `fn_53b14` on the block at `0xa800_0000_20f2_50d0` and returns its address. | established; observed |
| 0x31e90 | Invalidates all 64 TLB entries: EntryLo0 and EntryLo1 zero, PageMask `0x6000`, EntryHi stepping by `0x8000`, `tlbwi` with the index counting down from 63. | established; observed |
| 0x81880 | `(a0)`: calls `fn_81770(a0, n + 1)` where `n` is the doubleword at +40 of the record at `0xa800_0000_20f2_fae8`, truncated to 32 bits. | established; observed |
| 0x81720 | `(count, size)`: calls `fn_812cc(count * size)` and, for a non-null block, `fn_87f08(block, size)` (clearing it); returns the block. | established; observed |
| 0x64028 | `(record, out1, out2)`: stores the word at +4 in the halfword `*out1`, and in `*out2` 1024 when flag `0x10` of the word at +0 is set, else the word at +8, divided by the word at +64 when flag `0x4` is set and that word is non-zero. | established; observed |
| 0x44298 | `(buffer, length)`: reverses the bytes of each of the first `length / 4` words of the buffer in place, through a stack temporary (so assembly: the stack stores are compared). | established; observed |
| 0x833d8 | Calls `fn_812cc`; a null result is reported through `fn_80528` and returned. | established; observed |
| 0x3a6d0 | `(address)`: -1 when `fn_3b3d0(address, buffer)` fails or when the type byte it leaves at +43 of the buffer is 2 and the address is `0x9000_0000_1900_0000`, else 0. | established; observed |
| 0x447ec | `(table, row)`: starting after the slot remembered at +136 of the row, takes the first of slots 1 to 7 whose doubleword at +200 is zero, remembers it and returns `row * 8 + slot`; 0 when none is free. | established; observed |
| 0x6df08 | Reads a variable with `fn_86034`; 0 when its first byte is `v`, else whether `fn_4d298()` is non-zero. | established; observed |
| 0x3b368 | `(unused, index)`: the word at +24 of the 88-byte record for `index` (records start at `0xa800_0000_20f0_1b88`); when that is zero, whether `fn_3ab10(index)` is non-zero. | established; observed |

The harness (`tools/ip27prom-diff/scenarios_ip30.py`, group `k`) runs seeded scenarios as group `j` does, with the records the routines read set up in `init` (a record pointer in the PROM's global, words, flags and slot tables) and HEART's counter and the CP0 registers scripted
where a routine reads them. `fn_3a6d0`'s four scenarios are written out, since the callee leaves its answer in the caller's frame. 146 scenarios reach every instruction of the 40 but one dead word (the `or` after an unconditional branch in `0x6df08`).
