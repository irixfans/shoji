# O2 PROM `firmware` segment (4.18): audio start-up, volume and the chime (module audio-chime)

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, run-time addresses), from the stock
request trace of QEMU's `o2` (R10000 offering, console=d, AutoLoad=No) up to the first `Option? `, and from running the
stock routines under an instruction-level emulator (Unicorn, a MIPS64 release 1 core with an FPU) against a scripted audio
block. Grades: **established** = read in the instructions and reproduced by running the stock routine against the rebuild;
**observed** = seen in the stock trace; **inferred** = what a register, value or name means; **not run** = read in the
instructions, never executed by the stock boot to the prompt. 4.8's `firmware` segment was not checked.

QEMU's `o2` has no audio block, so the stock boot only ever reads the presence word and stops. Everything past that point is
established by the emulator runs, not by a boot on a model that has the block; the hardware meaning of each register is
inferred from how the routines use it.

Rebuilt in `windo2/prom/firmware/src/{audio_chime,audio_chime_regs}.rs`. The tests are `audio_chime_tests.rs` over
`tests/audio_chime_stock.txt`, recorded by `tests/record/audio_chime.py`. The tunes' voice records are not in the repository:
`assets.d/audio.txt` names the byte range that `build.rs` copies out of the user's unpacked stock segment, and the tune cases
of the tests skip without it.

## What is in the module (established)

| Stock range | Role | Run in the stock boot |
|---|---|---|
| `0x81000910` | presence test: bit 1 of the doubleword at `0xbf300000` | yes, twice |
| `0x81000934` | configuration-tree installer for the audio node | yes |
| `0x8100098c` | empty routine the `play` command calls after a tune | no |
| `0x81000994` | the start-up tune player (volume, codec power-up, buffer, ring feed) | yes, returns after the presence test |
| `0x81000d6c` | hands out bytes of the player's RAM | no |
| `0x81000d90` | builds a tune from its voice records | no |
| `0x81000e08` | fills a delay line with noise, removes its mean and scales it | no |
| `0x81001368` | one voice: noise fill, then the filter loop into the output buffer | no |
| `0x81001590` | codec reset and power-up | no |
| `0x810017f4`, `0x81001878` | codec register read and write | no |
| `0x81039268` | swap each pair of bytes in a buffer | no |
| `0x81039930` | the `play` command | no |

The module map's name for `0x81039268` (`play_tune_sequence`) and its description are wrong: it plays nothing. It swaps the two
bytes of every pair in a buffer and, every so many 16-byte blocks, calls an empty hook (the print lock's release routine). The
module map lists the SCSI tape module as dependent on this module, so the swap is probably there for the disk and tape drivers; call
sites were not rechecked. The rebuild keeps the map's name for the entry point and calls the body `swap_pairs`.
The player at `0x81000994` is inlined into the start-up code in the rebuild (`av_volume_init`).

## The presence test and the tree node (established, observed)

`audio_present` reads the doubleword at `0xbf300000` and tests bit 1. QEMU's `o2` returns 1, so the block is absent. The stock
trace has two such reads: the installer's, at record 1830647, and the player's, at record 2982897, after the player's
prologue has saved its registers (records 2982887 to 2982896). Both go through the shared 64-bit read helper.

`install_audio` (an installer-table entry, run between the serial and keyboard installers) returns at once when the block
is absent. Otherwise it adds one child under the root whose template words are: class 5 (controller), type
`0x19` (audio), flags `0x60` (input and output), version 1 and revision 10, two words left zero, affinity 1, identifier
length 3 and the identifier `A3`; it then stores 1 into the new node's key word. When the add fails the stock code reports the failed allocation
and goes on storing through a null pointer; the rebuild stops there (declared difference, never reached by a boot).
Not run: no boot has the block.

## When it plays (established)

`main` dispatches on the start reason; for a reason of 0 or 1 it calls the player with tune 0 before the autoboot check. The
`play N` command (`0x81039930`) wants exactly two arguments, otherwise returns -1 (`0xffffffff`) at once. It converts its
argument as a decimal or `0x` number, plays that tune, calls the empty routine and returns 0. A tune number above 10 plays
nothing, but the codec has been powered up and the volume set by then (cases `play-12` and `tune 11` in the fixture).

## The player (established by the emulator runs)

1. Return if the presence bit is clear.
2. Read the `volume` variable as a number (`strtoul`, so `0x20` works and `-5` becomes a huge unsigned number). Zero returns here. (With the variable unset,
   stock hands a null pointer to the number parser; no recorded case covers that and the boot always has the variable.)
3. Take the volume as a signed word, cap it at 255 (a negative one stays), and set `level = 17 - volume / 17` (division toward
   zero, so 255 gives 2, 80 gives 13 and -5 gives 17). The two attenuation registers get `level << 8 | level`.
4. Power the codec up (next section); a failure returns.
5. Reset the allocation pointer to `0xa1400400`, the uncached alias of the first free RAM above the firmware's own memory.
6. A tune number past the table returns. (The check is after step 5, so a bad number leaves the pointer set.)
7. First time only: take one tile from the DMA tile pool and write its physical address (low 29 bits) to `0xbf310000`; the pool
   routine is called once and the tile is kept in a static for later plays.
8. Allocate `((size * 4) + 0x3f) & ~0x3f` bytes for the sound, clear them, build the tune into them, flush the caches.
9. Feed the ring (below).

The player copies into the second 4 KiB of the tile (its address ORed with `0x1000`) while the register above holds the tile's
own address. Why the two differ is not known. Control register `0xbf300040` takes `0x400`
(reset), the player waits 1000 us, then `0x200` (run); the write position register `0xbf300050` is set to 0. The loop then keeps
the ring topped up: it reads the status doubleword at `0xbf300000`, shifts it right by four and keeps bits 5 to 11 of the result (mask
`0xfe0`) as the play position, computes how far the write position is ahead of it (adding 4096 when negative), and copies
`min(0xff0 - ahead, bytes left)` bytes from the sound to the ring at the write position, splitting the copy at the end of the ring.
It then writes the new position to `0xbf300050` and waits 1000 us. The loop ends when every byte has been copied; it does not
wait for the ring to drain, so the chime finishes after the function returns.

## Codec power-up (established)

The codec is reached through two registers: a command word at `0xbf300008` (register number at bit 17, data in the low 16 bits,
bit 16 set to ask for a read; written as a doubleword whose high half is the sign of the low) and the answer at `0xbf300018`
(low 16 bits). Every access keeps a 32-entry halfword shadow of the registers: a write stores the value in it first, a read
stores the answer. Both are followed by a bus sync. After a write the routine waits twice a "unit", after a read four times;
the unit is 42 us until the codec leaves initialisation and 32 us after.

Sequence, with the data written in hex:

1. Write 1 to `0xbf300000`, wait 1 us, write 0: a reset pulse.
2. Read register 0. While bit 15 (initialising) is set, wait 500 us and read again, then 300 us and read again; if it is still
   set, return -1.
3. Register `0x1a` := shadow | `0x595`; wait 294 us; unit becomes 32.
4. Register `0x1c` := shadow & ~`0x8000`; wait 480000 us.
5. Read register 0. If bit 14 (power-up in progress) is set: wait 100000 us and read once more; still set, print
   `audio failed power-up to standby` and return -1.
6. Register `0x19` := shadow | `0x4000`; register `0x1b` := shadow | `0x3d3`.
7. When the `audiopass` variable exists and is nonzero, register 4 := `0x808`.
8. Register `0x1c` := shadow | `0x3800`; register `0x0f` := `0xd0a`; register `0x11` := `0x84d0`.
9. Registers 9 and `0x0a` := the attenuation word; register 8 := shadow & `0xff9f`. Return 0.

The shadow's start values (all 32 halfwords) are in `audio_chime_regs.rs`; they decide the read-modify-write results of steps 3, 4,
6, 8 and 9, and are recorded by running the stock routine, not read from a manual. What registers 4, 8, 9, 0xa, 0xf, 0x11 and
0x19 to 0x1c do in the codec is inferred only.

## Tunes and the synthesiser (established; the data is the user's)

The table has eleven tunes, `play 0` to `play 10`. Tunes 0, 8, 9 and 10 have the same shape (seven voices, delay lines of up
to `0xa8` words, the same size term) with records of their own, and tunes 1 and 5 likewise. Each tune
is a list of 32-byte voice records in the stock data section (`0x81054394` to `0x81054b94`, 64 records), plus four numbers kept in
the player's code: the offset of its first record, a size term (the buffer is four times it, rounded up to 64), the number of voices,
and the longest delay line among them, which is the size of the one work area allocated for the tune. A record holds, as big-endian
words: delay line length in words, number of output samples, output offset in words, peak amplitude (a single-precision float),
and four filter terms (single-precision floats, called a, b, c, d here). The tune table's constants are in `audio_chime_regs.rs`;
the records themselves come from the image at build time.

A voice runs in two stages over the shared work area, which sits just after the sound buffer's allocation (so a voice whose output
reaches far enough overwrites the line, as stock's does; the rebuild uses raw word accesses for it).

**Noise.** The generator is `v = (((v * 0x41c64e6d + 0x3039) >> 1 (arithmetic)) - 1)`, in 32 bits, each result being the next
input; the sample is `v * 2^-31 - 0.5`, doubled. After `length` samples the routine takes the mean of the line out, finds the
largest absolute value and scales the line so that value is the voice's amplitude. A line length of zero or less does nothing.
The generator's state is one word of the routine's stack frame that the routine does not initialise. It is written back only for
the first `length mod 4` values of each call (an artefact of how the compiled loop is unrolled by four); the rebuild keeps that
behaviour, and carries the word between voices and between plays in a static.

**Filter.** For each of `samples` steps, with `x` the line's current word and `u`, `w` the previous outputs: `u = a * (c * x + b *
x_prev)`, the output frame (two words, left and right) gets `trunc(x) << 8` added to both, then `w = d * u + u_prev - d * w_prev` is
stored back into the line, the line pointer moves on a word and wraps from the last word to the first. When the sample count is
odd the first step has no previous terms (they are added as plain zeros). `trunc` is the FPU's truncate-to-word: toward zero,
and `0x7fffffff` for NaN or anything out of range, positive or negative (checked on the model FPU the comparison runs on, which
matters for the voices with huge amplitude in the fixture).

## The noise seed (observed at the player's entry; inferred at the first voice)

Stock never writes the generator word before reading it, so the chime's first voice starts from whatever an earlier call left in
that stack slot. The slot is `0x13c` bytes below the player's entry stack pointer (the player's frame `0x88`, then frames of `0x30`,
`0x80` and `0x18`, word at offset `0x14` of the last one; fixture cases with a seeded slot differ from the unseeded ones, so the
location is checked).

In the stock text-console boot to the prompt the player's prologue saves the return address at `0xa13fbeac`, so the entry stack
pointer is `0xa13fbf00` and the slot is at physical `0x13fbdc4`. Its last store before the player runs is the word `0x810443f0`
(record 2981302, by the routine at `0x81044878`, a code address left by an earlier call). The slot lies `0xb4` bytes below the player's frame. Of the routines the player calls before the
first voice, the codec power-up and the strings code run for real in the emulator and leave the slot alone (the seeded cases match
the rebuild, which does not touch it); the variable lookup (frames `0x20` and `0x28`), the cache flush (`0x18`, then a routine
reached through a stored address that was not followed), the tile allocator, the clear and the register accessors were read and
need at most `0x48` bytes, or are leaf routines, so none should reach it. That is a static read: it was not run, because no model
has the audio block.
The rebuild starts from `0x810443f0` (`NOISE_SEED_FIRST`) and the fixture records a case (`tune-0-boot-seed`) that the Rust
reproduces. A different boot (console=g, other devices present) or a later `play` finds some other stale word; the rebuild carries
its own state across plays instead, which is a declared approximation of that unknowable value. The audio output is therefore
exact for a chime in the text-console boot and reproducible, not exactly SGI's in other contexts. Grade it observed once a model
with audio can be run against stock.

## Checks (established)

`audio_chime_tests.rs` replays 31 cases of the recorder (presence, power-up with the busy and slow-to-power variants, the
`audiopass` variable, the volume parser's corner values, each tune, the `play` command's argument handling, and the seeded
cases): the same event stream (reads and writes of the block, syncs, delays, flushes, variable lookups, messages, tile, copies) by
hash and count, the same sound RAM and ring tile afterwards, the same allocation pointer. Eight voices of our own reach what the
tunes do not (odd sample count, a line of one word, output that overruns its line, overflow, NaN); the swap and the FPU truncation
have direct tests. The tune cases need the user's stock segment.

On QEMU's `o2`, with the skip windows cut as if this module (and the PCI and 32-bit loader modules) were rebuilt, the whole-run
comparison against the stock trace matches the installer's presence read (stock record 1830647) request for request, and the
console bytes are identical. The comparison then diverges in the PCI scan, one request later than the same build without this
module (343454 against 343453), so the divergence is not this module's. The player's read comes after that point, so it is not
compared in order; the rebuilt boot makes exactly one such read there (stock makes one, record 2982897).

For the divergence list this means: with the module counted as rebuilt, `tools/skipwin.py` stops skipping records 1830642 to
1830645 (the installer's prologue) and 2982887 to 2982896 (the player's prologue), and the by-hand line for record 1830647
must go too, because that read is now made by rebuilt code and a skip hides stock's half of the match (a diff run with the
line kept stops at that read). Until the module map counts this module as rebuilt the committed lists keep the old windows.

## Not run / open

- No boot has run the codec or ring code; the register meanings, the ring's size and the position field are inferred from use.
- `swap_pairs` and `play_command` have no caller in the rebuilt image yet, so they are not linked.
- The stock code's use of two words that are never written to scale the swap's pause is kept (`SWAP_SCALE_ON`, `SWAP_SCALE`, both zero).
- Whether the real block lets the player's 1000 us waits and its position field run as the loop assumes is unchecked.
