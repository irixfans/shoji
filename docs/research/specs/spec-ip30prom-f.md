# IP30 PROM 4.17, work package f: stacks, cache and clock set-up, locks, the 1-wire ROM reads and vector save and restore

Written from the shipped 4.17 image (sha256 `ee4722ca...`, see [work package a](spec-ip30prom-a.md)) and the first-slice stock trace on QEMU's `octane`.
Grades: established (the instructions were read), observed (the stock run did it on the model). Addresses are flash offsets. RAM addresses
`0xa800_0000_20f2_xxxx` are the PROM's own variables (the cached window over physical `0x20f2xxxx`); `0x9000_0000_...` addresses are the uncached xkphys view
of a physical address. Callee names (`fn_6b280`) are the function's flash offset: nothing is known of what they are for beyond what they do here.

These 35 functions are the third group the first slice runs that were still SGI's bytes (an 8-byte vector slot, then 208 to 412 bytes each). As in [work package e](spec-ip30prom-e.md),
the instruction sequence is the behaviour: stack stores and delay-slot work are in the compared trace, so 33 are SGI's own instructions in assembly
(they assemble to SGI's bytes, call targets as symbols) and only the two clock set-up routines (`0x17804`, `0x581c4`) are Rust. A Rust bank probe was tried for `0x1610` and
`0x319e0` and came out larger than the functions, so those are assembly too.

| Address | Behaviour | Grade |
|---|---|---|
| 0xc10 | Boot stage: stores marks in RAM, points sp at this processor's stack (`0x9000_0000_20ff_f000` less the HEART ID doubleword shifted by 15) and runs `fn_184c`, keeping its result at `0x9000_0000_20f0_0008`. | established; observed |
| 0x1610 | `(base)`: stores `0x1111...` at `base + 256` and its complement at `base`, then doubled patterns against `+0x800_0000`, `+0x200_0000` and `+0x4000_0000` (`+0x400_0000` from Bridge revision 6, read only after the second fails), each aliasing test setting a bit of a mask; returns the word at `0x9fc1bf78 + mask`. | established; observed |
| 0x156a4 | `(mask, us)`: for processors 0 and 1 (not the one `fn_177cc` names) in `mask` that HEART shows, raises a bit in `0xaff10020` and polls `0xaff10030` for it until its clock counter passes `us * 12500`; returns 1 unless one never cleared. | established; observed |
| 0x16190 | Boot stage: walks a one through the clock chip's register 14 (`0x80` to `1`); on a mismatch prints three strings with `fn_16414` and runs `fn_1653c`. It returns through `$24` and `$30`, as the boot helpers do. | established; observed |
| 0x17804 | Clock set-up through IOC3 register `0x1f600028` (bits 18:15 cleared and bit 18 set meanwhile, put back after) and the DS1687's index port `0x1f6a0000` and data port `0x1f6c0000`: register A gets `0x20` then `0x30`, register B keeps bit 7 and takes 6, register `0x75` is read (`n` or `N` or anything else decides bit 3 of register `0x4b`), register `0x4a` is read and cleared and returned, register `0x4b` is rebuilt, registers 12 and 14 are read. | established; observed |
| 0x30100 | The main PROM's first vector slot: jumps to `fn_304e8`. | established; observed |
| 0x30fa0 | The main PROM's copy of `fn_c10`: the same stores at other RAM addresses, calling `fn_31c1c`. | established; observed |
| 0x319e0 | The main PROM's copy of `fn_01610`, with its table at `0x9fca2d58`. | established; observed |
| 0x31ca0 | Zeroes CP0 28, 29 and 26, then issues cache operation `0x1c` at byte offsets 0 and 1 of each 4 bytes over half of `fn_4adf0()` bytes from `0xa800_0000_2000_0000`. | established; observed |
| 0x339b0 | The main PROM's copy of `fn_156a4`, with `fn_5818c` naming the current processor. | established; observed |
| 0x35550 | The main PROM's copy of `fn_16190`, with `fn_36094` and `fn_361bc`. | established; observed |
| 0x4ae34 | Stores the three caches' size, line size and line mask words at `0xa800_0000_20fb_84d0..84e0` from `fn_4add0`, `fn_4adf0`, `fn_4ae14`. | established; observed |
| 0x4afc0 | `(addr, len)`: for an address in the cached xkphys windows or kseg0, index writeback-invalidates the range (ops 1 and 0 per 64 bytes up to half the word at `0xa800_0000_20fb_8470`, then op 3 per 128 bytes and op `0x14` at the last line). | established; observed |
| 0x51288 | Reads the string at physical `0x1f0000b4` into a local buffer (`fn_6de58`), searches it for the strings at `0x9fc976f0`/`f8` (`fn_8fa18`, `fn_8fad4`, `fn_8eb20`) and stores a number `<< 16 \| ` the byte at +9 of the match at `0xa800_0000_20f2_5190`. | established; observed |
| 0x52a38 | `(p)`: sets words 9, 13, 15, 33, 67, 69 and 75 of `p`, runs `fn_52b3c`, `fn_53218` and `fn_52cdc` by the ID in word 1, then sets bit 21 of word 9 and rewrites word 67. | established; observed |
| 0x52b48 | `(p, a, flag, n)`: scans the 4-bit fields of the word at `p + 644` (`p + 652` when `a` is odd) for ones in a given state and rewrites up to `n` of them; returns the count. SGI's code has a second routine at `0x52c00`, inside this function's range. | established; observed |
| 0x52cdc | `(p)`: writes `0x1111`, `0x2222` and `0x4444` at `p + 0x80000`, `0xa0000` and `0x90000`; the one that reads back sets bits 18:17 of word 9 and `fn_71414` probes the window at `p + 0x80000`; the word at +268 is put back. | established; observed |
| 0x581c4 | The main PROM's copy of `fn_17804`. | established; observed |
| 0x5dc04 | `(a0)`: with `a0` null sets up the UART table at `0xa800_0000_20f2_5fc8` (the UART count word, two clears of 1048 bytes, the two pointers from `0x9fcc73d8`, `fn_5dd24` and `fn_5e890` per UART); else re-runs it only when `a0`'s doubleword at +32 changed. | established; observed |
| 0x5f620 | Takes the processor number `c` from `fn_5818c`; for 0 or 1 runs `fn_51cbc` on its table entry (`fn_52724`, `fn_8e4b8` first if a pending pointer is set) and calls `fn_5f780`, `fn_5ee7c`, `fn_80528` when that fails; other values print an error. | established; observed |
| 0x6137c | `(a0..a4)`: calls the RAM copy of the flash routine (`fn_616f4` makes it when the pointer at +2112 is null) with the five arguments, masking the interrupt with `fn_50dfc` (and `fn_50d48` after) unless the flag at +2140 says it is masked. | established; observed |
| 0x616f4 | Copies the `0x568` bytes from `0x9fc60e14` with `fn_879a0` to a 128-byte aligned spot near `0xa800_0000_20f2_68a8 + 183` (after `fn_4b140` when `fn_6167c` says the range is cached); keeps the copy's address at +2112 and a derived entry at +2104. | established; observed |
| 0x61d6c | `(n)`: for `n` 0, 3 or 15, the word at +4 of the flash block at the window plus `0x2ff00`, `0x30000` or `0xf0000` when `fn_61c18` (`fn_61bcc` for 15) accepts the address, else 0; 0 for other `n`. | established; observed |
| 0x6b280 | `(index, len, dst)`: copies bytes of the clock-RAM cache at `0xa800_0000_20f2_be60` (242 long, filled once through the DS1687's index and data ports) to `dst` and NUL-terminates; `(0xb210, 5)` and `0x22b` are special cases. | established; observed |
| 0x6b62c | `(v)`: rechecks the clock-RAM cache's checksum (`fn_6b200`), clearing bit 5 of its byte 102 and rewriting the cache after a mismatch; returns 1 when the first byte of `fn_6b41c(2, 1)` equals `v`. | established; observed |
| 0x6b84c | Clears the word at `0xa800_0000_20f2_bf5c`, then tries `fn_6b62c` with 2 to 6 and keeps the first that answers there; runs `fn_6b818`, and `fn_6b760` if none did; returns 1 if one did. | established; observed |
| 0x6c574 | `(us)`: `fn_6c740(us * 1000, scale)`, the scale a counter ratio `fn_6c53c` computes once (kept at `0xa800_0000_20f2_c098` or, for small `fn_88230` values, 999/1000 of it at `...c0a0`). | established; observed |
| 0x6cb68 | `(bus, serial, family, crc)`: gathers 64 bits from the bytes at `bus + 32`, checks the CRC-8 over them (3 on failure) and returns the serial bytes, family and CRC byte through the non-null pointers. | established; observed |
| 0x6ccd8 | `(bus, family, serial, crc)`: after `fn_6c7dc`'s reset, sends `0x55`, `*family`, `serial[5..0]` and `*crc` with `fn_6c874`; the first negative result is returned, else 0; 4 if `fn_6c7dc` is positive. | established; observed |
| 0x6d3a0 | `(dst, src, n)`: appends the `n` bytes at `src` to the string at `dst`: 33 to 127 copied, controls and bytes over 127 as `.`, spaces dropped, `:` `;` rewritten in `src` as `?` and 255 as a space; one space if nothing was added; NUL-terminated. | established; observed |
| 0x6e19c | Pushes the exception vectors (4 x 128 bytes at `0x80000000/80/100/180`) and the two words at physical `0x1028` and `0x1030` onto the save area at `0xa800_0000_20f2_c0b8`, flushing each with `fn_4afc0`; `fn_8bab0` first if four are already saved. | established; observed |
| 0x6e31c | Pops the saved exception vectors (4 x 128 bytes at `0x80000000/80/100/180`) and the two words at physical `0x1028` and `0x1030` from the save area at `0xa800_0000_20f2_c0b8`, flushing each with `fn_4afc0`. | established; observed |
| 0x74b10 | `(out)`: under `fn_74ccc`'s lock, finds the first of 50 16-byte entries from `0xa800_0000_20f2_d7d0` whose word 3 is not 1, stores its index at `*out`, zeroes words 0, 1 and 2, sets bit 0 of word 3 and releases the lock (`fn_74dc4`); `fn_80528` first if all 50 are taken. | established; observed |
| 0x74ccc | `(n)`: takes the two-processor lock of the 16-byte entry `n` at `0xa800_0000_20f2_d7d0`: flag 1, claim turn, flag 2, then waits while the other processor's flag is 2. | established; observed |
| 0x87f08 | `(p, n)`: zero-fills `n` bytes at `p`: byte stores under 15, else doubleword stores (`sdl`, then 64, 32, 16, 8 bytes at a time, `sdr`). | established; observed |

The harness (`tools/ip27prom-diff/scenarios_ip30.py`, group `f`) has 243 scenarios: each function's paths with scripted device reads, RAM and callee results. The 33 assembly
functions are byte-identical to SGI's, so their scenarios show that each path is reached; the two Rust ones differ and pass, and changing one immediate of either is caught 23 of 24 times.
Where a description above says what a routine is for (a lock, a table, a queue) it is read from the stores and compares, not from any name.
