# IP27 CPU PROM 6.156: reset-time register clear, exception entry and cache routines (flash 0x01cd8-0x034ec)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets = flash offsets) and the stock request trace on
QEMU's `origin200`. Trace results are model behaviour, not hardware. Grades: **established** = read in the instructions and seen
in the trace; **observed** = seen in the trace; **inferred** = read in the instructions only (path the stock run never takes);
**software expectation** = a register's name or meaning taken from public Linux headers or the QEMU manual page.

The rebuild is hand assembly, instruction for instruction (checked word for word against the payload, relocations included).
All of it is stackless and uses no RAM. Functions listed here run in the reset-vector alias (`0xffffffffbfc00000 + offset`) in the
stock run; the cache routines are plain code and behave the same through the mapped window.

## Hub addresses used (software expectation: names from Linux `hubpi.h`, `hubmd.h`, `hubii.h`, `hubni.h`)

| Address (uncached, local node) | Name | Use here |
|---|---|---|
| `0x9200000001000020` | `PI_CPU_NUM` | read as the processor index (0 = A, 1 = B); the exception entry also writes Cause, EPC and BadVAddr to it (established) |
| `0x9200000001000108` + 8 x index | `PI_RT_COMPARE_A`/`_B` | the PROM stores small progress numbers here (established) |
| `0x9200000001220050` + 8 x index | `MD_LED0`/`MD_LED1` | indicator, Origin 2000 style (established) |
| `0x9200000001220080` + 32 x index | Origin 200 indicator A/B | indicator, Origin 200 style (established; see the QEMU Hub page) |
| `0x9200000001400128` | `IIO_ILCSR` | bit 8 is the link warm reset (established read-modify-write; meaning per the QEMU Hub page) |
| `0x9200000001600108` | `NI_SCRATCH_REG1` | bit 53 set by the exception entry (inferred; path not run) |
| `0x9000000010000090` (word) | machine-type word | non-zero: Origin 200 (read at every indicator write, established) |

## Indicator write and progress word (established, used by `fn_01cd8`)

*Progress*: read `PI_CPU_NUM`, multiply by 8, doubleword store the value at `0x...01000108` + that. *Indicator*: word-read the
machine-type word at `0x10000090`; then read `PI_CPU_NUM` again; if the word is zero store the value at `0x...01220050 + 8 x index`,
otherwise at `0x...01220080 + 32 x index`. Each store is a doubleword. Order of requests: type word, `PI_CPU_NUM`, indicator.

## fn_01cd8: clear registers and call the TLB set-up (0x1cd8-0x2174, established, run once)

Entry: ra = return address, kept in t5 (the only register not cleared; returned through at the end).

1. Status := `0x24400080` (CU1, FR, BEV, KX).
2. Progress 1, then indicator 1.
3. Clear every GPR except t5 and every FPR, as pairs (one `add rd,zero,zero` and one `mtc1 zero,fN`); `mult at,v0` clears HI/LO
   (both zero); `mtc1 zero,f0` 33 more times (a loop of 32 counted down to -1, SGI's quirk kept).
4. CP0 clears: Cause, WatchLo, WatchHi, Wired, ECC (`mtc0 zero`, regs 13, 18, 19, 6, 26); then `dmtc0 zero` to regs 2, 3, 4, 11, 20
   (EntryLo0, EntryLo1, Context, Compare, XContext).
5. Progress 2, then indicator 2.
6. FP check: write 0 to f0 and read it back; non-zero (inferred, not run): progress 0x81, indicator 0x81, call the halt routine at
   `0x38fe0` (does not return). Then write `0xa5a5a5a5a5a5a5a5` to f0 and read it back; a mismatch takes the same failure path
   (inferred).
7. Clear f0, f1, f2, f4, f5 with `dmtc1`, call the TLB set-up at `0x58e0`.
8. gp := `0xc00000001fce5028` (flash offset `0xe5028`, past the end of the payload).
9. Jump to t5 (every other register is zero except gp).

Clobbers: everything. Stores: only the progress and indicator doublewords above.

## fn_0230c: link warm reset (0x230c-0x2334, established)

Doubleword read of `IIO_ILCSR`, OR bit 8 (`0x100`), doubleword write back, return. Clobbers v0, v1. Called once from the reset
block with no arguments.

## fn_0296c: general-exception entry (0x296c-0x2a60, established up to the report call)

The vector stub at `0x380` jumps here (`0x100`, `0x200` and `0x280` reach three sibling copies at `0x2a60`, `0x2b54`, `0x2c48`
that differ in the message and the code 243 to 245; not rebuilt, not run).

1. Status := Status | `0x24000002` (EXL).
2. Three doubleword stores to `PI_CPU_NUM`: Cause (word read), EPC, BadVAddr (observed: 0x1c, an EPC in flash, the bad address).
3. f2 holds a handler address left by earlier code: read it, clear it, and if non-zero jump to it (inferred, not run).
4. Otherwise ra := f31 (`dmtc1 ra,f31`, saves the faulting context's ra); if f1 is non-zero (established: it is) a0 := f1, Status
   bit 1 cleared (EXL off), a1 := 1 and jump to the routine at `0x5aea4` (established).
5. If f1 is zero (inferred): call `0x50c8`, set bit 53 of `NI_SCRATCH_REG1` (read-modify-write, doublewords), call `0x5914`,
   a0 := 242, a1 := a message pointer in flash (`0xc00000001fc7495e`), jump to the error reporter at `0x2788`.

## Cache size routines (established)

Each reads Config (CP0 reg 16) and returns a power of two in v0, clobbering v1 and at only:

- `fn_03070`: secondary cache size = `1 << (19 + Config[18:16])`.
- `fn_03090`: primary instruction cache size = `1 << (12 + Config[31:29])`.
- `fn_030b4`: primary data cache size = `1 << (12 + Config[28:26])`.

## fn_030d4 and fn_032b0: cache self-tests (established, both pass in the stock run)

Return 0 on success. They save ra in t4 around the size call, then walk a four-entry table of 24-byte records in flash. Each record
is six words: the first two are TagHi/TagLo patterns, the third an ECC pattern, the last two the data patterns (at +16, +20).
Index base is `0xa800000000000000`, so every cache operation hits the first index range.

`fn_030d4` (instruction cache; table at flash `0x74b30`, four records): sets per way = size / 128. For each record: write TagHi/TagLo
(regs 29, 28), `cache 0x8` (index store tag) on way 0 and way 1 (`0(addr)`, `1(addr)`) of every set at a 64-byte stride; then
`cache 0x4` (index load tag) on way 0 of every set, comparing TagHi then TagLo with the pattern (mismatch returns 11), then way 1
(returns 12). Second pass over the same table, per record: TagHi/TagLo/ECC := data patterns (regs 29, 28, 26), then for each set 16
times: `cache 0x1c` (index store data) ways 0 and 1, `cache 0x18` (index load data) way 0, compare all three (mismatch returns 9),
`cache 0x18` way 1 (returns 10); address advances 4 bytes per step.

`fn_032b0` (data cache; table at `0x74b90`): sets per way = size / 64. Tag pass with `cache 0x9` (store), `0x5` (load) at a 32-byte
stride; mismatch returns 3 (way 0) or 4 (way 1). Data pass with `dmtc0` of the word at +20 to reg 28 and +8 to reg 26, `cache 0x1d`
(store data) ways 0 and 1, `cache 0x19` (load data) way 0 then way 1, eight steps of 4 bytes per set, comparing reg 26 then reg 28;
mismatch returns 1 (way 0) or 2 (way 1). The data pass in `fn_032b0` does not set TagHi, unlike the instruction-cache pass.

The cache request order and the values written to CP0 are the contract: the trace shows each `cache` operation with its address.

## fn_03470: clear the instruction cache (established)

ra saved in t4 around a call to `fn_03090`; sets := size / 128. TagLo, TagHi and ECC := 0. Then, starting at the index base, `cache 0x8`
on way 0 and way 1 with a 64-byte stride, for `sets + 1` iterations (the loop test is `<=`; kept). Then v0 := sets x 64 (half the
cache size in bytes) and `cache 0x1c` (index store data, zero) on both ways, advancing 4 bytes, for v0 / 4 iterations. Returns with
v0 <= 0. The stock run calls it once.

## Not covered by the stock run (inferred)

The FP-check failure paths, the handler-in-f2 jump and the f1 == 0 branch of the exception entry, and every mismatch return of the
cache self-tests. The routines at `0x2174`, `0x2334`, `0x2788`, `0x2934`, `0x2a60`, `0x2b54`, `0x2c48` and `0x2d3c` are not executed by the
stock run up to the banner and are not rebuilt; they stay SGI's bytes.

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_0296c` with a handler address in `f2` (the jump through it), with `f1` clear (bit 53 of `NI_SCRATCH_REG1`, then the report through `0x2788`) and with `f1` set (EXL cleared, jump through `0x5aea4`): the rebuilt bytes equal SGI's. The FP-check failure paths and the cache self-test mismatch returns stay read-only.

## Function boundaries added to functions.txt

The old entry at `0x230c` (0xa30 bytes) held eight routines the start heuristic merged: `0x230c` (link warm reset), `0x2334` (node I2C
controller set-up: writes to the `0x220000`/`0x220008` pair, which the QEMU Hub page places the PCF8584 at; not run), `0x2788` (the
shared error reporter the exception entries jump to), `0x2934` and the four exception entries `0x296c`, `0x2a60`, `0x2b54`, `0x2c48`
(each entered by `j` from the vector table).
