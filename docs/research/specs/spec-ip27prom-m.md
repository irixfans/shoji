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

Entered once, from 0x019cc, with the mapped window active. In order (graded **established** up to the banner, **inferred** after it
because the trial stops there):

1. Progress word 13, then the `DisableIO` variable: found sets bit 34 of the IIO scratch register. Table entry 0x74cc8 + 24 goes
   into FP register 3. Seven doublewords at Hub 0x210000, 0x210010, 0x210018, 0x210020, 0x210028, 0x210030, 0x210038 are cleared
   (the PROM's own state words; the one at 0x210018 holds the I/O scan's slot bits). A 500-count spin must move the real-time
   counter, else the routine reports it (0x588e0).
2. 0x5878c (rendezvous), progress 40, 0x5862c, progress 56 and 0 (the progress word is cleared), then on the master: progress 76,
   0x58520 and 0x5847c(nasid, 5,000,000), progress 77.
3. Context: FP register 5 = 0xa800000000104000; 0x58438; callback and entry walk (0x583b8 with the callback at 0x5aa38);
   `NI` register 0x10 = -2, ID bytes (0x582e8), `NI` 0x10 = 1; on the master the display names ("        " and "P%2d M%2d" from the
   module and slot bytes) via 0x5820c; 0x580e8.
4. Boot flag bit 17 selects IIO scratch bit 32. Unless flag bit 56 is set run 0x57e78. The module number comes from the ID byte,
   or from the `Origin200Module`/`LastModule` variable (parsed by 0x57afc), or from the NI scratch register 1 (top byte) on a
   non-master. 0x57894 builds the 56-byte record used by the I/O scan. A DIP-switch menu is printed when flag bit 17 is clear.
5. The memory-configuration register (`MD_MEMORY_CONFIG`, Hub 0x200018) is rewritten from the PROM data words at flash 0x88, 0x8c
   and 0x9c; PI error-stack registers 0x418/0x420 are read and cleared; the NI/IO state is initialised; PI_CRB_SFACTOR (0x38) gets
   8192 and Hub 0x2000b0/b8 get bit 62. When the I/O scratch bit 34 is clear the I/O scan runs (0x56d68, 0x56b9c, 0x56ad0,
   0x56a24) and sets bit 33.
6. The banner `\n\nIP27 PROM %s\n` (0x57844 with the version string at 0x74cc8) and the master/slave CPU lines.
7. After the banner (never reached by the trace): PROM length, BSS length and flash count; the hub clock; the hub I/O status; the
   revision/module line; the previous-run LED line; memory configuration; the diagnostic level, DIP-switch reports and the
   cache-test level; the NI scratch registers 0 and 1; the two passes (master first, then the slave) that scan eight slots through
   0x55e9c and 0x55a98 and set the bits of the state word at Hub 0x210018; the `DisableA`/`DisableB` bookkeeping; node context
   for the second CPU bank; the final call into the copy of the PROM that runs from RAM (0x45f8).

## Not verified

The trial stops at the end of the banner line, so every path of the main routine after 0x59258 and every path not taken before it
(the DIP-switch menu, the failure paths of every helper, `DisableIO`, 0x57e78 with a variable set) is checked by reading only.

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_585a8` for processors 0 to 4 with and without the scratch bits set: matches. The scenarios for the main routine (`DisableIO` found or missing, the DIP-switch menu run or skipped, a stuck real-time counter) are in `tools/ip27prom-diff/scenarios.py` and skip until an ELF rebuilds `fn_58c3c`; run on SGI's bytes they reach those paths.
