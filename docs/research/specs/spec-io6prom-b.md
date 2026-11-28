# IP27 base I/O PROM 6.156, work packages b to d: the monitor from its banner to the System Maintenance Menu's prompt (slices 2 to 4)

Written from the nested copy of the monitor in the 6.156 CPU PROM (`ip27prom.bin` of the container `0dbd5d5f...`, the 741,486-byte ELF at `0xc000000011c00000`) and the stock request trace of the run from its first instruction to the menu's `Option? ` (5,180,661 records). Offsets are from the load address; ratings are the six of QEMU's SGI manual pages as in [spec a](spec-io6prom-a.md). Nothing was read from a real machine or from IRIX source, and the names are ours.

The three slices end at the banner line (record 350,236), `NVRAM checksum is incorrect: reinitializing.` (453,782) and the prompt (5,180,661). To the prompt the monitor runs 535 functions of 1,806 (187,784 of 521,184 bytes of code); 18 are slice 1's, 4 more belong to slice 2, 85 to slice 3 and 428 to slice 4. All of them are in `origint/baseio/src`: modules `pk_b` to `pk_i` hold the 517 new ones as SGI's instruction sequences (`tools/genpk.py` writes them from the image, so their bytes equal SGI's) except the ones `pk_j` has in Rust. Callers, frames and delay slots of an assembly function are SGI's.

## Rust routines (`pk_j`)

| Address | Behaviour | Grade |
|---|---|---|
| 0x19a38, 0x10b54 | no arguments: give 1, give 3 | inferred |
| 0xea98, 0x2e064, 0x2e2e4, 0x2e6ac, 0x2ec50, 0x454a0, 0x45548, 0x6c160 | no arguments: give 0 (the entries of function tables a machine without that feature leaves empty) | inferred |
| 0xab0 | the low 16 bits of the Hub register at `0x9200000001000020`, sign-extended | inferred |
| 0x16c14 | reads the register at `0x9200000001400150` twice and gives how many of its bits `0x400000` (first read) and `0x800000` (second) are set | inferred |
| 0x7d2c8, 0x36578, 0x7ccc0, 0x5bbe8, 0x6d824, 0x6e430, 0x65464 | one word or doubleword of the monitor's globals read, written or cleared (addresses in the source); 0x6d824 reads a field at +72 of its argument, or a global when the argument is null | inferred |
| 0xcf8, 0x372b4, 0x74904 | stores into a record: the argument in the second doubleword and zero in the first (0xcf8), only the second (0x372b4, which gives 0), or the head of a list (0x74904: two fields cleared and a pointer 512 bytes on) | inferred |
| 0x2a844, 0x2a85c | a byte at +24 plus 32 times a signed halfword at +34 (0x2a844) or a word at +28 (0x2a85c), as a signed 32-bit number | inferred |
| 0x7134c, 0x71318, 0x72c04, 0x35f7c, 0x698c0 | C string length, copy, append, bounded append and bounded copy that pads with zeros. The bounded ones take a signed 32-bit count; 0x35f7c copies one byte whatever the count and stores the end mark over the last byte it kept, store for store as SGI's loop does | inferred |
| 0xa8e4 | `(x, y, out)`: the signed 128-bit sum of two pairs of doublewords (high first), the low half stored before the high, 1 when it overflowed | inferred |

Not in Rust: thirteen leaf routines whose Rust is larger than SGI's range, because the compiler leaves delay slots empty and the image has no free tail (0xd04, 0x87a4, 0xb494, 0x47f54, 0x749b4, 0x7e730, 0x2a870, 0x6e180, 0x6e450, 0x7140c, 0x73960, 0x69938 and 0x7961c: each 4 to 60 bytes over); every routine that calls another, because its frame stores are compared, so it stays SGI's sequence until its callees are all source; and the routines that move CP0 or run a load-linked loop, which need the instruction itself.

What the run shows: the memory clear and the device probes dominate the records; the NVRAM checksum message (slice 3) follows 100,000 records of the NVRAM driver, and the menu 4.7 million after it, almost all of it a probe loop. The harness (`scenarios_io6.py`, groups b to d: 118 scenarios on 30 Rust routines) runs each on seeded inputs against SGI's bytes. Not read: the paths the stock run does not take (the other bounded-count values, null pointers); the harness drives them.

Unverified: the real-time counter is read by the monitor as microseconds (a Hub register at `0x9200000001030100` times 8 over 10), and a few stored times follow the instruction count, so the comparison declares them (`divergences.d/b4.txt`); what the machine does with them is not read.
