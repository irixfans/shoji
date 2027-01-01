# Indy (IP24) PROM 5.3 Rev B10: routines written by hand

What the jump buffer, address probe, serial console, cache, EEPROM, clock RAM, start-up tune, SCSI DMA, interactive-mode
entry and timing routines in [`recomp/hand/ip24`](../../../recomp/hand/ip24) implement. The reset
entry has [its own spec](spec-fw-recomp-reset-ip24.md). Addresses are the flash window at 0xbfc00000. Behaviour is
**established** by reading the PROM unless marked; ours run under Unicorn.

## setjmp and longjmp (0xbfc42030, 0xbfc42064)

The buffer is 11 words: `ra`, `sp`, `fp`, `s0` to `s7` (the O2's has two more). `setjmp` stores them and returns 0;
`longjmp(buffer, value)` loads them and returns from that `setjmp` with `value`, or 1 when it is 0. Observed by running
the PROM's two routines under Unicorn: 11 word stores, then 11 word loads, at offsets 0 to 40. Callers keep the buffer
in their own frames, next to saved registers.

## Address probe (0xbfc30fc0)

Takes an address and a width of 1, 2 or 4, and returns 1 when loading it raised a bus error, else 0. In order: stores 0
to the memory controller's CPU error status (0xbfa000ec big-endian, 0xbfa000e8 little-endian); keeps the fault buffer
word at 0xa8740e94 (plus 0x200 times the CPU number, 0 on an Indy) and Status; sets Status to 0x4001; saves the RAM
vectors (0xbfc0eac0) and installs its own (0xbfc0edf8); takes a `setjmp` into a buffer on its stack. The first time it
arms that buffer, loads from the address into register 0 (another width prints the string at 0x9fc513b0 instead) and
waits 10 microseconds (0xbfc10ab8) for the error. Both ways it then restores the vectors (0xbfc0ec54), Status and the
fault buffer word.

A translation loses the load, its result being unused.

## Exceptions (0xbfc39680)

With Status.BEV clear, SGI's handler clears the CPU and GIO error status (0xbfa000ec and 0xbfa000fc big-endian,
0xbfa000e8 and 0xbfa000f8 little-endian) and, when the fault buffer word is not 0, clears that word and does
`longjmp(buffer, 1)`. Ours does the same, except that a breakpoint (our missing-routine traps) or a cache error is
reported whatever is armed, and that it clears the error status only when it returns. The boot vectors have their own
handler in SGI's PROM, which looks at no buffer.

## Serial console set-up (0xbfc039e0)

Takes nothing, returns nothing; SGI's needs no stack. It programs channel B of the Z8530 (command register 0xbfbd9833 big-endian,
0xbfbd9830 little-endian) with these register and value pairs, each write of a register number or a value after a spin of
100 loop passes (the part's recovery time):

| Register | Value | Z8530 manual |
|---|---|---|
| 9 | 0xc0 | hardware reset |
| 4 | 0x44 | x16 clock, one stop bit, no parity |
| 3 | 0xc0 | 8-bit receive, receiver off |
| 5 | 0xe2 | 8-bit transmit, DTR and RTS, transmitter off |
| 11 | 0x50 | both clocks from the baud rate generator |
| 12, 13 | 10, 0 | time constant: 9600 baud from 3.6864 MHz |
| 14 | 0x01 | generator on |
| 3 | 0xc1 | receiver on |
| 5 | 0xea | transmitter on |

## Cache sizes (0xbfc0e2c4)

With interrupts off (Status.IE cleared, the old Status restored before returning) it records, in words of uncached RAM:

| Address | Value |
|---|---|
| 0xa87c7ad8, 0xa87c7ae0 | primary instruction and data cache sizes: 4 KB shifted left by Config bits 11:9 and 8:6 |
| 0xa87c7adc, 0xa87c7ae4 | their line sizes, 16 |
| 0xa87c7afc, 0xa87c7b00 | line sizes less one, 15 |
| 0xa87c7ae8 | secondary cache size, from the probe below |
| 0xa87c7aec, 0xa87c7af8 | secondary line size 128, and 127 |
| 0xa8747500 | the secondary line size less one again |

Without a secondary cache (the probe returns 0): 0xa87c7aec is 16, 0xa87c7af8 and 0xa8747500 are 15, and 0xa87c7b08 is 0.
Then, when PRId names implementation 0x20, 0x21 or 0x23 (R4600, R4700, R5000), word 0x11 of the CPU board's EEPROM, times
0x1000, goes to 0xa87c7af4, and when it is not 0 the secondary line size is 32 (31 in both other words). Those parts also
get half the data cache size at 0xa87c7b08 and 32-byte primary lines (0xa87c7adc and 0xa87c7ae4 32, 0xa87c7afc and
0xa87c7b00 31).

SGI runs from the uncached alias from the line sizes on, since the probe writes cache tags, and returns to the segment
it was called in. Ours runs its whole body there.

## Secondary cache probe (0xbfc0e4d0)

Returns the size in bytes; runs uncached. Config bit 17 set means there is none: 0.

1. Loads a word through the cached window at 0x80000000 plus 0x08000000 plus each of 128 KB, 256 KB, ... 4 MB, which
   leaves a valid tag at each of those indexes.
2. With TagLo and TagHi 0, stores the tag at index 0x88000000 in the primary instruction, primary data and secondary caches.
3. Reads the secondary tags back (index load tag) from 128 KB up, doubling. The first that reads 0 is index 0 again: that
   offset is the size. At 4 MB it stops and returns 4 MB.

SGI's loads go to register 0, so a translation loses them and the probe then finds no size.

## CPU board EEPROM read (0xbfc0a904)

A 93CS56 (256 words of 16 bits) on the memory controller's register at 0xbfa00034 big-endian, 0xbfa00030 little-endian:
bit 1 chip select, bit 2 clock, bit 3 data to the part, bit 4 data from it (chips `platforms/ip22/reset-byte-order.md`).
The read command is a 1, the opcode 10 and eight address bits, most significant first, each taken on a rising clock edge;
the part then gives the 16 data bits, one per rising edge.
The 0 the part puts out before them is on the line at the last address edge. The routine returns the word and leaves the part deselected.

## Secondary cache write-back of a range (0xbfc0e590)

Takes a cached address and a length. For each 128-byte line from the address rounded down, at least one: loads a word
of the line; loads one from the line 4 MB away (the address with bit 22 flipped, ORed with 0x88000000 when that is below
0x88000000), which shares the secondary index and so writes a dirty line back; then Hit Invalidate (secondary) on that
second line. Both loads go to register 0, so a translation loses them.

## Start-up tune (0xbfc030b4)

Takes the tune's number, returns nothing. SGI's decoder is part of the PROM that it copies to RAM and calls there, for
speed; ours is a Rust function called through the cached alias. In order:

1. Sets the audio buffers' allocation cursor (word 0xa8740008) to 0xa8800010 and allocates 2000000 bytes for the samples,
   then 0x960 for the DMA descriptors, whose address it stores at 0xa8740004 (allocator 0xbfc0355c: returns the cursor and
   adds the size).
2. Returns if bit 15 of the HAL2 revision register (0xbfbd8020) is set: no audio.
3. Reads the volume (the string at NVRAM offset 0xe8, 3 bytes: 0xbfc028c4, parsed by 0xbfc42710) and returns if it is 0.
4. Picks the tune. Data is in the PROM, and the word after it is its length in bytes:

   | Number | Data | Length word |
   |---|---|---|
   | 0 | 0x9fc55ac0 | 0x9fc60ebc |
   | 1 | 0x9fc60ec0 | 0x9fc6a030 |
   | 2 | 0x9fc6a034 | 0x9fc6db30 |

   Tune 2 first waits for the audio DMA (0xbfc03578 with 1, 2, 3000). No caller passes another number; SGI's then reads
   an unset pointer, ours returns.
5. Sets up the HAL2 (0xbfc02d60) and writes the volume to 0xbfbd8804, then 0xbfbd8800.
6. Decodes the data into the sample buffer, one 32-bit word a sample.
7. Builds descriptors over the samples' 8 bytes per data byte (0xbfc02ff4: descriptors, samples, bytes), turns the output on
   (0xbfc02e80) and starts DMA channels 1 and 2 on the descriptors (0xbfc02f0c: descriptors, 0, channel).
8. Tunes 1 and 2 wait for the DMA again.

The data is IMA ADPCM, high nibble first, with the IMA step and index tables, starting from predictor 0 and index 0. For
each nibble the index moves by the index table (held to 0..88), and the predictor moves by
`(magnitude * step) / 4 + step / 8`, with the step from before the index moved, down when bit 3 is set, held to 16 bits.
The sample is the predictor times 256. SGI's starts from the predictor (halfword) and index (byte) it left at 0xa8740000,
which nothing sets before the first tune; ours keeps no state.

## kseg0 uncached (0xbfc047d8)

Takes nothing, returns nothing. Sets Config's K0 field (bits 2:0) to 2, uncached, and keeps the other bits.

SGI's routine has no return: after the write come eight no-ops, which include the empty routine at 0xbfc04800, and the
return is that of the empty routine at 0xbfc04810. All its callers enter at 0xbfc047d8. The one `jal 0xbfc04800` pattern
in the image (at 0xbfc70eac) is in data.

## Clock RAM read (0xbfc110b0)

Takes an offset, a count and a buffer. The DS1386's registers are one byte in each word from 0xbfbe0000; this reads from
word 0x40 (0xbfbe0100), the start of what SGI uses as non-volatile variables. It stores the low byte of each of `count`
words from 0xbfbe0100 + 4 * offset, then reads the same words again and discards them, then stores a 0 byte after the
last one copied. A count of 0 or less stores only the 0.
It returns the address the second round ended at, 0xbfbe0000 + 4 * (offset + count): SGI's code adds that round's 0x100
in the load. With no count it returns 0xbfbe0100 + 4 * offset. What the second round of reads is for is **not established**.

## SCSI DMA chain (0xbfc30088, 0xbfc2feac)

A channel's state is six words or more: +4 the channel number, +8 the descriptor a flushed transfer goes on from, +0xc the
table's size in descriptors, +0x10 its physical address, +0x14 the address the CPU writes it through. A descriptor is 16
bytes, three words the HPC3 reads: buffer, then the end-of-chain flag (bit 31) with the byte count (bits 13:0), then the
next descriptor's physical address. SGI stores the flag as a byte and the count as a halfword, which name those bits only
for a big-endian CPU; ours store whole words and keep the other bits.

Map (channel, buffer, length): a buffer off a word boundary maps nothing and returns 0. Else one descriptor runs to the
first page boundary if the buffer starts off one, then one to a page, for as many as the table's size allows, then one
with the end flag and no count. It returns the bytes mapped, and writes the chain back from the data cache (0xbfc0e14c)
when the word at 0xa87c7af0 is not 0.

Flush (channel, into memory, left): the channel's control register is the first word of its entry in the table at
0x9fc7b418, 0x2c bytes an entry. With `into memory` or `left` 0 it writes 0 there. Else it sets flush and the
active-bit mask (0x28) and reads up to 512 times for the active bit (0x10) to clear, panicking if it does not. With
`left` not 0 it then finds where the transfer stopped from the current descriptor on (a first descriptor no longer than
`left` is passed over, then one for each further 4 KiB), takes `left`'s low 12 bits off that count and adds them to its
buffer address, and records that descriptor as the one to go on from.

## Entering interactive mode (0xbfc00624)

The ARCS EnterInteractiveMode vector (entry 0x9fc00624), and what `startup` calls when it does not autoboot. It takes
nothing and does not return.

It looks at its return address. When that is inside the PROM (physical 0x1fc00000 up to the end of the PROM's code),
the word 0xa87c7ad0 is 0xfeeddead (PROM RAM is set up) and the word 0xa8740dc8 is 0, it sets the stack pointer to
0xa87ffff0, stores that at 0xa8740e40 and calls the monitor (`main`, 0xbfc02a50). When the word 0xa8740dc8 is not 0 it
closes the open devices first (0xbfc3bc1c) and does not call the monitor yet. Both, and every caller outside the PROM
(a loaded program), then start over: Status 0x30400000, two device resets (0xbfc00b58, 0xbfc00bd0), clear PROM RAM
(below, which moves the stack), a GIO reset pulse (0xbfc041d4), the memory list (0xbfc02470 with 0), the power switch
(0xbfc0db98) and the monitor. If the monitor returns: Status 0x30400000, Cause 0, stack 0xa87ffff0 less 0x1000, the
cache sizes (0xbfc0e2c4), a data cache write-back (0xbfc0e278), the interactive set-up (0xbfc0276c) and a loop.

The same body, from the Status write, is entered with other values in s0 by the Halt (0xbfc005ec, 1), Restart (3) and
Reboot (4) vectors; Halt shows its dialog (0xbfc025d4) where the others call the monitor, then goes on the same way.
Ours covers EnterInteractiveMode and Halt.

In our image "inside the PROM" is the flash window or the RAM the translated routines are unpacked into (physical
0x08680000 to 0x08720000). Ours runs the clearing on a stack of its own, outside PROM RAM.

## Clearing PROM RAM (0xbfc00828, on into 0xbfc009d4)

With a secondary cache (Config bit 17 clear) it does Index Writeback Invalidate (secondary, CACHE op 3) on each 64
bytes of 4 MB at 0x88000000. Without one it does the same for the primary data cache (op 1) and then the primary
instruction cache (op 0), every 16 bytes up to each cache's size (4 KB shifted left by Config bits 8:6 and 11:9). It
then stores zero from 0x88740000 to 0x887ffffc, does the same cache operations again, and runs on into 0xbfc009d4.

0xbfc009d4 stores 0xfeeddead at 0xa87c7ad0 and the CPU's HI register (the bad memory banks the reset path found) at
0xa87c7ad4, sets the stack pointer to physical 0x087ffff0 in the segment of its return address, stores it at
0xa8740e40, sizes memory on a stack 0x1018 bytes lower (0xbfc01a5c) and stores the size at 0xa8740dbc. It returns with
the stack pointer 0x1000 under the top. Ours does not move the stack (its caller does) and stores 0 for HI: our memory
bring-up stops on bad memory. SGI's two routines use no stack; ours need one outside PROM RAM.

The default of the PROM's vector slots, `notimplemented` (0xbfc007c4), stays translated. It prints its message and calls
0xbfc00624, which does not return. SGI's first jumps to the address in the frame pointer when that is not zero; the
translation drops the jump.

The code after that call is an entry of its own, 0xbfc007ec: it clears PROM RAM (0xbfc00828), sets the software up
(0xbfc02470) and runs the menu (0xbfc02a50). SGI enters it from 0xbfc0078c when the marker is gone, and the monitor's
`init` command names it. We have no routine for it. The pinned facts have no pointer for the command's entry either, so
`init` in a translated image jumps to SGI's address, where our image has other code, and stops in an exception.

## Counter timing (0xbfc31490)

Returns how far counter 2 of the 8254 counted down from 10000 during a 512 pass loop, run twice, the second reading
used; a reading above 10000 starts over. The 8254 is at 0xbfbd9030 big-endian (0xbfbd98b0 when the IOC's system ID
at 0xbfbd9858 has bit 5 set), control at +0xf and counter 2 at +0xb in bytes. It writes 0xb4 to control, 0x10 and
0x27 to the counter, waits, writes 0x80 to latch and reads low then high; after the second pass it writes 0xb8. A read
of CPUCTRL0 (0xbfa00004) follows each write. When the system ID has bit 5 set and bits 4:1 are below 4, it measures
nothing and returns 0x12c if its return address is uncached (bits 31 and 29 set), else 0x14.

`delay_us` (0xbfc10ab8) turns the count into the time one pass takes and takes that off the delay once a pass of its own
loop, so a pass of the two loops has to cost the same. SGI's are both a branch and its delay slot. Ours are both a
subtraction and a branch with an empty delay slot, as the compiler writes them. They also have to run from the same
memory: SGI's calls stay in their caller's segment, and a little-endian image, whose translated code is in cached RAM,
has this routine there too.

## Caller's address (0xbfc3e230)

Returns its return address. `delay_us` (0xbfc10ab8) reads the segment from it to pick the cached or uncached loop count.

