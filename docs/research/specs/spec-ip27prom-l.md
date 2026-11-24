# IP27 CPU PROM 6.156: string helpers, console printf and console choice, IOC3 and xtalk set-up, Hub error and network-interface init (flash 0x55590-0x57e78)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets = flash offsets) and the stock request trace on
QEMU's `origin200`. Trace results are model behaviour, not hardware. Grades: **established** = read in the instructions and seen
in the trace; **observed** = seen in the trace; **inferred** = read in the instructions only (path the stock run never takes);
**software expectation** = a register's name or meaning taken from public Linux headers, the QEMU manual page or the chips pages.

Every function here runs in the mapped window (`0xc00000001fc00000 + offset`) with the stack and the PROM's gp set. SGI's code
keeps its addresses and string bases in a table of doublewords in flash, addressed from gp (`0xc00000001fce5028`); the entries
this package uses are listed in the next section. Callers and callees outside the package are named by flash offset.

## gp table entries used (read from flash, no side effect)

| gp offset | Value in 6.156 | Meaning |
|---|---|---|
| -31024, -31000, -30968 | flash `0x5dfe8`, `0x65fe8`, `0x6dfe8` | bases the format strings are reached from (a byte offset is added) |
| -30984 | flash `0x74cc8` | console descriptor array: descriptors at +24, +96, +168, +240 (stride 72) |
| -30976 | flash `0x32740` | output descriptor the plain printf prints through |
| -30880 | `0x9000000010000090` | machine-type word: non-zero on an Origin 200 (software expectation; read in the trace as 1) |
| -30856 | `0x9200000001800000` | another node's Hub window with nasid 0; the nasid goes in bits 39:32 |
| -30888 | `0x9200000001c00000` | the same, 4 MB further (memory-directory side) |
| -30200 | `0x9200000008000000` | widget 8 window with nasid 0 |
| -29680 | `0x03fffffe000f00f0` | a value, not an address: stored to `NI + 0x18` |
| the rest | `0x9200000001xxxxxx` | Hub registers, named below by offset from `0x9200000001000000` |

## Hub registers (software expectation for the names: Linux `hubpi.h`, `hubmd.h`, `hubio.h`, `hubni.h`; offsets seen in the trace)

| Offset | Name | Use in this package |
|---|---|---|
| `0x000040`, `0x000048` | `PI_CPU_PRESENT_A`, `_B` | read to see which processors exist (observed: 1, 0) |
| `0x000400` | `PI_ERR_INT_PEND` | stored -1, later 12 (observed) |
| `0x000408`, `0x000410` | PI spool compare words | `0x1aaaaaa`, `0x1555555` or `0x16555aa`/`0x9aaa55` (observed: `0x1aaaaaa`) |
| `0x000448`, `0x000468` | `PI_ERR_STATUS1_A_RCLR`, `_B_RCLR` | read to clear (observed) |
| `0x000490` | PI control word | stored `a0 & ~0x10`, then `| 0x10` when both processors are present (observed: `0x2f`) |
| `0x0004a8`, `0x0004b0` | NACK counters | `0x100000` per present processor, 0 on a revision-2 NI (observed `0x100000` for A) |
| `0x0004b8` | PI mask | `0xfffff` (observed) |
| `0x200058`, `0x200068`, `0x200078`, `0x200088` | `MD_DIR_`, `_PROTOCOL_`, `_MEM_`, `_MISC_ERROR_CLR` | read to clear (observed) |
| `0x210010` | `MD_PERF_CNT0` | the PROM clears single bits in it, one per call (observed: 0x8000 cleared 42 times) |
| `0x210020`-`0x210038` | `MD_PERF_CNT2`-`CNT5` | scratch the PROM saves its $f0 flag word in (inferred, not run) |
| `0x400150` | `IIO_SCRATCH_REG0` | bits 32, 34 and 21 steer console choice and checkpoints (observed `0x100800000`) |
| `0x400128` | `IIO_ILCSR` | link control: bit 10 link enable, bit 13 ready (observed `0x3fc03ff240a`) |
| `0x4001f8` | `IIO_IECLR` | stored -1, later `0x10000` (observed) |
| `0x600000` | `NI_STATUS_REV_ID` | chip revision in bits 7:4 (observed 3) |
| `0x600008`-`0x608088` | NI protection, vector, age, port registers | reset by `fn_5706c` |

## fn_55590: parse a decimal string (0x55590-0x5566c, established)

`a0` = string. Reads one byte at a time through the aligned word that holds it (a word load, then a shift left by 8 x the low
address bits and an arithmetic shift right by 24). An optional leading `-`, then digits `0`-`9`; stops at the first other byte.
Accumulates `acc = 10 x acc - digit` in 32-bit arithmetic and negates at the end unless the sign was `-`, so the most negative
number round-trips. Returns the 32-bit result sign-extended. No other effect.

## fn_5566c: find a byte (0x5566c-0x556d8, established)

`a0` = string, `a1` = byte value. Returns the address of the first byte equal to `a1`, or 0 at the terminator; the terminator is
tested first, so searching for 0 returns 0. Same word-load byte read as above.

## fn_556d8: clear a bit of `MD_PERF_CNT0` (0x556d8-0x5571c, established)

`a0` = bit number. Calls `fn_05f40` (disable the interrupt sources it manages; takes `a0` through), doubleword-reads
`MD_PERF_CNT0`, clears bit `a0`, writes it back, calls `fn_05ef8` (re-enable, a write of 0x73 or 0x74 to `PI_INT_PEND_MOD`
by processor). The write happens before the call. Observed 42 times with bit 15, value `0x8000` read, 0 written.

## fn_56610: printf through the selected console (0x56610-0x566c8, established)

`a0` = format, `a1`-`a7` = arguments (the n64 argument registers are spilled to the frame so the callee gets a pointer to
them). Saves the current console selection (`fn_58b30(0)` returns it), picks a descriptor, selects it, prints with `fn_26bf0`
(format, pointer to the arguments), restores the old selection, returns 0.

Descriptor: the first (+24) unless the flag word `$f0` (`fn_03f80`) has bit 7; with it, `fn_5aa30` (always 0 in this image)
non-zero picks the second (+96); zero and `IIO_SCRATCH_REG0` bit 32 set picks the fourth (+240); else the first. Established
for the first; the other three paths are inferred.

## fn_569a8: low nibble of `fn_549b8` (0x569a8-0x569cc, established)

Returns `fn_549b8() & 0xf`.

## fn_56a24: IOC3 serial set-up (0x56a24-0x56ad0, established)

`a0` = context: doubleword +0 handle, doubleword +16 IOC3 register base, halfword +24 baud (sign-extended).
Order of effects: `$f4 := ctx[0]` (`fn_03fe0`); print "IOC3_SIO_CR address" with `base + 40`; `fn_26d78(ctx)`; word store
`0x22e5e` to `base + 40`; read it back and print it (observed `0x422e5e`: the model sets bit 22); word store 0 to `base + 60`;
word store `0x3000c0` to `base + 52`; `fn_26d3c(baud)`; `fn_26c1c(ctx[0], baud or 9600)`: the baud when `fn_26d3c` returned
non-zero, 9600 otherwise. Returns `fn_26c1c`'s result.

## fn_56ad0: attach the console UART (0x56ad0-0x56b9c, established)

`a0` = context, `a1` = flags, `a2`, `a3` (unused, -1 from the one caller), `a4`. Stores 0 to context +40 (doubleword), +28
(word) and +0 (doubleword). Hub window = (`fn_5ac1c()` << 32) + the remote-Hub window; reads `IIO_ILCSR` there; returns -1 unless
bit 13 and bit 10 are set. Else `fn_37c68(window, ctx, a1, a2, a4)` fills in the UART base at ctx +0; with flag bit 0 set it
prints it; returns -1 if ctx +0 is still 0, else 0. Observed once: ILCSR `0x3fc03ff240a`, return 0.

## fn_56b9c: probe the widget at a node (0x56b9c-0x56d68, established for the Bridge path)

`a0` = nasid, `a1` = console argument, `a2` = flag. Installs a bus-error catch with `fn_5aee4` (a setjmp-style call; a non-zero
return is the second return after a fault): on a fault prints "xtalk_init resulted in an exception" with the nasid and slot
(`fn_5485c`) and returns -1 (inferred). Else reads `IIO_ILCSR` of the node's Hub window; link down or not ready: release the catch
(`fn_5af4c`), return -1. Else word-reads the widget id at the node's I/O space +4, part number = bits 27:12.

- Part 0xc002 or 0xd002 (Bridge, XBridge; observed 0xc002): widget 8 window; if `fn_444b0(a1, window)` is non-zero, read two
  values with `fn_443d0` and print "diag_bridgeSanity ... FAILED" (inferred); `fn_4421c(window, a1)`; word at window +36
  := (value and not `0xf000`) or `0x4000` (observed `0x7f0033f8` to `0x7f0043f8`).
- Part 0, 0xd000 or 0xd100: `fn_43fbc(io, a1)`, and with `a2` non-zero `fn_43e80(io, a1)` (inferred).
- Anything else: nothing.

Release the catch and return 0.

## fn_56d68: bring up a node's network link (0x56d68-0x56e5c, established)

`a0` = an address; the nasid is bits 39:32. Calls `fn_4553c`, `fn_454fc`; `fn_45494` zero returns 0. Else, at the Hub window
(+0x1c00000 table entry, nasid in bits 39:32): doubleword store `0xfffff` at +504, read +920, store it back with bits 14:8 replaced
by `0x28`, then `fn_45440(n, 0)`, `fn_453d0(n, fn_45424(n))`, `fn_45390(n)`; when the machine-type word is zero (Origin 2000)
`fn_45350(5000000)`; `fn_45334(n, 0)` returning -1 gives 0, else the result of `fn_451ec(n, that)`. Observed on the Origin 200
model: machine-type word 1, no delay call.

The node goes to `fn_45424` in `a0` and SGI's wrapper chain (`fn_45424`, `fn_45184`) passes it unchanged to `fn_5485c`, which reads the
slot identity at `(a0 << 32) + 0x1a20048` (established: the stock run reads `0x1a20048` of node 0 and gets `0x95`). A call that leaves `a0` to
chance reads another node's slot: with `a0` at the low word `0xffffffff` the trace shows the exception vector run at once after the
store of `0x4001` to the widget control register, with `0x91ffffff01a20048` stored as the bad address (observed). No catch is armed in
this stretch (inferred: the only arm before the banner is in `fn_56b9c`), so the run ends before the banner.

## fn_5706c: reset the network-interface registers (0x5706c-0x5714c, established)

No arguments. Doubleword stores, in this order: `NI_STATUS_REV_ID` `0x20000`; `NI+0x10` 1; `NI+0x18` `0x03fffffe000f00f0`;
`NI+0x110` 0; `NI+0x208`, `+0x210`, `+0x300`, `+0x308`, `+0x310` 0; `NI+0x400` -1; `NI+0x500`..`+0x538` (eight registers) 0. Then
reads `NI_STATUS_REV_ID`; revision (bits 7:4) 2 stores `0x7f0` to `NI+0x8000`, anything else `0x1bf0` (observed 3 and `0x1bf0`);
stores 0 to `NI+0x8008` and reads `NI+0x8088` (read to clear).

## fn_5714c: PI error and arbitration set-up (0x5714c-0x57288, established for the revision-3 path)

`a0` = flags, `a1` = enable spool, `a2` = enable; returns at once when `a2` is 0. Stores `a0 & ~0x10` at `0x490`; with bit 4 of `a0`
set and both processors present, reads and re-stores it with bit 4 set. Stores `0xfffff` at `0x4b8`. Reads `NI_STATUS_REV_ID`:
revision 2 prints "HUB2: PI_NACK_CNT set to 0" and stores 0 to `0x4a8` and `0x4b0`; otherwise stores `0x100000` to each of them
whose processor is present. With `a1` set: processor B absent stores `0x1aaaaaa` at `0x408`; else processor A absent stores
`0x1555555` at `0x410`; else `0x16555aa` at `0x408` then `0x9aaa55` at `0x410`. Observed: `a0` giving `0x2f`, B absent, `0x1aaaaaa`.

## fn_57288: clear Hub error state (0x57288-0x572d8, established)

Stores -1 to `PI_ERR_INT_PEND`; reads `0x448`, `0x468`, `0x200058`, `0x200078`, `0x200088`, `0x200068` (read to clear); stores -1 to
`IIO_IECLR`; reads `NI+0x8088`.

## fn_572d8: node-level Hub init (0x572d8-0x57384, established)

`fn_53e3c()` stored in the PROM statics at `0xa800000000104400`; `PI_ERR_INT_PEND` := 12; when `NI+0x8008` and `0x3eff000000`
equals `0x2000000000` read `NI+0x8088`; `IIO_IECLR` := `0x10000`; then `fn_53d30`, `fn_53c2c`, `fn_53b14`, `fn_53a70`, `fn_5399c`, each
with the Hub base `0x9200000001000000` and a pointer into the statics (`0x104408`, `0x104458`, `0x1044a8`, `0x104568`, `0x104588`).

## fn_57384: checkpoint (0x57384-0x573dc, established)

`a0` = code. `fn_5ab14(code)`; then, if `fn_585a8()` is non-zero and `IIO_SCRATCH_REG0` bit 21 is clear, `fn_3bc04(fn_569a8(), code)`.
Observed nine times, each with bit 21 clear (`IIO_SCRATCH_REG0` read `0x100800000`), so the `fn_3bc04` call is taken.

## fn_57474: keep the flag word across lost FPU state (0x57474-0x57558, established for the save half)

`a0` = mask. Reads `$f0` (`fn_03f80`); when `fn_585a8()` is non-zero stores `$f0 >> 60`, `>> 40`, `>> 20` and `$f0` to
`MD_PERF_CNT2`..`CNT5`. Calls `fn_5862c`. When `fn_585a8()` is now zero, rebuilds the word as `cnt2 << 60 | (cnt3 & 0xfffff) << 40 |
(cnt4 & 0xfffff) << 20 | (cnt5 & 0xfffff)` (reads `CNT5`, `CNT4`, `CNT2`, `CNT3` in that order) and writes `($f0 & ~mask) | (mask &
word)` back with `fn_03f74`. The stock run takes the save half and returns after the second `fn_585a8` call; the restore half (the three reads and the `fn_03f74` write) is inferred.

## fn_57844: printf (0x57844-0x57894, established)

`a0` = format, `a1`-`a7` arguments spilled to the frame; calls `fn_26310(output descriptor, 0, format, pointer to the arguments)`
and returns 0. About 1,180 callers in the image.

## fn_57894: choose the console (0x57894-0x57a7c, established for the first loop pass)

`a0` = context, `a1` = a string of letters, `a2`, `a3`, `a4`. Selects the first console descriptor (`fn_58b30(+24)`), `fn_580e8(a4)`,
then scans the string, one letter per pass, ending at the terminator or at the first letter that succeeds:

- `j`: `fn_585a8()` non-zero and `fn_5aa30() > 0` choose descriptor +96.
- `e`: unless an earlier `e` returned negative, `fn_5ab14(26)`, `fn_37e30()`, `fn_5ab14(28)`; a positive result chooses +240.
- `i`: with `fn_585a8()` non-zero and `IIO_SCRATCH_REG0` bit 34 clear: `fn_5ab14(83)`, `fn_56ad0(ctx, 2, a2, -1, a3)`, `fn_5ab14(84)`;
  a non-negative result sets `$f4 := ctx[0]` and chooses +168.
- other letters are ignored.

A chosen descriptor is selected with `fn_58b30` after the scan step. Ends with `fn_5ab14(29)`, `fn_37df0(ctx)`, `fn_5ab14(30)`.

## fn_57a7c: read the hex environment setting (0x57a7c-0x57afc, established)

`a0` = context. `fn_581b4(ctx + 440, "pwr q")`; `fn_541c0(ctx, 0)` negative is returned as is; `fn_53f34(ctx, buffer, 0, 0)` (96-byte
buffer on the stack) negative is returned as is; else `strtoul(buffer, 0, 16)` truncated to 32 bits and sign-extended.

## fn_57afc: strtoul (0x57afc-0x57e78, established for the digits-only and prefix paths seen)

`a0` = string, `a1` = end pointer (may be 0), `a2` = base. Stores the string start through `a1` first. A first byte that is not a
letter or digit: skip spaces and tabs only, then one `+` or `-`. Base 0: `0x`/`0X` 16, `0b`/`0B` 2, a leading `0` 8, else 10.
The first byte must be a letter or digit whose value (digit, or letter - 55 upper case, - 87 lower case) is below the base, else
return 0 with the end pointer at the start. A `0x` prefix with base 16 (or `0b` with base 2) is skipped only when a hexadecimal
digit (a 0 or 1) follows it. Then digits accumulate as `acc = base x acc + value` in 64 bits until a byte that is not valid; the
end pointer is stored; the result is negated for `-`.

## Rebuild notes

- The two function entries `fn_57090` and `fn_57a44` in `functions.txt` were continuations of `fn_5706c` and `fn_57894` and are
  merged into them.
- Larger than SGI's after rebuilding, placed in the flash tail and entered by a jump: `fn_56610`, `fn_5714c`, `fn_57288`, `fn_572d8`,
  `fn_57384`, `fn_57474`, `fn_57844`, `fn_57894` (about 1.8 KB together). Every other function is the same size or smaller.
- The rebuilt functions keep SGI's order and width of every device access. Their stack frames differ (different callee-saved
  registers, other frame sizes), which is the one declared RAM divergence in `origint/prom/divergences.d/l.txt`.
- The image must supply the format strings and the gp table: nothing of either is copied into the rebuild.
- Not run by the stock run, so checked by reading only: the other console descriptors in `fn_56610`; the bus-error catch, the
  xbow-class and diag-message paths in `fn_56b9c`; the Origin 2000 delay, and the "-1" result of `fn_45334` in `fn_56d68`; revision 2 in
  `fn_5706c` and `fn_5714c`; the processor-present combinations other than "A present, B absent" in `fn_5714c`; the `NI_PORT_ERROR`
  read-to-clear in `fn_572d8`; the restore half of `fn_57474`; the negative-result paths in `fn_57a7c`; `strtoul`'s whitespace, sign,
  `0b` and octal paths.
- `fn_55590`, `fn_5566c` and `fn_57afc` were also run against SGI's bytes under Unicorn (VR5432 model) on random strings,
  including the whitespace, sign, `0b`, octal and odd-base cases: 4,000, 2,000 and 6,000 inputs (twice, with and without an end
  pointer, for `strtoul`), results and end pointers identical.

## Unverified paths covered by the differential harness

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_5706c` with revision 1 and with revision 2 of the network interface (the other port parameter): every register access matches. The rest of the list above stays read-only. `fn_56610`'s other consoles and `fn_5714c`'s processor combinations were not scripted.
