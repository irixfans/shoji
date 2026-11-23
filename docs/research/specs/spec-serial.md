# The O2 PROM first-stage serial recovery loader (4.18 `sloader`)

Reviewed against the shipped segments; the reviewed pages are in the chips repository, platforms/ip32/prom-sloader.md and prom-post1.md (commit 501222cc).

Behaviour of the fallback the first stage runs when `post1` or `firmware` is
missing, or `post1` returns. Everything below was read from the stock segment
and checked against recorded runs of the stock code under Unicorn (model behaviour, not hardware).

## Entry and loop

The first stage calls one pass of the recovery loader and calls it again, forever,
each time the pass returns. A pass ends only when the record stream stops: a line
error, a bad record, an address outside the programmable flash, or an end record.
It then prints one status line and returns, and the next pass starts.

State that a pass keeps lives in a 0x17c-byte stack frame. Fields: buffered page
base (word at 0), 256-byte page buffer (4..0x104), records applied (0x104),
progress dots printed (0x108), a second counter that is never changed (0x10c),
nibble index of the current field (0x110), running sum (0x114), record address
(0x118, 2 bytes), extended address (0x11a, 2 bytes), length (0x11c), type
(0x11d), checksum byte (0x11e), data (0x11f up), segment base (0x170), linear
base (0x174) and mode (0x178). Only the page base, the three counters, the two
bases and the mode are set at the start of a pass; the other fields keep
whatever was on the stack. The data area and the page-buffer offsets are not
bounds-checked, so long records and unaligned addresses write into neighbouring
frame fields (see odd points).

## UART setup and the line-rate search

UART A is the only port used (registers one byte each, 0x100 apart). A prompt
step does, in order: line control := 0x80 (divisor latch open); divisor low byte
into the data register, divisor high byte into the interrupt-enable register
(divisor = 1,843,200 / (rate x 16)); line control := 0x1b (8 data bits, even
parity, 1 stop bit, latch closed); interrupt enable := 0; modem control := 3
(DTR and RTS); FIFO control := 7 (enable and clear FIFOs). It then sends
`"\n\rSL-"`, the rate in decimal, `"-8E"` and `'>'`, and raises DTR (read modem
control, set bit 0, write back).

Rates are tried from a table of 4800, 9600, 19200, 38400, 57600, 115200 and a
zero end marker; the search starts at the second entry (9600). After the
prompt it waits for characters (DTR stays up while it collects):

- A break condition moves to the next table entry and restarts the prompt. Running
  onto the zero marker wraps to the first entry (4800).
- Any other line error (framing, parity, overrun) sends the error's letter (F, P
  or O) and repeats the prompt at the same rate.
- Otherwise the byte is shifted into a 24-bit accumulator; after three bytes DTR
  is dropped and the word is compared: `SLD` ends the search in download mode,
  `SLH` ends it in hex-check mode, anything else repeats the prompt at the same
  rate (the accumulator and count restart).

Each prompt step re-initialises the UART from scratch.

## Receiving one UART byte

Read the line status register once. If bit 4 (break) is set the result is the
code for break. Else if any of bits 3..1 is set: bit 3 (framing) gives F, bit 2
(parity) gives P, otherwise (overrun) O. Else if bit 0 (data ready) is clear the
routine spins forever on the value it already read (see odd points). Otherwise
it reads and returns the data register. Errors win over data and leave the byte
unread. The error codes are returned in the high byte of the result (letter in
bits 15..8): break 0x3e00 (shown as `>`), framing 0x4600 (`F`), parity 0x5000
(`P`), overrun 0x4f00 (`O`).

## Transmitting

Read line status; if bit 5 (transmit-holding empty) is set, store the byte to the
data register. If it is clear, read the status once more; if it is set now,
store; if it is still clear the routine spins forever on that stale value. A
string is sent byte by byte up to its NUL. A number is sent in decimal, most
significant digit first, without padding (0 prints `0`).

## Record format

Intel HEX as ASCII, one record: `:` then length (2 digits), address (4), type
(2), extended address (4, types 2 and 4 only), data (2 x length digits, type 0
only), checksum (2). Digits 0-9, A-F, a-f. Any other character where a digit is
expected is taken as a repeat of the previous digit (including the very first
digit after the colon, which then repeats stack garbage; ours uses 0). Before
the colon, every byte is ignored. Bytes are assembled high digit first. Each
completed byte (every field except the half-filled ones) is added into the top
byte of a 32-bit running sum that restarts at the colon; the record is good when
the word is zero at the end, which means the byte sum including the checksum is
0 modulo 256.

Field order by type: length, address, type, then
- type 0 (data): length bytes of data, then the checksum;
- type 1 (end of file): the checksum;
- type 2 (extended segment address) and type 4 (extended linear address): two
  bytes at the extended-address field, then the checksum;
- types 3, 5, 6 and 7: nothing more is read; the record ends right after the
  type, without a checksum byte. The sum then excludes a checksum, so these
  records are rejected as a checksum error unless their length, address and type
  bytes happen to sum to zero. Only the low three bits of the type pick the field
  layout (type 8 is laid out like type 0), while the applier and the end test
  compare the whole byte.

The receiver ends a record at the state that follows the checksum. When it
ends: DTR is dropped and the sum word is tested; a non-zero sum gives the
checksum error `X` (0x5800), replacing any line error seen mid-record. Otherwise,
if the record type is 1 the code is end-of-file `$` (0x2400). Otherwise the
record is good (code 0).

In `SLH` (hex-check) mode a good record does not return: before each record the
receiver prints the records-applied counter in decimal and `'>'`, and it loops
for the next record. It returns only on an error, so `SLH` never returns a good
record, never hands records to the applier, and never ends on an end record.
In `SLD` mode a good record (including type 1, as `$`) returns after the one
record.

## What each record type does (applier)

- Type 0: for each data byte, address = segment base + linear base + record
  address + byte index (32-bit wrap). If the address is not inside the page that
  is currently buffered (distance from the page base outside 0..255), the loader
  switches pages (below); then the byte is stored in the page buffer at distance
  (address - page base).
- Type 2: segment base := extended address << 4.
- Type 4: linear base := extended address << 16.
- Any other type: nothing.

A write error from the page switch (`A`, below) stops the pass.

## Switching pages and the flash programming protocol

A switch to address `a` does:
1. If `a` is below 0xbfc04000 or at or above 0xbfc80000, fail with code `A`
   (0x4100). Nothing else happens.
2. If a page is buffered (page base non-zero): store the 256 buffer bytes, in
   order, as plain byte stores to the page base upward (each 4-byte group is
   stored high byte first). There is no software-data-protection command
   sequence and no wait for programming to finish. In `SLD` mode it then counts
   one more progress dot; if the count is a multiple of 64 it first sends a
   newline; then it sends `.`.
3. The new page base becomes `a` rounded UP to a multiple of 256 (not down).
4. The first 64 bytes at the new page base are read back from flash, one byte
   at a time in order, into the start of the page buffer. The other 192 buffer
   bytes are not touched (they keep stale stack contents; ours are zero).

The flash is written only while the ISA flash-write enable is up. The pass raises
it right after the line-rate search and drops it right after the receiving loop.
The enable is bit 0 of the ISA miscellaneous register, which is accessed as two
32-bit halves (high half at the base address, low half 4 bytes after it). Raise:
read low, read high, write low with bit 0 set, write high as read. Drop: read
high, read low, write low with bit 0 clear, write high as read.

## Pass sequence and exits

1. Find the line rate (above); result is the mode.
2. Zero the page base, records-applied, dots, spare counter, segment base and
   linear base; store the mode.
3. Raise the flash-write enable.
4. Receive a record; if it returned a code, go to 5. Otherwise apply it; if the
   applier returned a code, go to 5. Otherwise records-applied += 1 and go back to 4.
5. Make the final page flush: the stock calls the page switch with address 0,
   which the range check always refuses, so nothing is written and the last
   buffered page is never programmed. (The stock's code for the intended
   "flush only" path after the check is unreachable.)
6. Drop the flash-write enable.
7. Send one status byte, the records-applied counter in decimal, `'-'`, the
   spare counter (always 0) in decimal and a newline, then return.

The status byte is the code's letter: `X` checksum, `$` end of file, `A`
address outside the programmable flash. A line error seen while reading a record
(break, framing, parity, overrun) does not print its letter: the receiver
returns the code already shifted down one byte, and the pass shifts it down
again, so the byte printed is NUL (0x00).

## Status and error codes

| letter | value | meaning |
|---|---|---|
| `>` | 0x3e00 (0x3e in the record reader) | break condition |
| `F` | 0x4600 (0x46) | framing error |
| `P` | 0x5000 (0x50) | parity error |
| `O` | 0x4f00 (0x4f) | overrun error |
| `X` | 0x5800 | record checksum error (non-zero sum) |
| `$` | 0x2400 | end-of-file record received (SLD) |
| `A` | 0x4100 | page address below 0xbfc04000 or at/above 0xbfc80000 |

In the prompt phase the letters F, P, O (and the break) come from the raw
status (0x4600 etc.), so F, P and O are printed there; break is not printed
but moves to the next rate.

## Odd points (kept, not fixed)

- Receive and transmit poll the line status once and then spin on the stale
  register value: the receive routine hangs forever if the first read shows no
  data and no error, and transmit hangs when two back-to-back reads both show
  the holding register busy. Whether real hardware makes this reachable (a
  transmit FIFO that is still draining between characters would) is not
  verified.
- The final flush in a pass is rejected by the range check, so the last buffered
  page is never programmed; only pages that a later record pushes out are.
- Page base is rounded up, so a record whose address is not 256-aligned is
  switched to the next boundary and its bytes land at negative buffer offsets
  (writes before the buffer, into the page base word and the frame header, or
  outside the frame), and every following byte of the record switches page
  again.
- Only 64 bytes are read back but 256 are written, so a partly filled page
  overwrites the rest of its page with stale stack data.
- A data record's length is not limited: more than 81 data bytes run over the
  segment base, linear base and mode fields.
- A zero-length data record consumes one extra digit (the data field of zero
  bytes still takes a digit), shifting the checksum and the next record.
- Types 3 and 5 to 7 skip the checksum digits (the next record's bytes are read
  as the checksum then), so they are normally rejected.
- A line error in the middle of a record reports `X` rather than the line error,
  because the partial sum is non-zero.
- The status byte for line errors is NUL.
- `SLH` mode never programs and never returns a good record.
- The spare counter printed after the dash is never written.
- State not set at the start of a pass (nibble index, running sum, checksum byte,
  data bytes, page buffer) carries over from earlier passes on the stack; ours
  starts each pass zeroed.
- The first digit after a colon, if non-hex, repeats a stale stack word; ours 0.
