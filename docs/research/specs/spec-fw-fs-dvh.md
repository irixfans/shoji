# O2 PROM `firmware` segment (4.18): the volume header filesystem

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the ten routines at `0x8102e310` to `0x8102ef24` and the three at `0x81048000` to `0x8104815c` do, in our words:
the filesystem the boot loader uses to read a program out of a disk's volume header, and the three checks of the header
itself that the disk driver shares. Written from the shipped 4.18 `firmware` segment (flat image loaded at
`0x81000000`, addresses are run-time addresses) and from running the stock routines under an emulator against a scripted
disk driver. Grades: **established** = read in the instructions and reproduced by running the stock routine, compared
with the Rust line by line; **inferred** = what a name, field or value means; **not run** = read in the instructions,
no input reached it.

Rebuilt in `windo2/prom/firmware/src/fs_dvh.rs` (layouts in `fs_dvh_regs.rs`); its host test replays
`tests/fs_dvh_stock.txt`, recorded by `tests/record/fs_dvh.py`.

## Who calls what (established, by call sites)

The init routine (`0x8102e310`, SGI's `dvh_init`) hands the entry routine and the name `dvh` with the type mask 2 to the
device-name registry (`0x8100ff1c`). The registry's init walk calls it first, before the network and tape filesystems.
The path resolver then offers every open of a partition-type component to each registered filesystem whose mask shares a
bit with the component's type: the first whose probe answers 0 becomes the entry's filesystem. After that the ARCS
Open, Close, Read, Write, GetDirectoryEntry, GetReadStatus and GetFileInformation reach the entry routine, which
branches on the entry's filesystem operation word. The three header routines at `0x81048000` are not called from here:
the module map lists the SCSI disk driver as their user (inferred; not rebuilt yet). Calls out of these routines: the device driver (through the entry),
the allocator, the free routine, the transfer-buffer allocator and its release (`0x81016e64`, `0x81016e9c`), `printf`,
the string and memory routines, the two byte swaps (`0x81040f94` words, `0x81040fdc` halfwords) and the global `DEBUG`
word (`0x810720d0`).

## The call block (established)

The entry routine gets the address of the filesystem block that ends a 100-byte file entry, from its operation word at
entry offset `0x38`. Words of the block:

| Offset | Holds |
|---|---|
| 0x00 | the operation: 0 probe, 1 open, 2 close, 3 read, 4 write, 5 directory entry, 6 read status, 7 file information |
| 0x04 | the device node (the component) |
| 0x08 | the device driver's entry routine |
| 0x0c | the file entry itself |
| 0x10 | the name after the device (0 when there is none) |
| 0x14 | a 1 KiB transfer buffer (set by open) |
| 0x1c | the open file's node: a copy of its 16-byte directory entry (name, first block, size), or the directory's own |

The file entry's own words are the ARCS ones the rest of the firmware names: operation (0), partition (8), buffer (0x0c),
count (0x10), position high and low (0x14, 0x18), the block last read into the transfer buffer (0x1c), error (0x20),
unit (0x24), mode (0x2c). A driver is called with the device node and the entry and answers 0 or leaves an ARCS error
in the entry's error word. This filesystem asks it three things: operation `0x10` with request `0x6406` and the
destination in the count word (read the 512-byte volume header), the same operation with request `0x641d` and the
address of a word in the count word (set the retry count, always to 0x200), and operations 3 and 4 with the block in
the entry's block word (read, write).

Everything below talks in 512-byte sectors. A file's block number is the header's block number, and a read at byte
position `p` asks the driver for block `(p >> 9) + first block`.

## The volume header (established)

0x200 bytes, big-endian words. The routines here use:

| Offset | Field |
|---|---|
| 0x00 | the magic word `0x0be5a941` |
| 0x04 | two halfwords (swapped with the rest if the header was written the other way round) |
| 0x1c, 0x2c, 0x3c | eight halfwords, four words, six halfwords: the disk's parameters, swapped but not read here |
| 0x48 | fifteen file entries of 16 bytes: an 8-byte name (zero padded, not necessarily ended), a block word, a size word |
| 0x138 | sixteen partition entries of 12 bytes: block count, first block, type |
| 0x1f8 | the checksum word: chosen so that the 128 words add up to 0 |

A file entry is free when its block word is `-1`; an entry with a block and a size of 0 is a file of no bytes.

## The checks of the header

**Checksum** (`0x81048000`; established): the sum, modulo 2^32, of the 128 words from the address given. A valid header
sums to 0. The routine reads the words as they are in memory, so it is the same on a header in either byte order.

**Swap the fields** (`0x81048030`; established): for a header that was written in the other byte order, turns around
the eight halfwords at 0x1c, the four words at 0x2c, the six halfwords at 0x3c, the word at 0, the two halfwords at 4,
the 48 words of the partition table and the block and size words of each of the fifteen files, then clears the
checksum word and stores the negated sum of the words there. The names, and anything else, are left as they are. The
routine has no result.

**Valid** (`0x810480e8`; established): when the first word is not the magic, a copy of it with its bytes turned around
is compared with the magic; if that is not equal either, the answer is 0 and nothing is changed; if it is, the fields of
the header are swapped in place and the checksum rebuilt, so the header then sums to 0 whatever it carried. The
answer is 1 when the words then add up to 0, 0 otherwise. A header with the magic but a wrong sum answers 0 and is
not touched; a swapped header with a wrong sum answers 1, because the swap repairs the sum.

## The entry routine (`0x8102e340`; established)

A position with a non-zero high word is refused: the error word becomes 7 (ARCS EINVAL) and the routine answers that
word. Otherwise it branches on the operation word. An operation above 7 sets the error word to 7 and answers it. Every
other routine answers 0 for success or the ARCS error, and sets the entry's error word when it fails, except where
said.

## Probe (`0x8102e42c`; established)

Reads the volume header into the first of the two 512-byte static copies (`0x8106f950`) with request `0x6406`. The
driver's own answer is not looked at, only the entry's error word: a non-zero one is answered as it stands, including a
stale one that an earlier failure left. Otherwise the partition the entry names (word 8, set by the path's
`partition(n)`) must have a type of 0, a block count above 0 and a first block of 0 or more, all signed: then 0, else 7.
Nothing is checked about the magic or the checksum. A partition number above 15 reads past the table.

## Open (`0x8102e4e0`; established)

1. Reads the volume header into the second static copy (`0x8106fb50`). A driver answer other than 0 returns the entry's
   error word.
2. A name of 63 or more characters is refused with 12 (ENAMETOOLONG) after the header was read.
3. A name starting with `(` is copied (to 64 bytes on the stack), the bracket dropped and the copy cut at the first `)`
   or the end: `(sash)junk` becomes `sash`, and an unclosed bracket keeps the rest. Without a bracket the name is
   worked on where it is.
4. A name that starts with `/` and has more after it is slid down over the slash in place (the caller's own string is
   changed: `/unix` becomes `unix`, `//sash` becomes `/sash`). A lone `/` stays.
5. Allocates the 16-byte node (a failure prints "dvh: couldn't allocate space for volume" and answers 16, ENOMEM,
   without touching the error word; the node word is left 0).
6. In directory mode (mode bit `0x400`) the name must be exactly `/`: else error 18 (ENOTDIR) with the node left
   allocated (it is not freed on this path). The node becomes the name `/`, block `-1`, size 0; the transfer buffer is
   allocated and the routine answers 0. The entry's block word is left alone.
7. Otherwise the node's size is cleared and the entry's block word set to `-1`; the fifteen file entries are searched
   in order for one whose first eight bytes equal the name's first eight (a longer name matches an entry that holds
   only its first eight characters; a name shorter than the entry's compares up to its end, so it matches only an equal
   short name, and an empty name matches an entry with an empty name) and whose block is not `-1`. The entry is copied
   whole into the node, the transfer buffer allocated and 0 answered. No match frees the node and answers 14 (ENOENT).

The transfer buffer is the 1 KiB I/O buffer from the allocator the ARCS layer uses; running out of them is that
allocator's concern.

## Directory entries (`0x8102e73c`; established)

The caller's count is how many entries fit in its buffer (a count of 0 is refused with 7). The entry's position low word
is the index of the next file. At position 0 the header is read into the transfer buffer; a failure answers the error
word. Then up to the count of files from the position on, at most 15, are written as 0x28-byte entries: a length word
of 8, a 1 in the byte after it, the eight name bytes and a zero byte after them, 40 bytes on from the last. A file
is listed only if its size is above 0 (signed) and its block is not `-1`; every file looked at moves the position on by
one, listed or not. The count is rewritten to the number listed. When no file was listed the answer is 18 (ENOTDIR),
which is how a caller finds the end. A header that has changed between calls is not read again after the first.

## Read (`0x8102e8b0`; established)

The count is cut to what is left of the file (the size less the position, or 0 if the position is past the size, as a
signed comparison on the difference). Then, until the count is used up, one step each:

- When at least 513 bytes are left, the destination is word aligned and the position is on a sector, the step reads
  whole sectors straight into the caller's buffer: the left-over count rounded down to a sector multiple.
- Otherwise the step reads one sector into the transfer buffer and copies out of it the bytes from the position's offset
  in the sector to its end, or to the end of what is left, whichever is less.

Before asking the driver the step compares the sector it wants with the entry's block word, which holds the block the
transfer buffer was last read from: a hit on a one-sector step skips the driver. A direct step sets the block word to
`-1`, so a sector is never taken for a cache hit after a direct read. A failed or short read (the driver answers
non-zero, or the count it hands back differs from what was asked) is retried once: the first time sets the driver's
retry count to 0x200 through request `0x641d` and tries again, a second failure, or a failing request, prints "error
on vh read", sets the error word to 8 (EIO) and answers 8. The count is put back to the cut count on success. With
`DEBUG` non-zero, each read prints its arguments, the position, block, size and cut count, each driver read and each
skipped one.

Two things stock does that are kept: after the retry request succeeds the step is looked at again, and as the block word
still names the sector the failing read was after, a one-sector step finds a "hit" and goes on with the transfer
buffer's old contents instead of reading again (the "NO DEVREAD" line shows it with `DEBUG` set); and when the failing
read was a direct one, the second try goes ahead, since the cache test is only for one sector.

## Write (`0x8102eb98`; established)

The count is cut to what is left of the file; a position at or past the end (nothing left, a signed test) prints "vhwrite
can't be used to extend files, only to rewrite" with the position and answers 7. A cut count of 0, a position off a sector
or a count that is not a sector multiple prints "vhwrite at offset 0x%x for 0x%x bytes illegal alignment" (the position
and the count as the caller gave it) and answers 7. Otherwise the whole count goes in one request from the caller's buffer
to the block the position names, retried once as the read is. A
failure sets the block word to `-1`, prints "error on vh write" and answers 8. On success the block word is `-1` and
the count is the number written. With `DEBUG` set each write prints its arguments and each driver write; the block number
in the second line is a stack word stock never set, so the recording masks it and the Rust prints 0.

## Read status, close, file information (established)

**Read status** (`0x8102ee10`): the entry's error word becomes 3 (EAGAIN) and 3 is answered when the position is at or
past the size, else the count becomes the bytes left and 0 is answered.

**Close** (`0x8102ee4c`): releases the transfer buffer to the I/O buffer allocator and frees the node; answers 0.
Nothing checks that they were allocated: a close after a failed open frees what the entry's words held.

**File information** (`0x8102ee80`): builds a 0x44-byte answer in zeroed stack memory and copies it to the caller's
buffer: the size at 0x0c, the position low word at 0x14, the component's second word (its key) at 0x18, an attribute
byte at 0x20 (1 for a file, 0x11 for a directory, from the mode bit `0x400`) and at most 31 bytes of the node's
name from 0x21, padded with zeros. Answers 0.

## What was run

`tests/record/fs_dvh.py` runs the stock routines under Unicorn in 148 scenarios and 169 calls: the init (1), the entry
routine with each operation, an unknown one and a position over 4 GiB (11), probe with each partition outcome and each
way the driver can fail (10), open in 27 forms (plain, slashed, bracketed, empty, too long, the eight-character
cases, directory mode, failed header read, failed allocations, followed by close), directory listing in 9 forms (one
call, one entry a call, past the end, empty and free slots, a full header, zero count, failed header read), read in 36
forms (sub-sector, mid-sector, across a boundary, whole sectors direct, unaligned destinations, to and past the end
of the file, the cache hit, every retry path and the block number wrapping), write in 20, status in 5, information in
4, and checksum, swap and valid on eight headers each (good, bad sum, zeros, ones, bad magic, and the same swapped
or with a swapped bad magic or sum, 24). The disk driver, the allocator, the I/O buffer routines, `printf` and the
name registration are stand-ins that log each call; the string and memory routines and the byte swaps run as they are
in the segment. Each call's result, its log, the file entry's words and the memory the call could change are dumped,
and the Rust replays each scenario on a model of the same stand-ins and compares all of them; all agree. Changing
the direct-read threshold, a swap count, the cache test and the write's end test each fails the replay. Verified by that
replay: every routine here. Not on the console: nothing calls the init walk yet, so the registration, and with it every
other routine, is unreached in the rebuilt firmware (the stock boot runs the init; not compared on QEMU).

## Not run, read only

- Running out of I/O buffers: the allocator panics there (`out of io buffers`), the stand-in does not model it.
- A driver that changes the filesystem block or the node during a call: the Rust reads the node and the entry words once
  where stock reads them again after each driver call.
- A partition number above 15, and a position that makes the block number wrap past 32 bits except the one case
  recorded (`read_block_number_wraps`).
- The probe passes the filesystem block to the driver as a stray third argument (stock leaves it in a register); the
  Rust passes the device node and the entry, which is all a driver takes.
- The write's `DEBUG` line prints a stack word stock never set in place of the block; the Rust prints 0.
