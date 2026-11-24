# O2 PROM `firmware` segment (4.18): the tape directory filesystem (`tpd`)

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the eleven routines at `0x8102ef30` to `0x8102f8a0` do, in our words: a filesystem for a tape whose first
512-byte block is a directory of up to 20 files. Written from the shipped 4.18 `firmware` segment (flat image loaded
at `0x81000000`, addresses are run-time addresses) and from running the stock routines under an emulator on scripted
tapes, with the firmware around them replaced by logging stand-ins. Grades: **established** = read in the instructions
and reproduced by running the stock routine against scripted inputs, compared with the Rust line by line;
**inferred** = what a name, field or value means; **not run** = read in the instructions, no input reached it.

Rebuilt in `windo2/prom/firmware/src/fs_tpd.rs` (layouts in `fs_tpd_regs.rs`); its host test replays
`tests/fs_tpd_stock.txt`, recorded by `tests/record/fs_tpd.py`. The two directory routines it relies on sit in the
network boot module's range (`0x8102bcc0`, `0x8102bd60`) and are described with that module; here they are black boxes.

## Who calls what (established, by call sites)

Nothing calls these routines by name from outside the range. The firmware keeps a zero-ended table of filesystem
registration routines at `0x81054270`: the disk volume header's (`0x8102e310`), the network file transfer's
(`0x81029ca0`) and this module's `tpd_init` (`0x8102ef30`), in that order. The path code runs the table once at start-up
(`0x8100fec0`). `tpd_init` registers the entry routine `0x8102ef60` under the name "tpd" (string at `0x810519a0`)
for components whose type mask has bit 2 (value 4). That mask bit is the one tape controllers and tape units carry
(masks 36 for the two tape component types; the path code's mask table is rebuilt in `arcs_path_resolve.rs`).

The file entries in the ARCS I/O code then drive it. To open a path on a tape the path code asks each registered
filesystem of a suitable mask to probe the component, and the first that returns 0 becomes the entry's filesystem. The I/O
entries (open, read, close, directory entry, read status, file information) call the registered routine with the
address of the **request block**: the file entry's words from offset `0x38` on. Every routine here takes only that
address.

The request block (established; the first five words are filled in by the I/O code before every call):

| Offset | Field |
|---|---|
| 0x00 | operation: 0 probe, 1 open, 2 close, 3 read, 4 write, 5 directory entry, 6 read status, 7 file information |
| 0x04 | the tape component (its type is the second word) |
| 0x08 | the tape driver's routine; called with the component and the file entry |
| 0x0c | the file entry itself |
| 0x10 | the path after the device name |
| 0x14 | a 1 KiB transfer buffer, set at open and freed at close (this module's own) |
| 0x1c | the context of the open file, set at probe (this module's own) |

The routines also use these words of the file entry: the buffer address (`0x0c`), the byte count (`0x10`), the
position as a high and a low word (`0x14`, `0x18`), the block (`0x1c`), the error word (`0x20`) and the mode (`0x2c`,
bit 1 write, bit `0x400` directory).

## Reading the tape (established)

The tape driver is asked to read by writing 3 into the entry's first word and calling it with the component and the
entry; the entry's block number (`0x1c`), count (`0x10`) and buffer (`0x0c`) say what. The routine's result is taken as
"the count the driver left in `0x10`" when the driver returned 0 and as all ones when it did not; a transfer counts as
done only when that equals the count in the entry's field, read again after the call. Blocks are 512 bytes. Everything
in this module reads whole blocks: block 0 into the context's 512-byte buffer (probe, open) or the transfer buffer
(directory listing), single blocks into the transfer buffer for the pieces of a file read that do not start and end on
a block, and the whole blocks of a long read straight into the caller's buffer.

## The tape directory (established, by use)

Block 0 is the directory. After a 32-byte header it holds 20 entries of 24 bytes: a 16-byte name (not necessarily
terminated), the first block of the file and its size in bytes, both big-endian words. An entry with a zero size is
empty. A file's data starts at its first block and is read forward, so file offset `p` is block `first + p / 512`. The
network boot module's routines check a block for being a directory (`0x8102bcc0`: the first word is `0xaced1234` and the
128 words of the block sum to zero, or it is the byte-swapped word `0x3412edac`, which is accepted as it is and, when a
debug flag is set, listed) and look a name up (`0x8102bd60`: drops a leading parenthesised part and a leading slash
that is followed by more, matches 16 bytes, copies the 24-byte entry out). The name "/" is answered with block
`0xffffffff` and size 0 without searching: the directory itself. This module only calls them, so a scripted copy
stands in for them in the recording.

## The routines

**Context** (`0x8102f050`, `0x8102f0e0`). An open file's context is 8 bytes: a pointer to 24 bytes of directory
information and a pointer to a 512-byte DMA-aligned sector buffer. Making one allocates in that order, and on a failure
frees what it had (the information, then the context itself) and returns 0. Freeing gives back the information, the
sector buffer (through the DMA free) and the context. (established, including a failure at each of the three
allocations)

**Entry point** (`0x8102ef60`). Refuses any file position with a non-zero high word with error 7 (invalid); then runs the
routine for the operation in the request block: 0 probe, 1 open, 2 close, 3 read, 5 directory entry, 6 read status,
7 file information. A write (4) leaves error 21 (read-only). Any other operation, including 8 and above, leaves error
20. Each failure stores its code in the entry's error word and returns it. (established)

**Probe** (`0x8102f118`). Makes a context (a failure leaves error 16), stores it in the request block, reads block 0
into its sector buffer, and asks the directory check. A driver failure or a short count frees the context and leaves
error 8; a block that is not a directory frees the context and leaves error 7; otherwise returns 0 and keeps the
context. The context is left in the block even on failure (freed, not cleared). (established)

**Open** (`0x8102f200`), for reading only.
1. A mode with the write bit leaves error 21. No context (probe not run) leaves 8. A path of 63 characters or more
   leaves 12 (name too long); 62 is accepted.
2. It sets the information's size to 0 and the entry's block to all ones, then looks the path up, copying the entry into
   the information. Not found leaves 8.
3. If the found entry has block `0xffffffff` and size 0 it is the directory itself: opening it as a file leaves error 9
   (is a directory), opening it with the directory mode succeeds. Any other entry (including a zero-size file or a
   block of all ones with a size) opens as a file; asking for the directory mode on it leaves 18 (not a directory).
4. On success the 1 KiB transfer buffer is allocated into the request block and 0 is returned. Opening again without
   closing allocates another and loses the first.
(established)

**Directory entry** (`0x8102f344`). The entry's position (low word) is the number of the next directory entry to
look at, so a listing resumes where the last call stopped. A count of 0 leaves error 7. At position 0 it first reads
block 0 into the transfer buffer (any failure leaves 8). Then, until the caller's count is satisfied or entry 20 has
been passed, it looks at each entry: an empty one is skipped, and a used one is written as a 40-byte record in the
caller's buffer: the word 16, the byte 1 at offset 4 (the "file" attribute; directories do not exist on a tape), the
16 name bytes at offset 5, and a zero at offset 21 so that a full 16-character name is terminated. The position moves
past every entry looked at. It returns 0 with the count set to the records written; no record at all leaves error 18.
(established)

**Read** (`0x8102f4e4`). The count is first cut so the read ends at the end of the file (size minus position); a position
past the end gives a count of 0. A count so large that position plus count wraps past 4 GiB escapes the cut; if it is
also negative as a signed number nothing is read and the count is stored back as it was, with a return of 0. Then
until nothing is left:
- If fewer than 512 bytes are left, the position is not at a block start, or the caller's address is not word-aligned:
  take the part up to the end of the current block, or what is left if smaller. The block is read into the transfer
  buffer unless it is the block the entry already holds and the position is inside it (a block that starts at the
  position is always read again), and the bytes are copied to the caller.
- Then, if at least 512 bytes are left and the caller's address is word-aligned, the whole blocks that fit are read
  directly into the caller's buffer in one driver call, which moves the position and the entry's block on by the count
  the driver reported.
A failed or short driver call ends the read: it prints "error on tape read" and returns the entry's error word, setting
8 first when the word was 0 (an error the driver left stays); the entry's count is then not rewritten. A good read stores
the count it satisfied and returns 0. (established)

**Read status** (`0x8102f768`). The bytes left in the file: size minus position, stored as the entry's count. A position
past the end leaves error 3 and returns it. (established)

**Close** (`0x8102f7a8`). Frees the transfer buffer and the context, clears the context word, returns 0. Closing a
file that was probed but not opened frees a null buffer (the free is called with 0). (established)

**File information** (`0x8102f7e4`). Writes an ARCS file information record of 68 bytes to the entry's buffer: the end
address (low word) is the file size, the current position (low word) is the entry's position, the type is the
component's type word, the attribute byte is 1 for a file or 17 when the entry's mode asks for a directory, and the name
(at offset 33, copied as at most 31 characters of the directory name, then its length). Other words, including both
start addresses and the high words, are 0. (established)

## Quirks kept (established)

- The block cache compares only the block number: a read of the same block at a non-zero offset is served from the
  transfer buffer, one that starts at a block boundary reads again.
- Open sets the entry's block to `0xffffffff`, so the first partial read after open always goes to the tape.
- Open does not check for an open file already: a second open without a close loses the first transfer buffer.
- The context pointer stays in the request block after a failed probe (the memory is freed).

## What was run

`tests/record/fs_tpd.py` runs each of the eleven stock routines under Unicorn in 318 scenarios (1,253 calls): every
operation through the entry point with and without a file position high word, and every other value of the operation;
probe on a good tape, a bad directory, an empty tape, a failing and a short driver, and each of the three allocation
failures; open with and without the write and directory bits, a path of 62 to 100 characters, a missing name, the directory itself, a zero-size file
and an entry with a block of all ones and a size, with and without the directory mode; listings of full, sparse, empty
and zero-size directories with counts from 1 to 30, resumed from entry 3, 19, 20 and 25, and with failing and short reads;
reads at varied alignments of position, count and caller address, including counts that are negative as signed numbers
or wrap the position, a read that ends past the file, and each of the first four driver calls failing, failing with an
error word left, or returning short; status,
information and close; a whole open, information, status, two reads and close through the entry point; and 150 random
reads of three calls each on files from 0 to 3,000 bytes with random failures. The stand-ins for the tape driver, the
allocator, `printf`, the name registration and the two directory routines log each call, and each call's return value,
the file entry (with the request block), the context, the information, the sector and transfer buffers (as a hash)
and the caller's buffer are dumped; `strlen`, `strncpy`, `memmove`, `memset`, the signed minimum and the I/O buffer
allocator run as they are in the segment. The Rust replays each scenario on a model of the same stand-ins and compares
return value, call log and memory; all agree, and changing the Rust (the block count added in a bulk read, the name
limit, the end-of-listing test, the block cache test, the alignment test, the read-status count) fails the replay. Of
the 604 stock instructions in the range, 596 ran; the other eight are six one-instruction copies of branch-likely delay slots that no path enters and the two
instructions of a rounding shift's negative arm, which needs 512 or more bytes left and a negative count together.

## Not run, read only

- A failure of the transfer-buffer allocation at open (the I/O code's allocator calls the firmware's panic routine).
- A name of 31 characters or more with no terminator in the file information's name copy (the stock frame lets the
  length run on into the frame; a directory name is 16 bytes then the block and size words, so a real tape does not
  reach it).
- Close, status, information or read without a probe and an open (the context is null and stock reads through it).
- Not on the console: the Rust firmware does not yet run the table of registration routines, so nothing in it reaches
  the tape filesystem. In the stock boot to the first prompt only `tpd_init` runs (the module map marks it executed and
  the other ten routines not).
