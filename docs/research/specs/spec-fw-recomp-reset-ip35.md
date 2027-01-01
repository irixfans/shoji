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

## Waiting for a launch (vector slot 0x10, at 0x14b4, and 0x4474)

The main routine sends every processor but the first here, through the uncached slot at 0xffffffffbfc00010. No
arguments, and it does not return. SGI's touches no stack until the launch record gives one: the cache-as-RAM stack the
processor came with is in the way of RAM the first processor is bringing up. The slot's routine:

1. Status = 0x24400080. Clear the general and floating-point registers, the TLB, and Cause, WatchLo, WatchHi, Wired,
   ECC, EntryLo0, EntryLo1, Context, Compare and XContext. Test a floating-point register, stopping with code 0x81.
2. Map the flash (FrameMask 0, then TLB entry 62, as at reset) and go to 0x4474, still at the uncached address.

The loop at 0x4474 finds its launch record, again each time it starts at step 1. N is bits 38:32 of offset 0x160, the slice is offset 0x20, and a node's
memory is uncached at 0x9600000000000000 + N x 2^33. The doublewords at 0x2008 and 0x2028 of it are the offset in that
memory of the node's records and the bytes from one slice's to the next's. A record:

| Offset | What |
|---|---|
| 0 | 0xaddbead2addbead3, written by the waiting processor |
| 8 | not zero once the record is filled |
| 0x10, 0x18 | the routine and its complement |
| 0x20 | the routine's argument |
| 0x28, 0x30 | its stack pointer and global pointer |

1. Clear interrupt 10 + (slice and 1) by writing that number to offset 0x90, then SYNC. Write the first doubleword
   and zero the nine after it. Lamp code 0x45, lamps only.
2. Wait for that interrupt's bit in offset 0x98. Every 20,000 reads, go on without it if the doubleword at 8 is not zero;
   otherwise change the lamps, from 0x45 to 0 or back.
3. Code 0x46. Start again at 1 if the first doubleword has changed or the one at 8 is zero.
4. Read the routine and its complement and zero the complement in the record. Start again if they do not match.
5. Code 0x47. Load both pointers, zero or not, and call the routine with its argument. When it returns, code 0x48 and
   start again at 1 on the stack it left.

At step 2 SGI also looks at interrupts 14 and 16 plus the slice's low bit: with both set and the kernel's word for this
processor reading 3 it enters the PROM's debug monitor.

`slave_entry` in `recomp/rt`, [`recomp_slave_reset`](../../../recomp/hand/ip35/r_c00000001fc014bc.rs) and
[`recomp_slave_loop`](../../../recomp/hand/ip35/r_c00000001fc04474.rs) do this on no stack. Ours clears only the
floating-point registers the PROM keeps state in ($f0 to $f7), leaves the general registers, skips the register test and
code 0x48, and does not answer the kernel's request, since the debug monitor's entry is not written.

## Secondary cache tag stores (0x33dc, 0x3400)

Two entries of the PROM's table of cache routines. Each begins in the delay slot of the return before it, so no unit
starts there. Both do one secondary index store tag, from TagLo and TagHi; ECC is left as found. No stack.

| Offset | Takes | TagLo | TagHi | Line |
|---|---|---|---|---|
| 0x33dc | an index address, two tag words, a way | the first word | the second word | the address, way 1 if the way is not zero |
| 0x3400 | an index, a 36-bit tag | bits 31:0 | bits 35:32 | the index plus 0xa800000000000000; its bit 0 is the way |

[`store_scache_tag_way`](../../../recomp/hand/ip35/r_c00000001fc033dc.rs) and
[`store_scache_tag_36`](../../../recomp/hand/ip35/r_c00000001fc03400.rs) do the same.

## CP0 and FP registers by number (0x3c40, 0x3d68, 0x3e90, 0x3fb8)

Four routines take a register number, 0 to 31, and move that register with a 64-bit move. SGI finds its own address and
jumps into a table of 32 two-instruction stubs that follows, one per register, with no bound on the number.

| Offset | Takes | Does |
|---|---|---|
| 0x3c40 | a number | returns that CP0 register |
| 0x3d68 | a number and a value | writes the value to that CP0 register |
| 0x3e90 | a number | returns that floating-point register |
| 0x3fb8 | a number and a value | writes the value to that floating-point register |

Ours match on the number; past 31 a read gives 0 and a write does nothing. The facts give the last three no prototype,
so their translated callers pass no value and take no result. Until the facts have it, a caller of 0x3d68 does not
compile against ours.

## Code pinned in the instruction cache (0x4980)

Takes the address just past a stretch of code that starts where its caller resumes, at most 16 KB. It keeps its state
in $f6 (bit 1 loading, bit 2 loaded, bit 3 a cache compare failed, bit 4 switched off, bits 5 and 6 which way to go
next) and, in $f7, the argument or the last caller. The callers ignore the state it returns.

When it loads, it first pins itself and continues from the cached unmapped alias (0x98...), then, for each doubleword
of the caller's code: puts it in one secondary cache line with cache operations, runs a jump placed there so the
processor refills and predecodes the line, and stores what the instruction cache then holds at the index of the target
address. It tags those lines and returns into the cached alias of its caller, which from then on fetches nothing from
the flash or the secondary cache. With bit 4 set it only returns the state.

[Ours](../../../recomp/hand/ip35/r_c00000001fc04980.rs) always does the last: it returns $f6 and changes nothing. The
caller runs from the flash through the caches. QEMU models no caches. On hardware this is not enough: two of the
callers (0x3464, 0x36b0) write test patterns into the secondary cache while they run, so their code has to be pinned.
