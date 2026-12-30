# Indy firmware: the PROM hook, and what the ARC stage must provide

Firmware route (owner direction 2026-11-26): this is the pattern the other machines' chain loader
([chain-load](chain-load.md)) generalises. The hook is the image of a modified PROM chip (amended ruling 11 allows a programmed
chip), and iris loads that image as its PROM. The rest of this note is written as the patch-at-load form it was built in.

The hook, the stub and the layer's stage build described here are removed; the Indy and Indigo2 start from the little-endian PROM
(`ip22/prom`). The rest is the record of that route.

Status: the hook and its loader option were built and tested on iris, and the product ARC stage
([devarc](../../devarc/README.md)) starts the Indy behind it with devarc absent. The Indy half of
the product ARC stage's acceptance is met on iris (10 of 10 boots, a restart from NT's Start menu back to logon, a boot variable set by
NT surviving it; [acceptance](#acceptance-of-the-arc-stage-on-the-indy)). Nothing here has run on hardware. This note is
the hand-off and the record of what the stage does for each point. Ratings follow the replan's scale: established,
observed (in iris, not hardware), software expectation, inferred, approximation, unknown. Every "observed" below is
a result of the iris model.

## What exists

| Piece | Where | State |
|---|---|---|
| `prom_patch` option (`--prom-patch`), hash-pinned | iris `spike/indy-prom-hook` (`src/dev/prom_patch.rs`) | built, 6 unit tests; no longer used: `devarc/run-iris.py` loads the chip image below as the ordinary `prom` |
| The hook and its patch file | `chainload/ip22/src/hook.rs`, `chainload/ip22/mkpatch.sh` | built, 5 host tests under Unicorn (`chainload/ip22/test_hook.py`, run by `tools/build check`) |
| The chip image | `chainload/ip22/mkchip.py` | built, 5 host tests on synthetic images; writes the patched image from the user's PROM after a SHA-256 check. Whether the stock PROM tests a checksum and which flash part holds the image are unknown |
| Big-endian stub and layer | `chainload/ip22/src/stub.rs`, `devarc/src/board/ip22.rs` | removed |

The option takes a file of `offset word` lines headed by `prom-blake3 <hash>`. iris refuses any PROM image
that hashes differently, before storing a word, so a patch cannot land on the wrong PROM. The patch for the
IP24 5.3 Rev B10 PROM (blake3 `08712626...bb7c5`, sha256 `333a0b2e...86ae`) is 25 words: one at image offset
`0x3f4`, where the reset path calls the PROM's byte-order flip routine, now a jump into the image's free area
at `0xbfc7fa00`, plus a 24-word hook there. The file holds only words we wrote, no PROM bytes. Setting the
option also turns on iris's little-endian lane mirror.

The hook runs when the CPU comes out of reset little-endian (the stock reset path would flip it back):

- If the hand-off block is in RAM (magic `0x1e11f00d` at physical `0x60000`), it loads `a0`-`a2`, `sp`, `ra`
  and Status from the block and jumps to the entry address in it.
- If not, it calls the stock flip routine and continues the stock path. It writes no device register.

## Why F stops at the hook

After the PROM's flip the CPU is little-endian and every callable piece of the PROM is big-endian code, so
nothing in ROM serves the firmware calls NT's loaders make (`osloader` makes 13 of them in the Jazz trace). The
stock PROM also reads only SGI volume headers, not the FAT and ISO 9660 volumes NT's loaders open, and its
calls differ from ARC 1.2 in the ways [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md) lists. Whatever answers
those calls after the flip is the ARC stage, so "logon with devarc absent" and "the product ARC stage done on the Indy"
are the same condition. The hook only gets a little-endian program running under the stock PROM.

## What the ARC stage must provide on the Indy

1. **A first stage under the stock PROM.** The PROM runs only what it loads from a volume header, typed
   as `boot -f dksc(0,1,8)stub` or set as the autoboot file. The stub (big-endian, runs from RAM) is the
   only place the PROM's ARCS is still callable, so everything that needs it happens there: reading the
   second-stage files, the `scsihostid` and `console` variables, and the memory banks. Staged images are
   written at their final physical address plus the old bank base, and the MEMCFG write that moves the bank to
   physical 0 puts them in place. Memory is doubleword-invariant, so the stub turns each staged file into a
   little-endian image doubleword by doubleword (the words trade places as well as their bytes) and stores each
   hand-off word in the slot the hook's little-endian load reads ([design 3](windy-nt-platform.md#3-byte-order-and-ip22hw)).
2. **The entry contract the hook implements.** Hand-off block at physical `0x60000`, nine words: magic, entry,
   `a0`, `a1`, `a2`, `sp`, Status, `ra`, `scsihostid`. The layer is linked at physical `0x20000`, KSEG1 entry
   `0xa0020000`. The block, the restart marker and the boot variables live in a FirmwarePermanent page the ARC
   memory list reports (devarc: `0x20000` to `0x64000`). The CPU arrives little-endian with the
   Status word from the block (CU1, interrupts off, BEV clear), so the stage must put exception handlers in RAM
   before anything can fault. Caches are as the PROM left them and the MC is set for four banks of 128, 128,
   128 and 64 MiB with one at physical 0. The stage must initialise caches and the TLB itself (inferred,
   [design 7.2](windy-nt-platform.md#72-the-hand-off)); devarc's layer does, and prints what it did.
3. **The ARC call set of [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md) section 3**: the 19 vector entries
   `osloader`, `setupldr` and `arcinst` call, plus Load, Invoke, Execute and a working Restart; FAT, ISO 9660
   and MBR partition reading; ARC 1.2 memory-descriptor numbering; console FileIDs 0 and 1; the colour and
   `0x9b` input conventions.
4. **A disk path of its own.** devarc reads a RAM disk staged by the stub, so its `osloader` never touches
   SCSI. A product stage must read `scsi(0)disk(N)rdisk(0)partition(M)` itself after the flip, with a polled
   WD33C93A reader on HPC3 DMA, 512-byte sectors (2048 for the CD), because the stub cannot stage a whole disk.
   The repository's `wdhpc3` miniport is the nearest existing code. iris already serves a CD at SCSI id 4;
   which block size the PROM leaves it in is unknown.
5. **A real Indy configuration tree.** devarc's (printed at start-up) has `SGI-IP22`, an R4400 with a type-7
   secondary-cache node, a WD33C93 adapter with a disk, `pckbd`, `pcms` and the SCC, and a Newport display under
   the multifunction adapter. D must build the same shape from the machine it runs on (cache size from the
   CPU-config EEPROM word 17, disks found by probing, display present or not), not from constants. The
   PROM's own tree is big-endian and unreachable after the flip, so D's tree is its own (the strings the real
   PROM prints for peripherals are unknown, risk 6 in the design).
6. **One environment store, seeded and persistent across a restart.** The replan's model: an NT block in a
   FirmwarePermanent page, seeded from a file on the volume-header disk, never written into the PROM's own
   NVRAM block; a `WR_ST` restart keeps RAM, a power cycle returns to the seed. devarc's page at
   `0x61000` already survives a restart. D has to define the block's layout (magic, size, checksum) because the
   HAL's `HalSetEnvironmentVariable` writes the same page. D defined it (`arcfw::env::NvBlock`) and the HAL shares
   that code.
7. **Both ways out.** `WR_ST` (Restart, Reboot) re-enters the layer through the hook: observed in iris, where a
   `WR_ST` written from the monitor to a running layer printed its banner a second time. The stage must leave
   the marker valid and reset its own state on entry. `SIN` (return to the PROM) is a full reset with the
   EEPROM possibly still little-endian; in iris it hard-resets the machine and the PROM's POST ran with no
   re-entry (observed), but on hardware, if RAM and the EEPROM survive `SIN`, the hook finds the marker and
   starts the layer again instead of the PROM (unknown). `return_to_prom` in the HAL does not clear the magic
   today. After a plain power cycle RAM holds no marker and the hook runs the stock flip: the PROM turns the
   EEPROM back to big-endian and starts normally (observed in iris, divergence 3).
8. **A single-bank Indy.** The stub's remap assumes four banks; with one, its code and stack disappear at the
   MEMCFG write ([design 7.2](windy-nt-platform.md#72-the-hand-off)). D's first stage must handle it or
   refuse the machine.

## What the ntarc stage does about the eight points

Observed in iris `spike/indy-prom-hook` (`10b8fad0f`), one boot of `tools/bootcheck/boot indy-desktop`
([log](../notebooks/windy/indy-desktop-ntarc.boot.txt), [desktop](../notebooks/windy/indy-desktop-ntarc.png)).

| # | Point | State |
|---|---|---|
| 1 | A first stage under the stock PROM | done: `chainload/ip22`, built without its `ramdisk` feature, stages the layer and the environment seed `ntenv`, with no RAM disk |
| 2 | The entry contract | done: the layer is the hook's entry, its stack, Status and exception handlers as the note says; it initialises caches and the TLB itself |
| 3 | The ARC call set | done and unit-tested on the host (`crates/arcfw`); `setupldr` and the CD path are tested only against the NT CD's file system, not run |
| 4 | A disk path of its own | done: targets are probed with the WD33C93A and read through the HPC3's DMA channel, by the controller code the NT miniport uses, 512-byte sectors; a CD at id 4 is not exercised |
| 5 | A real tree | partly: the disks and CD-ROMs come from probing; the primary caches are the model's 16 KiB with 16-byte lines, the secondary cache is the model's 1 MiB (EEPROM word 17 is not decoded), and the display node is a build option |
| 6 | One environment store | done: the NT block, in a firmware-permanent page after the hand-off block, seeded from `ntenv`. The Indy HAL's `HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` read and write the same page through `arcfw::env`; the page's address comes from the platform words on the system node. NT's `NtSetSystemEnvironmentValue` reached it, and the value was read again after a restart |
| 7 | Both ways out | `Restart` and `Reboot` from NT: done. The HAL's `HalReturnToFirmware` writes `WR_ST`, the hook re-enters the stage through the hand-off block, and NT came back to logon (Start > Shut Down > Restart, 3 of 3); the stage's own `Restart` and `Reboot` calls write `WR_ST` too and have not been called. `SIN` is not handled |
| 8 | A single-bank Indy | not done |

The Indy's DMA is not cache coherent and osloader reads into KSEG0, so the stage reads the disk into an uncached buffer and copies it out
(the first run failed `Open` of `partition(1)` on a stale line).

## Acceptance of the ARC stage on the Indy

Observed in iris `spike/indy-prom-hook` (`10b8fad0f`, no iris change was needed), HAL, `newport.sys` and
`wdhpc3.sys` built from this repository, the Jazz-made NT 4.0 Workstation install (build 1381). Notebook entry and
logs: [windy notebook](../notebooks/windy.md#2026-11-24).

| F's criterion | Result |
|---|---|
| Logon, devarc absent, 10 of 10 boots | met: `tools/bootcheck/boot indy-desktop`, 10 of 10 pass the check file (marker lines, logon dialog and Start button crops); each run's volume-header disk holds only `stub`, `layer` and `ntenv`, with no RAM disk |
| `HalReturnToFirmware(Reboot)` returns to firmware and boots again | met: `tools/bootcheck/boot indy-restart`, Start > Shut Down > Restart by keystroke, NT asks for routine 3 (reboot), the HAL notes it on channel B, the stage starts again from the NT block and NT reaches the logon dialog and the desktop; 3 of 3 |
| A boot variable set from NT survives the restart | met: a native program run by the session manager in `autochk.exe`'s place sets `NTENVTEST` through `NtSetSystemEnvironmentValue` (first boot: absent, set, read back) and reads it again after the restart (3 of 3). A power cycle returns to `ntenv`: every first boot found it absent |
| A committed, rated divergence list | below |

What the check does not show: that the restart returns to the PROM (`SIN`), a one-bank machine, the IP22 PROM, a
CD at id 4, and anything on hardware.

## Divergences

What differs from SGI's firmware on the path as built. Every item exists in the Indy firmware route; those
under the stock-PROM side are in iris only.

| # | Divergence | Rating | Note |
|---|---|---|---|
| 1 | The PROM image is patched at load: one reset-path word and a 24-word hook | observed (iris) | hash-pinned; SGI's PROM bytes are never edited on disk. Hardware would need a PROM reprogram, or an EEPROM-resident equivalent that does not exist |
| 2 | The CPU starts little-endian by the PROM's own flip: EEPROM word 0 gets `0x8400` XORed and `WR_ST` fires | established (shipped PROMs); observed (iris) | the replan's byte-order table; the EEPROM stays little-endian until the next stock reset path flips it back |
| 3 | A power cycle with the EEPROM left little-endian: no marker, so the stock flip returns the machine to big-endian and the PROM menu | observed (iris, cold start with the EEPROM word set little-endian: menu reached) | hardware: unknown |
| 4 | NT starts from `boot -f dksc(0,1,8)stub` typed at the Command Monitor, or from the graphical menu's autoboot of the stub as `sash` | observed (iris) | the PROM's own boot variables are not changed |
| 5 | A 128 MiB bank sits at physical 0 and four banks are assumed (128, 128, 128, 64 MiB) | observed (iris); unknown (MC) | the MC spec gives 0 to the alias and EISA memory without saying which wins |
| 6 | `WR_ST` keeps MEMCFG and RAM, so the marker survives | observed (iris); unknown (MC) | the spec says `WR_ST` resets "most of MC". The hook does not rewrite MEMCFG: doing it before the marker check broke the stock path in iris, see below |
| 7 | iris runs a little-endian CPU with a sub-word lane mirror | approximation | the first mirror is word-invariant (byte `a^3`, words unchanged), which is right for devices and wrong for memory: the stub's staging and block layout assume doubleword-invariant memory (byte `a^7`, word `a^4`; established at specification level only, not observed on hardware; chips `cfd642ee`), so they need an iris whose memory is doubleword-invariant. DMA and device lanes in little-endian mode are inferred from the HPC and MC documents |
| 8 | The patch fits one PROM only: IP24 5.3 Rev B10 | observed | the IP22 5.3 Rev E flip routine sits at `0xbfc01f00` (design 7.2) and has no patch; the Indigo's PROM was read, not run |
| 9 | The stub runs in bank memory that its own MEMCFG write remaps under it | observed (iris, four banks); unknown (one bank) | a one-bank Indy is not handled (list item 8) |
| 10 | A boot variable survives NT's restart only because RAM does | observed (iris); unknown (hardware) | same dependence as item 6: the NT block lives in a firmware-permanent page, and a `WR_ST` that cleared RAM or MEMCFG would return the machine to the seed |
| 11 | The HAL's boot-variable calls return ESUCCESS, ENOENT (absent, or no block), ENOMEM (short buffer, full block, bad name) or EIO (no block on a set) | approximation | the statuses are ours; the 69-name HAL interface does not say what a short buffer returns. NT's `NtSetSystemEnvironmentValue` and `NtQuerySystemEnvironmentValue` worked against them in iris |
| 12 | The stub calls the stock flip from a big-endian CPU | inferred; unknown (hardware) | the flip stores `0x10000` at `0xbfa00000`, the little-endian view of CPUCTRL0, which is right on the stock path (the CPU is little-endian there) and a wrong-view access for the stub's big-endian CPU, where the register is at `0xbfa00004`. iris answers both addresses, so it hides this. The stub now stores WR_ST (with LITTLE, other bits kept) at `0xbfa00004` if the routine returns. Unknown on hardware: whether the wrong-view store restarts anyway, faults or is dropped, and the routine's EEROM access (at `0xbfa00034`, right for a big-endian CPU) is the stock one, not rewritten. Chips `cfd642ee` section 7.1, `257ea4bc` (unreviewed) section 1 |
| 13 | The layer sets the MC's LITTLE bit (CPUCTRL0 bit 18) itself | inferred | the flip clears it and no document says `WR_ST` reloads it; the write goes to the even word, which is a wrong-view access if the MC did not switch (unknown). The layer logs what it reads back |

### Finding: the hook must not write MEMCFG on the stock path

The first hook rewrote MEMCFG before it looked for the marker, on the reasoning that `WR_ST` might reset it.
Its stock-path fallback had never run. Run from a little-endian cold start with no marker, the machine
never reached the PROM menu: with the hook writing MEMCFG0 to any bank placement and then back to 0, the PROM's
POST stopped after the first bus error of its slot probe, with the CPU at an address in no bank
(`0x878745a0`) and Cause reading reserved instruction (state read from iris's monitor); no serial output
followed in 75 s. A hook that writes nothing reaches the menu, as does one that writes only 0 to MEMCFG0. The cause is
somewhere in iris's bank remap after a placement is set and cleared before POST; it is not diagnosed. The
PROM's POST itself writes MEMCFG0 = 0 first (observed in iris), so the failure may be an iris artefact; the hook as shipped writes no device
registers, so nothing depends on it. If `WR_ST` does reset MEMCFG on hardware the hand-off fails visibly (the PROM menu comes
back), which is the safer failure. Settle by running an Indy, or a second MC document.
