# IP27 CPU PROM 6.156, work package k: Hub error snapshots, the system-controller I2C exchange, the string and copy helpers (flash 0x5399c-0x54e84)

Written from the PROM payload (version 6.156, built Nov 18 2003, 908,752 bytes, run in place from flash), read as
instructions, and from the stock request trace on QEMU's `origin200` (2,942,547 records, one processor, node 0). Trace
and emulator results are model behaviour, not hardware. All addresses are flash offsets; the code runs through the
mapped window `0xc00000001fc00000 + offset`. Grades: **established** = read in the instructions and seen in the trace;
**observed** = seen in the trace only; **inferred** = read in the instructions only (the path did not run, or a meaning
was deduced); **software expectation** = from a public driver or datasheet; **unknown**.

Register names are those of the public SN0 Hub headers, matched by offset (software expectation); the I2C controller's
are the PCF8584's public ones, matched by the QEMU manual page's statement that a PCF8584 sits at Hub offset 0x22_0000
and answers at both aliases (software expectation).

## What the package covers

Fifteen functions the stock run executes, rebuilt as Rust (`origint/prom/src/pk_k.rs`). Six more in the range
(0x54888, 0x548b0, 0x548fc, 0x54924, 0x54d54, 0x54d88) are not executed before the banner and stay SGI's bytes.

| Flash | Size | Role |
|---|---|---|
| 0x5399c | 212 | Snapshot the I/O interface's request buffers into a 192-byte record. |
| 0x53a70 | 164 | Snapshot two network-interface registers into a 32-byte record. |
| 0x53b14 | 280 | Snapshot the I/O interface's write status, block-transfer registers and request buffers. |
| 0x53c2c | 260 | Snapshot the memory/directory error registers. |
| 0x53d30 | 268 | Snapshot the processor interface's error registers. |
| 0x53e3c | 248 | Count the local Hub's error indications; 1 when fewer than sixteen. |
| 0x53f34 | 652 | Split a record's command text into up to three words, or classify its keyword. |
| 0x541c0 | 412 | One message exchange with the system controller over I2C. |
| 0x5435c | 852 | One PCF8584 master transaction (write then repeated-start read). |
| 0x546b0 | 228 | Take a bit lock in a Hub register, interrupts off. |
| 0x54794 | 200 | Take one counted string from a 128-byte ring. |
| 0x5485c | 44 | Read a node's slot-identity register and decode it. |
| 0x549b8 | 36 | The same for the local node. |
| 0x549dc | 888 | memmove. |
| 0x54e20 | 100 | strlen. |

0x541c0 and 0x5435c are larger in Rust than SGI's functions and sit in the flash tail behind a jump (the overlay's overflow
mechanism). Entry conditions: SGI's global pointer is set (the PROM's pointer table is read through it) and the stack
exists; every function runs after the TLB entry for the mapped window.

## Pointer table

SGI's C reaches register addresses and text through a table addressed from the global pointer. The rebuild reads the
same entries in place (flash reads, not device requests). Entries used, with the value the 6.156 image holds (established
from the payload):

| gp offset | Holds |
|---|---|
| -31080 | start of the failure-message text block (messages at +1352, +1408, +1472, +1528, +1592, +1648, +1712, +1768) |
| -31088 | start of the keyword text block (keywords at +25976, +25984, +25992, +25996, +26000, +26008, +26024) |
| -30784 | 0x9200000001a20000, the I2C controller through the Hub window alias |
| -29880 | 0x9200000001000400 |
| -30632 | 0x9200000001608008 |
| -29872, -29864, -29856, -29848 | 0x9200000001200060, 0x...200080, 0x...200070, 0x...200050 |
| -29840, -29832 | 0x9200000001400000 and 0x92000000014001e0 (start and end of the request-buffer walk) |
| -29824 | 0x9200000001210010 |
| -29808 | 0x9200000001220048 |

## Hub register snapshots (0x5399c, 0x53a70, 0x53b14, 0x53c2c, 0x53d30)

Each takes (`hub`, `out`): `hub` is a Hub register window base with the node number in bits 32 and up (the local node's
is 0x9200000001000000), `out` a record buffer. Each arms the bus-error catcher (0x5aee4: stores the previous handler through
its second argument, returns 0, returns non-zero again if a later fault unwinds to it), and:

- on a fault prints two messages (the second without arguments; the first takes the node number, bits 32-39 of `hub`) and
  restores the catcher through 0x5af4c with the saved handler; the record is untouched. Inferred (the stock run takes no
  fault).
- otherwise clears the record (0x47364 with value 0), reads the registers below in this order, stores into the record
  with 8-byte stores, then restores the catcher. Established; the order and addresses are seen in the trace.

Offsets are from `hub`; "I/O" is `hub + 0x400000`.

- 0x5399c (192-byte record): record words 0-14 receive the fifteen request-buffer B registers (I/O + 0x408, stride 0x20);
  words 15-23 (byte offset 120 on) the nine registers at I/O + 0x198 (stride 8).
- 0x53a70 (32 bytes): word 1 = `hub + 0x600300` (network vector status), word 2 = `hub + 0x608008` (network port error).
- 0x53b14 (192 bytes): word 1 = I/O + 0x8; then the block-transfer registers I/O + 0x10000, +8, +0x10 into words 17, 19, 21 and
  I/O + 0x20000, +8, +0x10 into words 18, 20, 22; then for each of fifteen entries (stride 0x20) word 2+i receives request-buffer
  A (I/O + 0x400) and is stored again with bit 58 set when bit 48 of C (I/O + 0x410) is set. C is read after the first
  store.
- 0x53c2c (80 bytes): `hub + 0x200050` kept in word 1 if any of its top three bits is set; `+0x200070` in word 3 if either
  of the top two; `+0x200060` in word 5 if bit 63; `+0x200080` in word 7 if non-zero.
- 0x53d30 (80 bytes): `hub + 0x400` into word 2; `hub + 0x430` and, if its bit 63 is set and bits 25-61 do not equal 0x480041,
  `0x430` again into word 5 and `0x440` into word 7; the same for `0x450` (words 6 and 8, then `0x460`). The second read of
  0x430 and 0x450 is real; the model documents offsets 0x438 and 0x458 as the read-to-clear forms, 0x430 and 0x450 as
  plain reads.

The stock run takes the success path with no kept status words (observed: three reads in 0x53d30, four in 0x53c2c).

## Error count (0x53e3c)

No arguments. Reads, in order, `hub + 0x400` (count of set bits), `hub + 0x608008` (bits 24-37, count of set bits), `+0x200060`
(1 if bit 63), `+0x200080` (1 if any of bits 0-9), `+0x200070` (1 if bit 63), `+0x200050` (1 if either of the top two bits),
then fifteen request-buffer A registers from I/O + 0x400 at stride 0x20 (1 each if bit 55). Returns 1 if the total is below
16, else 0. Established (seen in the trace; every register read once, the walk of fifteen).

## Command text splitter (0x53f34)

Arguments: `rec` (a record whose command text starts at +536), and three optional word buffers (`w1`, `w2`, `w3`). Each non-null
buffer first receives a zero byte. Returns:

- if the text begins with the three-character keyword at keyword block + 25976: compares the text from +540 against five
  more keywords in order; returns -101, -102, -103, -104 or -105 for the first that matches (4, 3, 3, 4 and 9 characters
  long), or -112 if none. Inferred (not run).
- else if it begins with the two-character keyword at +26024: the third byte must be 0 (return 0) or a space (otherwise
  -112); from +539, if the text is empty or `w1` null return 0; otherwise copy the first word (to the next space or end,
  bytewise, then a zero byte) into `w1`; skip one space; if nothing remains or `w2` is null return 1; copy the second word the
  same way; return 2 under the same rule for `w3`; else copy the third word and return 3. A run of spaces gives empty
  words. Inferred. Neither path runs in the stock run, which takes only the unknown-keyword exit (-112): observed 178 stack
  stores and no device requests.
- else -112.

## System-controller exchange (0x541c0) and I2C transaction (0x5435c)

0x541c0(`rec`, `flag`): builds a frame in a 96-byte buffer: byte 0 = length L of the NUL-terminated string at `rec` + 440,
then the string, then a checksum byte = the low byte of -(L + sum of the string's bytes). Takes the lock (0x546b0 with bit 15, 5,000,000 us),
runs the transaction (0x5435c: node = halfword at `rec`, slave address 8, write length L+2, read buffer 96 bytes,
length-prefixed read with extra 2, timeout 1,000,000 us, `flag` as the idle requirement), releases the lock (0x556d8, bit 15),
and then: a negative transaction result is returned; a write count other than L+2 returns -100; a read count other than first byte + 2, or a first
byte of 96 or more, returns -112; otherwise the reply's bytes 1..n are copied to `rec` + 536 with a NUL after, and the reply
checksum (sum of the length byte and payload, plus the checksum byte, low byte) must be zero (return 0) or the result is -111.
Observed: the stock run calls 0x541c0 26 times (the transaction's return address into it is 0x5427c), each with slave address 8
(S0 = 0x10), and 0x5435c a further 16 times from the code at 0x58370 with slave address 0x57 (S0 = 0xae, one byte written,
one read). The framing and the call are established from the instructions and the trace; the checks after the call run only
partly in the stock run (the model's controller answers the first exchange) and are inferred.

0x5435c(`nasid`, `slave`, `tx`, `tx_len`, `tx_count*`, `rx`, `rx_max`, `rx_count*`, `rx_extra`, `timeout`, `need_idle`): the last three
arguments are on the stack (a 32-bit int, a 64-bit value, a 32-bit int). The controller is at the node's I2C alias; data
register S0 at +0, control/status S1 at +8.

1. Read the microsecond clock (0x5ad4c); zero `*tx_count` and `*rx_count`; call 0x3978c(`nasid`, `timeout`, 0). A negative result is returned. If `need_idle` is set and the result is 0, return -10.
2. Read S1; if any of 0x16 is set, return -2 (no stop is written for these early exits).
3. Write S0 = `slave` << 1; the deadline is the clock reading plus `timeout`; write S1 = 0xc5 (start).
4. Wait: read S1 (low byte); if bits 0x16 are set, write S1 = 0xc2 (stop) and return -2; if bit 0x80 is clear the byte is done; else if the
   clock is past the deadline, stop and return the phase's code. Every exit after step 3 writes S1 = 0xc2 and returns, including success.
5. Address done: if S1 bit 0x08 is set (no acknowledge) return -3. Timeout code in this phase: -6.
6. For each write byte: write S0 = byte; wait (timeout -7); add 1 to `*tx_count`; stop sending on a no-acknowledge (bit 0x08) or when
   `tx_len` bytes are sent. Zero `tx_len` skips this. A no-acknowledge here does not fail the call.
7. Write S1 = 0x45 (repeated start) and S0 = `slave` << 1 | 1; wait (timeout -6); no-acknowledge returns -3.
8. If `rx_max` is 1 write S1 = 0x40; read S0 once and discard it.
9. For up to `rx_max` bytes: wait (timeout -9); when the index equals `rx_max` - 2 write S1 = 0x40; read S0 and store the low byte; after
   the first byte, if `rx_extra` is not negative, `rx_max` becomes `rx_extra` plus that byte; add 1 to `*rx_count`.
10. Write S1 = 0x45 and S0 = 0xfe; wait (timeout -6); then the stop write and return 0.

Established for the sequence of requests: the trace shows, for a one-byte write and one-byte read to slave 0x57, S1 read (0x81),
S0 = 0xae, S1 = 0xc5, S1 read, S0 = 0x00, S1 read, S1 = 0x45, S0 = 0xaf, S1 read, S1 = 0x40, S0 read, S1 read, S0 read, S1 = 0x45,
S0 = 0xfe, S1 read, S1 = 0xc2. The timeout and error codes are inferred.

## Lock (0x546b0)

(`bit`, `timeout`): the lock is bit `bit` of the Hub register at `hub + 0x210010` (named MD_PERF_CNT0 by the public header;
the QEMU model stores it and never counts; software expectation that SGI uses it as a spin lock). If `timeout` is non-zero the
deadline is the clock plus `timeout`, else none. Loop: read the register; while the bit is set, return -1 if the clock is past the deadline,
else reread. Then disable interrupts (0x5f40), reread; if the bit is clear, read once more and write it back with the bit set and
note it taken; enable interrupts (0x5ef8); if taken return 0 else start over. Established: three reads, then the 8-byte store 0x8000,
seen at 0x54700, 0x5473c, 0x54780 and 0x54790.

## Ring reader (0x54794)

(`ring`, `out`, `cap`): the ring is a 128-byte buffer at `ring` + 276, head index (32-bit) at +408, tail at +404. Return -1 if
head equals tail. Take the count byte at the head and advance the head, index arithmetic by sign-folding modulo 128. A zero count writes a
zero to `out` and returns 0. Else take count more bytes (returning -1 if the ring empties first), storing the first `cap` - 1 and
dropping the rest; write a zero after them; return 0. Observed: the stock run reads the empty-ring result only.

## Slot identity (0x5485c, 0x549b8)

0x5485c(`nasid`) reads the 8 bytes at `(nasid << 32) + 0x9200000001a20048`, and 0x549b8 the local `0x9200000001220048`
(the Hub's MD_SLOTID_USTAT, software expectation); each passes the low byte to 0x461fc and returns its result.
Observed: 86 and 14 reads in the stock run.

## memmove (0x549dc) and strlen (0x54e20)

0x549dc(`dst`, `src`, `n`) returns `dst`. If `dst` < `src` or `src + n` < `dst` it copies upward, otherwise (overlap with the destination
above or equal) downward from the end. If the two addresses (upward) or the two end addresses (downward) are congruent mod 8 it copies single bytes until the
destination (end) is 8-aligned, then 64-byte blocks (eight 8-byte loads and stores in address order, descending for the downward
case), then 8-byte units, then single bytes; if not congruent it copies single bytes throughout. Source bytes are fetched as the aligned 32-bit
word shifted so the wanted byte is on top. Established (the trace shows the 8-byte store runs).
0x54e20(`s`) returns the length of the NUL-terminated string, reading each byte the same way.

## Stack residue SGI reads

SGI's flash probe (code at 0x2ad8c with the descriptor built in the frame of the function at 0x1bc5c) reads a descriptor field
that nothing initialises: a word 88 bytes into the 0x1bc5c frame. Which probe path runs depends on the stale word, which in the
stock run is the high half of a register 0x546b0's prologue saved in its 64-byte frame (observed: the word reads 0). A rebuild
whose frames for 0x541c0, 0x5435c or 0x546b0 differ in size from SGI's (288, 192 and 64 bytes) puts other words there and takes the
other path (observed in a first trial: the probe wrote 0xf where the stock run wrote 0xf0). The Rust functions therefore keep
SGI's frame sizes (padding where the compiler's is smaller). `origint/prom/divergences.d/k.txt` declares the stores that still
differ: the frame slots of 0x541c0 and 0x5435c, and one argument-register spill of SGI's print wrappers that holds a stale value.

## Unverified

Not shown by the stock run: the fault path of the five snapshot functions (message printing and restoring the catcher), the
keyword paths of 0x53f34, the word-copy paths of 0x53f34, every error exit of 0x5435c except the no-error path (-3, -6 to -10 and
the stop on a bus error), the 0x541c0 error returns (-100, -111, -112 other than by checks the run passes), the -1 timeout of
0x546b0, the non-empty ring path of 0x54794, and the downward and misaligned cases of 0x549dc (checked against a host copy of the
algorithm on random inputs, not against SGI's bytes). 0x541c0 and 0x5435c sit in the flash tail behind a jump because the Rust
is larger than SGI's functions.

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_549dc` with overlapping downward copies (aligned and odd), misaligned downward and upward copies, a zero length and an aligned multi-block copy, against SGI's bytes rather than a host copy: the order, width and value of every store match. The snapshot, keyword, error-return and ring paths stay read-only.
