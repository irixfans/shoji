# O2 PROM from the decompile-to-Rust pipeline

## 2027-01-01: the fixed translator, six linked units still fail the check

sgi-retools 7904d11fb5b8, chips 85a1c075d6d6, with the bench's recorded calls. Of 1,430 units 1,405 pass, 15 differ and
10 are unchecked, against 1,377, 30 and 21 of 1,428 before. Nine of the 25 that do not pass are written by hand. Of the
firmware's translated units, 0x81007220, 0x8100bb3c, 0x81010fb8, 0x810147e8, 0x81016a90 and 0x8103a76c do not pass and
are linked. 0x8103a76c (`panic`) passed before. Its translation is the same; the check now sees that the third panic
does not store its count before it spins.

Both images are diagnostic: the 25 units that do not pass are taken as passing. No routine is missing or traps. The
check runs the units big-endian in both builds, so the little-endian routines are not yet checked at these commits.

The first link failed. The unit for 0x81000820 calls the flash's first instruction by the name of SGI's first stage,
which brought that stage in without its data, and the three hand-written cache set-ups lacked the argument their caller
now passes. The first is now written by hand and the others take it.

The images of an earlier commit, sgi-retools 7d9ba8809da8, passed 1,389 units and failed both boot checks: each took a
bad read in `dk_dispatch`, because `Open` no longer passed the second argument, set before a switch. Behind that the
little-endian image hung in the startup tune. Our crate builder had stopped moving partial reads for a little-endian
CPU, so every audio codec register was written as 0. The check saw neither fault.

The images of 7904d11fb5b8 pass both: `o2-translated-desktop` (little-endian, sha256 03f84a948b15) and
`o2-translated-irix` (big-endian, 94f4c3b2b65d), one run each on 2027-01-01.

## 2027-01-01: why 34 linked units fail the check

Same commits as the entry below. Each failing unit that the image links was traced to a cause, by changing the unit or
the check where that settles it.

| Cause | Routines |
|---|---|
| The check (20): made-up results or arguments no caller passes, its instruction limit, endings it does not know, one misplaced recorded value | 0x810000e0, 0x810053d4, 0x8100bb3c, 0x8100c3a0, 0x8100dfc4, 0x8100f324, 0x81014588, 0x81016a90, 0x81017dd0, 0x8101ed84, 0x8101ef3c, 0x810222d8, 0x8103e0d4, 0x8104101c, 0x81041028, 0x81045028, 0x81045644, 0x81046b4c, 0x81046f90, 0x81048400 |
| The translator (8): extra call arguments, text that is written or indexed in place, a dropped device read, a lost return value or return address, a division that panics | 0x81007220, 0x8100aec8, 0x810090a4, 0x810312ac, 0x81041830, 0x8104103c, 0x8104512c, 0x810481a0 |
| The facts (4): a byte pointer typed as a byte, a split string, a missing parameter, a return value that is not one | 0x81010fb8, 0x810147e8, 0x81023c04, 0x810299b0 |
| Written by hand now (2) | 0x81006830, 0x810482b0 |

0x81010fb8 passes alone but its caller cuts the pointer to a byte, so the image stores to a wrong address.

The entry below says both byte orders give the same result, but both builds check the units big-endian. Checked
little-endian for the first time, before the link step's byte-order changes, 190 of 1,428 do not pass and 139 of those pass
big-endian. That does not say how the linked little-endian code behaves.

With the two routines by hand, diagnostic images: `o2-translated-desktop` (little-endian) and `o2-translated-irix`
(big-endian) passed once each (QEMU 11.1.90-24).

## 2026-12-31: 51 units still fail the check, and both byte orders boot

sgi-retools a83f0c6, chips 08e071f2be4d, `get_ra` and `read_sp` by hand: no trap stubs; of 1,428 units 1,377 pass, 30 differ, 21 are unchecked, the same in both byte orders. `o2-translated-desktop` and `o2-translated-irix` passed (QEMU 11.1.90-24).

## 2026-12-31: every routine in the O2 image exists, 49 still fail the check

sgi-retools 1e96b3c, chips 53286ffc, init_caches by hand: no trap stubs; of 1,432 units 1,368 pass, 39 differ, 25 are unchecked; `o2-translated-desktop` passed (QEMU 11.1.90-24), IRIX was not booted.

## 2026-12-31: a stored check for IRIX on the big-endian image

`o2-translated-irix` passed once, QEMU `sgi-origami-11.1.90-24`. The image is `build-image ip32 --big-endian --diagnostic`,
sha256 `d6f960068aec59188f41125f0dc08288dd9355698e4c4eb7de424b7491182262`, the bytes of the build below. It is not a
verified PROM: of 1,429 units 41 differ and 107 are unchecked, all 148 taken as passing, and `halt_baddata` traps. The
check sets `console=d` and `AutoLoad=No` in a copy, types IRIX's boot variables at the command monitor and boots sash
from the bench's IRIX 6.5.30 disk to `o2-6530 console login:`, with no panic line.
[Serial log](recomp-o2/be-irix-20261231.boot.txt). Nobody logged in.

## 2026-12-30: with the device structures through the bus accessors, the little-endian PROM draws its menu

Units from sgi-retools 9f50f24 (chips 0379ecc13837), built by `tools/recomp/run-image.sh` with `recomp/project.toml`'s
`[device_memory]` table; facts of the same chips commit for the link; QEMU sgi-origami 11.1.90-24; `--trap-missing`,
all 1428 routines linked in both orders with one trap.

**Two link fixes** were needed: each unit defines its own structures, so calls passing them link by symbol, and the tile
list is now a data symbol in RAM below the PROM.

**One fact is wrong.** 0x810493d0 is typed `unsigned char`, but holds the two-character string at the head of four
bytes, so the little-endian link fails on 0x810493d1 to 0x810493d3. These boots used a scratch copy of the facts with
`char[4]` there. The fix is the fact.

**Big-endian**, the serial monitor dialogue and menu option 1: the serial log is byte for byte SGI's 4.18 to
`o2-6530 console login:`.

**Little-endian**, `console=g` `AutoLoad=Yes`, the installed NT disk, 600 s: the screen shows the System Maintenance
Menu ([shot](recomp-o2/le-menu-20261230.png)), so GBE reads the tile list. NT is not booted:

- Every SCSI command times out, `(0, 1)` to `(1, 15)`. `Ph_OptimaEnque` (0x8101d700) stores the SCB's address through
  a pointer loaded from the adapter state, and that store is plain: RAM holds the array at 0x8107400c in the CPU's
  order, which the aic7880 reads as another address.
- The flash segment checksum (0x81025594, 0x81025614) sums words through `uint *` copies of the header pointer, which
  are plain too. RAM holds no `AutoLoad=`, and an image packed with `console=d` comes up as `console=g`, so the
  environment is still not read. That the checksum is the cause is read from the units, not traced.

The completion queue scan (0x810245d0) also reads bytes plainly; only the value is used, so the order does not matter.
Both gaps are the pipeline's, and no unit was edited.

## 2026-12-30: the black screen is the tile list

Units r33, facts of chips 7c8dd8e4, QEMU sgi-origami 11.1.90-24, the installed NT disk, `console=g` `AutoLoad=Yes`.

**The black screen** is the GBE tile list and nothing else. 0x8100cb38 stores 24 halfword entries, tiles 0x00d7 to
0x00ee, at 0xa0d60000 in the CPU's order; GBE reads them big-endian. With the little-endian PROM waiting and the screen
black ([shot](recomp-o2/le-black-20261230.png)), the bytes of each halfword of the list were swapped over QEMU's gdb
stub. The whole screen then appeared, with no other change ([shot](recomp-o2/le-tile-list-swapped-20261230.png)). The
swap was for this test only.

**What it waits for** is a key. The screen reads `Unable to boot; press any key to continue:`, and the PC is in the
keyboard poll (0x8101ef3c).

Two differences from SGI remain. The big-endian image of the same units draws a screen
([shot](recomp-o2/be-autoboot-20261230.png)) identical, pixel for pixel, to SGI's 4.18 with the same settings.

- SGI prints four lines about `/sash` before the prompt, and the little-endian PROM prints none. Its RAM holds
  `OSLoader=` and `SystemPartition=` empty, where the big-endian one holds `OSLoader=sash`. That fits the unread flash
  environment below; that it is the whole cause is not proven.
- The `Continue` button's label is broken. The facts type the font bitmaps at 0x8105cffc, 0x8105d08c and 0x8105e2e4 as
  glyph records (`unsigned char[4]`, `unsigned short[2]`), so the little-endian link leaves some of their halfwords
  unswapped. The bitmap the console text uses, at 0x8105b970, is typed `unsigned short[2126]` and matches in both
  images. The fix is the facts' types.

r35 and r36 were not used: r35's O2 units have none for 0x81003ebc, which `hooks.tsv` names, and against this tree r36
leaves 79 routines out.

## 2026-12-31: one command builds the image from a stock PROM

[`tools/recomp-image/build-image ip32`](../../recomp/README.md#the-translated-o2-prom-in-one-command) runs the pipeline
and the link itself: sgi-retools `a0fb5f684973`, chips `0b9cb971d521` for both the units and the link, crime
`f51b5a88a469`, `--diagnostic`. Of 1,429 units, 1,260 pass the check without recorded calls, 21 pass as far as neither
returns, 41 differ and 107 are unchecked; all are taken as passing, and `halt_baddata` traps.

Two builds into separate directories with `SHOJI_CACHE=off` gave the same 524,288 bytes, sha256
`ee25e84b03de7bace05b43d44b4804bd8ea4a4ffaac364968bfe2f189e79c892`, the image of the run below that first reached the
desktop. `o2-translated-desktop` passed on it once, QEMU `sgi-origami-11.1.90-24`, after `o2-setup` in the same run.
[Serial log](recomp-o2/build-image-20261231.boot.txt).

![the desktop](recomp-o2/build-image-desktop-20261231.png)

`--big-endian` gave `d6f960068aec59188f41125f0dc08288dd9355698e4c4eb7de424b7491182262`, also twice. With no disk it
draws SGI's `Unable to boot; press any key to continue:`. Nothing else was tried on it.

## 2026-12-31: the translated little-endian PROM starts NT to the desktop

Units from sgi-retools a0fb5f6 and chips 0b9cb971d521, linked little-endian with `console=g` and `AutoLoad=Yes`, on QEMU
`sgi-origami-11.1.90-24`. The image was not built from passing units only: every unit was marked passing for the link.
Its 1,432 routines are 1,413 translated and 19 hand-written. Of the translated ones 759 pass the per-routine check, 527
pass with recorded calls, 17 pass as far as neither returns, 41 differ and 69 are unchecked. The one trap stub is
`halt_baddata` (0x81048d18 in the link), called by the unchecked routine `init_caches` (0x81006b0c). An image from
passing units alone was not booted. Check `o2-translated-desktop` passes (one run, after `o2-setup` on the same HAL and
drivers): SGI's autoboot reports no volume header on NT's disk, Start System's `nt_start` hook enters the ARC layer, and
NT reaches the logon dialog and the desktop. The guest's own facts read `SGI-IP32`, `MIPS-R5000`, `Windo2 HAL (IP32)`,
build 1381 Service Pack 1 and, in winmsd, 1,048,576 KB of physical memory. Big-endian from the same units still matches
SGI's serial output to the IRIX login. Log: [serial](recomp-o2/le-nt-desktop-20261231.boot.txt).

![Windows NT desktop from the translated little-endian O2 PROM](recomp-o2/le-nt-desktop-20261231.png)

What failed on the way:

- The layer found no disk. `nt_start` read sector 0 with ARCS Read, and SGI's `dksc` strategy returns EIO on a disk with
  no SGI volume header. The hook now takes the driver's unit after the open and uses its READ(10) and READ CAPACITY.
- It still found none: the facts typed the SCSI command templates as words, so the little-endian link swapped them and
  every command went out with opcode 0. A local retype reached the logon box; chips 0b9cb971d521 makes them bytes.
- chips 59ac97c45db9 typed the audio component and the tune table as structures the link did not know.

## 2026-12-30: the chime plays; the little-endian PROM does not read the flash environment

Units r33, facts of chips 7c8dd8e4, QEMU sgi-origami 11.1.90-24, `-trace mace_audio_write`.

**The chime hang** was not the DMA. Every codec write reached QEMU with a zero value (`0x340000`, `0x380000`, ...), so
the DAC was never enabled, and the write pointer stayed at `0xff0` (197,723 more writes of it in a 420 s boot). The
unit for `write_codec_reg` (0x81001878) takes the low half of its `u32` parameter at byte offset 2, its big-endian
place. The decompiler does the same in 0x81020d88, 0x81020e08, 0x81022d00, 0x81031ab8 and 0x8103dc90. `recomp-crate`
now takes such a piece from the other end on a little-endian CPU. With that the chime plays to its end and the PROM
goes on. The big-endian image is byte for byte the same as without the change, and reaches its System Maintenance Menu.

**A facts error left in the sound.** The codec's default table at 0x81054330 is read as 32 halfwords, but the facts
type it `unsigned int[15]` and a word, so the little-endian link swaps each pair. The codec writes differ from the
big-endian boot's: register 0x1c gets `0x0000` then `0x3800` for `0x4400` then `0x7c00`, register 8 gets `0x8888` for
`0x8800`, and register 0x1a gets `0x05d5` for `0x0595`. The fix is the facts' type.

**Where it stops now.** After the chime the PROM waits in the keyboard read, under `run_boot_action`, `startup`,
`getchar` and the ARC `Read`; the screen is black but for the cursor and a few stray pixels. The SCSI timeouts and
the GBE tile list are the DMA byte order of the 2026-12-29 entry. That the wait is SGI's prompt after a failed
autoboot is inferred, not seen.

**The environment is not read.** An image packed with `console=d` `AutoLoad=No` behaves as `console=g`: its RAM holds
`console=g` and `AutoLoad=Yes`, where the big-endian boot's holds what was packed. The flash segment headers are
big-endian (`SHDR`, the lengths), and translated routines read flash as it is, so 0x81025614 compares the magic word
`0x52444853` with `0x53484452` and finds no segment. This reading of the unit is the cause as far as the code shows;
no fix was tried. Reversing all wide flash reads would scramble strings copied a word at a time, so it needs a
decision on which reads are fields. Not fixed.

## 2026-12-30: the little-endian image moves to 0x81300000 and reaches the chime

Units r33 (r34 carries a dropped commit), facts of chips 7c8dd8e4, QEMU sgi-origami 11.1.90-24, `--trap-missing`,
all 1428 routines linked in both orders with one trap.

**What writes RAM.** A QEMU plugin recorded the writers of each page while SGI's big-endian 4.18 took a serial monitor
session (`hinv`, `ls`, `ping`, `boot -f bootp()`, diagnostics), a graphics session, and twice the boot through sash to
the IRIX login. Above `0x81100000`, past the entry routine's clear, it saw:

| Range | Written by |
| --- | --- |
| `0x81100000` to `0x81250000` | the DMA tile pool: ethernet, the audio copy; diagnostics touch each tile's first word |
| `0x813fa000` to `0x81400000` | the PROM's stack (lowest stack pointer seen `0x813fad10`) |
| `0x81400000` to `0x814cf000` | the chime's buffers |

Below the PROM the frame buffer and its tile list are at `0x80d60000` to `0x80eef000`, and sash loads near
`0x8ff80000`. Nothing else wrote `0x81250000` to `0x813fa000`. NT's loader, NT Setup and the ARC layer were not
watched; the layer's addresses are those of `devarc/link-o2prom.ld`.

**Layout.** Big-endian is unchanged: 0x5690 bytes and 0x209c of `.bss` at `0x810f4000`, of 0xc000. Little-endian puts
0x151c0 bytes and 0x2b6c of `.bss` at `0x81300000`, in a window to `0x81380000`. `reserve_image` runs after
`0x81003ebc` and splits those pages off the PROM's memory list as FirmwarePermanent. `recomp-link` refuses an image
that overlaps a written range.

**Big-endian**, the serial monitor dialogue of 2026-12-29 and menu option 1: the serial log is byte for byte SGI's to
`o2-6530 console login:`.

**Little-endian**, R5000 started little-endian, 600 s, once with `console=g` `AutoLoad=Yes` and once with `console=d`
`AutoLoad=No`. There is no TLB fault. A RAM dump of the `console=g` run has our code and read-only data as linked,
but for one byte of a string the PROM itself fills in (`ICS1890-0` reads `ICS1890-3`), and the memory list reads:

```
type 6 0x01100000..0x01300000
type 7 0x01300000..0x01318000
type 6 0x01318000..0x01400000
```

Both runs print the same serial lines, `SCSI command timed out on (0, 1)` to `(0, 4)` and `(1, 1)` to `(1, 15)`, and
then nothing. No monitor prompt or NT appears, and the screen is black with a mouse cursor. At the end of both, the
PROM is in `play_hello_tune`'s loop: it copied the first 0xff0 bytes and has copied no more, because the ring read
pointer it computes does not advance. Whether the audio DMA is not running or the register is misread in this byte
order is not determined.

## 2026-12-29: rebuilt units print SGI's menu; the little-endian PROM overwrites itself

Units from sgi-retools 4194706 (main's 00e3569, which fixes the dropped `%R` argument, signedness, narrow casts,
unprototyped calls and the lost volatile loads, and three later commits, among them the Ghidra fix for the aliased
buffer below). Facts of chips 7c8dd8e4 for the link, shoji 65605f12a, QEMU sgi-origami 11.1.90-24, `--trap-missing`.
All 1428 routines are linked whatever the per-routine check says (757 pass, 525 with recorded calls, 18 as far as
neither returns, 58 differ, 67 unchecked); all compile, and the one trap is `halt_baddata`.

**Big-endian**, `console=d`, `AutoLoad=No`. The serial log is byte for byte SGI's 4.18 with the same settings, both
through the monitor's `help`, `version`, `printenv`, `hinv -v` and `ls dksc(0,1,8)` and through menu option 1 to
`o2-6530 console login:`. The item numbers are back. The report for `g -w 0x80000001` names the Status and Cause bits
as SGI's does; the registers and addresses differ, and SGI's fault is in a delay slot.

**Little-endian** does not reach NT. The SCSI commands time out as before, and then the PROM takes a TLB load fault at
0x81102170, in `memcpy`, over and over. Its own code has been overwritten. The image has code up to 0x811091c0, and
SGI's code uses RAM from 0x81100000 at fixed addresses: `init_free_list` (0x81002b30) starts a list at 0xa1100000,
and `play_hello_tune` (0x81000994) copies audio to 0xa1101000, 0xff0 bytes at a time. At the fault, RAM differs from
the image in 4 bytes at 0x81100000 and in 0x81101000 to 0x81101fef. So the link's limit of 0x81140000 is wrong; the
translation is not at fault. Not fixed: 0x151c0 bytes of code and data and 0x2b6c of `.bss` must go where only 0xc000
fit below 0x81100000.

To see past it, one run returned from `play_hello_tune` at once under gdb. The PROM then polls the keyboard
(`_scandevs`, `_kbdread`, `kbdgetc`, `kbd_poll_input`, under the ARC `Read`); NT is not offered within 420 s, the serial
line shows nothing more, and the screen was black in the unmodified runs. The check reports `_kbdread` (0x8101ed84)
and `kbdgetc` (0x8101ef3c) as differing in calls; whether that matters here is not determined.

No workaround of ours goes. An O2 crate has no variadic declaration that links by symbol, but the IP27, IO6 and IP35
units of the same build have 1046, 581 and 1476. `read_halves` stays. The unit for 0x81004dac now keeps the three
reads that `drain_write_buffers` is hand-written for; removing that is a separate change.

## 2026-12-29: why the menu has no item numbers

Big-endian, the r25 units all linked (1428 routines, one `halt_baddata` trap), `console=d`, `AutoLoad=No`, QEMU
sgi-origami 11.1.90-24. On the serial line SGI's PROM prints `1) Start System\r\n`; ours prints `\n\r) Start System\r\n`,
and so on for all five items.

The fault is in the unit for 0x8104584c, which `display_menu` calls to print: it formats into a 128-byte buffer and
writes it out a line at a time. SGI's loop (0x81045894 to 0x810458c0) keeps the current character in `v0`. The unit, and
Ghidra's C before it, keep it in the buffer's first byte, so each step copies the next character over the item number,
and the last one copied is the newline. The per-routine check reports the unit (`differs`: a call to 0x8104590c that SGI
does not make), but the boot links every unit, passing or not.

A relink with a copy of that unit, the character held in a local, prints the menu byte for byte as SGI's does. The copy
was only for this test; the fix belongs in the decompiler, and the pipeline is unchanged. `sprintn`, suspected on
2026-12-26, is not the cause: the unit's logic matches SGI's instructions.

## 2026-12-29: the wide-glyph fault fixed; why SCSI times out

Same setup, QEMU sgi-origami 11.1.90-24.

**SCSI.** The translated driver writes the words the AIC-7880 reads in the CPU's order. With `-trace aic7880_dma` the
chip reads a 4-byte entry of the command block pointer array at bus 0x4107400c, then asks for the 28-byte block at
0x8c550741, which is 0x4107558c byte-reversed (bus 0x44730741 on the second controller). The monitor shows the CPU's
little-endian 0x4107558c in that array. SGI's driver does no swapping of its own: it ORs 0x40000000 into the bus
address, and in QEMU's model that view reverses each 32-bit word of a big-endian PROM's memory into PCI order. The
rule is the model's, not proven on hardware.

The scatter list, pointer array and command block go through that view; the CDB and the data go through view 0,
which keeps bytes. The command block mixes bytes and words, and its byte fields land correctly through 0x40000000
from either byte order, so moving to view 0 would break them. Only the words need storing reversed, as shoji's own
little-endian driver does. The routines that write them are `init_scb`, the scatter list filler (0x8101a6d4),
`adp_dma_map`, `Ph_OptimaEnque` and `Ph_OptimaRequestSense`; `Ph_OptimaCmdComplete` reads a status word back. The
block and the list are cached (KSEG0, written back by hand); the two queue arrays are used through KSEG1.

GBE has the same problem: `fn_8100cb38` stores the tile list at 0xa0d60000 as CPU-order halfwords, and RAM holds
`d7 00 d8 00` where GBE needs `00 d7 00 d8`. The screen is black.

Not fixed: the generator sees one routine at a time, and these structures are reached through pointers kept in
memory, so it cannot tell from a store that a device will read it.

**Address error.** SGI's `CrmTpDrawbitmap` reads a wide glyph row with two halfword loads; the translated unit read
one word, which faults on a halfword address in either byte order. The generator now makes a word read through a
halfword pointer two loads (`read_halves`). A 600 s boot logged no exception. With the screen black, the drawn glyphs
were not seen.

**The handler's own fault** is a second translation error: SGI passes `printf` a bit table as the argument after each
`%R` and `%r` value, and the translated `printf` calls in the fault reports (0x810188cc, 0x81018fe0) lack it, so
`vprf` reads through address 0. Not fixed: it needs the units retranslated.

## 2026-12-29: the little-endian PROM fits the flash and reaches its SCSI probe, not NT

The byte reversal of device accesses (the fix for the `ec_mdio_rd` spin below) is now applied at every access the
generator cannot prove to be RAM: 9,037 sites, against 5,045 proven RAM. Little-endian, 1428 routines, `-Oz`:

| Image | Flash, of 0x80000 |
| --- | --- |
| no reversal | 0x7c800 |
| reversal at every site | 0x92200 |
| reversal except proven RAM | 0x8d800 |
| the same, load map LZ4-packed, RAM layout up to 0x81140000 | 0x60400 |

Booted on QEMU sgi-origami 11.1.90-24, R5000 started little-endian, with an installed NT disk and `console=g`
`AutoLoad=Yes`, for 600 s: the packed image unpacks and runs, the serial line shows only
`SCSI command timed out on (0,1..4)` and `(1,1..15)` with `intstat 0x0`, and the screen is black with a mouse
cursor. NT is neither offered nor booted. No boot check was run.

The first exception is an address error on a 32-bit load from 0x8105ddaa, at 0x810066f8, reached from
`font_draw_char` -> `CrmTpDrawbitmap` (the path for glyphs 17 to 32 pixels wide). The handler then faults on
address 0 and the PROM loops in `mp_show_fault`. The cause is not determined.

Not proven: the SCSI timeouts may come from the translated driver writing its DMA command blocks to RAM in the
CPU's order, where the controller reads them big-endian, as shoji's own little-endian PROM driver does by hand.
The GBE tile list would have the same problem. The reversal does not cover memory a device reads.

A traced boot (`tools/recomp-devtrace`) reached 8 device access sites in the image, none left plain. That covers
only the paths one short boot ran.

## 2026-12-28: the typed little-endian link boots as far as the ethernet PHY probe

The facts of chips 7c8dd8e4 type every datum: the little-endian link passes with nothing forced or copied unswapped
(1428 routines, `--trap-missing`), and the baud rate panic below is gone. With `console=g` and with `console=d` the
serial line shows only `ds2502_get_eaddr: ds2502_read_rom failed!`, and the screen is never initialised. Start
System's offer to NT is not reached.

The PROM spins in `mace_ec_install` -> `ec_mdio_probe` (0x810076a0) -> `ec_mdio_rd` (0x81007518), still on PHY address
0, waiting for the busy bit of the MACE PHY data register. SGI's code reads that 64-bit register with a 32-bit load at
its big-endian low half (MACE base + 0x280064), and writes the other two PHY registers the same way (+0x6c, +0x74).
There the QEMU monitor reads 0xffff0000, busy bit set. shoji's own little-endian driver (`crates/mace-eth`) uses
64-bit accesses at +0x60, +0x68 and +0x70. So the likely cause is the translated routines' register addresses, not
swapped data; that is not proven by a fixed build.

Evidence `recomp-o2-le-nt-2026-12`.

## 2026-12-28: first NT boot on the little-endian translated PROM panics

Little-endian, `recomp-link --trap-missing`, all 1428 routines linked, QEMU's O2 with an NT Setup disk on SCSI id 1.
The PROM runs far enough to probe the DS2502 and add its component tree, then stops with
`Illegal rbaud value: <NULL>` and `PANIC: assertion failure (0) in file IP32k.c at line 986`. NT was never offered
the boot.

The cause is SGI's data: the link copied what the facts did not type, so only the first word of the baud rate table
(0x8105527c) was in the CPU's order. The cache templates (0x81054fe0) were under-typed the same way. The link now
fails on untyped data instead. With the facts of chips 17088fe61a58 it still fails, on 125 objects (8,089 bytes), so
the typed link has not been booted.

A trial image from the same facts, with untyped data copied unswapped as before (not committed), gets no further. It
prints `ds2502_get_eaddr: ds2502_read_rom failed!` and nothing else, and the PC samples are in `usecwait` and the
CRIME timer read under it. With `console=g` the screen is never initialised, so Start System's offer to NT was not
reached. Which datum causes it is not known.

Evidence `recomp-o2-le-nt-2026-12`.

## 2026-12-27: the r25 units reach the IRIX console login

Big-endian, `--trap-missing`, on QEMU's O2 without `-icount`. With every unit linked (1428 routines, none left out),
menu option 1 reaches `o2-6530 console login:`. The menu's item numbers are still missing (`) Start System`).

The passing units, plus `sprintn` (0x8104512c) and 23 more non-passing ones forced in one per trap (1338 routines),
reach the same login. The units directory was emptied during that run, so steps 13 to 23 used units rebuilt from the
all-linked crate.

## 2026-12-26: everything linked reaches the IRIX console login

The newest units (1296 of 1425 pass their check) declare `cache_decode_config` and `run_boot_action` with `u32`, and
`call_on_fresh_stack` with a function pointer and a stack pointer. With the old hand-written signatures the callers did
not compile, and without `call_on_fresh_stack`'s the boot died with a nested exception after menu option 1.

With the three fixed, big-endian, `--trap-missing`, on QEMU's O2 without `-icount`: every unit linked but two that do
not compile (one `halt_baddata` trap), menu option 1 reaches `m-all console login:`. The menu's item numbers are
still missing (`) Start System`).

## 2026-12-26: all units boot to the IRIX login again

A newer set of units (1286 of 1425 pass their check), same setup, no engine output edited.

Every unit linked (none left out, one `halt_baddata` trap): the menu comes up and option 1 reaches the IRIX
login on QEMU without `-icount`. The menu's item numbers are missing: it reads `) Start System`, as it did with the
last set that booted. `sprintn`, which formats numbers, fails its check (it writes 0 where SGI's writes a
character); that it causes this is not tested. The serial line is the console, and the screen shot is black.

Passing units and the hand-written routines only (1293 in the crate): nothing on the serial port, first trap
`sprintn`. Swapping in the failing units one per trap, 15 in all: `sprintn`, `sputs`, `ds2502_read_mem`, 0x81002d28,
0x81000498, 0x8100dde4, 0x8100db6c, 0x8100d430 (unchecked), `setPhySpecifics`, `setNetSpecifics`, `read64_halves`,
`init_cfp_struct`, 0x81024c90, `ph_set_state`, 0x81046f90 (unchecked). All 16 boots print nothing; the next trap is
0x81047e80, from `_init_saio`. The PCI config routines that stopped the previous set now pass and were not trapped on.

## 2026-12-25: the passing units print nothing; all units stop in the PCI probe

A newer set of units, big-endian, `recomp-link --trap-missing`, on QEMU's O2. No engine output was edited.

Passing units and the hand-written routines only (1285 in the crate): nothing on the serial port, first trap
`sprintn` (0x8104512c). Each trapping unit was then swapped in although it fails its check, 15 in all, so what
runs after the first is unchecked code and the list is only an order of work: `sprintn`, `sputs`,
`ds2502_read_mem`, 0x81002d28, 0x81000498, 0x8100dde4, 0x8100db6c, 0x8100d430 (unchecked), `bcopy`, `AddChild`,
`setPhySpecifics`, `setNetSpecifics`, `read64_halves`, `pci_get_cfg`, `pci_put_cfg`. The first 14 boots print
nothing. With `pci_put_cfg` in, the console repeats `pci_put_cfg: writing to reserved reg 0x` and the PROM takes a
data bus error in `init_adapter`.

Every unit linked (none left out; the one trap is a `halt_baddata`): no menu. Without `-icount` it prints the same
line over and over and panics with a bus error, numbers missing from its report. Under gdb the fault is a read of
0xba001084 in `init_adapter`, from `adp78attach`, `pci_put_cfg`, `pci_startup`. The screen stays black.

The previous set of units, linked whole, reaches the IRIX login through menu option 1 on the same machine and
QEMU, without `-icount`. Four units passed their check then and fail it now: 0x81011c74 (`pci_get_cfg`),
0x81011d88 (`pci_put_cfg`, whose new translation calls `cmn_err` where SGI's does not), 0x8101f160 and
0x81047090. The new units linked whole, with those four taken from the previous set, reach the IRIX login again
(the guest logs `a3_init_codec: audio failed power-up to standby` on the way, which the previous set's boot did not).
Which of the four is enough to fix it was not tried; `pci_put_cfg` is the one on the faulting path.

# IO6 PROM

## 2026-12-25: our monitor prints its banner

Same day's units, on the `origin2000` deskside behind SGI's CPU PROM. Passing units only: nothing of ours; first
trap the main routine (0x82814). Failing units swapped in as above: the main routine, `vprf`, 0x18df4,
`check_modules`, `kdmtolocal`, 0x43fcc, 0x45d54, `io6prom_elsc_init`, `bcopy`, `cpu_is_nvvalid`, 0x0a894,
`nvram_io_count`, `initlock`, 0x71338, `create_graph_path`; the next trap is `init_module_locator`. After the third,
the console reads `BASEIO PROM Monitor  ()` and `CPUs on  nodes found.`, numbers missing; this is the first output
of ours from an Origin PROM. After the ninth it adds `NVRAM checksum is incorrect: reinitializing.` and SGI's CPU PROM reports
each later trap as a General Exception.

Every unit linked does not fit the flash (`.data1` over by 186,096 bytes), so no whole image was booted.
