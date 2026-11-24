# O2 PROM `firmware` segment (4.18): the SCSI tape driver, its sense decoding and the version segment finder

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`). Addresses are run-time
addresses. None of this runs in the stock boot to the first `Option? `: the tape driver is reached only when the
SCSI adapter's installer finds a tape and something opens `tape(...)`, and the version finder only from the `version`
command. Grades: **established** = read in the instructions and reproduced by running the stock routine under
Unicorn against scripted inputs and the Rust replayed on the same inputs; **inferred** = what a field or bit means
(the names are ours, taken from how the code uses them and from the SCSI sense layout); **not run** = read only.
4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{scsi_tape,fw_version_segment}.rs` (`scsi_tape_regs.rs` holds the layouts and
the drive table).

## What it calls and who calls it (established, by call sites)

The driver entry (`0x81035d6c`) is stored by the SCSI installer (`0x8101e630`) in the component of a tape; the ARCS
open, read, write, close and read-status paths reach it through the file entry. Nothing else calls into the
module. It calls: the adapter driver (`allocsubchannel`, `freesubchannel`, `doscsi`, a one-word setter at `0x81019914`),
the completion routine at `0x81022b00`, `delay_ms`, the heap, `memmove`, `memset_zero`, `strncmp`, the message printer at
`0x81045d80` and a cache write-back at `0x81039268` (the module map files that under audio; the tape code calls it
with a buffer and a length after a write and after a read). The version finder is called by `version` (`0x810002fc`).

## Owned state

* The error word (`0x81061780`): the last tape error, 0 for none. The completion routine at `0x81022b00` and the disk
  code set it too; Rust: `scsi_tape::SCSI_ERROR`.
* The highest adapter number (`0x8106f884`, 10 once the PCI bridge set-up has run); Rust: `scsi_tape::MAX_ADAPTER`.
* The position (`0x81072050`): blocks since the last rewind, -1 when unknown.
* The unit table (`0x810718d0`): ten rows of sixteen pointers, one unit per adapter and target, cleared by init.
  Row 10 would lie in the lock table that follows; the open check admits adapter 10, so the Rust table has an
  eleventh row of zeros.
* The shared request block for reads and writes (`0x81072058`, 0x58 bytes, `R_*` offsets).
* A flag word (`0x8105f170`) nothing writes (0), and one (`0x81055030`) whose test returns the same way on both sides; no
  effect, not modelled.

### The unit (0xC0 bytes, made by `calloc` on first open of an adapter and target; inferred names)

| Offset | Content |
|---|---|
| `0x00` to `0x0b` | the command descriptor block (`0x0a` keeps the command code, `0x0b` the open mode) |
| `0x0d`, `0x0e` | ANSI version, and a bit from inquiry bytes 3 and 7 read as words |
| `0x10` | the id word of the file that has it open, -1 when none |
| `0x14` | mode bits: bits 7, 6, 5 of the low byte, density code in bits 5 to 12 |
| `0x18` | the adapter driver's sub-channel |
| `0x1c` to `0x5f` | a copy of the drive's table row: kind (0x1c), sense style (0x1d), text lengths, vendor, product, extra mode-select length (0x38) and pointer (0x3c), density codes (0x40), drive flags (0x44), rate (0x48), short, long and rewind timeouts (0x4c, 0x50, 0x54; scaled by 100 after each copy), default block size (0x58) |
| `0x60`, `0x64` | the unit's request block and the one request sense uses |
| `0x68` | state flags (`ST_*`) |
| `0x70` | sense information bytes added up while open |
| `0x74` to `0x88` | block size in force, default, drive minimum and maximum, reads and writes counted |
| `0x8c` | the time the adapter was given with the last rewind or load |
| `0x90` | sense data (0x1a bytes) |
| `0xac` | a 0x28-byte DMA buffer for inquiry, mode and block limits answers |
| `0xb0` to `0xbc` | smallest and largest block seen, last block length, alignment |

### The drive table (`0x8105b690`, eight rows of 0x44 bytes, then a default row at `0x8105b8b4`; established)

Rows match the first N bytes of the inquiry vendor and product (N from the row). With an additional length of 0 the
lookup compares with "CIPHER" and "540S". Rows: Cipher 540S (style 1), Tandberg TDC 3660 (2), Archive VIPER 150 (3),
VIPER 60 (6), Python (7), Exabyte EXB-8200 (5), EXB-8500 (8), Kennedy 96X2 (4); the default row is all zeros. The
mode-select extra bytes for Cipher, Tandberg and the two Exabytes are in `scsi_tape_regs.rs`.

## Routines

All verified by Unicorn replay (see the end) unless a line says otherwise.

* `035818` unit id word: target in bits 5 to 7, adapter from bit 9, bit 0 set. `038c78` turns it into the second form the
  rest uses: the same adapter and target, bit 4 from bit 0, bit 5 when bit 1 is clear, bit 6 from bit 2.
* `035d6c` driver entry: operation 0 init (`035f0c`: clear the table, position -1), 1 open (`035950`), 2 close (`035ad4`), 3
  read and 4 write (`035b3c`), 6 read status (`035c54`); other operations set error 7 and return 7.
* `035950` open: adapter 10 or above, or target 16 or above, gives 13. An open unit is closed first. `0363f0` opens the unit
  (`035f3c` finds or makes it, then mode sense after open when the drive is online (`03636c`), prevent medium removal,
  read block limits, state `ST_OPEN`, owner), a rewind follows, and a partition word other than 0 spaces forward that
  many file marks. Any error closes it again and returns -1.
* `035f3c` find or make: a first unit gets its blocks, the default row and scaled timeouts; the sub-channel comes from
  the adapter driver (none: status 13). Inquiry must answer type 1, removable, with an ANSI version, else 13; the
  row is looked up and copied; test unit ready, then mode sense and mode select. An open unit gives error 5.
* `035ad4`/`0365f8` close: after a write, one or two file marks (two when the drive flag says so); with bit 4 of the id word
  clear a rewind, else the tape stays; prevent removal off; the recovered-error count is reported; the state is cut to
  its kept bits and the sub-channel freed; the error word takes the request's status.
* `035b3c` read and write fill the shared request and call `03699c`; then the error word and the count. `035c54` reads a block
  into a scratch buffer to say whether data is there.
* `03699c` one transfer: the unit must be loaded and online (`039020`), not at end of medium, the length a multiple of the
  block size (fixed-block drives: between the drive's limits, cut to the maximum when the request allows), and read and
  write not mixed without a close. A mode select follows when the compression request and state differ. The command
  runs; a read that moved everything and left the drive's buffer flag set runs once more. A short transfer sets the
  short bit and, after a file mark, the leftover bit. The completion routine is called and the position moves on.
* `037034` the command runner: clear and build the descriptor block, run it, and call the builder again with 1 (failed) or
  2 (done). Busy (8) retries every 200 ms while the time budget lasts, then error 5; check condition (2) reads sense
  through `0384b4` and retries three times on its answers 1 and 6.
* Builders (rebuilt as one `Command` per code; the stock addresses are in the address map): test unit ready, rewind,
  request sense (its own routine `037c08`), read block limits, read and write (6-byte), write file marks, space, inquiry,
  mode select, mode sense, load and unload, prevent and allow removal.
* `037da8` sense decoding by the row's style, `0384b4` sense key handling: see below.
* `038cc0` probes the length of the block the tape is at: a mode select to block size 1, a 4-byte read, then the old mode
  and a reposition. `039020` loads the tape and sets the mode.
* `039208` (`notice`) prints "NOTICE: SCSI tape #adapter,target " and then the message.

### Sense handling

`0384b4` reads the sense data with request sense (a failure, or a class other than extended, fails the request), takes the
information bytes and the count the failed command carried, calls the style decoder, and then acts on the key: 1
recovered (counted), 2 not ready (3), 3 and 4 and 11 failures with a notice, 5 illegal request (13, or 7 for one Archive
write case), 6 unit attention (8 for commands that move data, else retry), 7 data protect (21 or 7 by the media bits),
8 blank check and 13 volume overflow and 0 no sense (end of medium, file mark and incorrect length cases: the residue,
error 17 or 16, or the two block-size notices), 9 left as it is, 10 and 12 and above unexpected (a notice naming the key).
The style decoder `037da8` turns the additional sense code and its qualifier, or the drive's own bytes, into state
bits: end and beginning of medium, file mark, set mark, end of data, write protect, media bits, not online; styles 5 and
6 (Exabyte) also name servo, formatter and media errors. The messages are in the Rust file with their stock addresses.

## Stock quirks kept

* A read or write stores the entry's block number over the request's buffer word, never sets the request's block word, and
  compares that word (0) with the position, so it positions the tape whenever the position is not 0.
* Inquiry is checked by reading words, not bytes (two bits land on bytes 3 and 7).
* Notices print `msg_printf(6, fmt, address of the argument words)`: the first conversion shows that address and the
  rest are stack leftovers; the Rust passes its own addresses and zeros. Not comparable.
* The Exabyte class table covers codes 0xc to 0x3f from a nibble, so only 0xc names anything.
* The code divides by the unit's rate and block sizes without a check; a zero traps (`break 7`), as in the Rust.
* The adapter check admits adapter 10, one past the table.

## What was run

* Unicorn replay (established): `tests/record/scsi_tape_stock.py` runs the stock routines at their addresses with the adapter
  driver, allocator, delay, cache flush, message printer and completion routine replaced by logging hooks answering from
  a script (`tests/scsi_tape_stock.txt`). The Rust replays the same script and must log the same requests and leave
  the same unit, request and sense memory. Covered: every drive row's open, the default row and zero additional length,
  inquiry failures, no sub-channel, partition spacing, reads and writes with residues, file marks and incorrect length,
  busy and check-condition retries, close after read and write, read status, seek, the lookup and id conversion, the
  transfer routine on fixed-block ids and unit states, the block-size probe, and the sense decoders over a matrix of
  styles, kinds, codes and keys.
* `tests/record/version_segment_stock.py` runs `0x81003fa4` on generated flash images (fourteen cases): the marker at the
  start, unaligned, at the last scanned byte, past the scan, as a prefix of a longer string, no marker, an earlier
  segment, a damaged header, two version segments, name prefix and longer name. The Rust answers the same offsets and
  assertion lines.
* Not run: the real SCSI adapter and completion code (stand-ins answer: status, residue and sense data are what the
  script says), a real tape, console comparison (the tape cannot be reached from the serial console without the SCSI
  installer; the monitor's `version` comparison is noted in the commit message).

## The version segment finder (`0x81003fa4`; established)

Walks the flash segments with the finder's next-header routine. For the first whose name (at +0x14) is exactly `version`
it scans the 0x400 bytes from +0x40, byte by byte, for a place where the string is exactly `VSEGOK`, and returns 8
bytes past it (the marker, its zero and a pad byte), which is where the version text starts. No marker in the scan, or no
version segment, stops with an assertion in "IP32k.c" at line 0x5c6 or 0x5c9 ("IMPOSSIBLE"). Unlike the name finder it
does not check a body sum.

## Divergences

The lock calls (the stock routine at `0x8103e600` only returns) and the unlisted tests of the two never-written flag words are
left out. The message printer is called at level 6 directly as the console printf. `scsi_tape_fn_035d6c` is
`extern "C" fn(u32, u32) -> u32` (component, entry). The unit table has an eleventh row. The Rust panics where stock
would read past the unit table when an adapter number above 10 reaches the close path (stock reads other memory).
