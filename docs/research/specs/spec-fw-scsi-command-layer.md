# O2 PROM `firmware` segment (4.18): the SCSI command layer

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the nineteen routines at `0x81028690` to `0x81029c40` do, in our words: build and send SCSI commands for a disk
unit, queued (with a completion routine) or polled (the caller waits), try them again on busy, unit attention and
adapter errors, ask for sense data after a check condition and say in words what the sense data reports, wait for a
unit to become ready, and read a disk's capacity and block size. Written from the shipped 4.18 `firmware` segment
(sha256 `9cfc303d...`, its three load-map chunks at their run-time addresses; addresses here are run-time addresses)
and from running the stock routines under an emulator, with the Adaptec driver, the heap, the print routines and the
delay replaced by scripted, logging stand-ins. Grades: **observed** = seen in a stock run and reproduced by the Rust in
the replay; **inferred** = what a field, command or name means; **not run** = read in the instructions, no input
reached it. 4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/scsi_command_layer.rs`. The field offsets and SCSI codes are in
`scsi_command_layer_regs.rs` and `scsi_request_regs.rs`; what the layer asks of the rest of the firmware is in
`scsi_ext.rs`. The host test `scsi_command_layer_tests.rs` replays `tests/scsi_command_layer_stock.txt`, recorded by
`tests/record/scsi_command_layer.py` on the recorder engine `tests/record/scsi_engine.py`. The glue it calls (unit
name, request completion) is [the SCSI glue](spec-fw-scsi-glue.md).

None of this code runs in the stock boot to the first `Option? ` (the Adaptec installer probes the bus; it does not
open a disk), so there is no request trace of it from a stock run, only the emulator runs above.

## Who calls what

The disk driver (`dksc`, `0x8102714c` to `0x81028690`, not rebuilt yet) is the only caller found: it opens a disk
through the polled routines, queues reads and writes and starts them with `0x81028690`, and hands the timer routines
`0x8102985c` and `0x8102987c` to its own delay-then-call routine at `0x81027288` (inferred from the call sites).
Every command goes to the Adaptec driver's `doscsi` (`0x81019750`) on the unit's sub-channel, and the driver calls the
sub-channel's completion routine when a queued command ends (the stand-in does the same: observed; that the real
driver does is inferred from its disassembly).

## Records

Offsets are those of `scsi_command_layer_regs.rs` and `scsi_request_regs.rs`. All are **observed** at the offsets the
routines touch; what a field means is **inferred**.

- **Unit** (`0x368` bytes, made by the disk driver): the unit's copy of the volume header holds 16 partition entries of
  12 bytes (block count, first block, type) from `+0x138`. `+0x200` is the unit's own request block, which the polled
  commands use. `+0x260` is the queue record: head of the request list at `+0x14`, busy byte at `+0x20`, queue time at
  `+0x3c`, depth at `+0x44`. `+0x2c4` and `+0x2c8` are two counters that the layer only lowers. `+0x314` is the
  sub-channel, `+0x318` a pointer to an 8-byte capacity answer, `+0x31c` the block size, `+0x320` a pointer to a 24-byte
  sense buffer, `+0x324` six halfwords of open masks, `+0x350` flags (bit 0 write protected, bit 1 the ready check is
  running), `+0x354` a lock handle, `+0x358` the command block the layer builds, `+0x363` the retry count and `+0x364`
  a pointer to the one-byte INQUIRY answer (the device type).
- **Request block** (`0x48` bytes): flags at `+8` (1 read, 2 done, 4 failed, 8 data), link at `+0x14`, device word at
  `+0x1c` (partition in bits 0-3, target in 5-8, controller in 9-16), status byte at `+0x20`, byte count at `+0x24`,
  buffer at `+0x28`, queued-bytes counter at `+0x34` and the first block on the whole disk at `+0x44`.
- **Sub-channel** (the Adaptec driver's record for one target): `+0` command block address, `+4` its length, `+8`
  request, `+0xc` completion routine (0 means the caller waits), `+0x10` timeout in milliseconds, `+0x14` the unit,
  `+0x18` the adapter's result word (0 good; the layer retries 2 and 5, gives up on 6 and 1 and 5 in the polled
  path, and treats the low byte as the error of a polled command), `+0x1c` the SCSI status byte.
- **Shared error word**: the glue's `DISK_ERROR`. A failed request that ends through the glue's completion leaves its
  status there.

## Queued commands

**`0x81028690` start a request (observed).** Copies the READ(10) or WRITE(10) template into the unit's command block
(read when request flag 1 is set), clears the request's status byte, divides the byte count by the block size for the
block count, writes the request's first block and the count into the command block big-endian, and hands the
sub-channel the request, the completion routine `0x81028774`, a 6000 ms timeout and the command block. The divide by a
block size of 0 traps in stock.

**`0x81028774` completion of a queued command (observed).** Reads the sub-channel's request, unit and adapter result
and SCSI status. Each try is counted in the unit's retry byte; "a try is left" means the count was below 4 before it
was raised, so a command is sent at most five times.

- Adapter result 0, status 0: the request ends with no error.
- Status 8 (busy): while a try is left, wait 400 ms and start the request again (through the disk driver's timer and
  `0x8102985c`); with none left the request ends with error 8.
- Status 2 (check condition): the request-sense command goes out on the same sub-channel with the unit's own request
  block (count `0x18`, flag 1, buffer the unit's sense buffer) and the completion routine `0x81028948`. The retry
  count is not raised.
- Any other non-zero status: print "Unexpected status %d from scsi driver"; while a try is left start the request again
  at once, else end it with error 8.
- Adapter result 6: end the request with error 6, no message.
- Adapter result 2 or 5: while a try is left start the request again at once; with none left print "SCSI driver error
  %d" and end with 8.
- Any other adapter result: print "SCSI driver error %d" and end with 8.

Ending with an error sets the request's status byte to the code and flag 4. Every ending goes to `0x81028adc`.

**`0x81028948` completion of request sense, called `reqsense` in SGI's symbols (observed).** With a clean answer
(adapter result 0, status 0) it decodes the sense buffer (`0x8102904c`); then, while a try is left, prints "retrying" and
starts the original request again, after a pause of 100 ms times the retry count once the count has reached 3 (through
the timer and `0x8102985c`), or at once before that; with no try left the request ends with error 8. With a failed
answer: while a try is left it prints "retrying request sense (%s)" with "device busy" for status 8 or "previous failed"
for anything else, then runs the same sub-channel again after 100 ms times the retry count (timer and `0x8102987c`);
with none left it prints "reqsense: SCSI error %d status %d; original cmd not retried" and ends the request with status
0 and flag 4, which the glue's completion turns into error 8.

**`0x81028adc` a request ends (observed).** Takes the request off the head of the unit's queue and lowers the queue's
depth. Subtracts the request's queued bytes from the first counter and the queue time from the second. If the unit's
retry byte is non-zero and the request ended with a status or the error flag, prints "Exhausted retries, i/o failed". Then
either marks the queue idle (the lock routine's answer is 0, so this happens only when no request is next), or clears the
retry byte and queue time and starts the next request with `0x81028690`. Last it completes the finished request through
the glue (flag 2, and the shared error word when it failed).

**`0x8102985c` and `0x8102987c` (observed).** The routines the timer calls after its pause: the first starts a request
(`0x81028690`), the second runs a sub-channel's command again (`doscsi`). Both answer 0.

## Polled commands

**`0x81029414` take the unit and `0x810294c4` give it back (observed).** Taking waits while the queue's busy byte is set
and then sets it; the wait never ends on one CPU, as in stock (**not run**). Giving back clears the byte and, if a request
is queued, clears the retry byte and the queue time and starts it.

**`0x81028d58` send a polled command (observed).** Arguments: unit, command block address and length, timeout, data
buffer and byte count, and whether the transfer carries data. Clears the retry byte, then loops: take the unit, set the
unit's own request (count, buffer, status 0, flags with the data bit), copy the command block, call `doscsi` with no
completion routine, clear the request's flags, give the unit back. The adapter result's low byte decides: 0 passes the
SCSI status to `0x81028ed8` (answer 0 is success, `0x29` goes round again, anything else answers `0xffffffff`);
1, 5 and 6 answer the result at once; any other result is tried again while a try is left (the same five-send limit), then
answered.

**`0x81028c0c` polled read or write (observed).** Arguments: unit, buffer, first block, block count and the READ(10) or
WRITE(10) template. Takes the unit, sets the request (count is blocks times block size; flags 9 for the read template,
else 8), sends the command with a 6000 ms timeout, gives the unit back and answers 1 for success. A host error answers 0.
A write to a write-protected unit answers 1 before sending anything and **does not give the unit back**; the stock
code returns before the release, and the Rust does the same.

**`0x81028ed8` what a SCSI status means (observed).** Status 0 answers 0. Busy (8) waits 400 ms and answers `0x29`. A
status other than 2 prints "Bad status return. Status=%d" and answers `0xffffffff`. A check condition (2) sends
REQUEST SENSE into the unit's sense buffer (count `0x18`, 6000 ms, flags 9), taking the unit around it when the caller
asks, and answers whatever `0x8102904c` makes of the sense data; if the sense command itself fails it prints "error %d
status %d on disk status check" and answers `0xffffffff`.

**`0x81029550` wait until ready (observed).** Sets the ready-check flag (bit 1) and sends up to 41 TEST UNIT READY
commands (2000 ms), taking the unit around each if asked. A host error is tried again until the 41 are used. Otherwise the
status goes through `0x81028ed8`: 0 is ready; `0x29` tries again; 4 and 5 (the decoder's code for a unit that is not ready
or not started) start the unit (`0x81029704`) and try again when that answers 0, `0x29` or 4; anything else ends the wait.
Clears the ready-check flag and answers 0 (ready), `0xff` (never answered) or the last non-zero answer; prints "drive is
not ready" for any answer but 0.

**`0x81029704` start the unit (observed).** START STOP UNIT with the start bit, timeout `0x5dc0` ms (24 s); answers `0x29`
on a host error, else what `0x81028ed8` makes of the status.

## Sense data and messages

**`0x8102904c` decode a sense block (observed).** Arguments: unit, sense buffer, device word. Answers 0 (nothing to
report), `0x29` (try again), `0xff` or the additional sense code.

1. A first byte whose bits 4-6 are not `0x70` prints "invalid sense data %x, can't determine cause of error" and
   answers `0x29`. Key (byte 2, low four bits) 0 answers 0.
2. Bit 5 of byte 2 (wrong length) prints "unsupported block size requested". Additional sense code (byte `0xc`) 4 (not
   ready) sets the unit-attention byte for the device's controller and target in the disk driver's table, so the next
   transfer starts the disk.
3. Key 6 (unit attention) answers `0x29` and prints nothing. For other keys the key's name comes from a table of 16
   texts. A code below `0x65` takes its text from a table of 101 (`0x29`, or `0x19` with key 1, drop the name and print
   nothing; code 0 answers `0xff`); `0x89` with device type 5 gives "Tried to read audio track as data"; other codes of
   `0x65` or more print "ASC=0x%x".
4. Code 4 with the ready-check flag set drops the name, so the wait prints nothing about it.
5. Otherwise it prints the unit's name (`0x810297e8`) and the key's name, then `: ` and the code's text, `, ASQ=0x%x` for
   a non-zero qualifier, ` (deferred error) ` when bit 0 of byte 0 is set, `, (cmd|data byte %d)` and ` (bit %d)` from the
   key-specific bytes (valid bit `0x80`, command bit `0x40`, bit field bit 3), and `, block #%d` (the information
   field less the partition's first block) with ` (%d)` when it differs from the absolute block, when byte 0's bit 7 is
   set; else a newline. Key 1 (recovered error) answers 0, other keys the code.

**`0x810297e8` print a message about a unit (observed).** Formats the unit's name from the device word (prefix `dks`, then
controller, target and the partition field as the lun: `dks0d1s0:`), prints it with a trailing space, then the format with
two arguments. The second argument is whatever the caller had in the register; the Rust passes 0 where stock passes
nothing.

## Capacity and block size

**`0x8102989c` (observed).** Answers 1 when none of the six open masks is set, else 0.

**`0x8102992c` read capacity (observed).** READ CAPACITY(10) into the 8-byte answer, 6000 ms; on failure puts back the first
word it saved and answers `0xffffffff`; on success adds one to the last-block word and answers it.

**`0x810299b0` read the block size (observed).** Zeroes the size, allocates a `0x10c`-byte DMA buffer and sends MODE SENSE(6)
for all pages (`0x3f`, length `0xfe`; stock stores `0x3f` and `0xfe` into the data buffer too). On success the device
byte's bit 7 sets or clears the write-protect flag; the block descriptor's length is used when it is non-zero, else the
format page (code 3) is searched for and its bytes `0xc` and `0xd` give the size. A size still 0 becomes 512. Frees the
buffer. The Rust reads the same bytes; the only difference is that a failed allocation is handled in the same way
(**not run**).

**`0x81029b4c` set the block size (observed).** Answers the size at once if it is already that. Otherwise MODE SELECT(6) with
one 8-byte block descriptor carrying the size, then reads the size back with `0x810299b0`; answers the old size when the
disk now reports the new one, else 0. (Stock answers the old size, not the new one.)

## Differences from stock

- Command block templates, message strings and the two sense tables are Rust statics, not at their stock addresses.
- The unit's name, the sense text and the MODE SENSE and SELECT command blocks are built in one small static scratch area,
  not on the stack, so the model can compare addresses.
- Stock's two sense decode prints go through a level-6 logging routine that does nothing else; the Rust calls the buffered
  console printf directly, because that routine's stub takes one argument where two are needed.
- The completion routines and the two timer routines are `extern "C"` so the Adaptec driver and the disk driver can call
  them by the address stored in a sub-channel.
- The lock routines are called with the arguments they could use; they do nothing in stock.
- The disk driver's table of unit-attention bytes and its timer are the disk driver's; until it is rebuilt they are stubs
  that stop the machine if reached, and nothing reaches them.

## Not run

- The unit lock wait of `0x81029414` (it never ends with one CPU), a block size of 0, and a failed DMA allocation in
  `0x810299b0` and `0x81029b4c`.
- The real Adaptec driver and a disk on the machine. The stand-in finishes a command, and calls its completion routine,
  before the caller continues; the real driver may complete later (inferred from its code).
- Which adapter results besides 0, 1, 2, 5 and 6 the real driver produces.

## Evidence

`tests/scsi_command_layer_stock.txt` has 132 calls in seven scenarios: 26 sense blocks and the text they print, the status
and retry paths of polled commands (busy, check condition with unit attention and medium errors, each adapter result,
retries to exhaustion), the readiness wait including 41 failing commands and the start of a unit, the capacity,
block-size and write-protect readers, the polled reads and writes, sixteen queued requests (every branch of the
completion routines, retries to the limit, a second request starting when the first ends) and the completion routines
called directly with every result and retry count. The replay compares, for each call, the return value, the 731 log
lines (what the stand-ins were asked and the text printed), the 443 changed words of the units, the requests, the user's
buffers and the unit-attention bytes, and the shared error word. Six hand mutations of the Rust (the retry limit, the
retry pause threshold, the 400 ms pause, a sense code test, the write-protect answer and another answer) each fail the replay.

The image is not in the repository: `tests/record/scsi_command_layer.py` reproduces the transcript from it. The recorder
runs the disk driver's timer routine as shipped, so the replay's stand-in for it (a delay and a call) is a model of that
routine, not a measurement of it.
