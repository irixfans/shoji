# IP27 CPU PROM 6.156: the routines written by hand for the decompile-to-Rust pipeline

What [`recomp/hand/ip27`](../../../recomp/hand/ip27) implements, from reading the 6.156 PROM's code. **Established** by
reading, and each routine's cache operations and tag register writes were compared with the shipped bytes under Unicorn
over an emulated cache. In diagnostic images on QEMU the second program boots and the first has run as far
as its banner, which does not reach the wait for a launch. Nothing has run on an R10000. Addresses are offsets from the
load address 0xc00000001fc00000.

## Why these, and not the rest

The rewrite rules already turn the CP0 reads and writes (Config cache sizes at 0x3070, 0x3090 and 0x30b4; LLAddr at
0x5ae34 and 0x5ae40; EPC, BadVAddr and Cause at 0x5ae10, 0x5ae1c and 0x5ae28), the TLB clear at 0x58e0 and the SYNC at
0x5af4c into runtime calls that pass the per-routine check, so those are not hand-written. The rules also emit cache
operations, but not a usable routine for any of the eight below: the check cannot run 0x3470, 0x34ec, 0x356c, 0x3aac or
0x3b10, the self-tests lose tag register writes or do not build, and 0x3b10 returns through a register.

## Common to all eight

Sizes come from Config: secondary 512 KB shifted left by bits 18:16, primary instruction 4 KB shifted by bits 31:29,
primary data 4 KB shifted by bits 28:26. All caches are two-way; index operations take the way in address bit 0, from
index address 0xa800000000000000 up. None may touch memory between its cache operations, apart from reading the PROM's
pattern tables, and all but 0x35f4 run without a stack. 0x35f4's caller passes it a buffer on a stack, so ours may save
registers there before the first cache operation and take them back after the last. Loop counts are tested after the
body, so every loop runs at least once.

## Clearing and invalidating

| Offset | What | Per index, both ways | Indexes |
|---|---|---|---|
| 0x3470 | clear the instruction cache | TagLo, TagHi, ECC 0; index store tag (0x08), then index store data (0x1c) per word | tags: size/128 + 1 lines of 64 bytes; data: size/128 * 64 bytes |
| 0x34ec | clear the data cache | TagLo 0, TagHi 0x20000000, ECC 0; store tag (0x09), then store data (0x1d) per word | tags: size/64 + 1 lines of 32 bytes; data: size/64 * 32 bytes, plus one word |
| 0x356c | clear the secondary cache | TagLo, TagHi, ECC 0; store tag (0x0b), then store data (0x1f) every 16 bytes of the 128 | size/256 + 1 lines of 128 bytes |
| 0x3aac | invalidate the secondary cache | TagLo, TagHi, ECC 0; index writeback invalidate (0x03) | size/256 + 1 lines of 128 bytes |

0x356c and 0x3aac leave the index address after the last line as their result.

## Primary cache self-tests (0x30d4 instruction, 0x32b0 data)

Each runs a tag test over every row of its pattern table, then a data test over every row. The tables are at 0x74b30
(instruction) and 0x74b90 (data), four rows of six words: words 0 and 1 are the TagHi and TagLo of the tag test; words
4, 5 and 2 the TagHi, TagLo and ECC of the data test.

The tag test writes the row's tag to every line of both ways (size/128 lines of 64 bytes, or size/64 of 32), then loads
them back and compares TagHi, then TagLo. The data test works a line at a time: the instruction test stores and reloads
one word after another (way 0 and way 1 both stored, way 0 loaded and compared, then way 1), comparing TagHi, TagLo and
ECC; the data cache test does the same over eight words and compares ECC and TagLo only, and writes no TagHi.

The result is 0, or for the first mismatch:

| | tag, way 0 | tag, way 1 | data, way 0 | data, way 1 |
|---|---|---|---|---|
| instruction | 11 | 12 | 9 | 10 |
| data | 3 | 4 | 1 | 2 |

## Secondary cache self-test (0x35f4)

Takes a buffer of ten doublewords. The table is at 0x74b00, two rows laid out as above. There are size/256 lines of 128
bytes. Four tests, each stopping at the first mismatch:

1. **Tag patterns**, per row: TagLo is word 1 and TagHi word 0. Way 0 of each line is stored with both complemented
   (TagLo under the mask 0xffffcdff, TagHi under 15: each XORed with it) and way 1 with them as they are; then all are
   loaded back and compared.
2. **Tag addresses**: two counters start at 0; TagLo steps by 0x4001 and TagHi by 1 after every way. At each line
   TagLo is first ANDed with 0xffffcdff. The read pass repeats the sequence, ANDing the expected TagHi with 15 at each
   line too, and compares under those masks (way 1's expected value unmasked).
3. **Data patterns**, per row, for index offset 8 then 0: ECC, TagLo and TagHi are words 2, 5 and 4; they are stored
   (0x1f) at offsets 0 and 16 of each 32 bytes of the first size/2 bytes of indexes, both ways, then loaded (0x1b) and
   compared (ECC, TagHi, TagLo).
4. **Data addresses**, for offset 8 then 0, with ECC 0: every 16 bytes, TagLo is the low word of the index address and
   TagHi that plus 4, stored in both ways; then loaded and compared.

The result is 0; 18 or 19 for a tag mismatch in way 0 or 1; 5 or 6 for a data mismatch. A failure stores ten values:

| Word | tag tests | data tests |
|---|---|---|
| 0 | 15 | ECC read (test 4: 0) |
| 1 | expected TagLo | TagHi read |
| 2 | expected TagHi | TagLo read |
| 3 | 0xffffffffffffcdff | index address |
| 4 | the buffer | 16-byte steps left in the way |
| 5 | TagLo read | expected TagLo |
| 6 | TagHi read | expected TagHi |
| 7 | lines left | expected ECC (test 4: 0) |
| 8 | table row (test 2: the table's end) | table row (test 4: 0xffffffff) |
| 9 | index address | index offset |

32-bit values are sign-extended, except test 4's expected words and the 0xffffffff.

The last comparison of a step's last way 1 load is made after word 4 has been counted down for that step.

## Data-cache lines as RAM (0x3b10)

Takes an index address, a physical address and a byte count. It gives `count/32` data-cache lines a dirty exclusive tag
for consecutive physical lines from that address, and zeroes their data, so the cache serves as memory. The first
size/64 lines go to way 0 and any more to way 1, continuing at the next index address. A tag is the physical address
shifted right by 4, bits 35:8 kept, its parity in bit 0, state 3 (0xc0) and bit 61; TagLo takes the low word and TagHi
the high one. After the tag store (0x09), ECC and TagLo are 0 and the eight words are stored (0x1d).

SGI's routine returns through a register, which is its compiler-free way of having no stack; ours is an ordinary call.

## Waiting for a launch (vector slot 0x10, at 0x1c0c, and 0x4884)

As [the IP35's](spec-fw-recomp-reset-ip35.md#waiting-for-a-launch-vector-slot-0x10-at-0x14b4-and-0x4474): the same
register clearing, the same flash entry, the same launch record and steps, and the same things left out of ours. What
differs:

- N is bits 15:8 of the Hub's 0x9200000001600000, and a node's memory is uncached at 0x9600000000000000 + N x 2^32.
- The slice is 0 or 1. Only slice 1 adds the bytes at 0x2028 of the node's memory.
- The interrupt is 10 + slice.
- The lamps are at offset 0x220050 + 8 x slice, or 0x220080 + 32 x slice when the flash word at 0x90 is not zero.
- SGI's slot routine also writes progress codes 1 and 2 to the Hub's 0x9200000100000108 + 8 x slice and to the lamps.
  Ours does not.
- SGI's loop runs at the mapped address and looks for no request to enter the debug monitor. Ours runs uncached.

## Register dump (0x472c)

Takes a buffer and stores each general register in the doubleword at eight times its number: 1 to 3 and 5 to 31.
Register 0 has no slot written, nor has 4, which holds the buffer's address. The kernel registers are stored too. It
changes no register and runs without a stack. Rust cannot name the caller's registers, so ours is in the runtime.

## The second program's fault buffers

The program the PROM unpacks to RAM has its own copies of the fault buffer routines
([behaviour](spec-fw-recomp-exceptions-origin.md#fault-buffers)). `routines.tsv` lists them under the first program's
names, so one Rust routine serves both.

| Routine | First program | Second program |
|---|---|---|
| `setjmp` | 0xc00000001fc5ae70 | 0xc000000011c7e960 |
| `longjmp` | 0xc00000001fc5aea4 | 0xc000000011c7e994 |
| `setfault` | 0xc00000001fc5aee4 | 0xc000000011c7e9d4 |
| `restorefault` | 0xc00000001fc5af4c | 0xc000000011c7ea3c |

The second program's `setfault` and `restorefault` test a zero word of their own, at 0xc000000011c9cd7c. The routine at
0xc000000011c7ccc0, which the facts label `setjmp`, only stores its argument's low word at 0xc000000011cb3ac0; it is
translated like any other.

## Little-endian images

The hand-written code reads the pattern tables natively, as translated code does. The facts type only some of the
table words, and the link reverses only typed ones, so a little-endian image needs all 60 words at 0x74b00 to 0x74bf0
typed before these tests can pass.

## CP0 and FP registers by number (0x411c, 0x4244, 0x436c, 0x4494)

[The IP35's four routines](spec-fw-recomp-reset-ip35.md#cp0-and-fp-registers-by-number-0x3c40-0x3d68-0x3e90-0x3fb8), in
the same order: read CP0, write CP0, read floating point, write floating point. Ours are the same.
