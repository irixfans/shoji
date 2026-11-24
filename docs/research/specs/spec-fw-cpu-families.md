# O2 PROM `firmware` segment (4.18): the cache set-up of the R4000/R4400, R4600/R4700, R5000/RM52xx, RM7000 and R10000 families

Reviewed against the shipped segment; the reviewed pages are in the chips repository, platforms/ip32/prom-firmware-*.md (commit 41f1dda3).

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`). The R10000 path is also seen in the stock request trace on
QEMU's `o2`. The other families never run in the stock boot: everything about them was read in the instructions and reproduced by running
the stock routines under Unicorn on scripted CP0 answers. Addresses are run-time addresses. Grades: **established** = read in the instructions and
reproduced by running the stock routine under an emulator against recorded inputs; **observed** = seen in the trace only; **inferred** = what a
register, value or name means; **not run** = read in the instructions, never executed. 4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{cache_select,cache_config_decode,cache_op_stubs,cache_r5000,cache_r46xx,cache_r4x00,cache_rm7000,cpu}.rs`.
This extends spec-fw-cpu.md (start-up order, the R10000 set-up and FlushAllCaches).

## Dispatch (`0x810040c0`; established)

The family byte is PRId bits 15:8 after the rewrite below. The routine reads PRId twice (`0x81004e04`: one read is returned, the second decides the
rewrite): when the second read's implementation byte is 0x28 (RM5200/RM5271) the result is the first read's low byte with 0x2300 on top.
The dispatch first clears fifteen cache variables, then jumps through a table of 36 entries (families 4 to 0x27):

| family byte | initialiser | CPU |
| --- | --- | --- |
| 0x04 | `0x81005cc0` | R4000, R4400 |
| 0x09, 0x0e | `0x810062b0` | R10000, R12000 |
| 0x20, 0x21, 0x22 | `0x81006170` | R4600, R4700, a third implementation |
| 0x23 | `0x81005770` | R5000 (RM5200 and RM5271 read as 0x23) |
| 0x27 | `0x81006b0c` | RM7000 |

Every other value falls through to the unsupported path: `printf("Not supported CPU type. PRid<impl>=0x%x\n", family)` (the printf of the
libc-io group, `0x810442dc`), then the assertion `assert_fail("IMPOSSIBLE", "cache_mi.c", 233)` (`0x81003f5c`, module assert-panic, which formats
"assertion failure (...) in file ... at line ..." and calls panic). The assertion does not return in the firmware; the rebuild's dispatch calls the
same two routines. After any arm the ready flag (`0x81055030`) is set to 1.

## State (established)

Words at `0x81060030` unless noted; a name in capitals is the Rust static.

| address | name | meaning |
| --- | --- | --- |
| +0x30, +0x34, +0x38 | ICACHE_SIZE, DCACHE_SIZE, SCACHE_SIZE | sizes in bytes |
| +0x3c | SCACHE_SIZE_COPY | second copy of the secondary size, which the configuration tree reads; the R4000 initialiser never sets it |
| +0x40 | TCACHE_SIZE | RM7000 only: 0x40000 (see below); read by the configuration tree builder |
| +0x44, +0x48, +0x4c | ICACHE_LINE, DCACHE_LINE, SCACHE_LINE | line sizes |
| +0x50 | TCACHE_LINE | RM7000 only: 0x20 |
| +0x54, +0x58, +0x5c | ICACHE_MASK, DCACHE_MASK, SCACHE_MASK | line less one; the one-instruction routines clear these bits of their argument |
| +0x60, +0x64, +0x68 | DCACHE_HALF, ICACHE_HALF, SCACHE_HALF | half of the data, instruction (the R10000 uses the data size again), secondary size: where the flush loops of the R10000 start |
| +0x6c | WAY_STRIDE | RM7000: the data cache size over four, the offset between its ways |
| +0x70 | CACHE_KIND | 0 R4600/R4700/R5000/RM7000, 1 R4000/R4400, 2 R10000; the range write-back visits the secondary cache only when it is not 0 |
| `0x81072130` | the heap's DMA alignment mask | set to the last line size less one that an initialiser stored |

The routine table is 32 words at `0x81060078`: slots 0 to 29 are the cache operations in the order of the default table, slot 30 (`0x810600f0`) the
flush-all routine (called with 0), slot 31 (`0x810600f4`) the probe (an address in, 1 or 0 out). The rebuild keeps the table as 32 addresses
(`CACHE_TABLE`); the host test names the routines.

## Default operations (`0x81005e20` to `0x81006170`; established, read; two run in the stock boot)

`cache_op_nop` is a return. The other 21 stubs are alike, 40 bytes each: mask the argument with the complement of one line mask (instruction, data or
secondary), issue one `cache` instruction on it, return. In table order: instruction index invalidate (0x00), index load tag (0x04), index store tag
(0x08), hit invalidate (0x10), fill (0x14, twice); data index write-back-invalidate (0x01), load tag (0x05), store tag (0x09), create dirty exclusive
(0x0d), hit invalidate (0x11), hit write-back-invalidate (0x15, twice); secondary index write-back-invalidate (0x03), load tag (0x07), store tag
(0x0b), create dirty exclusive (0x0f), hit invalidate (0x13), hit write-back-invalidate (0x17, twice), hit set virtual (0x1f). The default table is
slot 0 index invalidate I, 1 load tag I, 2 store tag I, 3 nop, 4 hit invalidate I, 5 and 6 fill I, 7 to 9 nop, 10 to 16 the data stubs above in order,
17 to 19 nop, 20 to 27 the secondary stubs in order, 28 and 29 nop. The SCSI code's range write-back calls slots 15 and 25 (below).

## Shared steps (established)

**Primary cache decode** (`0x81005b14`, used by R4000, R4600/R4700, R5000, RM7000; not run on the R10000): instruction size `0x1000 << Config[11:9]`,
line 32 when Config bit 5 is set else 16, mask line less one; data size `0x1000 << Config[8:6]`, line 32 when bit 4 is set else 16, mask line less one,
and the DMA alignment mask set to the data mask.

**Table loader** (`0x81005c8c`): copies the first N entries of the default table. **Nop fill**: ten slots from slot 20 (or, in a branch of the R10000
initialiser that cannot run, from slot 5) are pointed at `cache_op_nop`.

## R5000 and the RM52xx (`0x81005770`; established)

Config is read once. After the primary decode: DCACHE_HALF = data size / 2, ICACHE_HALF = instruction size / 2. Secondary cache (Config bit 17
**clear** and Config[21:20] at most 2): size `0x80000 << Config[21:20]`, stored in both size words; line 0x20, mask 0x1f, DMA alignment mask 0x1f. A
field of 3 sets no secondary cache. The default table's first 20 slots are loaded, slots 20 to 29 are nop, slot 30 is the flush-all (`0x810058a0`), slot 31
the probe (`0x81005950`), CACHE_KIND is 0. The meaning of Config bit 17 and the field is as SGI's code reads them (**inferred**).

**Flush-all** (`0x810058a0`; **established**, not run in a boot): saves five registers, jumps to the uncached alias of its own body and walks the instruction cache
from the top index down by one line, `cache 0x00` on `0x80000000 | index` each; then the data cache the same way with `cache 0x01`. It loads the secondary
size and line but never flushes it. No `cache` operand is an address of the routine, so it needs no fixed address (the R10000's does, see
spec-fw-cpu.md).

**Probe** (`0x81005950`; not run in a boot, no caller found): `cache 0x05` (data index load tag) at the argument with the data mask cleared, then TagLo
is read. It reports 1 when TagLo[7:6] is not 0 and TagLo[31:8] equals the argument's bits 28:12 (`(a << 3) >> 15`). Otherwise the same is tried at the
index OR-ed with the data half (the other way) and, if that misses too, it reports 0.

## R4600, R4700 and the 0x22 implementation (`0x81006170`; established)

As the R5000 without a secondary cache: decode, the two halves, 20 default slots, nop fill, the R5000's flush-all and probe, CACHE_KIND 0.

## R4000 and R4400 (`0x81005cc0`; established)

Config is read once and kept in the argument register through three calls: the primary decode, the secondary-cache probe (`0x81005b98`) and the table loader
for 30 slots. Slots 30 and 31 are `0x81005a40` (flush-all) and `0x81005d48` (probe), CACHE_KIND is 1. No half-size words are set.

**Secondary cache** (`0x81005b98`, body `0x81005bb0`): when Config bit 17 is set nothing happens. Otherwise the line size is stored as `4 << Config[23:22]`
(4, 8, 16 or 32: it looks like a count of words where the other line sizes are bytes; kept, **inferred**) with the mask and the DMA alignment mask, and the size
is found from the uncached alias: TagHi := 0; `cache 0`, `cache 1`, `cache 3` on `0x80000000`; TagLo := `0x80000000 >> 12 << 8`; `cache 0x0b` there. Then,
stepping the address up by 0x80000: `cache 1`, `cache 3` on it, TagLo := `address >> 17 << 13`, `cache 0x0b` on it, `cache 0x07` (secondary index load tag) on
`0x80000000`, read TagLo, and continue while the value read is less than the value written. When the index wraps the tag read back equals the one written
and the offset reached is the size, stored in SCACHE_SIZE (not in the copy).

**Flush-all** (`0x81005a40`, body `0x81005a6c`): as the R5000's, then, when the secondary size is not 0, the secondary cache from its top index down by its line
size with `cache 0x03`. Because the line is stored as a word count the stride is 4 to 32 bytes: more operations than lines (observed in the recording).

**Probe** (`0x81005d48`; no caller found): the data index as the R5000's, without the second way by OR; then, when the secondary size is not 0, `cache 0x05` with
offset 1 on the same address, hitting when TagLo[11:10] is not 0 and TagLo[31:12] equals `(a << 3) >> 20` (twelve address bits against twenty tag bits: it can match only when the tag's top eight bits are 0; read, not run).

## RM7000 (`0x81006b0c`; established)

Config is read, then the primary decode, then WAY_STRIDE = data size / 4. **Tag clear** (`0x81006b7c`, from the uncached alias): TagHi and TagLo := 0; Config
read, bit 3 set, written, read back; `cache 0x0b` on every 0x20 bytes of 0x80000000 to 0x80040000 (8192 operations); bit 3 cleared, written, read back;
a jump back to the cached code; bit 12 cleared, written; Config read for the last time (four `nop`s after each CP0 access). The Config read at the end decides the rest:

- bit 31 clear: TCACHE_SIZE 0x40000 and TCACHE_LINE 0x20 (a 256 KB cache of 32-byte lines; **inferred** to be the RM7000's on-chip secondary cache,
  because of its size and because the configuration tree builder makes it the secondary node and pushes the field-sized cache to the third level);
- bit 17 clear: SCACHE_SIZE and its copy `0x80000 << Config[21:20]` (all four values are taken), line 0x20, mask 0x1f, DMA alignment mask 0x1f, CACHE_KIND 0.

The default table's first 20 slots are loaded, 20 to 29 are nop, then slot 0 := `0x81006a4c` and slot 10 := `0x81006aac` (index invalidate over the four ways: the
operation on the masked address and on its xor with a quarter, half and three quarters of the cache size), slot 30 := flush-all (`0x81006d78`), slot 31 := probe
(`0x81006e24`). The module map files `0x81006a4c` and `0x81006aac` under the R10000 module; nothing in the R10000 path reaches them.

**Flush-all** (`0x81006d78`, body `0x81006da4`): as the R5000's but with a `sync` before each `cache` instruction, and no secondary flush.

**Probe** (`0x81006e24`): four `sync; cache 0x05` probes of the four ways at xor offsets 0, size/4, size/2 and 3 size/4 of the data cache, each hit needing
TagLo[7:6] not 0 and TagHi[31:8] equal to `(a << 3) >> 15`.

## What an R5000 boot runs that the R10000 boot does not (read; not run on a model of the R5000 here)

- The dispatch arm and initialiser above, with its table: slot 0 stays the default index-invalidate stub of the instruction cache, slot 10 the data stub, slots
  20 to 29 are nop; FlushAllCaches (at start-up, from `cpu::flush_all`) is the R5000's, with one `cache 0x00` per instruction line then one `cache 0x01` per data line
  (1024 each at 32 KB with 32-byte lines), never the secondary cache. The vector copy's flush (`cache_wb_inval`) uses slots 0 and 10 and skips the secondary
  cache because CACHE_KIND is 0.
- The DMA alignment mask is 0x1f (or the data line less one) instead of the R10000's 0x3f or 0x7f, so aligned DMA allocations differ.
- The configuration tree names the CPU "MIPS-R5000" (family 0x23; PRId 0x28 reads as 0x23) with FPU "MIPS-R5000FPC", and builds a secondary cache node only when
  the secondary size is not 0 (config-ip32, `0x81003660`, `0x81003730`, `0x81003a54`).
- The register save and restore of the exception handlers (`0x810176b8`, `0x81017ab8`, trap-vectors group, not rebuilt: the rebuilt vectors stop at them) read PRId
  *without* the rewrite and skip WatchLo and WatchHi for implementations 0x20, 0x21, 0x23, 0x27 and 0x28, not 0x22 and not 0x04. The R10000 saves and restores them.
- Nothing else in the segment branches on PRId or reads Config: the other callers of the PRId reader are the configuration tree's name routines
  (`0x81003660`, `0x81003730`, and two copies in the unused second platform file at `0x810233ac`, `0x81023478`). The clock measurement (`0x81003208`,
  `0x81004f40`) reads Count only, which counts at the same rate on these CPUs. The memory sizing and clearing (spec-fw-memory.md), the display and the
  console code have no CPU branch. The SCSI code's range write-back (`0x8100481c`, called from `0x8101d870` and `0x8101d904`) calls slot 15 for every data
  line and, only when the secondary size and CACHE_KIND are both not 0, slot 25 for the secondary lines: on the R5000 slot 25 is never reached.

## What was run (established unless noted)

- Every initialiser arm for 36 CPU and Config combinations (R10000 and R12000 as the regression, R5000, RM5200/RM5271 with and without a secondary cache and with
  the reserved size field, R4600/R4700, R4000/R4400 with each secondary line field and four secondary cache sizes, RM7000 with and without each cache, and three
  unsupported family bytes) under Unicorn on the stock segment, with the PRId and Config answers scripted: `tests/record/cpu_families_stock.py` writes
  `tests/cpu_families_stock.txt`, which the host test `cache_select_tests.rs` replays against the Rust initialisers, request for request (PRId and Config reads,
  every cache variable and table store in order, the print and assertion calls). The two assembly helpers' requests are replayed as a count and a hash
  of the lines.
- The assembly routines (R5000, R4000 and RM7000 flush-all and probe, the 22 default stubs, the RM7000 way operations, the R4000 size probe and the RM7000 tag clear)
  against the built firmware: `tests/record/cpu_families_asm.py check` runs the same 207 scenarios on the stock addresses and on the rebuilt ELF and compares the
  ordered CP0 reads and writes, `cache` operations with their addresses, `sync`s and return values, and runs the whole rebuilt `cpu::init` on the 36 combinations
  against the same recording. The model gives a secondary cache that wraps at a chosen size and answers index load tags from lists. 0 differences.
- Not run: any R5000, R4000, R4600 or RM7000 on QEMU (the build's `o2` refuses them at this base), the exception-handler PRId branches, hardware.
  The Unicorn answers for `cache` tag reads are scripted, not a model of a real cache.
