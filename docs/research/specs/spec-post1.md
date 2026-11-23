# O2 PROM `post1` segment (4.18): what it does, in order

Reviewed against the shipped segments; the reviewed pages are in the chips repository, platforms/ip32/prom-sloader.md and prom-post1.md (commit 501222cc).

Proposed text for `platforms/ip32/prom-post1.md`. Written from the shipped 4.18 segment (sha256
`3c6959b2d398...`, flash `0xbfc04400`, `0x4d44` bytes) and from request traces of it on QEMU's `o2`
(R10000 offering). A rebuild written from this description made the same device, CP0, cache
and synchronisation requests, in the same order, as the stock segment from reset to the serial menu,
and the same RAM stores outside the stack page and the RAM copy of the diagnostic (below). Addresses
are flash addresses (`0xbfc04400` + offset) unless a RAM address is named. Grades: **established** =
read in the instructions and seen in the trace; **observed** = seen in the trace only; **inferred** =
what a register or value means. QEMU trace results are model behaviour, not hardware. 4.8's `post1` is `0x4c34` bytes (its differences are at the end).

## Segment

`SHDR` header at `+0x08`, length `0x4d44` at `+0x0c`, name length 5, version length 3, type byte 1,
name `post1`, version `1.0`, header balance word at `+0x3c`; the last word (`0xbfc09140`) balances the
body. The first word is a branch to `0xbfc04448`, the entry point. The segment holds, in order: the
entry function and the helper code around it (`0xbfc04448` to `0xbfc06fd0`), then `0x2150` bytes of
the power-on diagnostic that the code copies to RAM and runs there (`0xbfc06fd0` to `0xbfc09120`),
then `0x20` bytes of data and, at `0xbfc09140`, the balance word. The code and the diagnostic hold printing code,
strings ("Bank%d = %dM", "pass 1: Copy bootstrap", "This is the end of post1", and the test names
`mem_scache1` to `mem_scache10`, `pcache_init`, `scache_init`, `mem_init` and their `*_verify`
routines), a UART loopback test. **Established:**
every print call is an empty function in this build, so none of the text is ever written to a console
(the serial transcript from reset to the menu holds none of it). Of the diagnostic's tests only the
UART test is in the table the diagnostic walks (see below); the memory tests are never entered.

## Calling convention and return (established)

The first-stage loader calls the entry with `a0` = the start reason, `a1` = the firmware segment's
address in flash, `a2` = the battery-RAM reset counter read as a signed byte, with the stack in the
data-cache-resident page at `0x80000000` to `0x80001000` and Status as the loader left it
(`0x34410080`: BEV, KX). It returns 1 when it cannot go on (the firmware segment is not a load map, a
chunk is refused, the word sum is wrong, or the diagnostic damaged the saved stack pointer); the
loader then clears the lamps and falls into its serial recovery loader. Otherwise it jumps to the
firmware's entry, `0x81000000`, with `a0` = the start reason and `a1` = the battery byte, and does
not return. Failures that SGI's code does not report (memory missing in bank 0, a bad first-page test)
blink the lamps forever instead of returning.

## Steps, in order (established; R10000 offering seen)

1. **Memory sizing** (the function at `0xbfc05ad4`). Clears bit 0 of the 64-bit CRIME control register
   `0x14000008` (ECC off: a read, then a write). Then for each of eight banks, bank `n` at virtual
   address `n * 0x08000000` in KUSEG: set PageMask `0x01ffe000` (16 MB pages), write TLB entries 0 to 3
   mapping four pages 32 MB apart (EntryHi = bank address + `i * 0x02000000`, EntryLo0 =
   ((`0x40000000` + that address) `>> 6`) | `0x17`, EntryLo1 = EntryLo0 + `0x40000`, Index = `i`); write the bank-control
   doublewords of this bank and every later bank (`0x14000208 + 8*i`) with `((address >> 25) & 0x1f) |
   0x100`; write the eight-byte patterns (the address in the low half and its complement in the high
   half) to bank + `0`, `0x01fffff8`, `0x02000000`, `0x07fffff8`; write zero to bank + 16, 24, 32; read
   the four back in that order. The bank is a **32 MB part** when the reads of `0` and `0x02000000` both give
   the pattern of `0x02000000` and those of `0x01fffff8` and `0x07fffff8` both give the pattern of
   `0x07fffff8` (the upper half's writes wrapped onto the lower); a **128 MB part** when every read
   gives its own pattern; otherwise empty. An empty bank 0 prints nothing and blinks the lamps forever
   (set bits 5:4 of `0x1f310008`, then wait 500,000 ticks of the MACE timer and toggle, for ever). An
   empty bank anywhere else is recorded. Each bank's control doubleword is read back once, after
   classification (not for an empty bank 0). After each bank the four TLB entries are read back one
   at a time (`tlbr`) and rewritten with the valid bit of both EntryLo values cleared. After bank 7 the
   control registers are reprogrammed so the memory is contiguous: every 128 MB part in bank order
   first (`((total >> 25) & 0x1f) | 0x100`, total += `0x08000000`), then every 32 MB part
   (`(total >> 25) & 0x1f`, total += `0x02000000`), then every empty bank copies bank 0's current value
   (and bank 0's register is read once more after each such write). The function ends by unmapping the
   TLB entries again and returns the total. **Observed:** the model reports eight 128 MB banks
   (`0x100` to `0x11c` in `0x14000208` onward).
2. **Memory transfer engine clears memory** (function at `0xbfc061f0`, called with address
   `0x40000000` and length `0x8000`). Only when the CRIME identification register (`0x14000000`) low
   nibble is non-zero. The engine's page table (at `0x15001700`, four doublewords) is loaded from the
   page numbers of the span (high word `0xffffffff`, low word `0x80000000 |` the second page number), at most
   `0x20000` bytes at a time, after waiting for free queue slots (**inferred**: the engine's status word at
   `0x15004000` holds the used-slot count in bits 24:18; the wait is a short timed loop on the CRIME timer,
   zeroed first). Then the start and end addresses (`0x15003030`, `0x15003038`), a fill value of `0` (`0x15003018`), a
   byte mask of `0xffffffff` (`0x15003008`) and the command `0x11` (`0x15003800`), then one read of the
   status word. **Observed:** the model's engine status reads `0x1e000000`, `0x1e004104` and `0x1e009249`.
   The fill value is 0, so the call clears memory as its name says.
3. **First-page test and stack move** (function at `0xbfc0518c`, called with address 0 and length
   `0x1000`). Through the uncached alias of physical RAM `0` to `0x1000`: for each of the four doubleword
   offsets `0x18`, `0x10`, `0x08`, `0` and each of 64 bit positions, write a walking one (bit 0 first), read
   the CRIME identification register, read back and compare; the same with a walking zero. Then, for each word in turn,
   `0x5a5a5a5a` is written to it and its complement to the next word (the last word's neighbour wraps to
   the first), and the word is read back and compared with `0x5a5a5a5a`. Then every doubleword is filled with its own address
   in the high half and the complement in the low half, checked back, inverted in place, and checked again
   inverted. Any mismatch blinks the lamps forever, as for bank 0. After the test the 0x1008 bytes at
   `0x80000000` (the cache-resident stack and the word above it) are copied to the same offsets in
   uncached RAM (`0xa0000000`), the stack pointer is saved in `0xa0001008` and the stack pointer is
   switched to its uncached RAM alias.
4. **Cache and TLB initialisation** (function at `0xbfc06b28`, which calls the routine at
   `0xbfc06740`): the same instruction sequence the first-stage loader runs (see the loader page),
   including its R5000, RM52xx and RM7000 variants selected by PRId bits 15:8 (`0x23`, `0x28` and `0x27`).
   Its first call here discards the cached stack contents, so the stack is DRAM from now on.
5. **Diagnostic copy** (function at `0xbfc060f8`): clears CRIME control bit 0 again (read, write), copies
   seven words (a doubleword copy loop, its return and the delay-slot nop) from `0xbfc04fc4` to `0xa0010000`,
   runs them at `0x80010000` to copy `0xbfc06fd0` up to `0xbfc09120` (exclusive) into `0xa0004000`, and calls
   `0xa0004000`. Why SGI copies the stub to RAM and runs it there is **unknown**.
6. **The diagnostic** (RAM, entered at `0xa0004000`; 0x2150 bytes, flash `0xbfc06fd0`): calls a
   table-walking function at `0xa000542c` that runs a prepare routine, a test, the prepare routine again, and
   the table's second entry (which only returns -1), then one more prepare routine; and returns 1.
   - **Prepare** (`0xa000528c`): clears Status bit 0 (interrupt enable); zero to the CRIME doublewords
     `0x14000200`, `0x14000018`, `0x14000020`, `0x14000028`, `0x14000050`; PageMask 0; writes TLB entries `0` to `n-1`
     (n = 48 for PRId family `0x23`, else 35) with EntryHi = `i * 0x2000`, EntryLo0 = `0x15 + i * 0x80`, EntryLo1
     = EntryLo0 + `0x40` (the valid bit is clear, so every entry is invalid); then over the primary data cache
     (size `0x1000 << Config[8:6]`) in 32-byte steps from `0x80000000`: index-invalidate (`cache 0`), TagLo :=
     (address `>> 12`) `<< 8`, index-store-tag (`cache 9`); then if Config bit 17 is set, Config bit 12
     is set, `cache 3` at `0x80000000` is run and bit 12 is cleared.
   - **UART test** (`0xa00042c0`): writes zero to the MACE ISA ring register (`0x1f310000`) to release the
     ISA bus; runs a scratch-register test of the two UARTs (`0x1f390000` and `0x1f398000`, one byte per
     register on the last lane, registers `0x100` apart): write `0x55`, read the other port's scratch register,
     read back; write `0xaa` and likewise; then `0xf0` and `0x0f` with the same cross-reads; then a read of
     each of registers 0 to 6 of the port; the same for port B, except that its last pattern is `0xf0` again,
     not `0x0f`. A failure sets one of four bits in a result;
     any non-zero result lights the lamps (`0x20`, a wait of about 0.96 s on the MACE timer, `0x30`) and the test goes on. Then each port in turn
     (`0xa0004494`) goes into modem-control loopback: DLAB, scratch register `0x18`, divisor 12, 8N1, FIFO
     enable 1, interrupt enable 0, modem control `0x13`; drains up to 32 stale received bytes; then sends
     bytes 0 to 254 one at a time (polling the transmit-empty bit with up to 10,000 waits of 100 timer
     ticks, collecting any received byte after each send); waits 10,000 ticks; collects what is left (each
     extra byte after a wait); and checks that the first three bytes received are 0, 1, 2 and the rest
     follow the counting sequence. The result is 0, or `0x100` plus the index of the first wrong byte, or `0x200` for
     a port number other than 1 and 2. A port-A failure lights `0x20`, waits about 0.96 s, writes `0x30`; a port-B failure
     lights `0x20` twice. **Observed:** 255 bytes in and out of each port, and every wait ends at the
     first poll.
   - The memory tests named in the strings (`mem_scache1` to `10`, `pcache`, `scache`, `mem_init` and the
     `verify` routines) are never reached: the table has two entries.
7. **Firmware load** (`0xbfc04448`, after the diagnostic returns): checks that the saved stack pointer
   (`0xa0001008`) equals the uncached form of the stack pointer, clears bits 5:4 of `0x1f310008` (read, write) and
   reads the load map: the firmware segment's type byte (`+0x12`) must be 3, CRIME `0x14000200` is zeroed,
   and records of `{address, length}` follow from segment `+0x40`. For each record: unless it is the first, add
   the record's two words to a running sum; length 0 ends the list; the record is refused (the entry returns 1) when the address or the length is not a multiple of 4, or when the previous chunk's end (for the
   first chunk, the type byte, 3), masked to 29 bits, is below the stack page's start and the chunk's start is above
   the stack page's end, or the same test against `0xbfc0456c` to `0xbfc04780` (a range of this segment); otherwise the
   chunk is copied to `address | 0xa0000000`, 16 bytes at a time, adding every word to the sum. The final
   record's address is the entry point and the word after the record (at `+8`) joins the sum, which must be zero. Then
   Config bits 2:0 := 3 (cached), cache and TLB initialisation again, and the jump.

## Failure paths (instruction-level runs, not seen on the model)

Run under an instruction-level emulator against a scripted board, the stock segment does this
(the rebuild matched it request for request in every case): a bank 0 with nothing in it blinks the
lamps (`0x30`, `0`, `0x30`, ...) with no return; a stuck bit in the first page, whichever test finds it, does the
same; a 32 MB or an empty bank 1 or 2 changes only the bank-control writes and the RAM-store pattern
(**inferred** from the instructions: the model has no such bank); a CRIME identification register
with a zero low nibble skips the engine; the R5000, RM52xx and RM7000 families take the short cache
paths (`cpu-r5000`, `cpu-rm52xx` and `cpu-rm7000` in `post1/tests/harness-fixtures.json`: shipped code
run under Unicorn, what the code does; not hardware or QEMU); a firmware
segment whose type byte is not 3, with an unaligned address or length, or with a bad word sum returns 1 (the bad
sum only after the chunks are copied). A UART that fails the scratch test or an echo test lights
the lamps (`0x20`, then `0x30`; port 2: `0x20`, `0x20`, `0x30`) and the boot goes on. **Established by the
run:** port 2's loopback passes even when nothing echoes, if port 1 passed just before, because
port 2's receive buffer is the stack array port 1 filled and nothing clears it. The overlap test refuses a chunk only when its
physical start is above `0x1fc04780` and the previous chunk ended below `0x1fc0456c`; its stack-page half never
fires (the page's lower bound is 0 here), so a chunk lying over the stack page is not refused.

## Unknowns that remain

- What the engine's status bits mean beyond the used-slot count.
- Which of the four scratch-test failure bits is which beyond the pattern that failed (they all give the same lamp pattern).
- How the R5000, RM52xx and RM7000 branches (in both cache initialisations, the diagnostic's prepare routine and
  the cache-op helper at `0xbfc050bc`) behave on hardware; the Unicorn runs of them are shipped code (what
  the code does; not hardware or QEMU), and the QEMU run is R10000 only.
- The 128 MB / 32 MB / empty bank classification on real memory; the model reports eight 128 MB banks.
- The overlap test's intent: it refuses a chunk only when the previous chunk ended below a range *and* this chunk
  starts above it, which looks inverted.

## 4.8 differences

The 4.8 segment is `0x4c34` bytes, sha256 `ce7988abe296...`. It is the 4.18 code with: CPU families reduced
to "R10000 family or not" (`PRId` family `9` takes the R10000 path in the cache and TLB initialisation; the `0x23`, `0x27` and `0x28` tests and the RM7000 path are absent, so an R5000 takes
the R5000 path as before and an RM7000 takes it as well); the data offsets shifted with the missing code;
nothing else, by an instruction-level comparison after address normalisation. In the 4.8 cache-op
helper, `cache 0x15` sits in a delay slot and always runs; only `cache 0x17` depends on family 9.
