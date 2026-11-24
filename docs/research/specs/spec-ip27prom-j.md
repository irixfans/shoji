# IP27 CPU PROM 6.156: Bridge sanity diagnostic, II register helpers, slot tables and byte fill (flash 0x4421c-0x474a8)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets = flash offsets) and the stock request trace on
QEMU's `origin200`. Trace results are model behaviour, not hardware. Grades: **established** = read in the instructions and seen
in the trace; **observed** = seen in the trace; **inferred** = read in the instructions only (path the stock run never takes);
**software expectation** = a register's name or meaning taken from public Linux headers, the chips pages or the QEMU manual text.

The rebuild is Rust (`src/pk_j.rs`) except `fn_451ac`, which is eleven instructions of hand assembly because the compiler cannot
put the loop's last store in the branch delay slot and the function would not fit. Each function is linked at SGI's address and
is no larger than SGI's. Message text and the two small word tables stay in SGI's image and are read by flash address.

## Addresses used

Node-indexed uncached I/O window: `0x9200000000000000 + (nasid << 32) + offset`.

| Offset | Name | Use here |
|---|---|---|
| `0x01c00000 + 0x20` | `IIO_WCR` (widget control) | fields set by `fn_44d38`, `fn_453d0`, `fn_45440`; read by `fn_444b0` for the widget number in bits 3:0 |
| `0x01c00000 + 0x100`, `0x110`, `0x118` | `IIO_ILAPR`, `IIO_IOWA`, `IIO_IIWA` | opened wide by `fn_454fc`; `IIO_IIWA` also by `fn_44cb8` |
| `0x01c00000 + 0x128` | `IIO_ILCSR` (link control) | bit 8 set by `fn_44cdc`, bit 10 by `fn_45390`, bit 13 read by `fn_45494` |
| `0x01c00000 + 0x130`, `0x140`, `0x148` | `IIO_ILLR`, `IIO_IGFX_0`, `IIO_IGFX_1` | cleared by `fn_4553c` |
| `0x01c00000 + 0x160` to `0x190` | translation table entries 0 to 6 | cleared by `fn_4553c` |
| `0x01c00000 + 0x198` to `0x1d8` | `IIO_IOPRB_0` and 8 to f | bit 42 set by `fn_4553c` |
| `0x01c00000 + 0x308` to `0x340` | `IIO_PRTE_0` to 7 | read then cleared by `fn_4553c` |
| `0x01c00000 + 0x400` to `0x5f8` | CRB entries a, b, c, d (0x20 per entry, 15 entries) | cleared by `fn_451ac` |
| `0x01c10000`, `0x01c20000` (+0, 8, 0x10, 0x18, 0x20, 0x28), `0x01c30000` (+0, 8) | II blocks `IIO_IBLS_0/1` and a third block chips does not name | read and cleared by `fn_4553c` |
| `0x01800000 + 0x10` | `PI_IO_PROTECT` | set to all ones by `fn_454fc` |
| `0x01800000 + 0x90`, `0x98` | `PI_INT_PEND_MOD`, `PI_INT_PEND0` | the interrupt test in `fn_444b0` |
| `0x9000000010000090` (word) | machine-type word | non-zero on the Origin 200 (established, read by `fn_450f4`, `fn_461fc`) |
| `0x90000000100000a8` (word) | configuration flags | bit 0 clear on a deskside (QEMU Hub/IP27 manual page; software expectation), read by `fn_461fc` |

Bridge registers are 32-bit values in the low word of an 8-byte slot, so every access is the chips offset + 4 (software expectation
for the names, from the chips Bridge page and Linux): widget id `0x04` (part number bits 27:12, manufacturer bits 11:1, revision
bits 31:28), status `0x0c`, control `0x24`, request timeout `0x2c`, interrupt target `0x34`/`0x3c`, error command word `0x44`, LLP
`0x4c`, direct map `0x84`, arbitration `0xa4`, bus timeout `0xc4`, interrupt status `0x104`, interrupt enable `0x10c`, interrupt
reset `0x114`, host-error interrupt `0x12c`, device(n) `0x204 + 8n`, response-buffer maps `0x284`, `0x28c`. The word at `0x7c`
(slot `0x78`) is not named in chips. Part numbers: `0xc002` Bridge, `0xd002` XBridge, `0xd102` PIC, `0xd112` PBridge
(software expectation; the code treats them as such).

## fn_4421c: Bridge reset (0x4421c, established, run 3 times)

Argument: the Bridge's address. No result (callers ignore it). Frame 48 bytes.

1. Control word := (control & ~0xf) | widget number, the widget number being bits 27:24 of the Bridge's own address.
2. Read status word `0x0c` (value discarded), read control (kept), read the id (kept).
3. Control := control with bits 27:24 cleared; read control back; wait 2000 loops (`fn_045bc`); control := control with bits 27:24 set;
   read control back; error command word := 0.
4. Call `fn_371ac` (reset of the Bridge's interrupt registers; not rebuilt).
5. Slot byte := `fn_450f4(fn_549b8())`. Direct map := (slot byte & 0xff) << 20.
6. If (id>>28 | ((id>>12)&0xffff)<<4) is below `0xc0022` (a Bridge older than revision 2), print the "arbitration delay turned on"
   message and arbitration := `0x2ff08`. The stock run never takes this branch (inferred); the id there is `0x4c00206d`.
7. Response-buffer maps (both words) := `0x88889999` when the id word reads as part `0xd102` with manufacturer 36, or, failing that,
   a second read as part `0xd112` with manufacturer 36; else `0xba98`. The id is re-read for every test (up to four reads), as SGI does.
8. Bus timeout |= `0x3ff`; LLP := (LLP & ~0x3ff) | `0x3e0`.

## fn_444b0: Bridge sanity diagnostic, "bridge_sanity" (0x444b0, run once; many paths inferred)

Arguments: `flags`, the Bridge's address. Result: 0 pass, 51 a check failed, 81 took an exception. Frame 256 bytes; the exception
handler's buffer (13 doublewords) is at the frame bottom, the saved handler word at +104.

Flag bits (software expectation, from use): low nibble 2 = return 0 at once; 3 = always pass the name to the summary routine and keep
going after errors; bit 0 print "Running ..."; bit 4 pass the name to the summary routine; bit 5 keep going after errors; bit 6 skip the
reset-value checks.

Order of requests (established unless stated):

1. `fn_5aee4(buffer, &saved)` arms the fault handler (it returns a second time, non-zero, if a bus error hits later). Non-zero return
   (inferred, not run): print the "took an exception" line, call `fn_3ecfc`, `fn_3ecb8`, `fn_3ec74` on the two structure names, call
   `fn_58a40(name, 81, message)`, `fn_5af4c(saved)`, return 81.
2. Low nibble 2: `fn_5af4c(saved)`, return 0 (inferred; not run).
3. If bit 0: print "Running %s diag (Bridge base = 0x%08x)".
4. `part = fn_37314(bridge, name)` (part number, or -1 for an unknown id). Error count := 1 if negative else 0.
5. If part is `0xc002` and status bit 5 is clear: count an error, print "PCI bit set to 0 sn status reg".
6. If bit 6 is clear (reset-value checks, established): read request timeout; require its low 20 bits all ones (else print and count). Read
   control. XBridge/PIC/PBridge: after masking the low byte it must be `0x0f003200` or `0x0f004200`; others: `0x7f0033ff` or `0x7f0043ff`
   (else count and print two expected values and the value read; the first two are shifted right 8 for the XBridge family). Read
   device(0) and device(1): expect `0x18001000`, `0x18001002`. Then device(2) up to device(n-1), n = 4 for PIC and PBridge and 8 for
   others, expecting `0x18001004 + (k-2)`. Each mismatch is counted and printed with the expected and read values.
7. Read interrupt status; non-zero: count, print, read it a second time for the printed value.
8. Interrupt target registers: write `0xa5a5a5a5` to `0x3c`, `0x5a5a5a5a` to `0x34`; read each back (`0x34` masked to 20 bits, expected
   `0xa5a5a`); count and print on mismatch.
9. Read the hub's `IIO_WCR` low nibble (the widget number) for the Bridge's node (bits 39:32 of the Bridge address). Interrupt target
   upper := ((node << 6 | 0x8000) & 0xffff) | widget << 16; lower := low 32 bits of the node's `PI_INT_PEND_MOD` address; interrupt
   enable := `0x1000000`.
10. For interrupt numbers 0 and 7 to 19 (1 to 6 skipped, SGI's loop shape): write the number to the host-error interrupt word and, if it
    reads back equal, write `0xdeadbeef` to the word at `0x7c`. If interrupt status is not `0x1000000`, up to 1000 times wait 100
    (`fn_5ad88`) and read it again until it is. Read it once more; mismatch is counted and printed. Then up to 1000 reads of
    `PI_INT_PEND0` (delay 100 between) until bit `1 << n` is set; after 1000 failures count and print (number, bit, last value). Then
    interrupt reset := 8, `PI_INT_PEND_MOD` := n, one read of `PI_INT_PEND0` (discarded). The loop stops after the first iteration
    that leaves a non-zero count unless bit 5 is set or the low nibble is 3.
11. Interrupt enable, interrupt target upper and lower := 0. `fn_5af4c(saved)`.
12. Errors: `fn_58a40(name, 51, ...)`, print the count, return 51. No errors: if bit 4 is set or the low nibble is 3, `fn_548b0(name,
    flags)`. Return 0.

The stock run takes: step 3 and 4 (part `0xc002`), the status test passing, step 6 in its Bridge form with no mismatch, steps 7 to 11,
no errors. Not run: the exception path, step 2, steps 4 to 6 error branches, the XBridge-family comparisons, the retry loops' failure
exits and the error return (inferred, read twice against the instructions).

## II helpers (all established, run during node set-up)

Every one is `ii = 0x9200000001c00000 + (nasid << 32)` plus a register offset, with 64-bit accesses.

| Function | Behaviour |
|---|---|
| `fn_44cb8` | `IIO_IIWA` := `0xff01` |
| `fn_44cdc` | read `IIO_ILCSR`, OR `0x100`, write it, wait 10000 (`fn_045bc`), write the same value again, wait 10000 |
| `fn_44d38(nasid, v)` | `IIO_WCR` := (WCR & ~0xe000) | (v & 7) << 13; wait 10000 |
| `fn_45390` | `IIO_ILCSR` |= `0x400`; wait 10000 |
| `fn_453d0(nasid, v)` | `IIO_WCR` := ((WCR & ~0xf) | (v & 0xf)) & ~0x10; wait 10000 |
| `fn_45440(nasid, v)` | `IIO_WCR` := (WCR & ~0x20000) | (v & 1) << 17; wait 10000 |
| `fn_45494` | returns 1 if bit 13 of `IIO_ILCSR` is set; otherwise prints the "check Hub I/O link" warning and returns 0 |
| `fn_454fc` | writes all ones to `IIO_ILAPR`, then `PI_IO_PROTECT`, then `0xff01` to `IIO_IOWA` and `IIO_IIWA` |
| `fn_451ac` | for each of 15 CRB entries writes zero to the four registers a, b, c, d |
| `fn_4553c` | reads and clears `IIO_PRTE_0..7`; reads `+0x430008` and clears `+0x430000`; clears `IIO_WSTAT` (+8), `IIO_IGFX_0/1`, the seven translation entries; reads `+0x410018`, `+0x420018`, `+0x410000`, `+0x420000`, then zeroes offsets 0, 8, 0x10, 0x20, 0x28 of both blocks; clears `IIO_ILLR`; calls `fn_451ac`; then for the nine `IIO_IOPRB` registers, read and write back with bit 42 set |
| `fn_451ec(nasid, id)` | part = id bits 27:12. 0xc002 or 0xd002: `fn_44cdc`, `fn_45440(1)`, `fn_44d38(3)`, `fn_45390`; 0xc003 or 0xc102: same with `fn_44d38(4)`; part 0 (inferred): `r = fn_44dcc(nasid)`, revision = id>>28, if revision >= 2 `fn_44d8c`, then `fn_44d38(3 or 4, 4 when revision >= 3)`, return r at once if it is negative. All but the negative return end with `fn_44cb8` and return the 1, or `r` |
| `fn_45334(a0, a1)` | `fn_157fc(a0, a1, 1)` and its result |

## Slot lookups and tables (established paths marked)

`fn_450f4(code)`: low nibble >= 8 gives `0xff`. Otherwise it indexes a table of words in SGI's image at `0x1fcd4cc8 - K + 4 * (code & 7)`
(`K` = 11812 when the high nibble is 5; else 11836 if the machine-type word is zero, 11820 if not) and returns the low byte
(observed: the Origin 200 path, `K` = 11820). `fn_461fc(v)`: if the machine-type word is non-zero it returns `2 - (bit 7 of v)`
(observed); else it reads the configuration-flags word and indexes `0x1fcd4cc8 - 11896 + 4 * (v & 7)` if bit 0 is clear, `- 11864` if
set (inferred). `fn_45184(node)` = `fn_450f4(fn_5485c(node) & 0xff)`; `fn_45424(node)` calls `fn_45184` with the same `a0`. The tables hold per-slot bytes and are
not copied here: the user's image supplies them.

## fn_47364 and fn_4667c: fill and zero (0x47364, 0x4667c, established, called from many places)

`fn_47364(p, c, len)` returns `p`. The byte `c & 0xff` is stored: if len >= 8 and p is not 8-byte aligned, bytes up to alignment or the end;
then blocks of 32 bytes as four doubleword stores in the order +24, +16, +8, +0, while at least 32 bytes remain; then doublewords while at
least 8 remain; then single bytes. `len < 8` goes straight to bytes. The store order matters to the RAM-store comparison (a block does not
fold into one record). `fn_4667c(p, n)` = `fn_47364(p, 0, n)`. Paths with 8 <= len < 32 after alignment are not run (inferred).

## Stack and register state

Frames match SGI's size where a callee stores to the stack below (`fn_4421c` 48, `fn_444b0` 256, `fn_451ec` 64), so those callees' slots
land at SGI's addresses. The rebuilt functions' own frames differ and are declared in `origint/prom/divergences.d/j.txt`. Callees that
spill dead argument registers see different leftovers.

## Paths the stock run does not take

The stock run reaches no exception path, no error print and no XBridge-family branch in `fn_4421c` and `fn_444b0`, the non-Origin-200
branches of `fn_450f4` and `fn_461fc`, the part-0 branch of `fn_451ec`, the link-down warning of `fn_45494`, and the 8 to 31 byte
fill. Those are graded *inferred*. As a cross-check the instruction bytes of SGI's functions and of the rebuilt ones were run side by
side under an instruction-level emulator with every call stubbed and every device or table read scripted from one seeded generator
(hundreds of scripts per function, including all-good, all-random and forced values). The ordered device accesses, call arguments, result and
callee-saved registers were identical, and between them the runs executed every instruction of SGI's functions except dead code
(`fn_444b0` 0x448b4, a branch that cannot be taken after the 1000-count loop; `fn_461fc` 0x46288, a table-range test that is always
true). The fill was compared the same way over 1,712 alignments and lengths. This shows the rebuild matches SGI's code, not the hardware.

## Unverified paths covered by the differential harness

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_47364` for 9 combinations of alignment and length that take the byte, doubleword and 32-byte block paths (lengths 7, 8, 9, 20, 31, 32, 45, 70 and 100): the order, width and value of every store match.
