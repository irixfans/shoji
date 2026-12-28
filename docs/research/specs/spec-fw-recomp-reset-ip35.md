# IP35 CPU PROM 6.210: the reset entry of the decompile-to-Rust pipeline

What `recomp_rt::reset_entry` and [`recomp_reset`](../../../recomp/hand/ip35/r_c00000001fc01580.rs) implement on the
IP35, from reading the 6.210 PROM's reset routine (offset 0x400) and the routines it calls. It is the
[IP27's](spec-fw-recomp-reset-ip27.md) entry with another chip set under it. Checked under Unicorn; see the notebook for
what has run on QEMU. Bedrock registers are offsets from 0x9200000001000000.

Progress codes go to offset 0x108 + 8 x (slice and 1) and to the byte lamps at 0x90000000100000c0 + 8 x slice; the
slice is read from offset 0x20.

## SGI's cold path

| Step | What |
|---|---|
| 1 | keep Status in LLAddr; Status = 0x24400080; code 0x5e |
| 2 | the NMI and soft-reset bits of the old Status (0x180000, 0x100000) take other paths |
| 3 | offset 0x790010 = 0; five patterns on the byte lamps with a delay after each; a reset taken while in the PROM (ErrorEPC) goes to its own path; code 0x5f |
| 4 | Config = the flash word at 0x9000000018000064; its bits 24:0 must read back, else stop with 0xb4; code 0x60 |
| 5 | offset 0x608000 = all ones, 0x608008 = 0; 0x608010 keeps its bits 63:44 and 27:3 and gets 7 |
| 6 | clear every register and the TLB and test a floating-point register, stopping with 0x81 (0x1580) |
| 7 | the two processors of a node agree which goes first; the first also resets part of the I/O |
| 8 | code 3; map 0xc00000001fc00000 as the IP27 does (TLB entry 62) and run from there |
| 9 | offset 0x28 = 1; code 0x35; set the node timer (0x6b600); codes 0x36, 0xe |
| 10 | offset 0x7a0008 keeps its bits 63:48 and gets 0x0000ffff0c020000, the flash word at 0x900000001800008c and, shifted by 8, the one at 0x900000001800009c; code 0xf |
| 11 | unless offset 0x608010 reads 0x0ead.... with bit 8: test the primary caches, stopping with 0x83 or 0x84 |
| 12 | clear the instruction, data and secondary caches; give 32 KB of data cache lines physical 0x100000; set bit 1 of $f0 |
| 13 | sp = 0xa800000000104000; code 0x2b; call the main routine (0x698dc); code 0x97 and stop |

The cache clears and the claim of data cache lines do what the IP27's do, with the same cache sizes from Config, so both
PROMs use `recomp/rt`'s.

## Secondary cache line test and mark (0x29a4)

SGI's reset routine calls it after the cache clears. No arguments, no stack. In order:

1. TagLo = 0 (TagHi and ECC are left as found). On the line at index address 0xa800000000000000, way 0: index store
   tag, index store data at offsets 0 and 8, index load tag, index load data at offsets 0 and 8, all secondary.
2. TagLo, TagHi and ECC all ones; the same six operations; then all three zero.
3. For 513 lines of 128 bytes from that address: index store tag in both ways, then index store data every 16 bytes in
   both ways.
4. Store 0xdeadbeefcafecafe in the processor-number register (offset 0x20).
5. Read the real-time counter (offset 0x30100) and wait until it is 3,750,000 past that.

[`cache_init_mark_deadbeef`](../../../recomp/hand/ip35/r_c00000001fc029a4.rs) does the same. Our reset entry does not
call it.

## Where ours differs

- The IP27 entry's differences apply: caches cleared and stack claimed before the rest, TLB mapped first, soft reset and
  NMI stop with 0xb4, registers not cleared.
- Bit 1 of $f0 is set as soon as the lines are claimed. QEMU serves the claimed lines as RAM only while it is set; without
  it every stack access goes to a memory bank that is still disabled.
- The lamp patterns, the FPU test, the agreement between processors and the cache tests are left out, as are the other
  flags SGI keeps in floating-point registers. Every processor runs the entry.

## CP0 register by number (0x3c40)

Takes a CP0 register number, 0 to 31, and returns that register read with a 64-bit move. SGI finds its own address and
jumps into a table of 32 two-instruction stubs that follows, one per register. The setter (0x3d68) and the two FPU
accessors by number (0x3e90, 0x3fb8) have the same shape.

Ours matches on the number and reads 0 past 31. Only this one is written by hand: the facts give no prototype for the
other three, and their translated callers pass no value and take no result.
