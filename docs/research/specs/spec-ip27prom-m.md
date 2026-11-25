# IP27 CPU PROM 6.156, work package m: node start-up helpers and the main routine (flash 0x57e78-0x595cc, and the routine it begins)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200`
(2,942,547 requests, from reset to the end of the banner line). Grades: **established** = read in the instructions and seen in the
trace; **observed** = seen in the trace; **inferred** = read in the instructions only; **unknown**. Trace results are model
behaviour, not hardware. Addresses are flash offsets; this code runs through the mapped window (`0xc00000001fc00000 + off`).

Hub registers are the local node's, uncached XKPHYS `0x9200_0000_0100_0000 + Hub offset`. A register of another node is the
same address with the node number in bits 39:32. Machine-type word: the word at flash 0x90 (physical `0x1000_0090`) is
non-zero on an Origin 200 (established by the trace, which reads 1).

## Scope note

`fn_5878c` and `fn_587c4` in `functions.txt` are one routine (0x5878c-0x588e0: the first few instructions precede a prologue and
the code after the first call is its body); `fn_58c3c` and `fn_595cc` are one routine too (0x58c3c-0x5a7a0, frame of 1184 bytes,
epilogue at 0x59eb0, cold blocks to 0x5a78c, the executed blocks 0x5a518-0x5a540 among them). The list now carries them as
`0x5878c 0x154` and `0x58c3c 0x1b64`. 0x588e0 (fatal-error report), 0x58a40 and 0x58ac4 (small formatters) never run before the
banner and stay SGI's bytes.

## Calling conventions and the stack

All routines use the n64 convention. They find tables and register addresses through the global-pointer table (`$gp` =
0xc00000001fce5028); that table holds absolute addresses, so the rebuild reads the same entries. Some callees read stack words no
one initialised (the lookup state of 0x1bc5c, in the frame of 0x58b60, is the case the trial found: with a frame 16 bytes
larger the flash-command write that follows the lookup changed from 0xf0 to 0xf). A rebuilt routine therefore keeps SGI's frame
size, so its callees see SGI's stack addresses (the frame sizes are 208 for 0x57e78, 32 for 0x580e8, 144 for 0x582e8, 128 for 0x583b8, 32 for
0x58438, 64 for 0x5862c, 192 for 0x58b60). Established by the trial.

## Routines

| Address | Behaviour |
|---|---|
| 0x585a8 | Whether this CPU is the console master. Reads `PI_CPU_NUM` through 0x5aa80. CPU 0 and 2: 1. CPU 1: 1 unless bit 23 (0x800000) of the IIO scratch register (Hub 0x400150) is set. CPU 3: 1 unless bit 22 is set. Any other number: 0. Established; the trace calls it 36 times. |
| 0x58b30 | When `a0` is non-zero load FP register 3 with it; return FP register 3. The main routine calls it once with the table entry at flash 0x74cc8 + 24. |
| 0x58438 | Clear 632 bytes at the context `a0`, then store 1 at +436, -1 at +432 (words) and the node number `a1` at +0 (halfword). Established. |
| 0x5847c | `(nasid, ticks)`: poll the low byte of the register at local address 0x01a2_0000 of node `nasid` until it differs from its first value or `ticks` of the real-time counter (0x5ad4c, microseconds) pass. Returns 1 on a change, 0 on timeout. One read of the register before the first timeout test. Established. |
| 0x58520 | `(nasid)`: on the register pair at 0x01a2_0000/0x01a2_0008 of node `nasid`: store 128 to +8, 127 to +0, 160 to +8, 28 to +0, 128 to +8, read +0; when its low byte is not 127 return -1. Otherwise store 128 to +8, call 0x5485c(nasid), store `(result & 0xf) + 8` to +0 and 192 to +8, return 0. Established. |
| 0x5862c | Heartbeat wait. Stores 0x55 at frame+8 and 0 at frame+0, reads the CPU number twice (0x5aa80), builds a mask (bit 22 unless the first number is 1, then bit 23) and a shift (14, or 15 when the second number is 0). Number 0: store 0x171 to `PI` offset 0x90. Loop A: while bit (63 - shift) of `PI_INT_PEND1` (Hub 0xa0) is clear and the IIO scratch register has the mask bit set, call 0x39098(frame+8, frame+0). Store 0x170 (second number non-zero) or 0x71. Loop B: the same while the pending bit is set. Second number non-zero: store 0x70. Established; it runs 34 times from the main routine. |
| 0x5878c | CPU rendezvous. Reads `PI_CPU_NUM`, stores 36 at `PI` + 0x108 + 8 * number (the per-CPU progress word, Hub 0x108 and 0x110) and calls the progress indicator 0x5ab14(36). When both `PI_CPU_PRESENT_A` (0x40) and `_B` (0x48) are non-zero: read the own progress word (0x108 for CPU 0, else 0x110); when it is not 36 call 0x588e0(145, 4); then read the peer's word (the other one) up to 200,000 times until it reads 36. Peer answered: CPU 0 sets bits 23 then 22 of the IIO scratch register (two read-modify-write pairs), any other CPU calls 0x5ad88(1000); return 0. Otherwise (a CPU missing or never answering): clear the enable register of the peer (`PI` + 0x58 for CPU 0, else + 0x50), set the peer's bit in the IIO scratch register (23 for CPU 0, else 22) and return the sign-extended low word of the last peer read (0 when a CPU is missing). Established. |
| 0x58b60 | `(nasid, name, buf, default, flags)`: environment lookup. Store `flags` at frame+144; `0x1bc5c(frame, nasid, flags)`; when that fails skip to the tail with its error. Otherwise `0x16680(frame, name, buf, 0)`; success returns 0. On failure: when `default` is 0 and `flags` bit 2 is set print the lookup's message (0x164c4) through 0x57844 with the format at table 3 + 16688. Tail: with no buffer return the error; with a default copy it to `buf` (0x4cf50) and return 0; else store 0 at `buf[0]` and return the error. Established. |
| 0x57e78 | CPU disable variables. Looks up `DisableA`, `DisableB`, `EarlyInitCntA` and `EarlyInitCntB` (the counts default to "0"; frame buffers of 64, 64, 8 and 8 bytes). A variable is "on" when its lookup succeeds; a value of the form `NN:MM` is cut at the colon and, when `NN` reads (0x55590) as 32, the variable stays on only when the count (0x55590 of the counter text) is below 1000. When A is on and (B is on or the B-present register `PI` 0x48 reads 0), or A is off, B is on and the A-present register (0x40) reads 0: store 0 to the NI scratch register (Hub 0x600100). Call 0x5862c. When (A on and CPU 0) or (B on and CPU not 0): store 154 to the CPU's progress word, call 0x5ab14(154), clear bit 23 (CPU 0) or 22 of the IIO scratch register and zero `PI_CPU_ENABLE_A` (0x50, CPU 0) or `_B` (0x58). Always call the spin 0x45bc(200). Established (no variable is set on the traced run). |
| 0x580e8 | `(rec)`: two module-id bytes from the 16-byte record `rec` (bytes 5 and 6) or, with `rec` 0, from 0x25d0c(ctx, ...) (0 and 0 on failure), `ctx` being the context in FP register 5 (0x4010). When 0x25c88(ctx) is negative stop. Otherwise rewrite FP register 0 (the boot flags): keep bits 47:0, set bits 63:56 = first byte, bits 55:48 = second byte xor the low byte of the 0x25c88 result, bit 17, and bit 23 when either byte is non-zero. Established. |
| 0x581b4 | `(buf, fmt, a2..a7)`: store the eight argument registers in a frame as a va_list, call the formatter 0x26310 with the in-memory sink at flash 0x32728 and terminate the string; return 0. Established. |
| 0x5820c | `(ctx, name)`: format "dsp " at `ctx` + 440 (0x581b4), copy the first eight characters of `name` to +444 (shorter names padded with spaces), store 0 at +452, call 0x541c0(ctx, 0) and 0x53f34(ctx, 0, 0, 0); return the first negative result, else 0. Established. |
| 0x582e8 | `(ctx, out)`: read the 16 bytes at 0x700-0x70f of the node's ID device (bus device 0x50 | address bits 10:8). Per byte: store the address byte at frame+32, 0x546b0(15, 5,000,000), the bus transfer 0x5435c(ctx, device, frame+32, 1, frame+48, frame+56, 1, frame+72, int -1, long 1,000,000, int 0) (the last three are stack arguments), 0x556d8(15), copy the data byte (frame+56) to `out`. Established. |
| 0x583b8 | `(ctx, cb, arg)`: store `arg` at ctx+424 and `cb` at ctx+416; with `cb` non-null read 96-byte entries with 0x54794(ctx, buf, 96), calling `cb(arg, buf)` after each success until it fails. Returns 0. Established. |

## The main routine (0x58c3c-0x5a7a0)

Entered once, from 0x019cc, with the mapped window active; returns the value of its last call. Graded **established** where a
stock trace runs the code and the rebuild's run matches it, **inferred** elsewhere (read from the instructions only). Three traces
cover it: the banner trial (reset to the end of the banner line), the slice-2 capture (the banner to `Copying PROM code to memory
... DONE`) and the run on to `Discovering local IO`, which the hybrid image follows request for request.

### Frame

The frame is 1,184 bytes and its callees depend on where it is: some read stack words nobody wrote (the trap described for the
routines above), so every call runs at SGI's stack pointer and the rebuild keeps SGI's offsets. Offsets from the frame base:

| Offset | Holds |
|---|---|
| 0, 8, 16 | the three stack arguments of the ten-argument print of the cache-test registers |
| 32 | 16-byte record read from the node's ID device (byte 8: module number, byte 12: slot) |
| 48 | the display name text `P%2d M%2d` |
| 96, 120 | words: no module number known; module number |
| 104, 128 | module variable text (`Origin200Module` or `LastModule`) |
| 144 | 56-byte record built by 0x57894 and filled by the I/O scan; its word at +40 stands in for a missing Hub NIC |
| 200, 208, 212 | DIP-switch text; the I/O scan result a slave reads (a slave never writes it: a stale word); the halfword 0x566c8 returns |
| 216, 248 | four pointers each: names of the diagnostic levels, names of the boot stop points |
| 280, 312 | `OverrideNIC` text; the NIC value |
| 320, 328, 336 | output of 0x55fd8; bit 29 of the memory configuration as read; text of the slots that passed |
| 352, 360 | the two words 0x55e9c returns for a bank |
| 368-440, 568-720 | `DisableA`/`DisableB` value, early-init count and "Enabling CPU" texts; the module text; the `Premium` text |
| 728-871, 872 | ten words of cache-test state and the failure text; an output word of 0x54924 |
| 880-1023, 1040-1095, 1160-1175 | SGI's compiler temporaries. The rebuild keeps its own state words here. No callee reads them: **inferred**, because the 63 address-taken slots (`sp` + offset) reach at most offset 872 and the routine has no indirect call |
| 1024, 1032, 1096-1152 | the saved registers; stored in the order `s8` (offset 1024), `ra`, `s0`, `s3`, `s6`, `s5`, `s7`, `s4`, `s1`, `s2` |

The stock run's first store into the stack page is the save of `s8` at 0x103f60 (value 0); a trial compares it. The comparer
leaves out stores whose base register is `sp` (a function's own frame) and compares the rest, so a store SGI makes through a
pointer into its own frame (the slot text at offset 336, 0x599a8) has to be a pointer store in the rebuild too.

### Steps

1. Progress word 13 (stored in the progress word of this CPU, `PI` + 0x108 + 8 * number, then 0x5ab14), then the `DisableIO`
   variable: found sets bit 34 of the IIO scratch register. Table entry 0x74cc8 + 24 goes into FP register 3 (0x58b30). Seven
   doublewords at Hub 0x210000, 0x210010, 0x210018, 0x210020, 0x210028, 0x210030 and 0x210038 are cleared (the PROM's own state
   words; 0x210018 later holds the memory scan's bits). The real-time counter is read, 0x45bc spins 500 counts and the counter is
   read again; if it did not advance, the routine prints `rt_clock_test` and reports error 135 (0x588e0). Established.
2. 0x5878c (CPU rendezvous; the result is kept for step 9), progress 40, 0x5862c (heartbeat wait, called between most steps),
   progress 56, the progress word cleared, progress 0. The master then runs progress 76, 0x58520 and 0x5847c(nasid, 5,000,000),
   progress 77. Established.
3. Context: FP register 5 = 0xa800000000104000; 0x58438; the entry walk (0x583b8, callback 0x5aa38); `NI` register 0x10 = -2, the ID
   record (0x582e8), `NI` 0x10 = 1; on the master the blank display name, then `P%2d M%2d` from the slot and module bytes (0x5820c);
   0x580e8 folds the module bytes into the boot flags. Established.
4. Boot flag bit 17 clears or sets bit 32 of the IIO scratch register (read-modify-write). Unless flag bit 56 is set, 0x57e78
   runs. Established.
5. Module number (master): the ID byte when the machine word at flash 0x90 is zero and the byte is non-zero. Otherwise the number
   parsed (0x57afc) from `LastModule` (word zero) or `Origin200Module` (word non-zero), default "0"; a zero ID byte with a zero
   machine word also sets the no-module word. The traced Origin 200 takes the variable path (established; no variable is set).
   The ID record is built (0x57894); when 0x57a7c reports a record, flag bit 19 is set. The DIP-switch menu (four help lines, the
   prompt, 0x57558 with 5,000,000, the parse 0x57afc whose result goes to flag bits 63:48 together with bit 17) runs when flag bit
   17 is clear: inferred, the trace has the bit set. Established except the menu.
6. Flag bit 62 prints the DIP-switch notice and sets bit 34 of the IIO scratch register. `MD_MEMORY_CONFIG` (Hub 0x200018) is
   rewritten from the flash data words 0x9c, 0x8c, 0x88: a field from 0x9c at bit 44 (1 when the word is zero), 0x8c at bit 49, the
   constant 5 at bit 35, bit 29 when the word at 0x88 is zero. The PI error-stack words 0x418 and 0x420 are read and cleared (a
   cache-error signature 0x0ead in bits 27:16 with bit 8 set calls 0x573dc(2) and raises the flag step 9 reports). Progress 14, 15,
   87 (0x572d8), 88 (0x57288), 89 (0x5714c); `PI_CRB_SFACTOR` gets 8192 and Hub 0x2000b0/b8 get bit 62; a slot byte in 1..63 without
   `NoPFwar` calls 0x56e5c(8). Established.
7. The I/O scan (master, IIO scratch bit 34 clear): progress 82, `Starting PROM Boot process`, 0x56d68 on the PI base (a negative
   result reports error 160), progress 86; a slave takes the result from its frame. A positive result runs progress 83, the level
   from the flags, 0x56b9c, 0x56ad0 (progress 84) and, when that does not fail, bit 33 of the IIO scratch register and 0x56a24.
   Established (the scan runs in the trace).
8. The banner `\n\nIP27 PROM %s\n` (0x57844, the version string at 0x74cc8), then `Local master CPU %C revision: %x` (a slave
   prints its own revision line). Established; the trial ends at this line.
9. After the banner, to the call of 0x55738 (established by the slice-2 trace; 956 of the routine's 1,753 words run, the master
   path only): the PROM and BSS lengths and the flash count; the hub clock split at 1,000,000; the Hub I/O status;
   hub revision, module, its source (`MSC` or `PROM backup`) and slot; the error PC, and the other CPU's last LEDs when non-zero;
   `Configuring memory`; the diagnostic level, stop point and DIP-switch notices from the boot flags; the two `HUB_ERR_STS_WAR`
   checks (0x56548); NI scratch register 1 (module number, no-module flag, Hub revision, bank-0 flag, bytes 8 and 9 of the table
   entry, the console choice and the I/O-found bit) and register 0 (the Hub NIC: `OverrideNIC`, 0x562cc, the stand-in or a random
   value); then the two memory passes (master, then slave), eight slots each through 0x55e9c and 0x55a98, which set bit 0 and bit
   slot + 1 of Hub 0x210018 for a disabled bank (a 256 MB bank on a 180 or 195 MHz node, or a bank that fails its test); the
   `DisableMemMask` variable; the no-RAM and bank-swap messages; `Copying PROM code to memory`, then 0x55738.
10. After 0x55738 (established by the run past the copy: the hybrid image's requests equal stock's up to `Discovering local IO`,
   5,822,940 of them, and the console bytes too; RAM stores are not compared there; the master path only): the `UALIAS` switch messages and 0x059a0; `DisableA` and `DisableB` with their early-init counts
   (a first field of 32 counts failures; the entry text is rewritten with the count plus one); `ForceConsole`; the module variable
   rewritten; 0x54f1c and the `PROM clear failed` report; 0x54e84; the `Verbose` word at the end of the image (cleared, read back,
   set to 1 when the variable exists); the `Premium` variable; the node context of the other CPU bank; the secondary-cache test
   (0x035f4) and its failure report; and the last call, 0x45f8, into the copy of the PROM that runs from RAM.

### Quirks the rebuild keeps

The second read of the machine word; the slave's read of a stale frame word; the read-back of the `Verbose` word the routine has just
cleared; the order of the Hub reads in a call's delay slot (read before the call); the 500-count spin between two counter reads;
and the call count of 0x5862c and 0x585a8.

### The rebuild

`src/pk_main.rs`. The routine is larger in Rust than SGI's 7,012 bytes (8,356 bytes: 6,184 before the copy, 2,172 from it on), so it
is an overflow function in two pieces. The first piece starts with an assembly entry that makes SGI's frame and saves the
registers in SGI's order, then jumps to a body that has no frame of its own: it keeps its state in SGI's spill slots and reaches
SGI's code through inline assembly, so the compiler cannot move the stack pointer or hold a value in a register a callee clobbers
(`tools/check_frameless.py` checks the build). The body ends with a jump to the second piece, which holds everything from the
call of 0x55738 on and ends in SGI's epilogue. The copy of the PROM into RAM takes flash only below 0xdde00 and the routine goes
on running from that copy, so both pieces must lie below it: `ovf_layout.py` puts the first in the cleared remains of the
routine's own range (0x58c44-0x5a7a0, 7,004 bytes) and the second in the zero padding after the image header (0x74ed8). The extra
jump costs two instructions between the last two calls before the copy.

## Not verified

Three runs of the hybrid image match stock: the banner trial (264,171 requests, 3,591 RAM-store records, 80 console bytes), the
slice-2 run to the end of the copy (499,303 requests, 4,965 RAM-store records, 200 bytes, and the RAM copy equals the image) and
the run past the copy to `Discovering local IO` (5,822,940 requests, 222 bytes, no RAM compare). They all take the master path on
one processor. Checked by reading only (and, for the first four, by the harness below): the DIP-switch menu, `DisableIO`, the
stuck real-time counter, the failure branches of the helpers, the diagnostic-level and `HUB_ERR_STS_WAR` branches the traces do not take (the `LastModule` path of a zero machine word, the
`Origin200Module` path and the slave pass are in the harness too, below), and the RAM stores
of step 10, which no run compares.

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_585a8` for processors 0 to 4 with and without the scratch bits set: matches. The four scenarios for the main routine (`DisableIO` found or missing, the DIP-switch menu run or skipped, a stuck real-time counter, in `tools/ip27prom-diff/scenarios.py`) pass on the rebuild: the traces of device accesses, calls and non-frame stores equal SGI's.

The harness also runs the main routine with the machine word at flash 0x90 zero (the module number is looked up as `LastModule`) and non-zero
(`Origin200Module`), and as a processor that is not the console master with each of the two: the slave takes every "not the master" branch, runs
through the post-copy code and ends at the jump into the RAM copy (`0x45f8`), with the callees stubbed at their real argument counts so that stale
argument registers do not show. All four pass: the traces of device accesses, calls and non-frame stores equal SGI's. Two things stay out of
reach: the slave's read of a stale frame word is zero on both sides in the harness, and a stock trace of a second processor needs a plugin that
records more than one vCPU.
