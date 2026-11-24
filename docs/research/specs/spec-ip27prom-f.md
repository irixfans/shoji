# IP27 CPU PROM 6.156: formatted output, console UART and IOC3 helpers, hardware path parser (flash 0x25c88-0x2716c)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets = flash offsets), the stock request trace on
QEMU's `origin200`, and a differential run of the stock and rebuilt routines under an emulator with the same stubbed callees.
Trace and emulator results are model behaviour, not hardware. Grades: **established** = read in the instructions and seen in the
trace; **observed** = seen in the trace; **inferred** = read in the instructions only (path the stock run never takes, checked
against the rebuild in the emulator); **software expectation** = a register or field name taken from public Linux headers.

All functions here run in the mapped window (`0xc00000001fc00000 + offset`), after the PROM's own TLB entry. They use the stack
and the global pointer: SGI's code reaches its string pool, jump table and constants through 8-byte slots addressed from `$gp`
(`$gp` = `0xc00000001fce5028`, set by the reset code; established). Calls use the n64 convention: arguments in `a0`-`a7`
(`a4`-`a7` are `t0`-`t3`), result in `v0`, callee-saved `s0`-`s7`, `gp`, `sp`.

Functions in the range the stock run never executes stay SGI's bytes: `fn_25d0c`, `fn_25d84`, `fn_25dd4`, `fn_25e48`,
`fn_25ea0` (a vector-status poll with a diagnostic), `fn_26268`, `fn_262bc` (two small status printers), `fn_26d94` (decimal
parser), `fn_2702c`. The function list was split at three starts the heuristic had merged (`0x25d84`, `0x25e48`, `0x262bc`).

## Formatted output core: fn_26310 (0x26310-0x26bf0, run many times)

Entry: `a0` = output routine (called with the character in `a0` and the caller's cookie in `a1`), `a1` = cookie, `a2` = format
string, `a3` = pointer to the argument slots. Returns nothing meaningful. The wrapper `fn_26bf0` calls it with the console
character routine at `0x32740` (the slot at `$gp-32520`), cookie 0, and returns 0.

**Argument slots.** The next argument is the 8-byte slot at `(p + 7) & ~7`, and `p` then moves to the end of that slot. Every
argument, including 32-bit ones, occupies a whole slot. A 32-bit value (`*` width, `*` precision, `%c`) is the low word, the
second word of the big-endian slot (`+4`); a short (`%hd`, `%hx`) is the low halfword (`+6`); everything else is the doubleword.

**Walk.** Read a byte; zero ends the call. A byte other than `%` goes to the output routine unchanged. After `%`, in this
order and each at most once: `#` (alternate form); `-` (left-adjust); `0` (pad with `0`, else pad is a space; also accepted
after `-`); a width, either decimal digits or `*` (the next slot's low word, signed); then `.` followed by a precision, digits or
`*` (without digits the precision is 0, and a missing `.` also gives 0 so "no precision" and "precision 0" are the same); then
a length: `l` or `L`, optionally followed by one more `l` or `L` (all mean the argument is a full doubleword, no distinct
effect), or `h` (a short). Width and precision digit accumulation is 32-bit with wraparound. If `-` was given the width is
negated after the precision is read.

**Conversions** (the character after the above; the table at `0x5ca18` covers `%` through `y`, all other bytes are skipped
silently and the walk continues with the next byte, so a `%` at the end of the string reads on past the terminator):

| Conversion | Behaviour |
|---|---|
| `%` | output `%` |
| `C` | output the character `fn_5aa80() + 65` (meaning inferred: a processor letter; value as an `int`) |
| `s` | the argument is a string pointer, handed on as is |
| `c` | the low byte of the argument becomes a one-character string |
| `d`, `i` | signed decimal through `fn_06430` (base 10); `h` uses the signed low halfword, anything else the full doubleword |
| `u`, `M` | unsigned decimal through `fn_063ac`; `h` uses the unsigned halfword, else the doubleword |
| `b` | as `u`, with the alternate form printing `0` and the conversion byte first (so `0b` before decimal digits; SGI's quirk) |
| `o` | unsigned octal; alternate form prints `0` first |
| `x`, `X` | unsigned hexadecimal (digits as `fn_063ac` makes them); alternate form prints `0` then the conversion byte |
| `y` | `#016lx`: conversion byte becomes `x`, pad `0`, width 16, alternate form forced |
| `H` | the text `module/` copied by `fn_4cf50`, then the argument in decimal written after its 7 bytes |
| `S` | `/hw/module/`, the first argument in decimal, `/slot/`; then, if the word at `0x9000000010000090` is zero, `n` and a second argument in decimal appended at the end of the string, otherwise `MotherBoard` appended by `fn_3aaf0` |
| `P` | the argument converted by `fn_06124` |

The fixed prefix output of `#` goes straight to the output routine before the number is converted. Every conversion except `%`
and `C` ends by calling `fn_06220(output, cookie, string, width, precision, pad)` with the string built in a 72-byte local
buffer (or the argument pointer for `s`); width and precision are sign-extended 32-bit values and pad is `0x20` or `0x30`.

Constants: the strings `module/`, `/hw/module/`, `/slot/` and `MotherBoard` are in the string pool read through the slot at
`$gp-32544`. The machine-type word at `0x10000090` is the same word the reset code reads to tell the Origin 200 from other
Origin machines (non-zero on the Origin 200).

Grades. Established (executed): plain bytes; `%s`, `%d`/`%i`, `%c`, `%x`/`%X` with width digits, the `0` flag and `l`; return.
Inferred: `#`, `-`, `*`, `.`, `h`, `ll`, `%%`, `C`, `H`, `S`, `P`, `u`, `M`, `b`, `o`, `y` and the short-argument paths (the stock
run never reaches them; the rebuild matched the stock routine on 4,500 random formats combining all of them, comparing the
order and arguments of every call it makes).

## Console UART set-up: fn_26c1c (0x26c1c-0x26d3c, run twice)

`a0` = UART base (16550 register layout, consecutive bytes: 0 data/divisor low, 1 interrupt enable/divisor high, 2 FIFO control,
3 line control, 4 modem control, 5 line status, 7 scratch), `a1` = baud rate. Order of requests (established, observed at
`0x20008620178`, IOC3 serial port A):

1. A debug message `About to read %lx` with the base through `fn_56610`.
2. Read the timer `fn_5ad4c`; deadline = timer + 10000. Then read line status; if bit 6 (transmitter empty) is clear and the timer
   has not reached the deadline, delay `fn_045bc(200)` and read again. (The stock run saw bit 6 set on the first read.)
3. Line control := `0x80` (divisor latch), delay 200.
4. Divisor = `(baud * 8 + 0x6fe5d5) / (baud * 16)`, 32-bit signed division that traps on a zero divisor (observed 0x30 at 9600).
   Write divisor high byte to register 1, delay; divisor low byte to register 0, delay.
5. Register 7 := 6, delay; line control := 3 (8N1), delay; register 1 := 0, delay; FIFO control := 1, delay; FIFO control := 7;
   modem control := 3. The last two have no delay between them.

Each delay is a call with 200 as its argument. Every store is one byte wide.

## Small helpers

- `fn_26d3c` (established): 1 when the argument equals one of six words at flash `0xcbd18` (the table is SGI's: 300, 1200, 2400,
  9600, 19200, 38400; read in place by its address, so the user's image supplies it), compared as a sign-extended 32-bit value
  against the full argument; else 0.
- `fn_26d78` (observed): `a0` is a device record whose doubleword at `+8` points at a PCI function's configuration window; sets
  bits 1 and 2 of the word at `+4` (memory space, bus master; software expectation, from the PCI command register) and writes
  `0xff00` to the word at `+0xc` (the latency-timer field); returns the window pointer. Request order: load, store, store.
- `fn_27024` (established): returns 1.
- `fn_27054` (observed): writes the low byte of `a1` to the transmit register of an IOC3 serial port: base + `0x20000` + `0x170`
  when `a2` is non-zero, `0x178` when zero. A byte-wide store.
- `fn_27074` (observed): waits for received data on the same two ports. `a0` = IOC3 base, `a1` = port selector as above,
  `a2` = a caller name string. Up to 1000 polls: read the line status byte (`0x20000 + 0x175` for a non-zero selector, `0x17d`
  for zero), call `fn_5ad88(10)` (a 10-microsecond delay), stop when bit 0 is set. If the polls run out, print
  `%s: uart%c read timed out on LSR<Data Ready>` with the name and the letter `A + selector`. Returns the data byte read from
  `0x170` or `0x178`. A second timeout test after a successful poll exists in the instructions but cannot be true.
  Observed in the trace as a loopback test of the two ports (writes `A`..`E` to each, reads them back).
- `fn_2712c` (observed): IOC3 initialisation at `a0` (register names from Linux `ioc3.h`; software expectation): `sio_cr` (`+0x28`)
  := 1, then 0; `int_out` (`+0x2c`) read, bit 30 cleared, written back; `sio_cr` := `0x7ae5e`; `gpdr` (`+0x3c`) := 0;
  `gpcr_s` (`+0x34`) := `0x3000c0`. All 32-bit accesses, in that order.
- `fn_25c88` and `fn_261d8` (established, the failing-open and failing-read paths inferred): given a device record, copy a
  three-letter attribute name (`rsw`, `ver`) into the record at `+440` (`fn_581b4`), open it (`fn_541c0(dev, 0)`) and read it
  (`fn_53f34(dev, buf, 0, 0)`); a negative result at either step is returned unchanged. `fn_25c88` then converts the 16-byte
  buffer from hexadecimal with `fn_57afc(buf, 0, 16)` and returns the low 32 bits sign-extended XOR `0xff`; `fn_261d8` returns 0
  and leaves the text in the caller's buffer. `fn_26244` calls `fn_261d8` with a 96-byte local buffer and returns 1 for a
  non-negative result, else 0.

## fn_26e34: hardware path to slot number (0x26e34-0x27024, run once on the empty-string path)

`a0` = path string. Returns -1 for a null pointer or anything that does not parse; 0 for the empty string and for `default`
(compared with `fn_4791c`); otherwise `(module << 16) + slot` for `/hw/module/<module>/slot/io<n>` (slot = `<n>`, must be below
13) or `/hw/module/<module>/slot/MotherBoard` (slot = 25). The module field is the text up to the next `/`, copied into a local
buffer and converted by `fn_26d94`, a negative result failing the parse; the slot digits are the run of decimal digits after
`/slot/io`, converted by `fn_55590` (low 16 bits). Strings (`default`, `/hw/module/`, `/slot/io`, `/slot/MotherBoard`) are in the
pool read through the slot at `$gp-32512`. Established only for the empty string; the other paths are inferred and were matched
against the stock routine on 319 path strings.

## Rebuild notes

- Sizes: every function is the same size as SGI's or smaller. Stack frames are padded to SGI's sizes (`fn_25c88` 112,
  `fn_261d8` 32, `fn_26244` 112, `fn_26310` 224, `fn_26bf0` 16, `fn_26c1c` 48, `fn_26e34` 96, `fn_27074` 64) so callee frames sit
  at the stock addresses.
- The slot loads from `$gp` are done as SGI does, with an `ld` from the same slot, which keeps the Rust within SGI's byte
  counts; they read flash.
- Differences from the stock run (`divergences.d/f.txt`): the frames of these functions (the order and values of saved
  registers and locals differ), the saved registers and return addresses `fn_06220` stores below the `fn_26310` frame at
  `sp 0x103800`, and one stale argument register `fn_56610` spills.
- A zero baud rate traps in both builds (the divide is the same instruction pair); a zero module field or a format string that
  runs off its end behaves as in SGI's code.

## Unverified paths covered by the differential harness

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_27074`'s poll loop with the data byte ready after 3 reads, after 999 (the last poll) and with none ready in 1000 (the timeout message and the data byte read afterwards), on port B's register pair (and the timeout on port A's): all device reads, delays and message calls match. The formatted-output paths, `fn_26e34`'s parses and the UART set-up stay as graded above.
