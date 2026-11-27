# IP30 PROM 4.17, work package b: the boot stage's hand-written helpers and their copies in the main PROM

Written from the shipped 4.17 image (`IP30prom.bin` from the IRIX 6.5.30 media, sha256 `ee4722ca...`, 879,312 bytes) read as a flat
big-endian MIPS image at `0x1fc00000`, and the first-slice stock trace on QEMU's `octane` ([notebook](../../notebooks/prom.md)). Grades:
established (the instructions were read), observed (the stock run did it on the model). Addresses are flash offsets; the boot stage
(`0x0`-`0x18758`) is linked a second time as the main PROM's first part (`0x30100` on), so most routines below have a twin at the
offset in the third column. The routines run with no stack and callers keep loop state in registers across the calls (the bank probe holds
`t0`-`t3`, `t7` and `t8`), so a routine's register use is part of its behaviour. Names are the o32 ones: `t4`-`t7` are `$12`-`$15`.

| Address (twin) | Behaviour | Grade |
|---|---|---|
| 0x017cc (0x31b9c) | `(n)`: returns the zero-extended 32-bit HEART word `n` of the block at `0xaff00020`; touches only `t4`, `a0`, `v0` | established; observed |
| 0x017a8 (0x31b78) | `(n, v)`: stores `v` in that word, then reads the doubleword at `0xb8000000` into `$zero` so the store has landed | established; observed |
| 0x14788 | returns 1 if bit 5 of the word at physical `0x1f000104` (uncached xkphys) is set, else 0 | established |
| 0x177cc | returns the 64-bit register at `0xaff50000` (HEART's processor-ID word) | established; observed |
| 0x16120, 0x16130 (0x354e0, 0x354f0) | load `s5` with the address of a word register (`0xb000029c`, `0xbf000284`), keep the return address in `k1`, enter the walking-one test inside the next routine | established |
| 0x16140 (0x35500) | the same test for `0xbf6000b0`: write each power of two from 1, read it back, compare; return through `k1` with the register cleared, or on a mismatch run the failure report (three calls) | established; observed |
| 0x16e70 (0x3a7d0) | the same walking-one test with 64-bit accesses at `0xaff10018` | established; observed |
| 0x16300 (0x35f80) | console bring-up: writes the words at `0x1f000214` (0x1004), `0x1f022004` (bit 1 set), `0x1f022010` (0x400000), `0x1f60003c` (0), `0x1f600028` (0x20000) and `0x1f600034` (0x200c3), then the UART registers at `0x1f620178`: divisor latch on, divisor 48, 8N1 with the latch off, FIFO control 1, modem control 3 | established; observed |
| 0x165c0 (0x36240) | `(table, limit)`: stores at each power-of-two slot of the table its own address, then checks each slot still holds it and calls the failure report for each that does not; returns 1 if any failed. A tail past the last `jr` rewrites `ra` into KSEG1 and returns | established |
| 0x362e0 | replaces the top 24 bits of `sp` with those of `a0` | established |
| 0x0171c (0x31aec) | the memory bank probe: for probe sizes 64 down to 1 (halving) and each of four banks, reads the HEART word; if its size field (bits 21:16) equals the probe size minus one, sets bit 31, replaces the low nine bits with the running address (which starts at 64 and grows by the probe size) and writes it back; stops once four banks are set; returns the running address less 64, shifted left 25 | established; observed |
| 0x017e4 (0x31bb4) | `(lo, hi)`: zeroes memory in 128-byte steps, reading physical 0 (uncached) each time the address crosses a 16 KiB boundary | established; observed |
| 0x0184c (0x31c1c) | sums the size fields (bits 21:16 plus one) of the HEART bank words with bit 31 set, over the four words at `0xaff00020`; returns the sum shifted left 25 | established |
| 0x358bc | `(addr)`: sets bit 21 of the register at `0xaff00000`, zeroes the 128-byte line at `addr` rounded down, clears the bit | established |

Observed in the first slice: every routine above is entered; the failure paths of the walking-one tests and `0x165c0`'s tail are not.
The failure report routines (`0x1647c`, `0x1653c`, `0x360fc`, `0x361bc`) stay SGI's.

The rebuild ([ip30/prom/src/pk_b.rs](../../../ip30/prom/src/pk_b.rs)) writes all of them as assembly with SGI's register use; each assembles to
SGI's bytes (the overlay's output equals the stock image over these ranges), so the differential harness shows only that the paths are reached.
What the HEART bank word's fields mean and why the console set-up writes the words it does are not read here.
