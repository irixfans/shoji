# O2 PROM `firmware` segment (4.18): the `dksc` SCSI disk driver

Trace and emulator results are model behaviour, not hardware.

What the driver for `scsi(..)disk(..)` nodes does, at `0x8102714c` to `0x81028690` in the 4.18 `firmware` segment
(flat image at `0x81000000`). Written from the shipped bytes and from runs of the stock routines under an emulator with
the Adaptec driver, the heap and the print routines replaced by scripted stand-ins. Grades: **established** = read in
the instructions and reproduced by running the stock routine against scripted inputs; **inferred** = what a name,
field or command means; **not run** = read but never reproduced. The routines below the driver (the SCSI glue and the
generic command layer, with the unit and request record layouts) are in [spec-fw-scsi-disk.md](spec-fw-scsi-disk.md);
this page covers only what the driver itself decides. 4.8's `firmware` segment was not checked. The stock boot to
the first `Option? ` never opens a disk (the Adaptec installer scans the bus and stops), so there is no request trace.

Rust: `windo2/prom/firmware/src/disk_dksc.rs`; the offsets it shares with the command layer are in
`scsi_command_layer_regs.rs`, and what it asks of the rest of the firmware is in `scsi_ext.rs`.

## Where it sits (established, by call sites)

The ARCS path resolver gives the disk node the routine at `0x810272c8` (the Adaptec target scan registers it, the way
the serial and keyboard installers register theirs; **inferred**: it is the node's driver). Every open, close, read,
write, read-status and device control of an open file reaches it as `driver(node, entry)`, where `entry` is the open
file's record. The word at `entry+0` says what is wanted; the other fields it uses are `+4` the key, `+8` the
partition, `+0xc` the buffer, `+0x10` the byte count, `+0x1c` the block, `+0x20` the error word, `+0x24` the unit
number and `+0x2c` the open mode. The driver reaches the disk only through the command layer, which sends every command through
the Adaptec driver's `doscsi`.

## Names and state

**Device word** (`027380`): the open file's partition in the low bits, its key's low four bits (the target) shifted
left 5, and its unit number (the controller) shifted left 9. Everything below takes controller `(w >> 9) & 0xff`,
target `(w >> 5) & 0xf` and partition `w & 0xf`.

**Driver state** (stock `0x8106ef00` to `0x8106f770`): a table of unit pointers, `controller * 0x40 + target * 4`
for up to ten controllers; a lock table, `controller * 0x80 + target * 8`; one byte per controller and target that a
not-ready sense sets (the next transfer starts the disk first); and the request block `dkscstrategy` hands to the queue. Three
words are separate: the number of controllers (set by the PCI scan), a flag that the lock table has been made, and
the shared error word, which belongs to the glue. Open, close, read, write and device control clear the shared error
word first and copy it into the entry's error word on the way out. The lock routines are empty in the single-CPU build; the driver still
calls them where stock does.

**Address-resolution cache** (`02714c`, `027154`, `027280`; established): three routines of the network code's ARP
cache that the linker placed among the disk driver's. `027154` takes a pointer to a 32-bit address and hashes it
(`((a >> 16) ^ a) & 0x7fff`, modulo 19) to one of 19 buckets of five 12-byte entries. It returns the first entry in the
bucket whose byte at `+0xa` is 0. When all five are in use it evicts one, taking them in turn from a shared counter
that wraps at 5 and is not tied to the bucket, clears that entry's address with `02714c`, and returns it. Either way
the byte at `+0xa` becomes 1 and the address is stored. `027280` answers 1; a data table names it.

## Entry point (`0272c8`; established)

Operation 0 (init) answers 0. 1 opens, 2 closes, 3 reads, 4 writes, 6 reads the status, `0x10` is a device control.
Any other operation stores 7 in the entry's error word and answers 7.

- **Open** (`0273a4`): runs the shared open (`0278fc`) with kind 4, a file open. The entry's error word becomes the
  shared error; 5 (no sub-channel for the disk) is reported as 13, and the entry is updated to match.
- **Close** (`027404`): the shared close (`027cb0`), kind 4; the shared error goes to the entry.
- **Read and write** (`dkscstrategy`): fill the request block with the device word, flags (9 for a read, 8 for a
  write; bit 0 is "read", bit 3 "data transfer"), the entry's count, buffer and block, and status 0, then run `0283ac`.
  On an error answer it. Otherwise subtract the request's residual from the entry's count and answer 0. With the
  `DEBUG` variable non-zero it prints the function, address, count and block before and the return code after. Between
  filling the request and running it, stock also calls printf with the empty string; the rebuild does too.
- **Read status** (`0275c8`): the bytes left in the partition from the entry's block, `(partition blocks - block) *
  block size`, stored in the entry's count. When that is 0 the entry's error word and the answer are 3. A block past
  the end of the partition gives a wrapped count, as in stock.
- **Device control** (`027578`): the command is the entry's buffer word, its argument the count word. See below.

## Opening a disk (`0278fc`; established)

Called with the device word, the mode (ignored) and the kind of open (4 for a file; the masks keep a bit per partition
for each kind).

1. A controller number at or above the controller count sets error 20 and stops.
2. With no unit in the table for this controller and target, one is made (`0277ec`: the record from `calloc`, and
   three DMA-aligned buffers of 24 bytes for sense, 1 for the INQUIRY device type, 32 for the capacity). If the
   allocation fails the error is 16. Otherwise the first-open probe below runs.
3. With a unit already there, the ready wait runs again (a non-zero answer is error 8). Then, if the unit has a volume
   header and the partition asked for has 0 blocks, "invalid partition" is printed under the unit's name and the error
   is 20.
4. With no error, the Adaptec driver is asked for its per-unit work (`027664`; skipped for a CD-ROM, that is, device
   type 5, and for a unit with no sub-channel), and the open is recorded: the partition's bit in the mask for this
   kind, and for kind 4 a count of opens of that partition goes up by one.
5. With an error, a unit that no kind of open holds any more is released: the Adaptec per-unit work is undone with
   flag 0 and the unit freed (`027884`).

**First-open probe.** A sub-channel is requested from the Adaptec driver (none: error 5). The unit goes into the
table and is linked to the sub-channel and the device word. Then:

- INQUIRY (6 s) into the one-byte buffer; failure is error 8. The device type is the low six bits; 0, 4, 5 and 7
  are accepted, anything else is error 13.
- The ready wait. 0xff (no answer at all) is error 8; any other non-zero answer is error 20.
- The block size and write protection are read (MODE SENSE, 512 when the disk does not say).
- Block 0 is read into a DMA-aligned buffer of one block. If the read succeeds and the volume header check (the
  `dvh` file system's) accepts it, `0x200` bytes are copied into the start of the unit. If the check refuses it,
  "volume header not valid" is printed and the unit's first word stays 0. A failed read leaves the header empty and prints nothing.
- The mode byte (`+0x362`) is set to `0x11`. This happens whatever became of the header, so a disk with no valid
  volume header opens; only partitions above it are unusable.

## Closing (`027cb0`; established)

No unit for the controller and target is error 20. For kind 4 the partition's open count goes down and the mask bit
clears only when it reaches 0 (a count already 0 clears the bit at once); other kinds clear the bit. When no kind of
open holds the unit any more the Adaptec per-unit work is undone and the unit is freed. Freeing gives the
sub-channel back, empties the table slot, frees the three buffers and the record.

## Starting a transfer (`0283ac`; established)

The unit comes from the request's device word. A request fails (flag 4 set, status 8 when it has none, then the glue's
completion) when there is no unit, the unit has no volume header (first word 0), or the byte count is not a multiple of
the block size. Otherwise:

- A count of 0 completes at once with the residual set to the count; no command is sent and it is not an error.
- A block below 0, or a range ending past the partition's block count (signed compares), gives status `0x11`.
- A write to a write-protected unit gives status `0x15`.
- Otherwise the request is counted and queued (`+0x44` becomes the block plus the partition's first block). The
  per-controller not-ready byte, if set, is cleared and the disk started first (START UNIT through `029704`). The unit's
  statistics go up: commands, blocks, and for a write the write count and write blocks; the histogram of the
  direction counts the transfer under `floor(log2(blocks))`, capped at 7. The request goes on the tail of the queue and
  the queue's depth word goes up. If the queue was idle it is marked busy, its time word and the retry byte are
  cleared, and the command layer starts the head request (`028690`); otherwise the running request's completion
  starts it later.

The caller does not wait here; completion and the shared error word are the command layer's (see the shared page). The
count is divided by the block size, which traps in stock when that is 0.

## Device controls (`027de4`; commands by the SCSI command each sends, **inferred**)

Before the command runs, `0x6407` and `0x640b` get a `0x1000`-byte buffer, and `0x640a`, `0x640c` and `0x640f` call a
routine that stands for a permission check (it answers non-zero in this build; if it answered 0 the control would
return with no error and do nothing) and the last two get the buffer too. Controls that take a user structure read 12
bytes from the argument: `+0` the user's buffer, `+4` its length, `+8` a flag byte. Failure codes: 6 a copy failed
(stock's copies cannot), 7 a bad command or argument, 8 a command failed.

| Command | Action |
|---|---|
| `0x6406` | copy the unit's `0x200`-byte volume header to the argument |
| `0x6407` | read `0x200` bytes from the argument; if the header check accepts them they replace the unit's, else error 7 |
| `0x6409` | SEND DIAGNOSTIC, 12 s |
| `0x640a` | FORMAT UNIT, 24 min |
| `0x640b` | MODE SENSE for a length up to `0x1000` (else 7); the command's page byte takes the user's flag byte; the data go to the user |
| `0x640c` | MODE SELECT for a length up to `0x1000` (else 7); the select byte is the unit's mode byte; data come from the user; then TEST UNIT READY, then the block size is read again. Error 8 unless the ready answer is 0 or "try again" |
| `0x640d` | READ CAPACITY; the block count (last block plus one) goes to the user as one word |
| `0x640e` | READ DEFECT DATA for a length below `0x64001` (else 7); the format byte is ORed with the user's flag byte; length in bytes 7 and 8 of the command; data go to the user |
| `0x640f` | REASSIGN BLOCKS: an 8-byte list (a header with length 4, then the argument as a big-endian block number) |
| `0x6418` | INQUIRY of 36 bytes; bytes 8 to 35 go to the user |
| `0x641a` | set the unit's mode byte from the argument's low byte; any of bits `0xe0` set is error 7 |
| `0x641d` | set the block size from the argument (MODE SELECT, through the command layer); the layer answers the old size on success and 0 on failure (error 8); the old size is copied back |

Any other command is error 7. The unit used is whatever the table holds for the device word, with no check that it
is not empty.

## Stock behaviour the rebuild keeps

- The close indexes the unit table with the target alone and the free routine with target plus lun, both times 4 (right only for lun 0).
- `0x641a` stores the mode byte even when it reports error 7, and through an empty unit pointer.
- The `0x640e` and `0x6418` controls take their buffer length from the user's structure and do not check that
  `malloc` answered.
- A divide by a block size of 0 traps in stock and panics in the rebuild; no real disk reports 0.

## Differences from stock

- The command templates, messages and the sense tables are Rust statics, not at their stock addresses. The unit table
  and its neighbours are one Rust static in the late RAM section, since stock's addresses fall in the area the build
  gives other statics; scratch text and command blocks the control builds live in one static scratch area.
- The glue's copy routines take addresses, not user pointers, and answer 0.
- The lock routines are called with only the arguments they could use; they do nothing.
- Routines stock calls with a leftover argument register (`doscsi`, the sub-channel free, the Adaptec per-unit
  routine, the header check) are called with zeros for it.
- The routines `027288` calls after its pause, and `0272c8` itself, are `extern "C"`, so the Adaptec driver and the
  resolver can reach them by address.
- `0x81027280` is `unlisted_return_stub_027280`.

## Verification

`tests/scsi_stock.txt` is the shared fixture for the glue, the command layer and this driver:
`tests/record/scsi_scenarios.py` runs the stock routines under Unicorn on the flat 4.18 `firmware` segment with
scripted stand-ins for the Adaptec entry points, the heap, the print routines, the delay and the header check. The
driver's own scenarios (`glue` aside) are the address-resolution cache with eviction, opens of new and existing disks
and every failure path of an open, closes of one and several opens, reads, writes and read status at block, partition
and range limits, every device control with its failures, and unit creation and release. `scsi_stock_tests.rs`
replays the same calls on the Rust against a model of the same memory and compares every return value, the log of what the stand-ins were asked and
every changed word of the heap, the unit records, the driver tables and the user's buffers. Re-running the recorder
on the stock segment reproduces the fixture byte for byte (257 calls, 1196 log lines, 1243 changed words). Hand mutations of
the Rust were each caught: 18 when the fixture was first recorded, and on re-check the `0x15` status, the histogram
cap, the mode byte `0x11` and the cache's modulus. A mutation of the `0x640e` length limit survived, so the fixture now
also calls `0x640b` with lengths `0x1000` and `0x1001` and `0x640e` with `0x64000`; the limit mutations are caught.

Not run: heap exhaustion in the open (error 16), the unit lock wait of the command layer (never ends with one CPU),
a block size of 0, the real Adaptec driver, a disk on the machine. The volume header check is a stand-in here; it is
the `dvh` file system's own routine and is checked with that module.

## What would settle the open points

A first `ls` or `boot` of a disk through the monitor, which needs the Adaptec driver and an attached disk on the model;
whether anything besides the tape driver reads the shared error word.
