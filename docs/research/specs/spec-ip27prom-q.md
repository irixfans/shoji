# IP27 CPU PROM 6.156, work package q: the memory pattern tests and their drivers (flash 0x0fed8-0x10a34, 0x10d78, 0x2ba34, 0x2be74, 0x47668)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request traces on QEMU's `origin200`
with one processor: to the DONE after `Copying PROM code to memory` (4,830,142 records, RAM stores included) and to the DONE after
`Discovering local IO` (9,500,473 records). Grades: **established** = read in the instructions and seen in the trace;
**observed** = seen in the trace; **inferred** = read in the instructions only (a path no stock run takes); **unknown**.
Trace results are model behaviour, not hardware. Addresses are flash offsets; the code runs through the mapped window.

These are the memory-and-directory tests the PROM runs on a block of RAM it is about to use (the destination of its own copy, and the
memory of each node it sets up). The tests run in the second memory pass of slice 3 and in the destination set-up of slice 2; the stock
runs take the mode-0 path only.

Every test arms the PROM's bus-error catcher (0x5aee4, buffer at +16, previous catcher at +120) and writes the address it is about to touch
into the stack word at +128 before each access, so a fault is reported against that address. `rec` is a caller-supplied record of five
doublewords: address, mask, expected value, value read, the value read a second time (+32), and from +40 the ten words of the node's
error state (0x2b948).

## The four tests

All four walk `[start, end)` in blocks of 64 KB and ask the link check (0x4d61c, a deadline kept in a word at +8) once after each block; a
non-zero answer ends the test with -1. The scan inside a block takes 16 bytes (the two series tests) or 32 bytes (the two alternating tests)
at a time.

| Address | Behaviour | Grade |
|---|---|---|
| 0x0fed8 | `(start, end, pat, step, mask, rec, max)`: reads each doubleword and compares it with the series `pat`, `pat + step`, ... under `mask` (a difference outside the mask is ignored). A difference writes `0x11111111` to the local Hub register at `+0x20`, fills `rec` (address, mask, expected, value, the value read again), reads the node's error state into `rec + 40`, reports it through 0x2b050(rec, 1, 0), adds one to the count of reports and, when the count reaches `max`, prints a line (0x0fea4) and returns -1; otherwise asks the link check and returns -1 if it fails. Any difference makes the result -1 even when the scan finishes. A bus error reports the faulting address through 0x2b050(rec, 1, 1) and returns -1. Returns 0 when nothing differed. | established (no difference); the rest inferred |
| 0x10234 | `(start, end, pat, step, bits, rec)`: stores `pat \| bits`, `(pat + step) \| bits`, ... doubleword by doubleword. A bus error reports as 0x0fed8 does and returns -1. | established |
| 0x103c0 | `(start, end, even, odd, mask, rec, max)`: as 0x0fed8, but doublewords 0 and 2 of each 32 bytes must equal `even` and 1 and 3 `odd`. | established (no difference); the rest inferred |
| 0x1088c | `(start, end, even, odd, bits, rec)`: stores `even \| bits` in doublewords 0 and 2 and `odd \| bits` in 1 and 3 of each 32 bytes. | established |

## The drivers

| Address | Behaviour | Grade |
|---|---|---|
| 0x10d78 | `(wide, start, end, mode, rec, max)` over directory space: reads the node's error state (0x2b948 with no record), runs the passes below and reads it again. Mode 2 skips them and returns 0. The mask is 16 bits (`wide` zero) or 48 bits. In order, each after a progress line (0x569cc): when `mode` is non-zero, the 0x10a34 pass; then fill `0xd555..., 0xaaaa...` with the high bit set (0x1088c) and verify `0x5555..., 0xaaaa...` (0x103c0); the pair swapped, fill then verify; when `mode` is non-zero two more pairs with `0xc3c3...` and `0xbc3c.../0x3c3c...`; the series `0x9e0de51c090dde55` step `0xc0ffee0c0c0a0b19` with the high bit set, filled then verified; when `mode` is non-zero the walk (series from the start address, step 8). A pass returning a negative value ends the run with -1. | established for mode 0, wide 0 and 1 (every pass runs); the others inferred |
| 0x2ba34 | `(start, end, mode, rec, max)`: the same passes over memory, with all 64 bits compared and the stored words carrying no high bit; the patterns are `0x5555.../0xaaaa...` and `0xc3c3.../0x3c3c...` from SGI's table of constants. | observed (mode 0); the rest inferred |
| 0x2be74 | `(wide, start, end, mode, rec, max)`: runs 0x10d78 over the directory words of `[start, end)`: each address `a` gives `0x90000000c0000000 \| (a & 0xff00000000) \| ((a >> 2) & 0x3ffffc00)`; the end is taken for `end - 0x1000` and 0x400 added. Returns -1 when 0x10d78 is negative, else 0. | established |
| 0x47668 | `(name, dest, len, premium, mode)`: set up the memory at `dest` for use. Reads the node's `MD_MEMORY_CONFIG` and, when bit 29 is clear, sets it for the whole run and restores the word at the end. The length is rounded up to 4 KB; when `dest` is on another node than the running one and its low 32 bits are zero, the first page is left out. After taking and releasing lock 10 around each line (0x5571c, 0x556d8): print the set-up line; unless mode is 2 test the directory (0x2be74, `max` 4) and return -1 on failure; fill the directory (0x4d28c); unless mode is 2 test the memory (0x2ba34, `max` 4) and return -1 on failure; zero the memory (0x47364), and when the address has `0xa8` in its top byte call 0x03aac; restore the memory-controller word; read the node's error state; return 0. | established for mode 0 and a local node; the remote page skip and the failures inferred |

## Not rebuilt

0x10a34, the extra directory pass that modes 1 and above add before the alternating patterns, is not executed in either stock capture and
stays SGI's bytes.

## Instruction counts

The scan loops are assembly that takes SGI's instruction count per iteration (18, 12, 34 and 14): the link check inside a test fires on a timer,
and a loop of another length moves the check to another request. The first Rust version of the scans compared identically up to the first deadline
and diverged there (stock 1717 ticks, ours 1170), which is how the count was found. The word at +128 is stored through a register, not
through the stack pointer, so `divergences.d/q.txt` declares those stores.
