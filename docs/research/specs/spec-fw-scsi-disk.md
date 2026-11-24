# O2 PROM `firmware` segment (4.18): the SCSI glue, the SCSI command layer and the `dksc` disk driver

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`), its disassembly, and runs of the
stock routines under an emulator with the Adaptec driver, the heap and the print routines replaced by scripted
stand-ins. Addresses are run-time addresses. Grades: **established** = read in the instructions and reproduced by
running the stock routine under an emulator against scripted inputs; **inferred** = what a field, command or name
means; **not run** = read, but never reproduced. None of this code runs in the stock boot to the first `Option? `
(the Adaptec installer probes the bus, it does not open a disk), so no request trace exists for it. 4.8's
`firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{scsi_glue,scsi_command_layer,disk_dksc}.rs`; the shared field offsets are in
`scsi_command_layer_regs.rs` and what the routines ask of the rest of the firmware is in `scsi_ext.rs`.

## Who calls what (established, by call sites)

`dksc` is the driver the path resolver gives `scsi(..)disk(..)`: the Adaptec target scan (`0x8101e630`) refers to the
driver routine (`0x810272c8`), as the serial and keyboard installers do for their drivers (**inferred**: it is the disk node's
driver), and every open, read, write, close and device control of that node is a call `driver(node, entry)`. The driver opens a disk through the command layer, which sends
every command through the Adaptec driver's `doscsi` (`0x81019750`) on the unit's sub-channel. Outside this range the
tape driver calls the glue's request completion (`0x81022b00`) and reads the shared error word, and the Adaptec
installer calls the glue's free (`0x81022b5c`). The ARP code calls `0x8102714c` and `0x81027154`; a data table names
`0x81027280`. The three sit among the disk driver's routines but are the ARP cache's (below).

## Records

**Unit** (`0x368` bytes, from `calloc`; offsets as `scsi_command_layer_regs.rs`): the first `0x200` bytes are a copy
of the disk's volume header, whose first word is 0 when the header was missing or invalid. Sixteen partition entries
of 12 bytes (block count, first block, type) start at `+0x138`. `+0x200` is the unit's own request block, used for the
commands the layer sends itself; `+0x21c` is its device word, the device number the disk was opened as.
`+0x258` and `+0x354` are locks and `+0x260` a queue block (head `+0x14`, busy byte `+0x20`, depth `+0x44`);
`+0x274` is the head again, the request in progress. `+0x2b0..+0x2f4` are statistics (commands, blocks, writes, write
blocks, and two histograms of eight counters indexed by the log2 of the request's block count, reads at `+0x2d4`,
writes at `+0x2f4`). `+0x314` the sub-channel, `+0x318` an 8-byte capacity buffer (one `0x20`-byte allocation), `+0x31c`
the block size, `+0x320` a 24-byte sense buffer, `+0x324..+0x32f` six halfwords of open masks (a bit per partition for
each kind of open; kind 4 is a file open) and `+0x330` sixteen halfwords counting file opens of each partition,
`+0x350` flags (bit 0 write protected, bit 1 the ready check is running), `+0x358` the command block the layer builds,
`+0x362` a mode byte (0x11 after open), `+0x363` the retry count, `+0x364` a one-byte buffer for the first INQUIRY
byte (device type in the low six bits).

**Request block** (`0x48` bytes): `+8` flags (1 read, 2 done, 4 failed, 8 data transfer), `+0x14` next in the queue,
`+0x1c` device word, `+0x20` status byte, `+0x24` byte count, `+0x28` buffer, `+0x2c` block, `+0x30` residual,
`+0x44` the block plus the partition's first block.

**Sub-channel** (the Adaptec driver's record for one target, `0x4c` bytes): `+0` command block address, `+4` its length,
`+8` request, `+0xc` completion routine (0 = the caller waits), `+0x10` timeout in ms, `+0x14` the unit, `+0x18` the
adapter's result word (0 good; the layer retries 2 and 5, gives up on 6, and treats the low byte as the error of a
polled command), `+0x1c` the SCSI status byte, `+0x1d/0x1e/0x1f` controller, target and lun. The Adaptec completion
code sets `+0x18` and `+0x1c` and calls `+0xc` with the sub-channel (read from its disassembly; the stand-in does the
same, inferred).

**Driver tables** (stock `0x8106ef00` to `0x8106f770`, one Rust static): the unit pointers by controller and target
(`ctrl*0x40 + target*4`, ten controllers), a lock table (`ctrl*0x80 + target*8 + lun*8`), a byte per controller and
target that a "not ready" sense sets so the next transfer starts the disk, and the request block `dkscstrategy` hands
to the queue (`0x8106f720`). Separate words: the controller count (`0x8106f884`, stored by the PCI set-up),
the lock-table-ready flag (`0x8106f778`) and the shared error word (`0x81061780`, the glue owns it).

## Glue (`0x81022a20` to `0x81022b7c`; established)

`022a20` writes the unit's name, "dks" with controller, target and lun as `dks0d1s0:`, and returns the buffer.
`022a74` and `022a98` copy bytes (user to kernel, kernel to user) and return 0; the two are the same routine.
`022abc` appends a request at the tail of the list headed at `queue+0x14`. `022b00` finishes a request: if it is
marked failed, the error word becomes its status byte, or 8 when that is 0; then the done flag is set.
`022b3c` and `022b5c` are `malloc` and `free`.

## Command layer (`0x81028690` to `0x81029c40`; established)

`028690` starts a request: the READ(10) or WRITE(10) template, the block and block count in the command block, the
sub-channel set up with the queue's completion routine, 6 s. `028774` is that completion routine: with a good adapter
result a busy status (8) pauses 400 ms and starts again, a check condition (2) sends REQUEST SENSE with `reqsense`
(`028948`) as the completion, any other non-zero status prints "Unexpected status" and tries again; adapter results 2
and 5 try again, 6 ends the request with error 6, others print "SCSI driver error" and end it with 8; each retry counts
in `+0x363` and the fifth failure ends the request with error 8. `reqsense` decodes the sense (`02904c`), prints
"retrying" and starts the request again (after a pause of 100 ms times the retry count from the third retry on), or,
when the sense command itself failed, tries it again after a pause with the reason ("device busy" or "previous failed");
the fifth failure of the request ends it with 8, of the sense command with status 0 (which the glue turns into 8). `028adc` takes a request off the
queue, prints "Exhausted retries" when it failed after retrying, starts the next request, completes the finished one.
`02985c` and `02987c` are the routines `027288` calls after its pause: start the request, and run a sub-channel's command
again.

Polled commands: `028d58` (unit, command block, length, timeout, buffer, count, direction) holds the unit
(`029414`), sends the command through the unit's own request with no completion routine, gives the unit back
(`0294c4`), and reads the answer: adapter result 0 goes to the status routine `028ed8`; results 1, 5 and 6 fail at once
with the result; others are tried again up to four more times; the answer is 0, `0xffffffff` (status error) or the adapter
result. `028c0c` does one READ(10) or WRITE(10) of up to `blocks` blocks the same way and answers 1 for success; a write to a
write-protected disk answers 1 without sending anything, **without giving the unit back** (stock; the unit stays
marked busy). `028ed8` maps a SCSI status: 0 good, 8 busy (a 400 ms pause, answer `0x29` = try again), other than 2 prints "Bad
status return" and answers `0xffffffff`, 2 (check condition) sends REQUEST SENSE into the unit's buffer and answers what
`02904c` makes of it. `029414` takes the unit: it waits for its busy byte to clear, then sets it (with one CPU the wait
never ends when the byte is set; stock has the same loop). `0294c4` gives it back and starts the next queued request.

`02904c` decodes a sense block and prints it. A first byte whose bits 4-6 are not `0x70` prints "invalid sense data" and
answers `0x29`. Key 0 answers 0. Otherwise: bit 5 of byte 2 prints "unsupported block size requested"; additional sense
code 4 (not ready) sets the unit-attention byte for the controller and target; key 6 (unit attention) answers `0x29`
silently; other keys print the key's name (a table of 16 texts), then `: ` and the code's text (a table of 101 codes;
`ASC=0x..` for a code of `0x65` or more; "Tried to read audio track as data" for `0x89` when the device type byte is 5),
`, ASQ=0x..` when the qualifier is not 0, ` (deferred error) ` when bit 0 of byte 0 is set, `, (cmd|data byte N)` and
` (bit N)` from the key-specific field, `, block #N` (the information field less the partition's first block) and
`(N)` when the two differ. Codes `0x29` (reset) and `0x19` with key 1 print nothing (key 6 and these only answer);
code 0 answers `0xff`; code 4 with the ready check running prints nothing. The answer is the code, or 0 for key 1.
`0297e8` prints a message: the unit's name (`dks0d1s2:`) and the format with two arguments. `029550` is the ready wait: with bit 1 of the
flags set, up to 40 TEST UNIT READYs: adapter errors and busy are tried again, a not-ready sense (answers 4 and 5)
starts the disk (`029704`, START UNIT, 24 s) and tries again, other answers end the wait; it answers 0 (ready), `0xff`
(never answered) or the last answer, printing "drive is not ready" for anything else than 0. `02989c` answers whether no
kind of open holds the unit; `02992c` reads the capacity (READ CAPACITY, last block plus one, `0xffffffff` on failure,
restoring the buffer); `0299b0` reads the block size and write protection from MODE SENSE (the block descriptor, else the
format page; 512 when the disk does not say); `029b4c` sets the block size with MODE SELECT, answers the old size when the disk then
reports the new one and 0 when not.

## Disk driver (`0x8102714c` to `0x81028690`)

The `dksc` driver (open, transfer, close, device controls, the ARP cache helpers that sit among its routines) is
specified in [spec-fw-disk-dksc.md](spec-fw-disk-dksc.md).

## Stock behaviour the rebuild keeps

The write-protect early return of `028c0c` that leaves the unit held; `027884` indexes the unit table with the lun times 4 added
to the target times 4 (right for lun 0 only); the device control that sets the mode byte (`0x641a`) stores it even when it
sets error 7, and through a null unit; `0299b0` stores `0x3f` and `0xfe` into the data buffer as well as the command block;
the `READ DEFECT` and `INQUIRY` controls take their buffer length from the user's structure with no check on `malloc`;
`029b4c` answers the old block size, not the new one; the divide by the block size traps in stock (and panics here) when
it is 0; a message's second argument is whatever the caller had in the register.

## Differences from stock

- The command-block templates, the message strings and the two sense tables are Rust statics, not at their stock
  addresses; the replay names a template as `cdb:NAME`.
- The unit table and its neighbours are one Rust static in the late-initialised RAM section (stock's addresses are
  inside the area the build gives other statics); names, text and command blocks the routines build are in
  one small static scratch area, not on the stack.
- The glue's copy routines and the device control's copies take addresses, not user pointers, and answer 0.
- `0297e8` and the sense decoder print through the buffered console printf with the level-6 logging routine's work
  (`45d80` at level 6 does nothing else) folded in, because that routine's stub has one argument and two are needed.
- Calls to the lock routines pass only the arguments the routine could use; they do nothing in stock.
- A message with two format arguments passes both; a routine that stock calls with a leftover register argument
  (`doscsi`, `freesubchannel`, `scsi_adaptec_fn_019914`, `volume_header_valid`) gets zeros for it.
- The completion routines (`028774`, `reqsense`) and the routines `027288` calls are `extern "C"`, so the Adaptec
  driver can call them through the address it finds in a sub-channel.
- The routine at `0x81027280` is `unlisted_return_stub_027280`, with no arguments.

## Verification

`tests/scsi_stock.txt` was recorded by `tests/record/scsi_scenarios.py` running the stock routines under Unicorn: the Adaptec
entries (`doscsi`, sub-channel allocate and free, the per-unit call), the heap (a bump allocator), the three print
routines, the delay and the volume header check are stand-ins that log and answer from a script (the string, memory and
lock routines run as shipped). 257 calls in 14 scenarios cover the glue, the ARP cache with eviction, 26 sense blocks and the
printed text, the status and retry paths of polled and queued commands (busy, check condition with unit attention and with
medium errors, every adapter result, retries to exhaustion), the ready wait including 41 failing commands, the capacity, block-size
and write-protect readers, opens of new and existing disks and every failure of an open, reads, writes and
read status at block, partition and range limits, the request completion routines with queued requests, and every device
control with its failures. 1196 expected log lines and 1243 changed words are compared: every call's return value, what the
stand-ins were asked and the changed words of the heap, the unit records, the driver's tables and the user's buffers; the Rust
runs the same sequence against a model of the same memory. 18 hand mutations of the Rust were each caught, and the length limits of three device controls were added after a mutation of one of them survived. The completion routines run
inside the stand-in `doscsi` (the real adapter driver calls them from its command-complete routine, which `doscsi` reaches
before it returns; read in its disassembly, **inferred** for timing).

Not run: the heap running out (`0278fc`'s answer 16, `0299b0` and `029b4c` with no buffer), the unit lock wait of `029414`
(never ends with one CPU), a block size of 0, a write of the first request of a queue that another request
precedes (the stand-in finishes a command before its caller continues), the real Adaptec driver, a disk on the machine.
Nothing was compared with a real or emulated disk: that waits for the Adaptec rebuild.

## What would settle the open points

Which adapter results (`+0x18`) the Adaptec completion produces besides 0 and 2: the layer tests 1, 5 and 6, and
the completion's result mapping was not read;
whether anything but the tape driver reads the shared error word; what raises the two queue counters at `+0x2c4` and `+0x2c8`
(only lowered here); a first `ls` or `boot` of a disk, which needs the Adaptec driver, the monitor and an attached disk.
