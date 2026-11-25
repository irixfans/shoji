# IP27 CPU PROM 6.156: memory set-up and tests, the PROM copy to RAM, Hub interrupt diagnostic, node identity (flash 0x55590-0x57e78, second slice)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets = flash offsets) and the stock request trace on
QEMU's `origin200` with one processor, taken from the end of the banner line to the DONE that follows the PROM-to-RAM copy
(4,830,142 records). Trace results are model behaviour, not hardware. Grades: **established** = read in the instructions and seen in
the trace; **observed** = seen in the trace; **inferred** = read in the instructions only (a path the stock run never takes);
**software expectation** = a register's name or meaning taken from public Linux headers, the QEMU manual page or the chips pages;
**unknown**.

These are the eleven functions of the range that run in this slice and not before the banner; package l's spec
([spec-ip27prom-l](spec-ip27prom-l.md)) covers the others (string helpers, console printf, UART and Hub set-up). Every function
runs in the mapped window with the PROM's stack and gp set. SGI's code reaches addresses and string bases through the gp table of
doublewords in flash (gp = `0xc00000001fce5028`); the entries used here are listed next. The strings are in SGI's image and
stay there: the code adds a byte offset to a base, and the offsets are named in `src/pk_l2.rs`.

## gp table entries used (read from flash, no side effect; established)

| gp offset | Value in 6.156 | Meaning |
|---|---|---|
| -31024, -31000 | flash `0x5dfe8`, `0x65fe8` | string bases |
| -31016, -31008 | `0xc00000001fcdddd0`, `0xc00000001fc00000` | end and start of the PROM image (length `0xdddd0`) |
| -30992 | flash `0x0671c` | layout the node-identity parser takes |
| -30976 | flash `0x32740` | output descriptor printf prints through |
| -30912, -30864 | `0x9200000001000020`, `0x9200000001000090` | PI registers: processor number, wait state |
| -30832, -30824 | `0x9000000010000000`, `0x9000000030000000` | PROM copy source on this node, and on another node (plus the nasid in bits 39:32) |
| -30808 | `0x9200000001a00000` | the node's memory-controller window (node alias) |
| -30480, -30224 | `0x90000000c0000000`, `0x90000000c0000200` | uncached directory space, and the offset of a directory entry's word pair |
| -29784 | `0x9600000001a00000` | node RAM at 0x1a00000, cached |
| -29768, -29760, -29752, -29744 | `0x8000ffffffffffff`, `0x800000000000ffff`, `0xc00000000006`, `0xdaedbaefdaedbaef` | test patterns and a directory state word |
| -29736 | `0x9200000001a000a8` | the window where the identity text is read |
| -29720, -29728, -29712, -29704, -29880, -29696 | `0x...1000430`, `0x...1000450`, `0x...1000458`, `0x...1000438`, `0x...1000400`, `0x9200000002400208` | PI error status A and B, their clear registers, PI_ERR_INT_PEND, and a register of node 2's Hub window |

## Registers (software expectation: Linux `hubpi.h`, `hubmd.h`; the chips Hub page for the 0x1a00000 alias)

| Address | Name | Use |
|---|---|---|
| window `+0x18` | `MD_MEMORY_CONFIG` | the bank probe writes a 3-bit type per bank into bits 23:0 (bank n at bit 3n) and sets bit 28 (`0x10000000`) when all memory is premium; the copy routine reads bit 28 as the directory format; fn_46a90 (outside this slice) turns the register into a mask of eight 3-bit size codes. Observed: `0x1e4fa80f000004` before, `0x1e4fa81fffffff` during, `0x1e4fa80f000004` after the probe |
| window `+0x20` | refresh counter | `0x800000000000057d` written once (observed) |
| window `+0x90`, `+0x98` | directory selector pair | 16 values `n << 32 \| 0x29` written to each (observed) |
| window `+0xa0` | refresh control | read, then `0x3212` written (observed) |
| `0x1000020` | PI processor number | read by fn_56548 (observed 0); the exception handler writes Cause and EPC here |
| `0x1000090` | PI wait state | 319, 63, 320, 64 written by fn_56038 (observed) |
| `0x1000400` | `PI_ERR_INT_PEND` | `0x300000` written by fn_56548's catcher path (observed) |
| `0x1000430`/`0x1000438` | PI error status A / its clear | read (observed `0xc002008c00000000`), then zero written (observed) |

## fn_5571c: take a lock (0x5571c-0x55738, established)

`a0` = bit number. Calls fn_546b0 (take lock `a0` of `MD_PERF_CNT0`, interrupts off) with a1 = 0, meaning no time limit, and returns its
result. Frame 16 bytes with the return address at +0; hand-written because the frame the callee runs in is read by the comparison.

## fn_569cc: printf when diagnostics are on (0x569cc-0x56a24, established; print path inferred)

`a0` = format, `a1`-`a7` = arguments. Stores a7 down to a1 at +72 down to +24 of an 80-byte frame, then the return address at +0 and the
format at +16, so the seven registers form a va_list from +24. Calls fn_03fd0; when it returns non-zero calls fn_26310 with the output
descriptor from gp -30976, a1 = 0, the format and the va_list pointer. Returns 0. In the stock run fn_03fd0 returns 0 every time (diagnostics
off, 44 calls); the print branch is inferred.

## fn_55738: copy the PROM to RAM and verify it (0x55738-0x55918, established; failure reports inferred)

`a0` = mode. Frame 192; a 120-byte catcher buffer at +0.

1. nasid = low 16 bits of fn_5ac1c (sign-extended); `directory_hi` = bit 28 of `MD_MEMORY_CONFIG` of that node (a read, observed once).
2. Source = the local source (gp -30832) when fn_5ac1c still returns the same nasid, else the remote source (gp -30824) + nasid << 32.
   Destination = nasid << 32 \| the cached RAM alias. Length = image end - image start = `0xdddd0`.
3. fn_47668 (set up the destination: name text, destination, length rounded up to 4 KB, `directory_hi`, mode); a negative result returns -1.
4. A progress line (fn_569cc), then fn_05668(source, destination, length): the copy (113,600 RAM stores in the stock run).
5. Mode 2 stops here (prints "done", returns 0). Otherwise: progress line, fn_056e0(source, destination, length, buffer) as the read-back
   verification (a negative result calls fn_2b050(buffer, 0, 0) and returns -1), a progress line, then fn_2a840 over the destination.
   A zero low byte of the sum means the copy is good: print "done", return 0.
6. Otherwise report the bad RAM sum (low byte and sum), sum the original, and log through fn_58a40 (tag, code 41 when the original sums
   to zero low byte, meaning the copy was bad; code 40 and a second report when it does not), return -1.

Established: steps 1-5 with a good checksum (the stock run). Inferred: step 6, the remote source, the negative returns. The image's byte
sum over `0xdddd0` bytes is zero (promkit's `promgen64-byte-sum` check agrees), so a hybrid image whose bytes differ from SGI's must
have its sum restored or this routine takes step 6; the choice of the byte is the packer's.

## fn_55a98: stuck-bit test of a directory entry and a memory word (0x55a98-0x55e9c, established for the good path; fault and failure paths inferred)

`a0` = wide (0: 16-bit directory words, else 48-bit), `a1` = physical address in node-RAM space (nasid in bits 39:32), `a2` = verbose.
Frame 496: node state buffer +0, catcher buffer +80, saved catcher +184, cause text +192, spills at +272 and +400..+424.

1. Optional progress line. fn_2b948(nasid, 0) and fn_2b948(nasid, state) read the node's error state; fn_37fe0 non-zero reports it, calls
   fn_2b3e0 and makes the result -1.
2. Arms a bus-error catcher (fn_5aee4). When it fires: report the node and slot, read Cause through fn_0411c(13), have fn_2b2a4 name it,
   report, log through fn_58a40 (code 44) and return -1.
3. The directory entry's address: bits 7:4 of the entry from `(a1 >> 3) & 0x1f0`, node bits from `a1 & 0xff00000000`, `(a1 >> 2) & 0x3ffffc00`,
   OR the entry space at gp -30224. Writes bit 63 to the word pair, reads both back masked (16 or 48 bits) and reports any set bit as
   "stuck at 1"; writes the 0x800...ffff pattern (or `0x8000ffffffffffff` when wide) and reports masked values different from the mask as
   "stuck at 0". Each failure logs code 44 and makes the result -1.
4. Writes the entry its state: narrow `0x3a0` and the second word 0; wide `0xe080` and 0; and the directory base word 6 (narrow) or
   `0xc00000000006` (wide), the last as the delay-slot instruction of the branch over the next progress line (a fault there reports from a
   delay slot).
5. Disarms and re-arms the catcher. When it fires: writes `0x11111111` to PI+0x20, calls fn_2b948 and fn_2b050(pair, 1, 1), returns -1.
6. Writes `0xdaedbaefdaedbaef` to the address (in the delay slot of fn_2b948(nasid, 0)), zero, flushes (fn_2afd4) and reads back, invalidates
   (fn_2af60); a non-zero read reports "stuck at 1", code 43. Writes all ones, flushes, reads, invalidates; any other value reports "stuck at 0".
   The results of fn_2afd4 and fn_2af60 are or-ed into the return value. fn_2b948(nasid, 0) and the catcher are disarmed on the way out.

Observed (stock run): one narrow-format pass with no failure; the directory writes `0x8000000000000000`, `0x800000000000ffff`, `0x3a0`, 0 and
state 6 at `0x100c0000000`/`0x...200`/`0x...208`. Inferred: every report and both catcher paths.

## fn_55e9c: address and size of a memory bank (0x55e9c-0x55f48, established)

`a0` = nasid, `a1` = bank, `a2` = out pointer for the address (or 0), `a3` = out pointer for the size (or 0). Saves nasid << 32 at +0 of
its frame, reads `MD_MEMORY_CONFIG` twice (once as the argument of fn_46a90, which decodes the eight size fields into a bitmask, once to
take bits 33:32 shifted right one). `*a2 = (nasid << 32) \| ((bank xor that bit) as int32 << 29)`. `*a3` = 0 when bank's 3-bit field of the
mask is 0, else `0x400000 << field`. Returns that size, or the decoded mask when `a3` is null. Observed: nine calls, reading
`0x1e4fa82f000004`.

## fn_55fd8: the eight size fields (0x55fd8-0x56038, established)

`a0` = nasid, `a1` = out. Calls fn_46a90 on `MD_MEMORY_CONFIG` (the read is the delay slot of the call in SGI's code) and stores the eight
3-bit fields of the result one per byte at `a1[0..8]`. Returns fn_46a90's result.

## fn_56038: Hub interrupt diagnostic (0x56038-0x562cc, established for the passing path; failure paths inferred)

`a0` = mode. Mode 2 returns 0 at once. Otherwise: PI wait state <- 319; fn_53870(63); fn_537e4(1024, 1024, text) raises the L2 interrupt
and must return non-negative, then wait state <- 63 and fn_537e4(1024, 0, text) must return non-negative (the clear); fn_53698(63);
fn_53870(64); wait state <- 320; the same two calls with 2048 for L3 (wait state 64 for the clear); fn_53698(64); fn_548b0(tag, mode).
Returns 0. A negative result anywhere ends in the failure report: fn_537d8(0, 157), the slot nibble (fn_569a8), the processor number
(fn_5aa80), fn_53744(tag, cpu, cpu) and fn_58a40(tag, slot, fn_58ac4(slot)); the function returns the slot nibble. In mode 3 the two L2
failures first print which half failed. Observed: wait state writes 319, 63, 320, 64 and no failure.

## fn_562cc: read and print the node identity (0x562cc-0x56548, established for the not-found path; the rest inferred)

`a0` = nasid, `a1` = detail, `a2` = out pointer. Frame 1296: controller text buffer at +0 (1024 bytes), the parsed record at +1024, its
three bytes at +1120..+1122, the first page at +1128, the second at +1160, a scratch string at +1192, the identity address at +1256, `detail` at
+1264. Takes lock 18 (fn_5571c), clears byte 0, reads the identity text with fn_39f6c from `(nasid << 32) + gp -29736`, and looks for the board
markers (two names) with fn_41e5c. Neither found: `*out = -1`, result -1 (this is what the stock run does). A marker found: a third marker
searched from there gives a hex number (fn_57afc, base 16, six bytes past the marker) stored in `*out`. With `detail` zero it returns 0.
Otherwise fn_3e054 reads the record (non-zero: -1), `*out = 0`, fn_3ded8 parses it (non-zero: `*out = -1`, -1), fn_1b80c reads the two pages
(non-zero: print "not available", 0); prints the family header; page A (type byte 1) gives a 10-byte serial and a 19-byte part number, page B
(type byte 32) a 6-byte word, a 6-byte revision, six numbers and a 14-byte name (each through fn_549dc into the scratch string, NUL-terminated);
a page of another type prints "not available" with its type byte. Releases lock 18 (fn_556d8) on every path. Returns 0, or -1.

## fn_56548: acknowledge the PI error status (0x56548-0x56610, established for the caught-fault path; the rest inferred)

No arguments. Frame 128: catcher buffer +0, saved catcher +104, processor number +112. Reads PI+0x20 (the processor, sign-extended 32),
then that processor's status (A at +0x430 for 0, B at +0x450 else). When `(status >> 25) & 0x1fffffffff == 0x480041` and bit 63 is set, returns 1.
Otherwise arms a catcher; when it fires it disarms and writes `0x300000` to PI_ERR_INT_PEND. Else it writes zero to that processor's clear
register (A: +0x438, B: +0x458) and reads `0x9200000002400208` as the delay slot of the call that disarms the catcher: the read faults (observed
in the stock run: the exception handler writes Cause `0xffffffff8000001c`, bit 31 set because the read is in a delay slot, then EPC), the catcher
catches it and the routine runs its first path again. Returns 1 on every path. Observed: status read `0xc002008c00000000`, clear write, caught fault,
`0x300000` write. Unknown: why node 2's register is read (it is not present on the Origin 200).

## fn_566c8: probe the memory banks (0x566c8-0x568ec, established for one standard bank; premium, mixed, empty inferred)

`a0` = nasid, `a1` = out (u16). Stores 0 to `*a1`. Progress code 75. Reads `MD_MEMORY_CONFIG`, keeps it AND `0xffffffffef000000`, writes it back
OR `0x10ffffff`. For each bank 0-7 calls fn_28460(`0x9600000000000000 + nasid << 32 + bank << 29`, &flag): 0 = no memory; 4 asks fn_28320
(non-zero turns the type into 3). fn_282e0(type) names the size; prints the bank line (premium when the flag word is non-zero). A premium bank
sets bit `bank` of `*a1`; a standard bank sets a seen flag. The type goes into the 3-bit field for the bank (`type << 3*bank`, 32-bit) and
`0x400000 << type` adds to the total. After the loop: standard only: nothing; both: two lines (mixed, treating all as standard); premium only: bit 28
set in the configuration; neither: a "no memory" line. Writes the configuration and prints the total in MB (`total >> 20`) and the kind. Observed: the
register ends with 4 in its low 24 bits (bank 0 has type 4, the other banks none, no premium bank). Returns nothing.

## fn_568ec: refresh set-up (0x568ec-0x569a8, established)

`a0` = nasid, `a1` = period (observed 90,000,000). Progress code 74. Writes the pair `n << 32 \| 0x29`, n = 0..15, to window+0x90 then +0x98 each time.
Writes `period * 15620 / 1,000,000,000 \| 1 << 63` to window+0x20 (observed `0x800000000000057d`), waits 156 us (fn_5ad88), reads window+0xa0
and writes `0x3212` there. Returns fn_5ad88's result.

## Unverified

Paths the stock run does not take are inferred from the instructions, not run: fn_569cc's print branch; fn_55738's remote source, mode 2 and all
failure reports; fn_55a98's catcher paths, stuck-bit reports and the wide format; fn_56038's failure reports; fn_562cc after the marker test;
fn_56548's processor-B and clean-status paths; fn_566c8's premium, mixed and empty cases. No Unicorn run was made.

## Differences from SGI's code the comparison tolerates

`divergences.d/l2.txt` holds four lines. Frame sizes equal SGI's, so every callee runs at SGI's stack addresses, and Rust's own saves and
spills through sp are dropped by the per-instruction store rule like SGI's.

- fn_562cc and fn_55a98 keep locals in the frame and reach them through a computed pointer where SGI uses sp, so their stores are not sp stores
  and `ramstk` drops them inside the function's frame.
- fn_28460 (SGI's, not rebuilt) stores a flag word through the pointer fn_566c8 passes; Rust places that local at another offset, so a `ramloc`
  line compares those eight stores by width and value.
- Seven functions are larger than SGI's (fn_569cc, fn_55e9c, fn_562cc, fn_55738, fn_56548, fn_566c8, fn_55a98) and sit in free flash
  (`.text.ovf.`). fn_56548's bus error stores its EPC, which differs there (`reqval` line); the write, its place and width stay compared.
- fn_568ec divides by a constant, which the compiler turns into a multiply: fewer instructions before the 156 us wait, with no effect on the
  requests.

## Trial result

Stock capture to the DONE after "Copying PROM code to memory" (4,830,142 records, 733 MB) against the hybrid image with these eleven functions
and the 205 of the first slice, from the committed tree with no local changes: requests identical (499,303), console identical (200 bytes), RAM
stores identical outside the declared lines. Removing any one of the three store lines or the `reqval` line makes the comparison fail. The
byte-sum fix, the RAM copy's range (`copy.txt`) and the overflow-to-function mapping in `promtrace.py` that the first runs of this slice lacked
are all in the tree now. The seven overflow functions that stock runs only before the copy sit past the copy's end; fn_569cc, which can run
later, sits below it.
