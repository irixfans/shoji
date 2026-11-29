# IP27 CPU PROM 6.156: the coprocessor-0 move tables' remaining entries (flash 0x0420c-0x4324)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets are flash offsets). No stock capture runs any of
these functions in slices 2 to 6, so every statement is **established** by reading the instructions, and the harness shows the
rebuild keeps them. Names of the registers are **software expectation** (the R10000's public register list); the PROM's own use of
registers 7, 21, 22 and 23 is unknown.

This continues [package c2](spec-ip27prom-c2.md), which describes the reader table at 0x4144 and the reader dispatcher `fn_0411c`.

## The reader table's tail

Reader `n` is two words at `0x4144 + 8 n`: `jr ra` with `dmfc0 v0, $n` in the delay slot. This package rebuilds readers 25 to 29
(`0x420c`, `0x4214`, `0x421c`, `0x4224`, `0x422c`) and 31 (`0x423c`); reader 30 (`0x4234`) is `read_error_epc` in c2. In the R10000
these are the performance counter, ECC, cache error, TagLo and TagHi registers (25 to 29); 31 has no R10000 meaning.

## The writer table and its dispatcher

- **`fn_04244(n, value)`** (12 words): writes `value` (a1) to CP0 register `n` (a0) by jumping into a table of two-word writers at
  `0x426c + 8 n`. It is the writer twin of `fn_0411c`: `v0 = n << 3`, `k1 = ra`, `bal` to find its own address, `k0 = ra`, `ra = k1`,
  `k0 += v0 + 0x18`, `jr k0`. It uses only `v0`, `k0` and `k1`, so it needs no stack, and returns `n << 3` in `v0` by accident of that.
  Writer 0 (`dmtc0 a1, $0`, Index) is the dispatcher's own last two words.
- **`fn_04274` to `fn_04324`** (writers 1 to 23, eight bytes each): `jr ra`, `dmtc0 a1, $n` in the delay slot; `a0` is not read.
  Writers 24 to 31 (`0x432c` on) are not in this package.

## Rebuild and checks

All 30 are hand assembly in `src/pk_av.rs` and assemble to SGI's bytes (the overlay's output equals the payload over each function's range).
`tools/ip27prom-diff/scenarios_av.py` runs each of the 29 two-word entries directly, with four register values for a reader and two
for a writer, and each of the 32 register numbers through both dispatchers (the table entry is a stub there, so the logged call shows
where the jump landed). 132 scenarios, all `identical`; a reader's word changed to another register makes four of them diverge, and
changing the dispatcher's offset immediate is caught (`--mutate`). Not covered: writer 7, because Unicorn's CPU raises an exception
on a write to coprocessor-0 register 7 on SGI's bytes and the rebuild's alike, so the harness cannot run it; the bytes are equal by the overlay check above.
