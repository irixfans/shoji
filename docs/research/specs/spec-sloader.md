# O2 PROM first-stage loader (`sloader`, 4.18): what it does, in order

Reviewed against the shipped segments; the reviewed pages are in the chips repository, platforms/ip32/prom-sloader.md and prom-post1.md (commit 501222cc).

Proposed text for `platforms/ip32/prom-sloader.md`. Written from the shipped 4.18 segment (sha256
`3c8276ac1c5e0ebf4989bdcf4fde341d2bc9e202b33cba0816fc7e0547408c90`, flash `0xbfc00000`,
`0x4000` bytes) and from request traces of it on QEMU's `o2` (R10000 offering): the reset-time
behaviour below matched, request for request, by a rebuild that was written from this description. Addresses are flash addresses. 4.8's loader
was not read for this page (**unknown** how it differs). Grades: **established** = read in the
instructions and seen in the trace; **inferred** = what a register or value means. QEMU trace results are model behaviour, not hardware.

## Segment

`SHDR` header (`+0x08` magic, `+0x0c` length `0x4000`, `+0x10` name length 7, version length 3, type
byte 1, `+0x14` name `sloader`, `+0x34` version `1.0`, `+0x3c` balance word, last word of the
segment balances the body). The first word is a branch to `0xbfc00048`, which branches to the
reset code. The segment ends with the data the code reads: two segment names, a descriptor of the
flash window, a table of serial line rates and the loader's strings. Code and data above the
reset block are ordinary compiler output; the reset block, the vectors, the cache routines and
the five ARCS routines are hand-written assembly.

## Addresses other code depends on (established)

| Address | What |
|---|---|
| `0xbfc00000` | reset vector |
| `0xbfc00100` | re-entry with a reason code in `a0` and the caller's target address in `t9` |
| `0xbfc00200`, `0x280`, `0x300`, `0x380` | boot-exception vectors (TLB refill, XTLB refill, cache error, general): with `s8` zero, spin after reading Status, Cause, CacheErr and EPC into `t0` to `t3`; otherwise `jr s8` with `a0` = 0, 1, 2, 3 |
| `0xbfc015f0`, `0x161c`, `0x1648`, `0x1674`, `0x16a0` | five routines the firmware patches into ARCS slots: `0xbfc015f0` into slot 7 (EnterInteractiveMode) with `a0` = 2, `0xbfc0161c` into slot 3 (Halt) with `a0` = 3, and `0x1648`, `0x1674`, `0x16a0` into slots 4 to 6 with `a0` = 4 to 6 (names inferred). Each calls `0xbfc00100` with `a1` = 0 and `t9` = `0xbfc00100` |

The firmware also calls `0xbfc00100` with reason 7 (`0x81000348`) and goes to the reset vector
`0xbfc00000` from `0x81000830`. Apart from those two, nothing in `post1` or the firmware names an address in this segment as a branch target (a scan of both for
`jal` and for `lui`/`ori` pairs; one data word at `0x81054f58` holds the flash base). In a cold boot to the
serial menu the stock run enters no loader block after handing over (observed).

## Cold reset (established, R10000 offering order)

1. Read the 64-bit CRIME control register `0x14000008`. If Status bits 20:19 are both set, or the
   control register's bits 13:12 equal 3, take the warm path.
2. Clear all 31 general registers and the low word of all 32 floating-point registers (`mtc1` writes
   only the low word, so the high words keep their values; Status is set to `0x24000000`, CU1 and FR,
   for the FPU writes, FCSR cleared, then the old Status put back).
3. Write the eight bytes of `$t9` (zero on reset), low byte first, to the clock chip's battery RAM
   bytes `0x37` to `0x3e` through the MACE ISA window (`0x1f3a0007 + 0x100*n`), one byte each. Bytes
   `0x3b` to `0x3e` are always 0 (the shifts are 32-bit `srl`).
4. Clear bits 5:4 of the 64-bit ISA miscellaneous register `0x1f310008` (read, write).
5. If Status.BEV is set (power-on and soft resets): read battery byte `0x3f`, write it back plus
   one, and if Status.SR is clear write LLAddr := 0 (the start reason 0). If SR is set the byte is
   read once more and the reason stays what the registers hold, zero.
   If BEV is clear (re-entry from the firmware): Status := `0x400000`; reasons 2 to 7 continue,
   reason 1 blinks slowly, reason 0 or any other blinks fast.
6. Status := `0x34410080` (CU0, CU1, FR, DE, BEV, KX); Config.K0 := 3 with the other bits as read;
   Cause, PageMask, WatchLo and WatchHi := 0.
7. Write 6 to each UART's FIFO control register (`0x1f390207`, `0x1f398207`); write `0x400` to
   the four serial DMA control doublewords `0x1f318000`, `0x1f318020`, `0x1f31c000`,
   `0x1f31c020`; write 1 then, after 256 loop passes, 0 to the ISA ring base `0x1f310000`.
8. Initialise the caches and TLB (below), then the stack in cache (below), then call the loader main
   (below) with `a0` = the start reason and `a1` = battery byte `0x3f` read as a signed byte.

## Re-entry (established)

`0xbfc00100`: LLAddr := `a0`; store `a0` as a doubleword at CRIME `0x14000270`; store zero at
CRIME `0x14000200`; then run the reset sequence from step 3 with `t9` as the caller left it, so the
battery bytes `0x37` to `0x3a` record the caller's `t9`: `00 01 c0 bf` when called through
the slots (`0x3b` to `0x3e` stay 0). (CRIME `0x200` is the memory controller control word and `0x270` the ECC replace register in
the CRIME census; why a reason goes there is **unknown**.)

## Warm path (established, not seen in a run)

First time (LLAddr not `0x7d83`): LLAddr := `0x7d83`; store ErrorEPC at `0x8000040c` and Status at
`0x80000404`; Status := `0x34410080`. Always: read the CRIME timer `0x14000038`, add `0x07f28008` and poll
it until it passes that (a delay of about 2 s: the CRIME timer ticks at 66.67 MHz and the constant is 2 s of ticks); if the word at
`0x80000400` equals `XFER` (`0x58464552`) jump to the address in the word at `0x80000408`; otherwise
blink fast. What writes `XFER` is **unknown**; the NT plan notes that NT's start-up overwrites the word
at `0x400`.

## Blink loops (established; the pattern's meaning is inferred)

Forever: store `0x400` (slow, reason 1) or `0x800` (fast) to CRIME control, then toggle ISA misc bits
5:4 (read, xor `0x30`, write) and wait. The wait is a countdown whose `addi` leaves the register at -1
rather than unchanged, so it still ends after one pass. Both
patterns therefore toggle as fast as the loop runs (**inferred** from the instructions; not seen).

## Cache and TLB initialisation (established; R5000 and RM7000 branches are shipped code run under Unicorn, what the code does, not hardware or QEMU)

CPU family from PRId bits 15:8: `0x23` and `0x28` the R5000 and RM52xx, `0x27` the RM7000, any other
value the R10000 family. All write PageMask := 0 and TagHi := 0 first.

- **R10000 family** (seen): TLB entries 63 down to 1, entry `i` with EntryHi = `0xffffffffa0000000` |
  (`0x10000000` less `0x2000` per step from entry 63), EntryLo0 = EntryLo1 = (that address >> 12) << 6
  | `0x11`, written by `tlbwi` (index 0 is not written). Then zero TagHi, TagLo, the ECC register and
  run `cache 8` (index store tag, primary instruction) over 256 lines of 64 bytes, both ways (byte
  offsets `+0` and `+1` from the line); the same zeroing and `cache 9` over 512 lines of 32 bytes, both
  ways; the secondary size from Config bits 18:16 (`0x80000 << n`, a value of 6 or more hangs);
  `cache 0xb` over the secondary cache in 64-byte steps from the top of its first half down, both
  ways (the code means to test Config bit 13 for a 128-byte line but tests a bit of the size, so the
  step is always 64); then, with the three registers zeroed again, `cache 0x1d` and `cache 0x1c` over
  the first 16 KiB in steps of 4 bytes, and `cache 0x1f` over the secondary cache's first half in
  steps of 16 bytes, each at both `+0` and `+1`. The R10000 path runs at least 17,920 cache
  operations.
- **R5000 and RM52xx**: 47 TLB entries (47 down to 1) in the cached half (EntryHi base
  `0xffffffff80000000`); Config.SE cleared; index-invalidate (`cache 0`) over the primary
  instruction cache (`0x1000 << Config[11:9]` bytes, 32-byte lines, from the top down), then
  index-store-tag (`cache 9`) over the data cache (`0x1000 << Config[8:6]`), each with TagLo =
  (`0x10000000` + offset) >> 12 << 8.
- **RM7000**: as the R5000 with Config bits 12 and 3 cleared and the data-cache tag written to TagHi.

## The stack in cache (established)

4 KiB at `0x80000000` is made to behave as RAM before any DRAM is usable, then filled. Per family:
R5000 and RM52xx: TagHi := 0, then for each 32-byte line `TagLo := 0xc0`, `cache 9`. RM7000: the same with
TagLo `0xc0` and TagHi 0 each line. R10000: the secondary line size (64, or 128 if Config bit 13) from Config; per
line from `0x80000000` through `0x80001000` (the loop runs once past the top) `TagLo := 0xc00 | (address
& 0x3000) >> 5` and `cache 0xb`; then TagHi := `0x40000000`, TagLo := `0xc8`, one `cache 9` at
`0x80000000` (the loop that should cover the whole area runs one pass). The area is then filled with
doublewords from the top down to `0x80000008`, each holding the complement of its own address. The model serves the area as a
device (`r10k-staged-lines`), so its traffic appears as device requests. The stack pointer is
`0x80001000`.

## Loader main (established)

1. Find `post1`: the first segment of that name whose body sum is good (finder below).
2. Find `firmware`: the first segment of that name, **without** a body sum.
3. Clear bits 5:4 of ISA misc as two 32-bit accesses (read `0x1f310008`, read `0x1f31000c`, write the
   high word back unchanged, write the low word with bits 5:4 cleared).
4. If both exist, call `post1` (the segment base, whose first word skips its header) with the start
   reason, the `firmware` segment and the battery byte. If it returns zero go to the fallback; if it
   returns anything else, clear the lamps once more, then the fallback. If either is missing, clear the
   lamps again and enter the fallback. The fallback is called again whenever it returns.

## Segment finder (established; answers recorded for 13 generated images)

A window `{base 0xbfc00000, end 0xbfc80000, step 0x100}`. A header is valid when its address is a
multiple of the step, `+8` reads `SHDR`, the length at `+0xc` is a multiple of 4, and its sixteen
header words sum to zero. The next segment after one at `a` is the first valid header at or after
`a + length` rounded up to the step (an invalid header is skipped in steps); a valid header with a
zero name length ends the list; running off the window ends it. A name matches when the lengths
agree and the bytes are equal. The body sum covers the words from `+0x40` to the length rounded up
to a word and must be zero. A length under `0x40` makes the stock sum loop run until the address wraps.

## Serial recovery loader

See the separate section appended by the translation of the fallback.

## Unknowns that remain

The meaning of the CRIME writes at re-entry; what writes `XFER`; how the R5000 and RM7000 branches behave
on hardware (Unicorn runs of the shipped code are not hardware or QEMU); whether the blink loop's `0x400` and `0x800` CRIME
stores reset real hardware (they are the CRIME soft-reset and cold-reset stores the kernel uses); the
4.8 loader.
