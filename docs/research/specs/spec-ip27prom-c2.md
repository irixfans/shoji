# IP27 CPU PROM 6.156: low-flash functions run from the banner to the end of "Copying PROM code to memory" (flash 0x03ebc-0x05b54)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets = flash offsets) and a stock capture on QEMU's
`origin200` (one processor) from reset to the last byte of the line `Copying PROM code to memory ...............<tab><tab>DONE`
(4,830,142 requests, taken twice; the two traces are byte-identical). Trace results are model behaviour, not hardware. Grades:
**established** = read in the instructions and seen in the trace; **observed** = seen in the trace; **inferred** = read in the
instructions only; **software expectation** = a name or meaning taken from public headers, the QEMU manual page or the chips pages.

This continues [package c](spec-ip27prom-c.md), whose range (0x034ec-0x06674) these ten functions share. Of that range the second
slice runs ten more functions that the first slice did not; all ten are rebuilt in `src/pk_c2.rs` as hand assembly. Each comes out
byte for byte equal to SGI's (the overlay's output compares equal over the function's whole range), so the hybrid's requests,
stores and registers are SGI's by construction. Functions of this range that the second slice does not run (the cache test at
0x035f4, the fatal-reset entry at 0x05340, the hand-off at 0x045f8, the TLB setter at 0x059a0) stay SGI's bytes: the capture never
reaches them.

## Coprocessor-0 readers (established)

- **`fn_0411c(n)`**: returns CP0 register `n` (0-31) in `v0`. It computes the address of a table of two-word readers, 8 bytes each,
  starting at 0x4144 (`bal` to get its own address, then `+24 + 8n`), and jumps in; each reader is `jr ra` with `dmfc0 v0, $n`
  in the delay slot. Reader 0 is the last two words of this function; readers 1 to 31 are the functions at 0x414c, 0x4154, ...
  (SGI's). The dispatcher saves `ra` in `k1` and uses `k0`, so it needs no stack. Called from 14 places; two blocks observed.
- **`fn_041ac`, `fn_041bc`, `fn_04234`**: readers 13 (Cause), 15 (PRId) and 30 (ErrorEPC), each executed in this slice. They are
  rebuilt individually because the table's targets are separate functions.

## Flag word (established)

- **`fn_03fd0()`**: bit 16 of floating-point register 0 (the PROM's global flag word; see package c), returned in `v0` as 0 or 1.
  Its caller is the routine at 0x566c8.

## Byte sum (established)

- **`fn_03ebc(block)`**: sums a 1 KiB block (128 doublewords at `a0`). Per doubleword `x`: `sum += (x & M) + ((x >> 8) & M)` with
  `M = 0x00ff00ff00ff00ff`, in 64-bit adds, so each byte lands in a 16-bit lane and the lanes carry into one another only through the
  full-width add. Returns the sum. The caller (0x2a840, the checksum routine) adds the four 16-bit parts of the result to its own total.
  Run over the whole 0xdddd0-byte image in RAM and in flash; the PROM's rule is that the byte sum of the image is a multiple of
  256 (observed: the stock image's low byte is 0, a hybrid with other bytes fails "PROM checksum is incorrect" unless the overlay tool sets one filler
  byte, which `tools/pack/overlay.py` does).

## Memory fill (established; one call observed)

- **`fn_055d0(start, end, a2, a3, t0)`** (`t0` is register 8, the fifth argument in SGI's o32-style use): while `start < end`
  write one 1 KiB block: 64 doublewords of `t0` (in 16 passes of four stores), then 64 doublewords alternating `a2`, `a3` (16
  passes of `a2 a3 a2 a3`); the end is compared once per block, so a range that is not a multiple of 1 KiB is written to the next
  block boundary. Observed once, by the memory initialisation: `start 0x90000000c0000000` (the directory space reached through
  the node's backdoor window, device `sn0.node0.backdoor.dir`), `t0 = 6`, `a2 = 0x3a0`, `a3 = 0`, ending near
  `0x90000000c06b77f8`. Eight-byte stores only.

## Image copy and verification (established; observed)

- **`fn_05668(src, dst, len)`**: `len` rounded up to a multiple of 64 (zero copies nothing); per 64 bytes eight doubleword loads
  (the pointer `a0` advanced after the second), then eight stores (`a1` advanced after the third load). Observed once: source
  the boot flash through `0x9000000010000000`, destination `0x9600000001a00000` (physical `0x1a00000`), length `0xdddd0`
  rounded to `0xdde00`; 113,600 doubleword stores (the last at `0x1adddf8`).
- **`fn_056e0(a, b, len, report)`**: compares `a` with `b`; returns 0 when the first 32 bytes are equal. Established by reading: the
  loop that follows the first 32-byte step is a loop that decrements the count and advances both pointers without loading, so
  only the first 32 bytes are ever compared (SGI's behaviour, kept). Observed once with `len = 0xdddd0`: one step of four flash
  reads (RAM loads are not traced), then 28,400 passes of the four-instruction tail loop (113,600 instructions), then return 0. On a difference in the first
  32 bytes (path not run): the report at `report` gets, as doublewords at offsets 0 to 48, the address in `b` of the differing
  doubleword, -1, the `a` word, the `b` word, the `b` word read again, the Hub memory-error read-and-clear word (local window
  `0x9200000001200078`, `MD_MEM_ERROR_CLR` in the chips page) and the directory-error one (`0x9200000001200058`,
  `MD_DIR_ERROR_CLR`); it returns -1. Both are read-to-clear registers, so the path has side effects (software expectation).
  Called from 0x55738 (the copy verification), with the copy at `0x9600000001a00000` and the flash window.

## NIC transfer, doubleword form (established; observed)

- **`fn_05b54(reg, hi, lo, delay)`**: the 64-bit twin of `fn_05bc8` (package c). Calls `fn_5a908()` for a base word, stores
  `base | (hi << 10) | (lo << 2)` to `reg` as a doubleword, reads `reg` as a doubleword until bit 1 is set, calls the delay
  `fn_5ad88(delay)` and returns bit 0 of the last read. Observed: `reg = 0x9200000001a000a8`, base `0x162c00000`, stores
  `0x162c82104` (5), `0x162c14078` (234), `0x162c019b8` (126) and `0x162c01834` (1,280), then about 52,640 polling reads (folded runs in the trace). The low parts
  `0x82104`, `0x14078` and `0x1834` are the same command words the 32-bit twin sends to the Bridge's number-in-a-can window (package
  c). The register name at `0x01a000a8` is not established.
  The frame is 48 bytes: `s7` at 0, `s0` at 8, `ra` at 16, `s8` at 24, `s1` at 32; SGI's callees and later routines read the
  stale words, so the slots and the order of the saves are kept.

## Calling conventions

`fn_03ebc`, `fn_03fd0`, `fn_055d0`, `fn_05668` and `fn_056e0` are leaves that use argument, `v0` and temporary registers only
(registers 8 to 15 among them). `fn_0411c` uses `k0` and `k1`. Only `fn_05b54` has a frame.
All are linked in the mapped window (`.text.fn_<offset>`); the capture runs them nowhere else.

## Unverified

Paths the stock run never takes: `fn_056e0` on a mismatch (it reads two read-to-clear Hub registers; checked by reading and by
the bytes being SGI's, not run); `fn_055d0` with `start >= end`; `fn_05668` with a zero length; `fn_0411c` with any register but
13, 15 and 30 (the dispatcher is the same code for all; readers 0 to 31 other than those are not rebuilt and are SGI's bytes).

The trial that checks these ten functions ran with 13 executed functions of other packages still SGI's bytes: `fn_548b0` (package
k), `fn_5571c`, `fn_55738`, `fn_55a98`, `fn_55e9c`, `fn_55fd8`, `fn_56038`, `fn_562cc`, `fn_56548`, `fn_566c8`, `fn_568ec` and
`fn_569cc` (package l) and `fn_5a908` (package n). Among them are the callers of `fn_056e0` and `fn_03fd0` and the callee of
`fn_05b54`, so those call sites are checked only against SGI's code. When those packages are rebuilt the slice's trial runs again.

## Form of the code

The ten functions are hand assembly, instruction for instruction, because the hybrid's bytes over each then equal SGI's and the
requests, stores and instruction counts match by construction. Rust would be the more independent form for the three plain
functions (`fn_03ebc`, `fn_03fd0`, `fn_05b54`); whether to convert them is a review decision, not made here, and untried.
