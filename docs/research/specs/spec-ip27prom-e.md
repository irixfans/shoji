# IP27 CPU PROM 6.156, work package e: part-number reader and log ring (flash 0x1878c to 0x1bb4c)

Written from the shipped 6.156 payload (flat image, flash offset = file offset; the PROM runs it at
`0xc00000001fc00000 + offset` after its own TLB entry), from the stock request trace of QEMU's `origin200`
up to the banner line, and from the rebuild in `origint/prom/src/pk_e.rs`. Grades: **established** = read in
the instructions and reproduced by the stock-versus-rebuild comparison; **observed** = seen in the trace;
**inferred** = what a name or value means; **not run** = read in the instructions, never executed by the
stock boot to the banner, so only read, not compared.

Fifteen functions run before the banner. All are rebuilt. Another function SGI's list puts inside the last
entry (0x1badc, 112 bytes, a "print the NIC string of one node" helper that never runs here) is split off
in `functions.txt` and left as SGI's.

## What the package is

Two unrelated groups share the range.

* The Dallas 1-wire part reader the PROM uses to read the identity of the Hub's "NIC" part (a number-in-a-
  can on each module part): a bit-level bus operation behind a two-word record, ROM search, Match ROM, page
  reads and the text the PROM prints about the part (inferred from the strings "NIC: ..." and
  "Part:/Name:/Serial:/Revision:/Group:/Capability:/Variety:/Laser:", and from the 1-wire command bytes).
* The console log ring: characters the PROM prints before the banner are held in a 128-byte ring with a
  prefix at the start of each line, and sent to a remote console in chunks (inferred; the sender and the
  acknowledgement reader are outside the range).

Two helpers sit between them: a pair of hub-register reads (0x1878c) and a hex-digit writer (0x1ac6c).

## Conventions SGI's code uses here (established)

* The global pointer (gp) addresses a table of 64-bit slots in the flash image's data: gp-32688 holds the base
  of the message strings (flash 0x6dfe8), gp-32744 the base of the format strings (flash 0x65fe8), gp-30920 the
  address of the Hub register read by 0x1878c (`0x9200000001400150`). The rebuild reads the same slots through gp
  and uses SGI's strings in place; no string is copied.
* Arguments in a0-a7, result in v0, 64-bit compares of full registers. The bus functions return a signed
  value: negative is an error from the layer below and is passed up unchanged.
* Stack frames of SGI's routines are laid out by SGI's compiler; the rebuild's differ (see Divergences).

## Hub register read (0x1878c, observed and established)

`fn_1878c()` returns the number of the two flags set: bit 22 of the first read and bit 23 of the second read
of the Hub's I/O scratch register 0 (`IIO_SCRATCH_REG0`, hub offset 0x400150, physical `0x20001400150`,
uncached address `0x9200000001400150`). Two 8-byte reads, nothing written. Bit 23 is the comparator
rendezvous "alive" signal (QEMU hub manual page); bit 22 is only seen in the stock run to read 0 (value
`0x800000` the first 84 times, `0x100800000` later). Called about 85 times before the banner.

## The bus record and bit operations (0x18ac8, 0x1acec, 0x1ad18; established, observed)

The bus-driver record (the "NIC record") starts with two 64-bit words: a function address
and the argument it takes. The three routines call that function with `(arg, a, b, c)` and return its
(signed) result:

| routine | call | meaning (inferred) |
|---|---|---|
| `fn_18ac8(rec, bit)` | `bit != 0` ? `(arg, 6, 110, 0)` : `(arg, 80, 30, 0)` | write one bit: 1 is a short pulse, 0 a long one |
| `fn_1acec(rec)` | `(arg, 6, 13, 100)` | read one slot |
| `fn_1ad18(rec)` | `(arg, 520, 65, 500)` | reset pulse and presence sample; 0 means present |

The numbers are microsecond timings of the standard 1-wire slots (6/55/64 us style); they are passed
through, never interpreted here. 936 calls of the write routine and 2944 of the read routine are seen in the
stock run, all through the real bit-bang function (not in this range).

## ROM search state and `fn_18b08` (established for the executed paths)

Record fields used by the search, byte offsets: `+0x10` last discrepancy (32 bits), `+0x14` done flag (32),
`+0x18` bit number, 1 to 65 (32), `+0x1c` last zero position (32), `+0x20 .. +0x5f` the bits found so far, one
byte per bit, bit n at `+0x1f + n`.

`fn_18b08(rec)` finds the next device (the standard 1-wire search):

1. If the done flag is set, return 1.
2. Reset (`fn_1ad18`). Negative: return it. Nonzero: return 4 (nothing answered; no message printed).
3. Store last zero = 0 and bit number = 1, then write the byte 0xf0 (`fn_3de5c`, the byte writer) and return
   its error if negative.
4. For each of 64 bit positions: read a slot, then its complement (two `fn_1acec`; a negative answer from
   either is returned). Both 1: return 2 (no device). Exactly one 1, or a 2-or-more: store that first answer
   at the bit's byte and write it as the direction. Both 0 (a conflict): if the last discrepancy equals the bit
   number, store 1; if it is smaller, store 0 and make the bit number the last zero; if larger, take the stored
   byte, and if it is 0 make the bit number the last zero. Write the direction bit (`fn_18ac8`; negative:
   return), then store bit number + 1.
5. After bit 64: store the last zero as the last discrepancy, set the done flag if it is 0, return 0.

The order of stores and bus calls is the contract; the checks use the whole 64-bit register.

## Part selection and reading (0x1ad44, 0x1ae84, 0x1b80c; established, observed)

`fn_1ad44(rec, family*, serial*, crc*)`: reset; negative returns it; nonzero prints "nic_match_rom: couldn't
see presence pulse during match rom command" (`fn_57844`, the PROM's printf) and returns 4; else writes
0x55 (Match ROM), the family byte, the serial bytes from index 5 down to 0, the CRC byte, each through
`fn_3de5c`, returning the first negative result; returns 0.

`fn_1ae84(rec, family*, serial*, crc*, first, map*, out*)` reads one 32-byte page, 0 on success, else:
* start at page `first`; while `map[page] != 0xff` the next page is the complement of that entry (low 8 bits);
  more than 63 hops prints "nic_read_one_page: loop in NIC redirection map" and returns 5;
* `fn_1ad44` (non-zero: return it); write 0xf0, the page address low byte then high byte (address = page x 32,
  a 16-bit address); when the family byte is 9 read and discard one byte (`fn_3ddf0`, the byte reader, negative
  returns); read 32 bytes into `out`; CRC16 (`fn_3dd68`, byte and a halfword accumulator) over those bytes;
  the sum must be 0xb001 (the usual remainder), else return 3.

`fn_1b80c(rec, family*, serial*, crc*, page_a*, page_b*)` fills the two pages:
* family 9: a 64-byte map of 0xff (written bytewise), then `fn_1ae84` page 0 into `page_a` and page 1 into
  `page_b`, returning the first nonzero result.
* any other family: `fn_1ad44`; write 0xaa, 0, 1; then eight times read 10 bytes, CRC16 them (the first
  time seeded by the three command bytes, 0xaa 0 1; a sum other than 0xb001 prints "nic_read_mfg: invalid crc16
  reading redirection map page %d" and returns 3) and keep the first 8 bytes at map + 8 x page; then
  `fn_1ae84` pages 0 and 1 as above.

## The text (0x1b008, 0x1b088, 0x1ac6c, 0x1b180)

`fn_1ac6c(out, byte)` stores the two lower-case hex digits at `out[0]`, `out[1]` (no terminator).

`fn_1b008(dst, src, n)` appends the hex of `n` bytes at the end of the string `dst` and terminates it; `n`
non-positive writes only the terminator at `dst_end + 2n`. Appended length 2n, so `dst` must have room.

`fn_1b088(dst, src, n)` appends `n` bytes as text: `:` and `;` become `?` and 0xff becomes a space (**in the
source buffer too**); bytes 33 to 127 are copied; control bytes (below 32) and bytes 128 to 254 become `.`; a
space is dropped; if nothing was appended one space is. Terminates the string. Used for the fields of the
part so they cannot contain the `;` separators.

`fn_1b180(rec, out)`: returns 6 if `out` is null. Otherwise repeatedly asks `fn_3ded8` (the search and
read of one part; fills ROM bytes at frame +0, family at +6, CRC at +7; status 0 to 6) until the family is
11 or 9. Statuses and the text appended with `fn_4cf50` (copy): 1 none; 2 "NIC:Failure reading interface;
Laser:unreadable;"; 3 "NIC:CRC failure reading interface;..."; 4 "NIC:Not present on interface;..."; 5 "NIC:Mfg
part with redirection loop;..."; 6 "NIC:Called with invalid parameter;..."; anything else "NIC:Can't access
part;..."; all return the status. With status 0 and a usable family: `fn_1b80c`; its result negative is
returned; positive appends "NIC: data not available;"; zero: if the first byte of page A is not 1 append
"NIC: page A data not available", else "Part:" + page A bytes 11..29 + page B 0..5 + ";Name:" + B 16..29 +
";Serial:" + A 1..10 + ";Revision:" + B 6..9 + ";Group:" + hex B 10 + ";Capability:" + hex B 11..14 + ";Variety:" +
hex B 15. Every case that did not return ends with ";Laser:" + hex of the six ROM bytes + ";", and returns 0.
(`fn_3aaf0` appends a string; `fn_1b088` and `fn_1b008` find the end of `out` themselves.)

Frame locals of `fn_1b180`: ROM 0..5, family 6, CRC 7, page A 8..39, page B 40..71.

## The log ring (0x19e08, 0x19fd8, 0x1a5c0)

Record fields, byte offsets: `+0` 16-bit node number (printed in the prefix); `+0x8c .. +0x10b` the ring
(128 bytes); `+0x10c` head, `+0x110` tail (32 bits each, 0 to 127; empty when equal); `+0x1b4` "at line start"
flag; `+0x1b8` the six-byte header `"acp N "` of a message (inferred), immediately followed by `+0x1be` the chunk buffer. The record is the one whose
address is the current CPU's FP register 5 (`fn_04010`, `dmfc1 $f5`).

`fn_1a5c0(c)` = `fn_19fd8(fn_04010(), c)`; returns its value.

`fn_19fd8(log, c)` puts one character in the ring; 0 on success, -1 if a flush fails:
1. Used = head - tail, plus 128 if head < tail. For a character other than LF/CR, if used >= 84: store CR, LF,
   flush (result ignored), set the line-start flag.
2. If the line-start flag is set and `c` is not CR: if free room (tail - head - 1, or +127 if not wrapped) is
   under 8 flush (failure: return -1); then write a prefix `"%c%c %03d: "` made by `fn_581b4` (sprintf) from
   `fn_569a8() & 0xf` + 48, `fn_5aa80()` + 65 (processor number, 0 or 1) and the node number, into the ring,
   byte by byte, advancing the head; clear the flag.
3. If free room under 2 flush. A LF stores CR, LF and flushes (flag set first); any other character is stored; a
   CR sets the flag.
Head advance is a signed remainder by 128. Observed: 27 calls in the stock run, one with a prefix, one flush; the text
that reached the ring was `"1A 000: Starting PROM Boot process\r\n"`.

`fn_19e08(log)` flushes: while bytes are pending (head - tail, +128 if wrapped): write the header
`"acp %d "` with the number `fn_06464()` returns at `+0x1b8`, copy up to 86 bytes (wrapping at the end of
the ring) to the chunk buffer, terminate it, send it (`fn_541c0`), read the reply
(`fn_53f34` into a 16-byte frame buffer, errors returned), parse a hex count from it (`fn_57afc`, base
16), and if the count is non-negative and not larger than what was sent advance the tail by it (signed remainder
by 128), then recompute what is pending. Returns 0 when nothing is pending, else the first error.

## Divergences

See `origint/prom/divergences.d/e.txt`: only RAM stores of stack frames. Every rebuilt routine has the frame
size SGI's has (checked from the prologues: 0x18b08 32 bytes, 0x19e08 176, 0x19fd8 48, 0x1ae84 64, 0x1b180 112,
0x1b80c 224, the others as SGI's), so the routines below them sit at SGI's addresses. The stores that
differ are the rebuild's own saved registers and spills, and the registers SGI's unchanged routines below
save, which hold the rebuild's values. `fn_1ac6c` has no frame (SGI's builds a 17-byte digit table on the
stack and reads it back); the rebuild computes the digit.

The ring head and tail advance with a mask of 127; SGI computes the signed remainder by 128 in about five
instructions. The operands are ring indices plus a small non-negative count, so the results are equal; the
rebuild is that many instructions faster on every character, which keeps the timed waits after it from
shortening (the comparison allows a wait to be longer than stock's, not shorter).

Timing: the comparison of timed waits passes only when the rebuild executes about as many instructions as SGI's
before each wait. With the first version of `fn_19fd8` (5 instructions more per character than SGI's) one wait
(request 250539, after the log lines) came out two counter ticks shorter than stock's, where the tolerance
is one tick; the ring-index mask above removes that margin.

## Unverified paths

Read but not run before the banner: the done path of `fn_18b08` (returns 1), return 2, the discrepancy branches
(last discrepancy equal/smaller/larger), `fn_1ad44` with no presence (message), `fn_1ae84` redirection and
loop error, family 9 branches of `fn_1ae84` and `fn_1b80c`, CRC error paths, `fn_1b180` statuses 1 to 6 and
the data-not-available branches, `fn_1b088`'s `?`/space/`.` rewrites except the characters in the real strings,
`fn_1b008` with `n <= 0`, `fn_19fd8` with a full ring, the wrap branch of `fn_19e08` and its error returns.

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_1b008` with `n` of 0, below 0 and 5, and `fn_1b088` on text with `:`, `;`, `0xff`, control bytes, high bytes, spaces, an all-space run and a zero count (the lone space): every store matches. The log ring and the 1-wire error paths stay read-only.
