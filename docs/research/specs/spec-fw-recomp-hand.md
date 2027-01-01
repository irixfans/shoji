# O2 PROM 4.18: the routines written by hand for the decompile-to-Rust pipeline

What [`recomp/hand`](../../../recomp/hand) implements, from reading the 4.18 firmware segment. **Established** by reading
unless marked. The entry, the cache fill and the exception frame were also run beside SGI's routines under Unicorn, big-endian,
as were the write-buffer drain, both cache set-ups, the secondary cache set-up, the four whole-cache invalidations, the
secondary-cache tag set-up and the 64-bit division.

## Entry (0x81000000)

Entered with a start reason and a counter, on no stack it may use. Clears RAM through the uncached window from the end of
the initialised data up to 0x813fffc0; sets the word at 0x81054260 (first start) to 1, the word at 0x81061830 (top of the
firmware's RAM) to 0xa1400000 and the word at 0x81054264 to 0; sets the stack pointer to 0xa13fc000, uncached; calls the
main routine (0x81000370) with both arguments, and again whenever it returns. It does not touch Status.

SGI's data ends at 0x8105ffe0, and ours clears from there too. It skips what the link loaded above SGI's zero-initialised
data ([recomp](../../../recomp/README.md)).

## PROM restart (0x81000820)

No argument. Calls the flash's first instruction (0xbfc00000) with 7 and 0. Nothing in the firmware segment calls it or
holds its address.

## Boot action (0x81000848)

Takes a number from 0 to 7 and jumps through a table of eight addresses in its own code; a larger number returns. The
table is in SGI's data, so a translation that calls through it lands on whatever our image holds at those addresses.

| Action | Calls, in order |
|---|---|
| 0, 1 | tune 0 (0x81000994), start-up (0x81039ac0), the firmware's main loop (0x810000e0) |
| 7 | start-up, the main loop |
| 2 | the main loop |
| 3 | tune 1, halt (0x81000654) |
| 4 | tune 1, power-off (0x810006d4) |
| 5 | tune 1, restart (0x810006f4) |
| 6 | reboot (0x81000768) |

None of these calls is meant to return; SGI asserts and spins if one does.

**Divergence.** Ours spins without the assertion message. SGI passes the power-off whatever the tune left in the argument
register; ours passes 0.

## Call on a given stack (0x810163a0)

Five arguments: three for the function, the function, and a stack top (0: the current stack). Writes back and
invalidates the caches, calls the function with the stack 32 bytes under the top, with the function's own address as its
fourth argument, restores the stack and returns the function's value.

## Exception entry (0x810175c0, general vector)

The record is 0x200 bytes at 0x81061838; [spec-fw-exception-report](spec-fw-exception-report.md) has its words and the
frame layout (general register `n` at 4n). In order:

1. The interrupted `ra`, `at` and `v0` go to record words 0x3c, 0x08 and 0x0c.
2. For a breakpoint whose instruction is `break 1`, when the word at 0x80001010 is non-zero and the word 4 past what it
   names is non-zero, control goes to that address with the interrupted registers.
3. Kind 1 (record 0x20), EPC, Status, BadVAddr, Cause, the interrupted stack pointer, CacheErr and ErrorEPC go to the
   record.
4. Unless the nesting word (0x24) is 1, it is set to 1 and the frame at record word 0x48 (0: 0x81061a38, not stored back)
   gets the registers (`k0` and `k1` as 0xbad00bad and 0xbad11bad), HI, LO and the CP0 registers, the FP registers when
   Status.CU1 is set, and the watch registers and XContext except on PRId implementations 0x20, 0x21, 0x23, 0x27 and 0x28,
   which clear record words 0x150 and 0x154 instead.
5. With interrupts off and out of exception level, calls the dispatch (0x8101839c).
6. Restores from the frame that record word 0x48 names then, and clears the nesting word.

Not implemented by `recomp/hand`: the separate entries for the TLB vectors (kinds 2 and 4) and the cache-error vector
(kind 5, which runs uncached), and the vector stubs in low memory that reach the entry. The runtime's entry switches to
its own stack instead of the record's (word 0x44).

## Vector installation (0x810242b8)

SGI zeroes the record words at 0x34, 0x38 and 0x4c, copies 16 instruction words from its own vector code to each of
0x80000000, 0x80000080, 0x80000100 and 0x80000180, brings the caches up to date, and stores its handlers' addresses at
0x80001014, 0x80001018 and 0x810625b0 (the last uncached).

**Divergence.** Our image does not carry SGI's code, so each vector is four instructions of our own that jump to the
runtime's exception entry, the cache-error one through its uncached alias; the three address words name that entry too.
The TLB refill and cache-error kinds the record distinguishes are therefore not reported.

## Status and Cause swaps (0x81022b90, 0x81022bd0)

Each reads its CP0 register (Status, Cause), writes its argument there and returns what it held. The translation of both
loses the write and still passes the per-routine check, which does not compare CP0 writes.

## Instruction-cache line fill (0x81006640, R10000)

Takes an address. With the line size from 0x81060044, runs from its own uncached alias: TagHi 0, index-invalidate the
line, store each word of the line, read through the uncached window, as instruction data, then store a tag made of the
address (`(a << 3) >> 15 << 8 | 0x48`).

**Divergence.** SGI ANDs the address with whatever the caller left in `$9`, where the code around it computes the line
mask and never uses it. Compiled callers leave nothing predictable there, so ours uses the line mask.

## Secondary-cache tag set-up (0x81006830, R10000)

Takes an address. It sets the primary data tag for that address (0x81006728), then does cache operation 0x03 at the
address plus 1 and at the address (bit 0 picks the way), sets TagHi to 0x80000000 and TagLo to
`physical address >> 18 << 13 | 0xc00 | address & 0x3000`, and does operation 0x0b at the address. It uses the address
again after the call, in the register that passed it. The R10000 set-up (0x810062b0) puts its address in the word at
0x810600d4, and only the cache table listing (0x81004230) reads that word.

**Divergence.** SGI's routine stores `ra` a second time where it should load it, so it returns to the instruction after its
own call and repeats for ever, 0xb0 bytes further up the stack each time. Ours returns.

## Whole-cache invalidation (0x810058a0, 0x81005a40, 0x81006518, 0x81006d78)

None takes an argument. Each jumps to the uncached alias of its own body, then walks each cache by index through the cached
window: offsets from the size less one line down to 0, one operation per line at 0x80000000 plus the offset. The primary
instruction cache is index-invalidated (operation 0x00) and then the primary data cache written back and invalidated
(0x01). Sizes and line sizes are words in RAM:

| Cache | Size | Line size |
|---|---|---|
| primary instruction | 0x81060030 (one way: 0x81060064) | 0x81060044 |
| primary data | 0x81060034 (one way: 0x81060060) | 0x81060048 |
| secondary | 0x81060038 (one way: 0x81060068) | 0x8106004c |

| Routine | Installed for | Differences |
|---|---|---|
| 0x810058a0 | R5000 | primaries only, over their whole sizes |
| 0x81005a40 | R4000 with a secondary cache | also the secondary cache (0x03) when its size is not 0 |
| 0x81006d78 | the RM7000 (below) | 0x810058a0 with a `sync` before each operation |
| 0x81006518 | R10000 | one way's size; each index is operated on for both ways (address bit 0), then a cache barrier (0x14) at the index. The secondary cache is included when its way size is not 0. Each walk does at least one line. A barrier on the uncached body comes before the jump |

SGI's routines preserve the registers they use; compiled callers do not need that.

## Secondary cache set-up and sizing (0x81005b98)

Takes the Config word and runs from its uncached alias. When bit 17 is set there is no secondary cache and it does
nothing. Otherwise:

1. The line size is 4 shifted left by Config bits 23:22, stored at 0x8106004c, and one less at 0x8106005c and 0x81072130.
   **Inferred** from the R4000 manual: that field counts words, so the walk above steps four times as often as it needs to.
2. TagHi is set to 0 and the lines at 0x80000000 are index-invalidated in all three caches. TagLo is set to
   `0x80000000 >> 12 << 8` and index-stored (0x0b) as that line's secondary tag.
3. For each multiple of 512 KB above 0x80000000: write back and invalidate the primary data and secondary lines there,
   set TagLo to `address >> 17 << 13`, store it, then index-load (0x07) the tag at 0x80000000. Stop when the loaded tag is
   no longer below the one just stored: that address shares index 0, so its distance is the cache's size.
4. The size goes to 0x81060038.

A nop separates each TagLo write from the tag store using it, and two separate the tag load from reading TagLo. The routine
writes nothing to RAM between the two groups of stores, so nothing of its own is in the cache being set up.

## setjmp and longjmp (0x810464c0, 0x810464fc)

The buffer is 13 words: `ra`, `sp`, `fp`, `s0` to `s7`, `fp` again, `t9`. `setjmp` stores them and returns 0;
`longjmp(buffer, value)` loads them and returns from that `setjmp` with `value`, or 1 when it is 0.

## One doubleword load (0x81004d70)

Takes a pointer and returns the doubleword there, read by one 64-bit load, which the callers use on device registers.
The translated routine reads twice, one for each half, and o32 Rust splits a 64-bit volatile read into two words, so
ours is the runtime's `load64`.

## Write-buffer drain (0x81004dac)

Three doubleword reads, uncached, in order: 0xb4000008 and 0xb4000200 (memory controller), then 0xbf310008 (ISA
bridge). The values are unused; the reads are the effect, since each waits for the writes posted ahead of it.

## Cache set-up, R5000 (0x81005770) and R4000 with a secondary cache (0x81005cc0)

Both read Config and pass it to the primary cache decoder (0x81005b14), which records sizes and line sizes in RAM and
leaves its argument register as it found it. Both then use that word again: the set-ups depend on it, though the calling
convention does not promise it. Their caller leaves 0x8106003c in the argument register, which neither reads. Both
preserve `at`, `a0` and `t0` to `t2` for their caller; compiled callers do not need that.

The R5000 set-up stores half the data and instruction cache sizes (0x81060034, 0x81060030) at 0x81060060 and 0x81060064.
When Config bit 17 (no secondary cache) is clear and bits 21:20 are 0 to 2, the secondary size 512 KB shifted left by
them goes to 0x81060038 and 0x8106003c, its line size 32 to 0x8106004c, and 31 to 0x8106005c and 0x81072130. It then
copies 20 cache routine pointers into place (0x81005c8c), fills the 10 words at 0x810600c8 with the empty routine
(0x81005e20), and installs 0x810058a0 at 0x810600f0, 0x81005950 at 0x810600f4 and 0 at 0x81060070.

The R4000 set-up initialises the secondary cache from the same Config word (0x81005b98), copies 30 routine pointers,
and installs 0x81005a40 at 0x810600f0, 0x81005d48 at 0x810600f4 and 1 at 0x81060070.

## Cache set-up, RM7000 (0x81006b0c)

No argument that it reads; the caller leaves 0x8106003c there, as for the two above. Passes Config to the primary cache
decoder (0x81005b14) and stores a quarter of the data cache's size (0x81060034) at 0x8106006c. From its uncached alias:
TagHi and TagLo 0, Config bit 3 (secondary cache) set, index store tag (0x0b) on the 256 KB of lines at 0x80000000 in
steps of 32, then bit 3 cleared. Back in cached space it clears bit 12 (tertiary cache) and reads Config again: with bit
31 clear, 0x40000 goes to 0x81060040 and 32 to 0x81060050; with bit 17 clear, the secondary size 512 KB shifted left by
bits 21:20 goes to 0x81060038 and 0x8106003c, its line size 32 to 0x8106004c, 31 to 0x8106005c and 0x81072130, and 0 to
0x81060070. It then copies 20 cache routine pointers into place (0x81005c8c), fills the 10 words at 0x810600c8 with the
empty routine (0x81005e20), and installs 0x81006a4c at 0x81060078, 0x81006aac at 0x810600a0, 0x81006d78 at 0x810600f0
and 0x81006e24 at 0x810600f4.

**Unrun.** No test bench has an RM7000, so this one is checked against its reading only.

## Register reads (0x8104100c, 0x81041014)

No argument. 0x8104100c returns the address its call returns to (`ra`); 0x81041014 returns its caller's stack pointer.
Each is the return with the register move in its delay slot. Nothing in the firmware segment calls either or holds its
address.

## 64-bit division of numbers up to 2^53 (0x810482b0)

Arguments: where the quotient goes, where the remainder goes, the dividend and the divisor, each number as its high and
low words. The four 64-bit division routines call it when the divisor is at least 0x10000 and neither number is above
2^53. SGI divides in double precision with the FPU set to round toward zero; its other path is for numbers that do not
fit a double, which the callers never pass. A translation without the rounding mode rounds to nearest: 0x18000 / 0x10000
gives 2. Ours divides in integers.

**Divergence.** SGI's code writes each double as two single registers, which needs Status.FR clear. The PROM runs with it
set, and then, under Unicorn, SGI's 0x18000 / 0x10000 gives 0. With it clear SGI's results and ours are the same.

## Loads that need no hand-written routine

The other loads into register 0 in this image are a header word inside the entry routine (0x81000040), one read of a RAM
word in the console output routine (0x8100a074), and byte loads in two post-1 register tests (0xbfc05464 and an
unreferenced copy at 0xbfc07354) that the translator keeps.
