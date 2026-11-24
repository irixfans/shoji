# O2 PROM `firmware` segment (4.18): flash programming

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the routines at `0x81003450` to `0x81003520` and `0x810394d0` to `0x81039928` do, in our words: programming one
word into the boot flash, switching the flash's write enable, laying down a new segment and rewriting an existing one in
place. Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, addresses are run-time
addresses) and from running the stock routines under an emulator with the firmware around them replaced by logging
stand-ins. Grades: **established** = read in the instructions and reproduced by running the stock routine against the
inputs listed below, compared with the Rust; **inferred** = what a name, value or sequence means; **not run** = read, no
input reached it.

Rebuilt in `windo2/prom/firmware/src/flash_write.rs`; its host test replays `tests/flash_write_stock.txt`, recorded by
`tests/record/flash_write.py`. The module map calls the three entry points `unlisted_code_003450`, `strlen` (it is the
segment creator, and the name is a map artefact) and `flash_write_fn_0396f0`.

## Who calls what (established, by call sites)

Only the environment code uses them. Segment creation is called once, from the routine that applies the default
environment and creates the `env` segment when it is missing (`0x8100ad1c`); rewriting is called from the environment
saver (`0x8100ac38`) and from the `resetenv` command (`0x8100b074`). None runs in a boot that saves nothing, which is why
the stock boot to the menu never reaches them. They are reached through the flash area's descriptor, the same
structure the segment finder walks (`0x81054f58`): after start, end, step and size (`0xbfc00000`, `0xbfc80000`, `0x100`,
`0x80000`) it holds three code pointers: the word programmer (`0x81003450`), a finish step (`0x810034e0`, which does
nothing: a bare return) and the write-enable switch (`0x810034e8`). The segment routines never touch the flash or the
enable bit themselves; they call these entries. The Rust keeps that shape (`FlashArea` carries the three pointers), so a
test can put its own entries in.

## Writing one word (`0x81003450`; established)

`write_word(dst, word, state)`: `state` points at a running count of bytes written since the flash last settled. The
routine writes the word as four byte stores, most significant byte first, to `dst`, `dst+1`, `dst+2`, `dst+3`. After
each store it adds one to the count. When the count reaches exactly 256 it waits, then reads the byte just written back
and compares it with the byte it stored; a mismatch repeats the wait and the read, without limit; a match sets the
count to zero. The count is stored back once, at the end. The wait is a down-counter of 2048 steps. Nothing else is
checked: a count that starts above 256 never equals it again and just keeps counting, and the count wraps at 2^32 like
the add that makes it.

Why (inferred, from the part's data sheet, not from the firmware): the boot flash is an Atmel AT29C040A, which takes a
256-byte page loaded by consecutive writes and then programs it by itself; while it does, a read of the last byte comes
back with the top bit inverted, so software reads until the byte shows what it wrote. The firmware starts that read after
every 256th byte of a run, counted from whenever the count was last zero, not from an address boundary. A segment is laid
down from a 256-aligned address in one run with the count at zero, so its page ends coincide with the page boundaries;
the rewrite does the same.

## The write-enable switch (`0x810034e8`; established)

`set_write_enable(on)`: reads the 64-bit word at physical `0x1f310008` through its uncached alias `0xbf310008` (the
second word of the MACE ISA control block, miscellaneous control), sets bit 0 when the argument is not zero, clears bit 0
when it is, and writes the 64-bit word back. Other bits are kept. Bit 0 is the flash write enable (inferred from the
module map's role text and from the code only ever toggling this bit around flash writes). The 64-bit width matters: the
register is read and written as a doubleword.

## Creating a segment (`0x810394d0`; established)

`create_segment(area, address, name, version, pool, length)`: `name` and `version` are C strings, `pool` is where the body
bytes come from, `length` the body size in bytes. It returns 0 always.

1. Saves one word of the exception record (word 0x13 of the record at `0x81061838`) and restores it before returning.
   A `setjmp` is taken in between so that a fault inside could abandon the work; the stock code never stores the buffer's
   address in that word itself, so on a clean run the save and restore change nothing.
2. Checks that the name and the version are each shorter than 255 bytes. When either is not, it calls the assertion
   routine with the text `strlen(segName)< 255 && strlen(vsnData) < 255`, the file name `flashwrite.c` and line 45, and
   then carries on regardless if that routine returns (the emulator recording makes it return; the real routine ends in
   the panic path, not run).
3. Builds the header in a zeroed 544-byte buffer: the word `SHDR` at +8; the total length at +12, which is the body length
   rounded up to a multiple of 4, plus 0x44; the name length at +16 and the version length at +17, each one byte (so a
   length of 256 or more is truncated to its low byte); the name copied to +20 and then the version copied to +52. A name
   longer than 32 bytes therefore reaches the version's place and the version's bytes overwrite the name's there; only
   the first 64 bytes of the buffer ever reach the flash.
4. Turns the write enable on, starts the byte count at zero, and programs fifteen header words from the buffer, adding
   each to a sum; then programs the sixteenth header word as the negation of that sum, so the sixteen words add to zero.
5. Programs the body from `pool` one big-endian word at a time, up to (address + total length, rounded up to 4) minus 4,
   summing as it goes; the last word of the segment is the negation of the body sum, so the body words from +0x40 on, the
   balance word included, add to zero. A segment with no body has just that balance word, which is zero.
6. Calls the area's finish step, then turns the write enable off.

The body words are read from `pool` as bytes in big-endian order, so `pool` need not be aligned. The segment ends at
address + total length rounded up to 4, which for a body whose length is not a multiple of 4 includes the padding bytes
read from `pool` past the body, up to the rounded size.

## Rewriting a segment (`0x810396f0`; established)

`update_segment(area, segment, body)`: returns 0 when the segment was rewritten and 6 when it was not.

1. Saves and restores the same exception-record word, with a `setjmp` in between; the result starts at 6.
2. Asks the segment finder's header test whether `segment` is a valid header (256-aligned to the area's step, `SHDR` at
   +8, a length that is a multiple of 4, sixteen header words summing to zero). It does not check the body sum. When the
   header is not valid it prints `<fw> <rewriteFlashSegment> NO VALID FLASH SEGMENT` and a newline on the console and
   returns 6 without touching the flash or the enable bit.
3. Copies the sixteen header words out of the flash, turns the write enable on, starts the count at zero, and programs
   the same sixteen words back, balance word as it was. It does not call the finish step.
4. Programs the body from `body` the way creation does, up to segment + the stored length, rounded up to 4, minus 4,
   then the negated sum; turns the write enable off; returns 0.

The header is programmed again, not skipped, so a rewrite writes every word of the segment. The name, version and length
stay as they were; only the body and its balance word change. A rewrite cannot make a segment longer or shorter.

## Not reproduced and not run

- A fault inside either routine would land on the `setjmp` and leave through the restore, returning with the write enable
  possibly still on; the Rust takes the same `setjmp` but nothing here makes it fault.
- The wait-and-read-back loop after every 256th byte is exercised only with a flash that has already settled (the
  recording's flash is memory). The repeat on a mismatch is read, not run, in both stock and Rust.
- The assertion routine's real behaviour is not run; both sides log the call and continue.
- No end-to-end run: nothing here saves an environment variable on the model, resets, and reads the flash back. That
  dialogue is the check that the programming sequence is right for the model's flash and for the part, and is still to
  be done.

## What was run

Stock `0x81003450`, `0x810394d0` and `0x810396f0` under an emulator, on the flash as RAM, with the area's finish and
enable entries, the assertion routine and the console print replaced by stand-ins that log their arguments, and the stock
word programmer either in place or replaced by a stand-in that logs `(offset, word)`:

- the word programmer at count 0, 0xfc to 0xff (the 256th byte falls on the first, second, third or fourth byte), 0x100
  (never equals 256) and 0xffffffff (wraps to 3);
- creation and rewrite for the environment's own size (940 bytes), short and long names, bodies of 0, 1, 2, 3, 4, 5, 7,
  8 and 100 bytes, names of 254, 255 and 300 bytes, versions of 254 and 255 bytes; the flash bytes, the order of the enable,
  finish and enable calls, the assertion call and its three arguments are compared;
- the full sequence of programmed words, in order, for three creations and their rewrites;
- refused rewrites: erased flash, a misaligned segment, a damaged header word, a length that is not a multiple of 4 and a
  missing `SHDR`, the last two with the balance word fixed so only that field is wrong. Each returns 6, prints once, makes
  no enable call and leaves the flash unchanged.

The Rust test checks each of these against the recorded line, and changing the finish call, the page size, the name limit
or the failure code makes it fail.
