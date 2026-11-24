# IP27 CPU PROM 6.156: cache set-up, floating-point globals, TLB writers, slice wait and formatting helpers (flash 0x034ec-0x06674)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets = flash offsets) and the stock request trace on
QEMU's `origin200`. Trace results are model behaviour, not hardware. Grades: **established** = read in the instructions and seen in
the trace; **observed** = seen in the trace; **inferred** = read in the instructions only (a path the stock run never takes, or a
name or meaning); **software expectation** = a register's name or meaning taken from public Linux headers, the QEMU manual page or
the chips pages.

Of the range's 241 functions the stock run executes 27 (the rest stay SGI's bytes). Rebuilt here, in `src/pk_c.rs`: the cache
routines, the TLB writers and the slice wait are hand assembly (the first three and `fn_058e0`, `fn_05ef8` and `fn_05f40` come out
byte for byte equal to SGI's); the floating-point accessors, the delay, the parity function and the node and formatting helpers are Rust.

Registers: floating-point registers 0, 3, 4 and 5 serve as the PROM's globals (per the chips page on node numbering: `f0` the flag
word, `f4` a global, `f5` the PROM data pointer; software expectation). The PROM calls the cache-size helpers `fn_03070` (secondary
size in bytes, `1 << (Config[18:16] + 19)`), `fn_03090` (instruction cache) and `fn_030b4` (data cache, `1 << (Config[28:26] + 12)`)
from the previous package. On this machine the data cache is 32 KiB and the secondary cache 1 MiB (observed).

## Cache routines: stackless, return address kept in a register (established, run in the mapped window)

Every cache address below is XKPHYS cached (`0xa800000000000000 + index`); `cache` ops are the R10000's (`0x09` primary data index store
tag, `0x1d` primary data index store data, `0x0b` secondary index store tag, `0x1f` secondary index store data; the field meanings are
inferred from the encodings, the sequences are established).

- **`fn_034ec`**: TagLo := 0, TagHi := `0x20000000`, ECC := 0. Let n = data-cache size / 64. Pass 1: for n + 1 lines (32 bytes
  apart), op `0x09` on way 0 and way 1 at the line address. Pass 2: for (n x 32) / 4 + 1 words (4 bytes apart from the base), op
  `0x1d` on both ways. 513 and 4097 passes observed.
- **`fn_0356c`**: TagLo := TagHi := ECC := 0. m = secondary size / 256. For m + 1 steps of 128 bytes: op `0x0b` on both ways at the
  base, then op `0x1f` on both ways at offsets 0, 16, ... 112. 4097 steps observed.
- **`fn_03b10(idx, phys, bytes)`**: gives primary data-cache lines tags for a physical range and zeroes their data (the cache
  stands in for RAM; the chips page on multiprocessor start calls this "the early stack"). `idx` is the XKPHYS index address of the
  first line, `phys` the range's physical address, `bytes` its length; lines = `bytes >> 5`. Tag template T = `0x2000000000000000 |
  0xc0 | (parity(3) << 2)` (parity(3) is 0). Per way, w = data size / 64 lines, way 0 first with min(w, lines) lines, way 1 with the
  rest. For each line: `x = (phys >> 4) & 0xfffffff00`; TagLo := `x | parity(x) | T` (a 64-bit value; the 32-bit `mtc0` of it is what the
  trace shows), TagHi := TagLo >> 32 (`0x20000000`); op `0x09` at the line (way 0 uses bit 0 of the address clear, way 1 set); ECC := 0,
  TagLo := 0; op `0x1d` at the line and every 4 bytes after it for 32 bytes; phys += 32. Observed once at reset: idx
  `0xa800000000100000`, phys `0x100000`, 32 KiB: 512 lines in each way, way 0 covering `0x100000`-`0x103fff`, way 1 `0x104000`-`0x107fff`
  (ops at `idx + 1` for way 1).

The routines call `fn_03e30` (below) and the size helpers and use a3, t4-t7, a1, a2 only; they touch no memory.

## `fn_03e30(x)`: parity (established)

Returns the xor of all 64 bits of `a0` in bit 0 (fold by 32, 16, 8, 4, 2, 1; returns `x & 1`). Clobbers `a0` and `v0` only.

## Floating-point accessors (established)

One `dmtc1` or `dmfc1`, then return. Rebuilt as Rust with inline `dmtc1`/`dmfc1`.

| Function | Effect |
|---|---|
| `fn_03f74(v)`, `fn_03f80()` | write, read `f0` |
| `fn_03f8c(v)`, `fn_03f98()` | write, read `f3` |
| `fn_03fa4(on)` | `f0` := `f0 & ~0x10000`, then `| 0x10000` when `on != 0` |
| `fn_03fe0(v)`, `fn_03fec()` | write, read `f4` |
| `fn_04004(v)`, `fn_04010()` | write, read `f5` |

## `fn_045bc(n)`: counted delay (established)

Loops `while (n != 0) n--` in two instructions (`bnez`, `daddiu -1` in its delay slot), so a count of 0 takes one pass and leaves `a0`
at -1. About 40 call sites; the counts are SGI's.

## TLB writers: run through the reset-vector alias (established)

- **`fn_057f0(index, hi_bits, va, lo0, lo1)`**: builds the 64-bit address of its own tail at the alias, jumps to it (so the entry it
  rewrites is not the one it runs from), then EntryHi := `hi_bits | (va & ~0x7fff)`, EntryLo0 := `lo0`, EntryLo1 := `lo1`, Index := `index`,
  `tlbwi`, return. Observed once: index 62, EntryHi `0xc00000001fc00001`, EntryLo0 `0x7f0012`, EntryLo1 `0x7f4012`.
- **`fn_058e0()`**: EntryLo0 := EntryLo1 := 0, EntryHi := `0xc000000000000000`, then `tlbwi` for index 63 down to 0. 64 writes observed.
- **`fn_05914()`**: keeps `ra`, jumps to its tail at the alias, PageMask := `0x1fe000` (1 MB pages), reg 21 := 0, then calls `fn_057f0(62, 1,
  0xc00000001fc00000, 0x7f0012, 0x7f4012)` and returns to `(ra & 0x1fffffff) | 0xc000000000000000`, the mapped window. Callers are
  all at the alias. (Mapping: boot flash read-only, uncached, ASID 1, per the chips page on node numbering.)

## Node-interface helpers (stack frames; Rust except the two marked)

Hub addresses used (uncached, node-local alias `0x9200000001000000`; names from Linux `hubpi.h` and `hubii.h`: software expectation):

| Address | Name | Use |
|---|---|---|
| `0x9200000001000020` | `PI_CPU_NUM` | slice number, read |
| `0x9200000001000090` | `PI_INT_PEND_MOD` | write: level in bits 6:0, bit 8 set raises it, clear lowers it |
| `0x92000000010000a0` | `PI_INT_PEND1` | pending levels 64 and up (bit = level - 64), read |
| `0x9200000001400150` | `IIO_SCRATCH_REG0` | flag word; bit 22 slice B alive, bit 23 slice A alive (per the chips page on multiprocessor start) |
| `0x90000000100000a8` | configuration-flags word (flash configuration block) | word read; bit 0 |

- **`fn_05bc8(reg, hi, lo, us)`** (Rust, `nic_transfer`): word store `(hi << 10) | (lo << 2)` to `reg`; read `reg` as a word until bit 1
  is set; call the delay `fn_5ad88(us)`; return bit 0 of the last read. The registers seen are `0x92000000080000b4` (a Bridge's
  number-in-a-can window, name inferred from the chips page) and `0x9200000008600030`; stores such as `0x82104`, `0x14078`, `0x1834`
  and polls (3,290 + 606 observed). Requests: one store, then the reads.
- **`fn_05ea8()`** (Rust): reads the configuration-flags word; bit 0 clear returns 1 (observed, 42 times); set calls `fn_569a8()` and
  returns 1 when it is below 5, else 0 (inferred: not run). Per the QEMU Hub page the bit selects how the deskside slot identity decodes.
- **`fn_05ef8()`** (hand assembly, byte-equal to SGI's): `fn_5aa80()` (the slice number) nonzero: doubleword store `0x73` to
  `PI_INT_PEND_MOD`; zero: store `0x74`. 84 stores of `0x74` observed. The frame is 16 bytes with `ra` at 0; later code reads the
  stale slots (see below).
- **`fn_05f40()`** (hand assembly, byte-equal to SGI's): a frame of 64 bytes (`f0` at 8: the doubleword `0xf0`; 0: zero; 16: start time;
  24: deadline). Returns at once when `fn_1878c()` (the number of slices marked alive) is below 2 (the only path observed, 84 times).
  Otherwise it reads `fn_5ad4c()` (microseconds) and `fn_5aa80()` (slice). Slice nonzero: stores `0x173` then `0x72` to
  `PI_INT_PEND_MOD` (raise 115, lower 114); returns at once if `PI_INT_PEND1` bit 52 is clear or bit 50 is set; else loops: call
  `fn_39098(&f0word, &zero)`, read the time, and when it is past start + 10,000,000 clear bit 23 of `IIO_SCRATCH_REG0` and store `0x172`;
  leave when bit 52 is clear or bit 50 set. Slice zero: stores `0x174` then `0x172`; returns if bit 51 or bit 50 is clear; loops the
  same way, on timeout clears bit 22 and stores `0x72`, and leaves when bit 51 or bit 50 is clear. Inferred (not run): a wait for the
  partner slice's pending level with a ten-second give-up that marks this slice not alive.
- **`fn_06464()`** (Rust): returns `(int)(PI_CPU_NUM + 2 * fn_569a8() - 2)` after reading `fn_569a8` first (`fn_569a8` returns at most
  0xff). Observed once (value 0).

## Formatting helpers (Rust)

- **`fn_063ac(dst, value, base, min)`**: unsigned conversion. Divides by `base` (a zero base takes the divide trap, as SGI's), emitting
  digits `0-9` then `a-z` least first into an 80-byte stack buffer, at least one and until the quotient is zero and `min` is used up
  (`min` counts down by one per digit while nonzero); then copies the digits reversed to `dst` and stores a NUL. Returns nothing.
  Checked against SGI's bytes in Unicorn over 1,170 cases (bases 2, 8, 10, 16, 36; values 0 to 2^64 - 1; min 0 to 20).
- **`fn_06430(dst, value, base, min)`**: a negative `value` stores `-` at `dst`, negates and advances; then calls `fn_063ac`. Same check.
- **`fn_06220(putc, ctx, s, width, maxlen, pad)`**: emits through `putc(char, ctx)`: a null `s` prints `(null)` (read in place at flash
  `0x65bc0`); the length is the bytes before a NUL, at most `maxlen` when `maxlen > 0`, else `fn_54e20` (string length); `width > 0` pads
  `width - len` copies of `pad` first; the bytes follow (each fetched as an aligned word and shifted, as SGI's); `width < 0` pads
  `-(len + width)` copies of `pad` after. Checked in Unicorn over 2,400 cases (five strings at four alignments, widths -10 to 12,
  maxlen -1 to 20, two pad characters). The null-string path is not run by the check.
- **`fn_06600(base, _)`**: calls `fn_4667c(base + 4, 136)`, `(base + 140, 136)`, `(base + 276, 136)` (zero the three 136-byte records
  of a PROM data block; `fn_4667c` clears a buffer, inferred). **`fn_06644(a0)`**: `fn_06600(f5, a0)`. Each run once.

## Stack frames and stale reads

SGI's code leaves stale words in its stack frames and later routines read them. Two functions here, `fn_05ef8` and `fn_05f40`, must keep
SGI's frame slots exactly: with Rust versions the first request divergence is a Hub write of `0xf` where the stock run writes `0xf0`
(a local that a later routine reads without setting). The other helpers that save registers (`fn_05bc8`, `fn_05ea8`, `fn_06220`,
`fn_063ac`, `fn_06430`, `fn_06464`, `fn_06600`, `fn_06644`) have the frame size of SGI's but may save `ra` and the callee-saved
registers in other slots or skip a save (`fn_05ea8` does not store `ra` when bit 0 is clear). `divergences.d/c.txt` lists those slots
(20 ranges from the stock and rebuilt traces) and six slots where SGI's variadic print wrapper at `0x581b4` spills argument
registers a4-a7 that the helpers leave with other values; nothing in the run before the banner reads them.

## Unverified

Not run before the banner: `fn_05ea8` with bit 0 set; `fn_05ef8` for a nonzero slice and `fn_05f40` past its first test (both byte-equal to
SGI's, so as unverified as SGI's code); `fn_06430` with a negative value and `fn_06220` with a null string (Unicorn covers the first, not
the second). Registers a Rust helper leaves other than `v0` differ from SGI's; a caller that relied on them would diverge (none does in
the banner run).

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_05ea8` with bit 0 of the flags word set, on both sides of its comparison with 5 (the helper returns 4 and 5); `fn_06430` with negative values in bases 10 and 16, including the most negative; `fn_06220` with a null string for positive, negative and short widths and with a length cap. All match SGI's requests, calls and output buffers. `fn_05ef8`'s nonzero-slice path and `fn_05f40` past its first test stay read-only.
