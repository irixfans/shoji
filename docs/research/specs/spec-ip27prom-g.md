# IP27 CPU PROM 6.156: console serial and PCI diagnostics, IOC3 enable and console probe (flash 0x2716c-0x27ddc)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets = flash offsets), the stock request trace on
QEMU's `origin200` (2,942,547 records; record numbers below are that capture's), the chips pages for the IOC3 and the Bridge and
the QEMU manual text. Trace results are model behaviour, not hardware. Grades: **established** = read in the instructions and
seen in the trace; **observed** = seen in the trace; **inferred** = read in the instructions only (a path the stock run never
takes, or a name or meaning read from a public header); **unknown**.

Seven functions, all run once or more before the banner, all rebuilt in `origint/prom/src/pk_g.rs`. Three of them (0x27abc,
0x27b28, 0x27b80) compile larger than SGI's (4, 8 and 12 bytes over), so each sits in the flash tail (`.text.ovf.fn_<offset>`) behind a
jump written at SGI's address; the rest of SGI's range is cleared. The other four are linked in place.

| Offset | Size | What | Stock run |
|---|---|---|---|
| 0x2716c | 0x558 | "serial_pio" diagnostic: loop characters back through the IOC3's two UARTs | once, records 2744401-2744976 |
| 0x276c4 | 0x3f8 | "pcibus_sanity" diagnostic: walk a one and a zero through an IOC3 register | once, records 2744092-2744398 |
| 0x27abc | 0x24 | offset of a PCI device's memory window in the Bridge's space | once, record 2744076 |
| 0x27ae0 | 0x48 | enable an IOC3 and set three of its registers | once, record 2746559 |
| 0x27b28 | 0x58 | 16-bit value read through two helpers from an IOC3 window | once, from 0x27bdc, record 2748623 |
| 0x27b80 | 0x5c | clear all Bridge interrupts under a fault handler | 16 times, first record 2743385 |
| 0x27bdc | 0x200 | find the IOC3 on a Bridge slot and fill console records | once, record 2748137 |

Calling convention: n64, arguments in a0-a7, result in v0. Every function is entered with gp set; the diagnostics read
two gp-relative words (gp - 32512 and gp - 32552) that point into the PROM's flash, to a table of message and name strings (the
other, to two titles for the error dump). Those loads are flash reads, not device requests. All messages and the diagnostics' names
(`serial_pio`, `pcibus_sanity`) are SGI's strings in flash and are read in place; none is copied here.

## The fault handler pair (read, not mine)

The diagnostics and 0x27b80 arm a fault handler with `fn_5aee4(buf, saved)` and drop it with `fn_5af4c(saved)`. `fn_5aee4`
reads a guard word in flash and, when it is zero, stores the previous handler word (FP register 1, used by the PROM as the "no-fault"
slot) at `*saved`, sets that register to `buf`, and saves ra, sp, s8 and s0-s7 into `buf` (88 bytes; the caller reserves 104). It
returns 0. A later fault, taken while the slot is
non-zero, restores those registers from `buf` and returns to the caller a second time with a non-zero v0 (established for the save,
inferred for the restore: no fault is taken in the stock run). `fn_5af4c` writes `saved` back into the register (after a `sync`) under the same guard. Every function that arms the handler reports a fault with the same sequence: print a banner naming the
diagnostic, `fn_3ecfc`, `fn_3ecb8`, `fn_3ec74(board title, error-info title)`, `fn_58a40(name, code, text)`, then disarm.

## Diagnostic arguments (0x2716c and 0x276c4)

`(flags, bridge, dev)`: `bridge` and `dev` name the IOC3's Bridge slot and go to `fn_3e9ac` and `fn_3e918` unchanged; `flags` low nibble
is the mode, the rest option bits:

| Flag | Meaning |
|---|---|
| mode 2 | do nothing, return 0 |
| mode 3 | as if the verbose and keep-going bits were set |
| mode 4 (serial only) | external-cable test: flags become 3, loopback is cleared instead of set |
| 0x01 | print the "running" line first |
| 0x10 | report every mismatch and the pass line |
| 0x20 | keep going after the first mismatch |
| 0x40 | serial: drain the receive FIFOs instead of failing on stale bytes; PCI: skip the reset-value check |

Result codes: 0 pass; 52 no IOC3 base address; 54 PCI walk mismatch; 55 / 56 stale characters in UART A / B's FIFO after reset;
60 UART B echo mismatch; any value with 0x3b ORed in for UART A echo mismatches; 83 / 84 a fault in the PCI / serial diagnostic;
otherwise the non-zero result of `fn_3e9ac` (established that it is passed through; its meaning is not mine).

## 0x2716c: serial diagnostic

1. Mode 2 returns 0 before anything else (no handler armed). Arm the handler; a fault gives the exception sequence and 84.
2. Derived flags: verbose = bit 0x10 or mode 3; keep-going = bit 0x20 or mode 3; drain = bit 0x40 set (read from the argument
   before mode 4 rewrites it). Mode 4 sets verbose, keep-going, "external", and passes flags = 3 on. Print the "running" line
   (name, bridge, dev) if bit 0x01 or mode 4.
3. `fn_3e9ac(flags, bridge, dev, name, 1)`: non-zero skips the test and goes to step 11 with no errors and result 0. Then
   `fn_3e9ac(.., 0)`: non-zero is returned as the result after disarming. Then `base = fn_3e918(bridge, dev)`: zero prints
   a message, calls `fn_58a40(name, 52, blank)`, disarms and returns 52. Observed: both calls return 0 and the base is non-zero.
4. `fn_2712c(base)`, `fn_3e7cc(base)`. UART registers are the 8-bit registers at `base + 0x20000 + 0x170..0x17f` (chips: `uarta_reg4` =
   0x2017c, `uarta_reg5` = 0x2017d; port B repeats them 8 lower, software expectation: 16550 modem control and line status).
5. Port A: read the byte at +0x17c (modem control); with "external" clear bit 4 (loopback), else set it; write it back. Then read
   +0x17d (line status): with "drain", if bit 0 (data ready) is set call `fn_27074(base, 0, name)` 8 times; without it, if bit 0 is set
   print, clear bit 4 of both ports' control bytes (read-modify-write, A then B), `fn_58a40(name, 55, blank)`, disarm, return 55.
6. `fn_3e824(base)`.
7. Port B, the same at +0x174 / +0x175, but with "drain" the status byte is read twice before the data-ready test; stale
   characters give code 56.
8. For c = 'A'..'N': `fn_27054(base, c, 0)`, `fn_5ad88(10)`, `fn_27054(base, c, 1)`, `fn_5ad88(10)` (a 10 microsecond delay).
9. Read back port A with `fn_27074(base, 0, name)` for 'A'..'N', comparing the low byte with the character sent. A mismatch ORs 0x3b
   into the result, counts an error, prints the sent and received values if verbose, and stops the loop unless keep-going. Then the same
   for port B (`fn_27074(base, 1, name)`); a mismatch there counts an error, prints if verbose, and **sets** the result to 60 (SGI's
   quirk: not ORed), stopping unless keep-going.
10. Unless external, clear bit 4 of the control byte of A and then of B (read, write).
11. Disarm. With errors: print the count, `fn_58a40(name, result, blank)`, return the result. Without: if verbose call
    `fn_548b0(name, flags)`; return 0.

Observed (stock): bridge/dev reach the IOC3 at widget 8, PCI device 2; the control bytes read 0x3 and are written 0x13 on both
ports (loopback on, records 2744511-2744549), the status reads 0x60 (no data), 14 characters go to both ports with ten-microsecond
delays and all 28 echo correctly, then the control bytes are written back 0x3 (2744965-2744971). Result 0. Not run: mode 3 and 4,
verbose, the drain, the stale-FIFO exits, any mismatch, the fault path, the base-missing path.

## 0x276c4: PCI sanity diagnostic

1-2. As steps 1 and 3 above up to the base, with the "pcibus_sanity" name, codes 83 and 52, and the reload order in the no-base exits:
   print, disarm, `fn_58a40`. Mode 2 here arms first and returns 0 after disarming. The "running" line prints on bit 0x01 only.
3. Unless bit 0x40: read the 32-bit register at `base + 0x144` (chips: `ehar_l`, the Ethernet hash address low word); a non-zero value
   prints the value and counts one error. (Observed: reads 0.)
4. Walk a one: for n = 0..31 write `1 << n` to `base + 0x144`, read `base + 0x140` (value discarded), read `base + 0x144` back and compare
   it, sign-extended from 32 bits, with the sign-extended value written. A mismatch counts an error, prints (expected, received) if
   verbose bit 0x10 or mode 3, and ends the walk unless bit 0x20 or mode 3.
5. All ones: the same with 0xffffffff, one step; a mismatch counts and prints with the walk-zero text (quirk), and the diagnostic goes on.
6. Walk a zero: for n = 0..31 write the complement of the sign-extended `1 << n` (so bit 31 gives 0x7fffffff), same read and compare. The
   printed expected value is `!(1u64 << n)` (64-bit), not the value written.
7. Write 0 to `base + 0x144`, disarm. Errors: `fn_58a40(name, 54, blank)`, return 54. Otherwise `fn_548b0(name, flags)` if verbose or
   mode 3, return 0.

Observed: 32 + 1 + 32 write / read-0x140 / read-back triples at pa `0x20008600144` and `0x20008600140`, all matching, then the final zero
(records 2744166-2744970 region). Result 0. Not run: any mismatch, bit 0x40, mode 3, the fault path.

## 0x27bdc: find the IOC3 on a Bridge slot, fill console records

Arguments (n64): a0 = widget address word (bits 31:24 widget, 39:32 node), a1 (passed on untouched), a2 = PCI device number,
a3 = `rec`, a4 = `second` (optional), a5, a6. A record is filled only while its first doubleword is zero. Steps:

1. `fn_3f6b8(a0, a1, a2, a5)`, result ignored.
2. Build `word = widget << 40 | ((a0 >> 32) & 0xff) << 48 | a2 << 32` (the node and device fields overlap by SGI's own arithmetic) and
   split it: dev = bits 39:32, func = bit 39, widget_field = bits 47:40, high = a sign-extended 16-bit field in bits 63:48.
3. `region` = high << 32 + widget_field << 24 + `0x9200000000000000` (the uncached IO window). The configuration address is
   `region | (dev << 12 + func << 8 + 0x20000)` (Bridge configuration space, device in bits 15:12). The memory window is
   `region | slot_window | func << 19`, with `slot_window` = `dev * 2 MB + 2 MB` for dev < 2 and `dev * 1 MB + 4 MB` for dev >= 2.
   Observed: widget 8, dev 2: config `0x9200000008022000`, window `0x9200000008600000`.
4. Read the identity word at the configuration address. If it is `0x000310a9` (vendor 0x10a9, device 3: the IOC3) the serial register
   address `window + 0x20178` is stored in a local; otherwise that local is not written (it is later read stale from the stack).
5. If `second` is non-zero and `*second` is zero: store, in this order, halfword 1 at +26, halfword 9600 at +24, the local at +0, read
   the identity word again, then the widget address word at +48, the widget byte at +34, the device byte at +35, the configuration address
   at +8, the window at +16, the identity word at +28.
6. If `*rec` is zero: `fn_3ff10(window, config, a6, 1, a5)`; zero returns. Otherwise store the local at +0, call `fn_27b28(window, config)`,
   then halfword 1 at +26 and the 16-bit result at +24, read the identity word, store the widget byte at +34, the device byte at +35, the
   configuration address at +8, the address word at +48, the window at +16, the identity word at +28.

Observed: both records filled (records 2748159-2748172, 2748621-2748660) at 0x103a10 (second) and 0x103bf0 (rec); the 16-bit result
is 0. The function returns nothing; the value in v0 is garbage SGI's callers ignore (read: no caller uses it, inferred).
Not run: `second` zero or already filled, `rec` already filled, `fn_3ff10` returning 0, a non-IOC3 identity.

## 0x27ae0: enable an IOC3

`(regs, cfg)`: read the identity word at `cfg`, read the command word at `cfg + 4`, write it back with bits 1 and 2 set (memory space and
bus master), write `0xff00` to `cfg + 12` (maximum latency timer), then, only if the identity word is `0x000310a9`, write 32-bit words
`0x7ae5e` to `regs + 0x28` (chips: `sio_cr`), 0 to `regs + 0x3c` and `0x3000c0` to `regs + 0x34` (chips: `gpcr_s`). Established; run once.
The 0x3c register has no chips row: unknown meaning.

## 0x27abc: PCI device memory window offset

`slot = 2 * dev + 2` when `dev` (signed) is below 3, else `dev + 4`; result = `((slot + bus * 16) << 20)` as a 32-bit value sign-extended.
Devices 0, 1, 2, 3 give 2, 4, 6, 7 MB, plus 16 MB per unit of `bus`. Run once, called from 0x3ef3c.

## 0x27b28: IOC3 window value

Arguments `(window, config)`; reads the identity word at `config`, and when it is the IOC3's passes `window + 0x80000` (otherwise the
word at the bottom of its own frame, uninitialised) to `fn_3c674(addr, 663, 5, buf)`, then returns the signed 16-bit value
`fn_55590(buf)` yields. Reading the two helpers: `fn_3c674` copies 5 bytes from `addr + 663` into `buf` with a 200 microsecond delay per byte
and a terminating zero; `fn_55590` converts a decimal string (optional minus sign) to an integer. So the value is a decimal field in
the IOC3's identification data; its meaning is unknown. Observed result 0.

## 0x27b80: clear Bridge interrupts

Arm the handler. On a fault print a message and return 0. Otherwise write the 32-bit value 1 to `bridge + 0x114` (the low word of the
Bridge's interrupt reset register, chips: `int_rst_stat` at 0x110; software expectation: all-clear) and return 1. Observed 16 times with
a0 `0x9200000008000000`, store at pa `0x20008000114`.

## Frames and the divergence list

The stock frames: 0x2716c 288 bytes (sp 0x103320 in the run), 0x276c4 224 (sp 0x103360), 0x27bdc 144 (sp 0x1033c0 and 0x103440),
0x27b80 128, 0x27b28 48 (0x27b80's layout is reproduced: jump buffer, saved handler, spilled Bridge address, ra). The rebuild uses frames of the same sizes (padding the three large ones) so every callee's frame is at the same address; its own spills
and saves sit in other slots and the SGI callees' saved copies of the diagnostics' saved registers differ with the compiler's register
choice. `origint/prom/divergences.d/g.txt` lists those ranges (frames of the three diagnostics and probe, and the callee slots below
them); outside them requests (264,171), console (80 bytes) and RAM stores agree with stock. Three more 8-byte slots (0x103948, 0x103a88,
0x103b18) hold elapsed times other code derives from the Hub counter; they come out one tick off because the rebuilt functions execute a
different number of instructions than SGI's (the jump into the flash tail alone adds two per call).

## Quirks kept

- UART B's mismatch sets the result to 60; A's ORs in 0x3b.
- The all-ones step of the PCI walk reports with the walk-zero text; the walk-zero report prints a 64-bit complement that differs from the
  value written for n = 31.
- Mode 4 rewrites the flags to 3 before they are passed on and printed.
- `fn_3f6b8`'s result is dropped; 0x27bdc returns a garbage v0.
- A failed identity check in 0x27bdc leaves the stored register address stale.

## Unverified

No path marked "not run" above can be shown by the trial. The rebuilt bodies were cross-checked against the instructions for each: the
verbose and keep-going combinations, the stale-FIFO exits, the fault paths and the no-base exits of both diagnostics, mode 4, and the
non-IOC3 and already-filled cases of 0x27bdc.

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_27bdc` with a non-IOC3 identity word, with the console record already filled, with the second record already filled and with `fn_3ff10` returning 0: every device read, record store and callee call matches. The diagnostics' verbose, keep-going and fault paths stay read-only.
