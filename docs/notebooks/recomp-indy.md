# The Indy PROM from the decompile-to-Rust pipeline

## 2026-12-31: the Indy pin moves to sgi-retools 18f126e

`tools/recomp-image/pins` now names sgi-retools `18f126e`, where `sysinit` and `Halt` compile; chips stays
`81d9b0a4b874`. `PowerDown` in the entries below is what the facts call the routine at 0xbfc005ec, which the firmware
vector's Halt entry points at: `Halt` here is the same routine. Both Indy checks of the translated image passed once
on images built from it, iris `v2026.12.29`. The images are diagnostic, not verified PROMs: of 1,191 units 62 differ
and 118 are unchecked, all 180 taken as passing, and only `halt_baddata` traps. Two little-endian builds into separate
directories gave the same bytes.

- `indy-translated-irix`, sha256 `26e043901f080b77dec3ebfff6457fe73c981c4b79c52790fed5caf2e7841116`:
  [serial](recomp-indy/pin-18f126e-irix-20261231.boot.txt).
- `indy-translated-desktop`, sha256 `d1b9b6f26e152d5ec0d3d356c7d41aa060aeff8146767fc6d05da3b1002e8577`, on a Setup disk
  made in the same run: [serial](recomp-indy/pin-18f126e-desktop-20261231.boot.txt).

![the desktop](recomp-indy/pin-18f126e-desktop-20261231.png)

With `AutoLoad=N` the big-endian image (the sha256 above, built again) stops at `exception 0000000c bfc13a18 087fefec`,
on a [serial](recomp-indy/menu-autoload-n-serial-20261231.boot.txt) and on a
[graphics](recomp-indy/menu-autoload-n-graphics-20261231.boot.txt) console. The PROM menu is still not reached.

## 2026-12-31: a stored check for IRIX on the big-endian image

`build-image ip24` now takes `--big-endian`, and `indy-translated-irix` passed once on iris `v2026.12.29`. The image,
sha256 `55e00d83a07413edc3305bc5031273f903e3f870c9f7816f4da02dcec66714e8`, is diagnostic, not a verified PROM: of 1,188
units 59 differ and 118 are unchecked, all 177 taken as passing, and `sysinit_bfc00624`, `PowerDown` and `halt_baddata`
trap. With `AutoLoad=Y` and `console=d` in battery RAM it boots IRIX 6.5.22 from a copy of the bench's disk to
`indy-6522 console login:`. [Serial log](recomp-indy/be-irix-20261231.boot.txt). Nobody logged in, and the PROM menu is
not part of the check.

## 2026-12-31: the PROM menu with newer units stops before it is drawn

A diagnostic run, not a check, and no pin moved. Units of sgi-retools `a321c57` with chips `0379ecc13837`, every one taken
as passing (68 differ, 109 unchecked), linked big-endian with `--trap-missing`. All compile and only `halt_baddata` traps:
`sysinit` and `Halt` are no longer missing. With `AutoLoad=Y` this image boots IRIX to the login prompt.

With `AutoLoad=N`, on a serial or a graphics console, it prints `Running power-on diagnostics...` and then stops with
the fault the entry above keeps logs of from the pin's image; this run's own logs were not kept. SGI's PROM with the
same battery RAM shows its menu, answers `help`, `hinv`, `printenv`, `version` and `ls` at the command monitor, and
boots IRIX from Start System.

The fault is a store in the unit for 0xbfc009d4 (`differs`), called from the unit for 0xbfc00828. It builds a stack
address from its own return address, which the translation takes as 0, so the store goes to 0x087fefec instead of
KSEG1. The unit also cannot move the stack pointer, and the unit for 0xbfc00624 takes its return address as 0 too.
The menu was not reached.

## 2026-12-26: a missing routine's trap is reported after BEV is clear

SGI's RAM vector set-up (0xbfc0edf8) passes its check but copies vector code from flash addresses where our image has
other code, so a trap after Status.BEV was clear went nowhere. It is now
[written by hand](../research/specs/spec-fw-recomp-reset-ip24.md#exceptions) and `recomp_reset` calls it first.

Newer units, passing only, every one compiling (118 stubs), big-endian on iris `2311cb13d` (`indy_ip24`, no disks).
The same link without the change prints nothing. With it:

```
shoji: exception 00000024 bfc2f43c 00000000
```

That is the trap for 0xbfc43484. The boot still does not reach the PROM menu.

## 2026-12-23: the image, the reset entry and the first link

`recomp-crate` and `recomp-link` take `--image ip24`. A synthetic crate links in both byte orders, and the reset entry
runs under Unicorn in both with SP at zero until memory is up.

Stock facts (chips `333d1a3a9`, `ip24prom-5.3revb10.bin`), with the hand-written routines and no translated units:
`recomp-link: facts: no data region`. The map calls everything from 0xbfc003c0 to the end of the flash code (the last
"routine", at 0xbfc4a8a0, is 0x35760 bytes long), so the link has no SGI data to keep and writes nothing. It also has no
data rows, which a little-endian image needs, and no prototypes.

The reset entry alone, with stand-ins for SGI's routines and a main routine of ours that prints the bank registers, on
iris `2311cb13d` (branch `indy/nt`, `indy_ip24`, two 128 MiB banks, big-endian), as the PROM:

```
recomp ip24: memory up, MEMCFG 7f207f40 00000000
```

Then iris's monitor banner; the run was ended by its 40 s timeout. Little-endian was not run on iris.

2026-12-23, again, with the image rebuilt from main at `643e0d15`, on iris `d882046eb` (branch `indy-little-endian`): the
same line on the serial console, big-endian.

## 2026-12-23: the first translated units

1180 units (names from chips `589f92519`), 892 of them passing the check (878 `pass`, 14 `passprefix`; big-endian, random
inputs only). With the hand-written routines the crate has 897 and compiles in both byte orders with none left out. 137
callees are missing: 67 `differs`, 63 `unchecked`, 7 with no unit. The most used are `backtrace` and `bcopy` (29 callers
each, `differs`) and `init_sema` (19, `differs`). The only compile error was ours: the Rust half declared the main routine
as not returning.

Neither byte order links: `recomp-link: facts: no data region`, with chips `589f92519` too.

## 2026-12-24: the first link with traps, and the first boot

Units translated with the names of chips `589f92519` (their routine bounds match it, not `73409f05`), 955 of 1180
passing the check, linked with the data regions of chips `7a84f329`. Both byte orders link with `--trap-missing`: 960
routines, 113 callees missing, 120 stubs. The little-endian image swaps 19760 bytes of data and leaves 33158 as
strings, 21944 ambiguous and 145210 unnamed in SGI's order. It was not booted.

Big-endian on iris `f733e2234` (`indy_ip24`), the first thing on the serial console is the trap in
`setup_serial_console`, whose unit does not pass.

Failing units swapped in, one for each trap:

1. `0xbfc039e0` (`setup_serial_console`): panics, silently. The unit ends in a call through a pointer it never sets.
2. `0xbfc110b0`
3. `0xbfc3e250` (`set_SR`)
4. `0xbfc0e2c4`: ends in a call to SGI's `0xbfc0e4b8` through the uncached window, where our image has other code. A bus
   error at `0xbfbd98bc` follows.
5. `0xbfc047d8`
6. `0xbfc0e590`

To get past 1 and 4, those two units had their last call deleted in a scratch copy, so what follows 3 is a diagnostic
run and not a boot of the units as translated. It reaches the start-up tune, leaves the boot vectors, and stops on a
TLB miss while executing RAM at `0xa8747af0`, with nothing on the console.

The link found one fault of ours: the facts named a routine the crate lacks `PowerDown`, the crate's `PowerDown` is
another routine, and SGI's pointer to the first was bound to the second. A missing routine whose name the crate uses
now gets `fn_<address>`.

## 2026-12-24: the serial console and cache routines by hand

`setup_serial_console`, the cache size set-up (0xbfc0e2c4) with its secondary probe, the secondary range write-back and
the CPU board EEPROM read are now written by hand ([spec](../research/specs/spec-fw-recomp-hand-ip24.md)). Big-endian
`--trap-missing` link of the same units, on iris `2311cb13d` (`indy_ip24`, no disks): the first stop is now the trap in
`fn_bfc110b0` (`shoji: exception 00000024 bfc232ec 00000000`), whose unit does not pass.

A diagnostic run with the failing units at 0xbfc110b0, 0xbfc3e250 and 0xbfc047d8 taken as passing prints nothing.
`play_hello_tune` copies 0x288 bytes of SGI's code from 0x9fc032cc into RAM and calls the copy, where our image has other
code; the CPU ends on a TLB miss at 0xa8747aec.
With that call deleted from a scratch copy of the unit, the next stop is the trap for `vprf`, reached from `sprintf`,
still with nothing on the console.

## 2026-12-25: the start-up tune by hand

`play_hello_tune` (0xbfc030b4) is written by hand, with a Rust ADPCM decoder in place of the code SGI copies to RAM
([spec](../research/specs/spec-fw-recomp-hand-ip24.md)). Big-endian on iris `2311cb13d` (`indy_ip24`, no disks), units
and check results of the same run:

- `--trap-missing`: the first stop is still `fn_bfc110b0` (`shoji: exception 00000024 bfc233fc 00000000`).
- With the units at 0xbfc110b0, 0xbfc3e250 and 0xbfc047d8 taken as passing (diagnostic only): the next stop is the trap
  for `vprf`, with nothing on the console. The tune is decoded and iris's audio DMA channels 1 and 2 each read its 92150
  words. Nobody listened to it.

## 2026-12-25: the clock RAM read and the kseg0 mode by hand

0xbfc110b0 and 0xbfc047d8 are written by hand
([spec](../research/specs/spec-fw-recomp-hand-ip24.md)). Big-endian on iris `2311cb13d` (`indy_ip24`, no disks), units
and check results of the same run:

- `--trap-missing`: the first stop is now the trap for `set_SR` (`shoji: exception 00000024 bfc235b4 00000000`).
- With only the unit at 0xbfc3e250 (`set_SR`) taken as passing (diagnostic only): nothing on the console. The monitor
  shows the trap for `vprf`, reached from `sprintf`, as the first exception. By then Status.BEV is clear and nothing
  of ours is at the RAM vectors, so the trap is not reported and the CPU runs on at 0x8000056c.

## 2026-12-26: pointer-typed units, two boots

1188 units translated with chips' newest IP24 facts, 1005 passing the check (841 `pass`, 150 `passrecorded`, 14
`passprefix`), 74 `differs`, 109 `unchecked`. Two links with `--trap-missing`, both byte orders: the passing units only,
and every unit (a copy of the results with each status set to `pass`). Both orders link with no error.

The first build failed on hand-written routines whose types no longer matched the typed units: the tune routine's NVRAM
calls, the clock RAM read, the cache write-back, `setjmp` and `longjmp`. All are fixed. What still does not compile is a
translated caller that disagrees with a translated callee, for example the unit at 0xbfc0f568, which passes `u32` to
0xbfc444b4's `*mut u8`.

| Link | Routines in the crate | Left out, not compiling | Missing routines | Traps |
|---|---|---|---|---|
| passing | 987 | 29 | 114 (69 `unchecked`, 29 `differs`, 15 not compiling, 1 no unit) | 128 |
| every unit | 1142 | 47 | 29 (27 not compiling, 2 no unit) | 39 |

The crate counts include the hand-written routines. QEMU has no Indy machine, so the boots are on iris `2311cb13d`
(`indy_ip24`, two 128 MiB banks, big-endian), with a copy of the bench's IRIX disk at SCSI id 1. Neither prints
anything on the serial console. A breakpoint or CP0 EPC puts the first exception at:

- passing: the trap for 0xbfc43484 (`differs`), called from `replace_str`;
- every unit: the trap for 0xbfc0f568 (does not compile).

The trap report is lost because Status.BEV is already clear and nothing of ours is at the RAM vectors: the CPU runs on
into RAM. Neither boot reaches the PROM menu, so IRIX was not tried.

Little-endian, on the same iris with EEROM word 0 at 0xfbff, takes an address error at the first instructions
(EPC 0xbfc00000) in both links. Not diagnosed.

## 2026-12-27: the 11-word jump buffer and the address probe

With every routine linked, the boot took a TLB miss in the routine at 0xbfc15c40: the runtime's `setjmp` wrote the O2's
13 words into the Indy's 11-word buffer, over the saved `s0` beside it. That is fixed, and the address probe at
0xbfc30fc0, whose translation dropped its load, is written by hand
([spec](../research/specs/spec-fw-recomp-hand-ip24.md)).

Same units and iris as above, big-endian only. The every-unit image overflows its last code region at the usual
optimisation level, so all three images were linked with `recomp-link` changed to build for size (a local change, not
committed). The console says:

- every unit: `shoji: exception 0000001c bfc3deb0 bf46a07c`;
- passing, with the unit at 0xbfc43484 (`differs`, on a random input only) taken as passing: the trap for 0xbfc4485c.

Taking the unit behind each trap as passing in turn (diagnostic only; each of these is `differs`):

| Trap | The check's complaint |
|---|---|
| 0xbfc4485c | return value |
| 0xbfc311e0 | uncached reads |
| 0xbfc04228 | memory writes |
| 0xbfc3e230 | return value |
| 0xbfc31490 | return value |

After those, the passing image stops where the every-unit one does: a data bus error (cause 0x1c) on the load in the
address probe, at 0xbf46a07c. SGI's handler returns from the armed buffer and the probe answers 1; our
`recomp_exception` only reports and stops. That is the next thing to write. No boot reaches the PROM menu.

## 2026-12-27: returning through the armed fault buffer

`recomp_exception` now does what SGI's handler does with an armed buffer
([spec](../research/specs/spec-fw-recomp-hand-ip24.md)). Big-endian on iris `2311cb13d` (`indy_ip24`, no display option
changed), the passing image with the units behind the six earlier traps taken as passing (diagnostic only) gets past
the address probe's data bus error. It stops in the Newport set-up, on the trap for `Ng1RegisterInit`
(`shoji: exception 00000024 bfc2bb40 bf46a07c`), whose unit is `differs`. Taking the unit behind each trap as passing in
turn, the next ones are `Ng1DacInit`, `Ng1CmapInit`, `rex3Clear` and 0xbfc195f4. No boot reaches the PROM menu.

## 2026-12-28: every routine linked boots IRIX to the login screen

With every routine linked, iris took a TLB load exception at 0x97f90a98 (BadVAddr 0x70): the program loaded from disk
read a zero firmware vector from the ARCS system parameter block, apart from the two handler words at 0x80001014.
`init_trap_vectors` had left their data cache line dirty, and it was written back over the block the PROM had since stored
through the uncached alias. It now writes back the 0x60 bytes SGI's routine does.

Every unit taken as passing (diagnostic: 72 are `differs`, 109 `unchecked`), units of 2026-12-27, big-endian,
`--trap-missing` with three traps left (`sysinit_bfc00624`, `PowerDown`, `halt_baddata`), iris `2311cb13d` (`indy_ip24`,
a copy of the bench's IRIX 6.5 disk). Little-endian was not run.

- 90 seconds: the graphical console shows "The system is coming up. Automatically reconfiguring the operating system."
- 900 seconds: the serial console shows `indy-6522 console login:` and the screen the graphical login.

No trap was taken. Nobody logged in, and the PROM menu was not exercised.

## 2026-12-29: little-endian stops on untyped data; the flash word order was wrong too

Units of 2026-12-29, every one taken as passing (diagnostic: 67 are `differs`, 109 `unchecked`), facts of chips
`7b48c08f9`, iris `402f7f4c` (v2026.12.29, `indy_ip24`, two 128 MiB banks, a copy of the bench's IRIX disk). The
big-endian link of the same units boots IRIX to `indy-6522 console login:` within 180 seconds.

**The little-endian link writes no image.** 994 objects of SGI's data have no type that gives their byte order: 726 in no
data row (141,710 bytes), 107 declared only as byte arrays (16,832), 161 words the facts are unsure are pointers
(1,072). These need facts. The boots below used a scratch `recomp-link` that copied them unswapped; none is committed.

**The image was in the CPU's word order.** The flash holds bus words, most significant byte first, whichever order the
CPU runs (`ip22/prom/tools/mkflash.py` reverses our own PROM's for this). The first boot ran byte-reversed
instructions: EPC 0xbfbfc430, then the CPU sat at the vector 0xbfc00380 with nothing on the console. `recomp-link` now
reverses each word of a little-endian `ip24` image.

With that, the next stops are the untyped data:

- `shoji: exception 0000000c bfc40ddc 107574bc`: `sprintf` stores through the pointer at 0xbfc7eee0 (in no data row),
  SGI's bytes `a8 74 75 10`, read as 0x107574a8.
- With untyped words that look like KSEG0 or KSEG1 addresses also reversed (a guess, to see past it):
  `shoji: exception 8000000c bfc3c6d4 500074a8`, `pon_morediags` storing through the pointer at 0xbfc6dc40, bytes
  `a8 74 00 50`.

Not reached, so not changed:

- Translated routines still use SGI's big-endian device addresses. A little-endian CPU has each MC register 4 bytes
  away, and HPC3 byte and halfword registers in the other lane (chips `platforms/ip22/reset-byte-order.md`, section 6).
  Constants in 37 routines name the MC and in 67 the HPC3 window. Some ran during set-up; their effect was not checked.
- Nothing offers NT: `hand/ip24` has no hook like the O2's `nt_start`, and the image carries no ARC layer.

## 2026-12-30: little-endian device addresses; the console speaks, and every unit no longer fits

`recomp-crate` now routes an `ip24` crate's unproven accesses through the runtime, as for the O2, and a little-endian
CPU gets the MC word four bytes down and the HPC3 byte or halfword in the other lane (3231 accesses proven RAM, 9836
routed). Units of the rebuild of 2026-12-29 evening (`r34`), facts of chips `610d2b270` (466 untyped objects), iris
built from `v2026.12.29` (`402f7f4c`), a scratch `recomp-link` that copies untyped data unswapped (not committed), and
the NT start hook (a separate change) linked in.

| Image, `--trap-missing` | Result |
|---|---|
| little, passing units only, routed | serial: `shoji: exception 00000024 bfc34928 00000000`, the trap for 0xbfc43484, where the big-endian passing-only image stopped on 2026-12-27; iris logs no MC CPU error |
| little, every unit, not routed | nothing on serial; graphics draws the menu frame, then the CPU is in `doscsi` after 60 seconds; iris logs 36 MC CPU errors |
| little, every unit, routed | does not link: `.code3` is 73340 bytes over |
| big, every unit, routed | IRIX to `indy-6522 console login:` |

The every-unit little-endian image had next to no room: routing only the constant device addresses was already 1700
bytes over. So the next step for that image is flash space, not a cheaper accessor. GIO slots are not routed; whether
REX3 needs it for byte accesses is not known. `recomp-devtrace` is a QEMU plugin, so it could not check this boot.

## 2026-12-30: an NT start hook

`hand/ip24/nt_start.rs` runs after the call `autoboot` makes once its message is drawn (0xbfc3e884). It finds a layer
slot, writes the layer and its saved record where bank 0 will be at physical 0x410000, moves every bank down by
0x08000000 and enters `ip22chain`, reusing our little-endian PROM's hand-over (`ip22/prom/src/handover.rs`).
`tests/hand_ip24.py` checks it under Unicorn: with no slot, on a big-endian CPU, with banks elsewhere, and a whole
hand-over from a slot `layerslot.py` built.

Not run on iris: no tool packs a slot into the translated image, the little-endian image still needs data types, and
the every-unit image has no flash to spare for a layer. Whether the layer comes up on a machine SGI's PROM set up
(Newport, SCSI, caches) is not known.


## 2026-12-30: the little-endian image fits, with its code unpacked into RAM

**Which RAM is free.** iris `402f7f4c` (v2026.12.29), `indy_ip24`, 256 MiB, big-endian, SGI's 5.3 PROM. At its first
entry to the main routine (PC 0xbfc31244) physical 0x08600000 to 0x08740000 was all zero. The range was then filled
with a pattern and sampled: unchanged through the menu countdown and autoboot until 28 s, and every one of its 320
pages overwritten by the IRIX kernel by 32 s. Not watched: the PROM menu, the command monitor, diagnostics, sash on
its own, or hardware. SGI's PROM lists 0x08740000 up as temporary. `reserve_image` takes 0x08680000 to 0x08740000 off
the memory list, which also covers our `.bss` at 0x08720000, listed free until now.

**Sizes**, every unit of the 2026-12-29 rebuild (`r35`) taken as passing, facts of chips `1e8e807aa15a` (64 untyped
objects), with the NT start hook: 0x6d52c bytes of code at 0x88680000, 0x3a4b8 packed at 0xbfc08b34. The largest free
run left is 0x78a8 (30,888) bytes at 0xbfc42fec. The NT layer is 78,756 bytes, so it has no room.

**The first boot** reported `exception 0000000c 887fef1c ffffef4c`. The hand-written `init_trap_vectors` calls
`write_back_dcache`, which was one of the packed routines, and `recomp_reset` unpacked after it: the CPU ran through
empty RAM into the stack. `recomp_reset` now unpacks first.

Then, on the same iris with a copy of the bench's IRIX disk, `--trap-missing` images:

- Big-endian: IRIX to `indy-6522 console login:`.
- Little-endian, with a scratch `recomp-link` that copies untyped data unswapped (not committed): no trap and nothing
  on serial. The screen shows an empty dialog frame. The stack reads `_init_stdio`, `panic`, `getack_andexit`,
  `getchar`: the console did not open and the PROM waits for a key. Why it did not open is not known. iris logs three
  bus errors at 0x1f46a078 from `probe_address`.

## 2026-12-30: why the little-endian console does not open

Units of `r35`, facts of chips `a2280ab21`, iris `402f7f4c` (v2026.12.29), untyped data copied unswapped by a scratch
`recomp-link` (not committed). `_init_stdio` opens `keyboard()`, `video()` and then `serial(0)`; each attempt fails in
`walk` (0xbfc346e4) with 13, because the component search at 0xbfc344e4 finds nothing: the ARCS `COMPONENT` templates
the keyboard, pointer, serial, network, SCSI and monitor nodes are built from hold their class and type byte-reversed.
The facts declare those words as byte arrays (0xbfc77b78 to 0xbfc78057, 16 of the 64 untyped objects), so the link has
no byte order for them. With those 16 alone swapped by word (diagnostic), the console opens and the screen shows the
PROM's menu. The link still refuses the image: the types are a change to the facts.

## 2026-12-30: high compression makes room for the NT layer

Same units and iris. Packed code, little-endian, and the largest free run it leaves:

| Packing | Packed bytes | Free run |
|---|---|---|
| `opt-level = "z"`, `lz4_flex` (before) | 238,607 | 31,057 |
| `opt-level = "s"`, `lz4_flex` | 245,165 | 28,995 |
| `opt-level = "z"`, LZ4 high compression, level 12 | 176,381 | 93,683 |

The NT layer (`ip22chain`, 78,360 bytes) and its record page (512) fit the last run uncompressed. High compression of
the layer alone would give 49,765 bytes, which nothing needs yet. With the `COMPONENT` words swapped as above, the
little-endian image reaches the PROM's menu; the big-endian link, which packs nothing, boots IRIX to
`indy-6522 console login:`. No slot was attached to either image, so the layer has not run from one.

## 2026-12-30: NT boots from the translated little-endian image

Units of `r35`, every one taken as passing (`--trap-missing`; three routines trap and were not reached), facts of chips
`81d9b0a4b874`, which types all of the PROM's data: `recomp-link` accepts the little-endian image with no scratch copy
of the data. 0xbfc7c2cc is still marked unsure. iris `402f7f4c` (v2026.12.29), `indy_ip24`, 256 MiB, EEROM word 0
0xfbff, a copy of the disk the Indy's Setup check made, the layer in its slot (`recomp-link --layer`, 0x136a4 bytes at
0xbfc33e00).

The stops on the way, in order:

- The disk read hung in `doscsi`. SGI sets the HPC3 up for big-endian DMA (the channel reported big-endian
  descriptors), and then the chain builder stored its flags and count as a byte and a halfword at big-endian offsets.
- The PROM reached its menu and never autobooted: `pon_morediags` returned 0x200, the SCSI self-test. Every inquiry
  went to id 0, the host, because the test loads a number's low byte at offset 3 of the word that holds it.
- With that fixed, ids 1 and 3 to 7 still failed with "command timeout": the driver's 3 selection retries were stored
  as the bytes 0 0 0 3 and read back as 0x03000000.

Then the PROM autoboots, `nt_start` enters the layer (`entered from the PROM: layer 78756 bytes, RAM 256 MiB from its
banks`), the loader runs `Windy HAL (IP24 Indy)` and NT 4.0 SP1 comes up to the logon dialog, and after logon to the
desktop. The guest's own report gives `System: SGI-IP22`, `MIPS-R4400`, 1 processor, newport at 1280 x 1024 x 256.
`bootcheck verify` of `indy-desktop` passes on that run once its marker for `ip22/prom`'s hand-over line is removed.
The run was driven by hand-built steps, not by a check in `tools/bootcheck`, so nothing keeps it working.

![the desktop](recomp-indy/le-nt-desktop-20261230.png)

The big-endian image of the same units boots IRIX to `indy-6522 console login:`.

Seen and not fixed:

- The graphical menu ignores the keyboard. The translation of the keyboard and mouse strategy routine (0xbfc20e84)
  lost SGI's jump table on the function code, and the check rates it `differs`; the driver then sends Set LEDs without
  end. Autoboot does not pass through the menu.
- The two new rules for big-endian byte places see only constant addresses and literal stores. A pointer built at run
  time that reads part of a word is still wrong on a little-endian CPU.
- Not listened to: the boot sounds, some of whose ranges chips now types as bytes. Not run: hardware, QEMU.

## 2026-12-30: a boot check for the translated image

`indy-translated-desktop` passed once on iris `v2026.12.29`. It takes the image from `IP24_TRANSLATED_IMAGE`. This one
was built fresh: units of `r35` taken as passing, facts of chips `81d9b0a4b874`, `--trap-missing` (three routines
trap), and `ip22chain` with `FEATURES=,newport` through `--layer`. Its screens and guest facts are `indy-desktop`'s:
identifier `SGI-IP22`, `MIPS-R4400`, 1 processor, build 1381, Service Pack 1, uniprocessor. The kept Setup disk on the
bench had another key, so `indy-setup` ran first and passed, on a private disk directory.

[Serial log](recomp-indy/indy-translated-desktop-20261230.boot.txt).

![the desktop](recomp-indy/indy-translated-desktop-20261230.png)

## 2026-12-30: one command builds the image from a stock PROM

[`tools/recomp-image/build-image`](../../recomp/README.md#the-translated-indy-prom-in-one-command) runs the pipeline and
the link itself: sgi-retools `48c3b1507756`, chips `81d9b0a4b874` for both the units and the link, `--diagnostic`. Of
1188 units, 994 pass the check without recorded calls, 17 pass as far as neither returns, 59 differ and 118 are
unchecked; all are taken as passing, and `sysinit_bfc00624`, `PowerDown` and `halt_baddata` trap.

Two builds into separate directories with `SHOJI_CACHE=off` gave the same 524,288 bytes, sha256
`8c184aebf55bf6c8c8b7d2a7542e9d22cc435651861bed1e0d19442d34ad28e1` (`test_reproducible`, 53 minutes for both). An
earlier build with sgi-retools `a3798f4` also passed the check below.

`indy-translated-desktop` passed on that image, iris `v2026.12.29`, from a Setup disk made in the same run.
[Serial log](recomp-indy/build-image-20261230.boot.txt).

![the desktop](recomp-indy/build-image-desktop-20261230.png)

The PROM's System Maintenance menu was not reached, so Start System from it is untested. The keyboard routine
0xbfc20e84 passes the check with this sgi-retools. With `AutoLoad=N` in battery RAM, serial or graphics console, the
PROM stops on the trap for `sysinit_bfc00624` (`shoji: exception 00000024 bfc094e8 bf46a07c`). With `AutoLoad=Y` and a
graphics console, Escapes sent during "Starting up the system..." did not stop NT from starting; why was not found.

## 2026-12-31: the menu comes up with AutoLoad=N

With sgi-retools `c67454d` and chips `81d9b0a4b874` the big-endian image draws the menu and command monitor like SGI's (serial and graphics, iris); little-endian works on serial, but its graphics menu lacks the background, icons and monitor text. `indy-translated-irix` and `indy-translated-desktop` pass. Both images are diagnostic: 109 of 1191 units are taken as passing and `halt_baddata` traps.

## 2026-12-31: the little-endian menu's colours, and the delays

Built from the same pins (sgi-retools `c67454d`, chips `81d9b0a4b874`), run on iris `v2026.12.31`. Every image here is a
diagnostic image, not a verified PROM: 112 of 1,191 units are taken as passing and `halt_baddata` traps.

Fixed:

- The runtime moved a little-endian CPU's byte and halfword accesses to the other lane in the HPC3 but not in the GIO
  slots, so Newport's colour map indexes were lost. The little-endian menu now has its background and the icons' frames
  and colours. 7,125 pixels still differ from SGI's: the icons' shapes have their 16-pixel halves swapped, because the
  facts type the bitmaps as words, and the yellow company line is garbled, whose table is not identified.
- `counter_delay` took four instructions a pass against three in `delay_us`, so a big-endian image's delays ran about a
  quarter short. Both are now three. In a little-endian image it also ran from the uncached flash while `delay_us` ran
  from cached RAM; it is now linked beside it. No boot showed either, and nothing was timed on hardware.

Checks:

- `indy-translated-irix`, sha256 `685fddf855a6b617e0e88371935df207ff9b89cbc1032dc1ddc2c101929e4411`: ok,
  [serial](recomp-indy/gio-lanes-irix-20261231.boot.txt).
- `indy-translated-desktop`, sha256 `a449cd98724c5e2c1c655b6ddf7c3829c3214c5b12e8a200a1e5a484f5e4d537`: ok,
  [serial](recomp-indy/gio-lanes-desktop-20261231.boot.txt).

![the desktop](recomp-indy/gio-lanes-desktop-20261231.png)

With `AutoLoad=N`, Start System from the serial menu boots IRIX on the big-endian image with the same console text as
SGI's. On the little-endian one it enters the NT layer, which stopped at `nothing to boot`, as the disk was IRIX's.

Open:

- The mouse cursor is missing in both byte orders. `Ng1RegisterInit` (0xbfc18f10) reads the VC2's display control after
  it has left read mode, where SGI's reads it before. With that one read moved in a throwaway big-endian image the cursor
  followed the mouse, but it still did not show until the first movement.
- `init` at the command monitor stops in an exception in both byte orders; SGI's goes back to the menu. The facts have no
  pointer for its entry, 0xbfc007ec.
- The firmware vector's PowerDown, Restart, Reboot and EnterInteractiveMode entries still hold SGI's addresses. The
  pinned facts are unsure of the last and have no pointer for the others. Not called in a boot.
- The CP0 Count calibration for older boards (0xbfc31594) lost both reads of Count in translation and returns 0.
