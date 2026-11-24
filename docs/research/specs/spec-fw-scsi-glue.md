# O2 PROM `firmware` segment (4.18): the SCSI glue

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the seven routines at `0x81022a20` to `0x81022b7c` do, in our words: format a unit's name, copy bytes to and from a
caller's buffer, queue a request, record a failed request's error, and allocate and free a block for the SCSI path.
Written from the shipped 4.18 `firmware` segment (addresses are run-time addresses) and from running the stock routines
under an emulator, with the heap and the print routine replaced by logging stand-ins. Grades: **observed** = seen in a
stock run and reproduced by the Rust in the replay; **inferred** = what a field or name means; **not run** = read in the
instructions, no input reached it.

Rebuilt in `windo2/prom/firmware/src/scsi_glue.rs`; the request-block fields it uses are in `scsi_request_regs.rs`. The
host test `scsi_glue_tests.rs` replays `tests/scsi_glue_stock.txt`, recorded by `tests/record/scsi_glue.py` on the
recorder engine `tests/record/scsi_engine.py`.

## Who calls them (inferred)

They serve the SCSI disk driver and the command code (inferred from the module map's role text). Those modules are not
rebuilt yet, so nothing in the Rust build calls these routines.

## Owned state

- **Last request error** (observed): one word. The stock recorder's table puts it at `0x81061780`. The Rust keeps it
  as the `DISK_ERROR` static; the disk and tape drivers, once rebuilt, read it from there.
- **Request block** (observed at the offsets the routines touch): flags at `+0x08`, link to the next request at
  `+0x14`, status byte at `+0x20`. Flag `0x2` is done, `0x4` is error.
- **Queue head** (observed): the queue record's link word at `+0x14`, the same word a request uses for its link.

## Routines

**`0x81022a20` unit name (observed).** Arguments: a prefix string, a destination, and three numbers (a controller, a
target and a logical unit). Writes the prefix, then the controller in decimal, a `d`, the target in decimal, an `s`, the
logical unit in decimal and a `:`, with a terminating zero. Returns the destination. The recording has `dks` with 0, 1,
2 giving `dks0d1s2:` and 9, 15, 7 giving `dks9d15s7:`.

**`0x81022a74` copy in and `0x81022a98` copy out (observed).** Both copy `count` bytes from the source to the destination
with the libc move, and return 0. Stock's copy has no failure path, so the answer is always 0. The recording covers a
16-byte and a 5-byte copy.

**`0x81022abc` queue a request (observed).** Walks from the queue's link word through each request's link until it finds
a zero link, sets the new request's link to zero, and stores the request in that last link. An empty queue gets the request
as its head. Three appends to one queue in the recording give a chain of three.

**`0x81022b00` finish a request (observed).** If the error flag is set, DISK_ERROR takes the request's status byte, or 8
when that byte is 0. Then the done flag is set and the rest of the flags are kept. The recording covers status `0x11`
(DISK_ERROR becomes `0x11`), status `0` (becomes 8), and a request without the error flag (DISK_ERROR keeps 8, flags
become 3).

**`0x81022b3c` allocate (observed).** Returns what the heap's `malloc` returns for the size. The recording's heap is a
stand-in, so its addresses (`0x81400000` for `0x40`, then `0x81400040` for `0`) are the stand-in's, not stock's.

**`0x81022b5c` free (observed).** Passes the block to the heap's `free`. The recording frees `0x81400000`.

## Not run

- Heap exhaustion. The allocator's failure answer is passed through, as stock does, but no recording reaches it.
- A zero-length copy and a copy into the same buffer. The libc move carries them; neither is in the recording.
- Queueing a request that is already in a queue. The walk would not end on a cycle; no recording covers it.

## Evidence

The replay checks, for each of the thirteen calls: the return value, the log lines (the name text, the heap's calls and
the heap's free), each word the call changed in the heap and the user buffers, and DISK_ERROR after the call. Any difference
in those fails the test. Mutation checks of the Rust were not run for this change.

The transcript is the glue scenario of the recording made with the 4.18 image. The image is not in the repository, so the
transcript is not re-recorded by this change; `tests/record/scsi_glue.py` reproduces it from the image.
