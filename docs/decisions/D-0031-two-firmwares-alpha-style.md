# D-0031: Two firmwares, Alpha-style, on every machine whose PROM can be reflashed in place

- Date: 2026-11-26
- Decided by: owner
- Status: in force, amended 2026-11-28 (space by tuned LZMA, elite packers where measured) and twice on 2026-11-27: the little-endian firmware is a build of SGI's rebuilt PROM, not a thin NT console, and the owner's review of the dual-boot image settled how it fits (see the amendments at the end). Nothing built beyond what the chain loader already does on QEMU and a first packed IP27 image
- Amended on 2026-12-03 by [D-0039](D-0039-os-type.md): `os_type` replaces the `boot ... nt` switch and the Return to IRIX item as the user's control

## Context

The chain loader of D-0020 boots a big-endian shim from a volume header. The shim writes a dual-order boot block, clears bit 15 of the mode word and resets. Setting bit 15 again for the way back to IRIX needs an erase of the sector with the reset code, and the first design left it as a separate step. D-0021 meant one image holding a big-endian build and a little-endian build of SGI's PROM. That image has no room on the Origin 200 and 2000, and it needs a little-endian rebuild of the whole PROM that NT does not need: NT needs only the ARC layer and the machine's set-up code that `ntarc` already carries.

DEC's Alpha machines solved the same problem with two firmwares: SRM for the Unix side and AlphaBIOS for NT, one chosen by a stored setting, and each can start the other.

## Decision

On every machine whose PROM is reflashed in place, which is the Origin and Onyx families on the IP27 and IP35 boards (Origin 200, 2000, 300, 350, the Fuel and Tezro), the target is two firmwares in one flash:

- A small start-up block runs in either byte order. It is the dual-order boot block and stub of the chain loader.
- SGI's big-endian PROM runs when the CPU comes up big-endian. This is SGI's own binary until our rebuild replaces it.
- Our little-endian NT console (`ntarc`'s front-end and layer) runs when the CPU comes up little-endian.
- The stored byte-order setting, the mode word at `+0x64`, bit 15, picks which one runs after a cold reset.
- The shim is the installer, run once from disk, like Alpha's firmware-update floppy. The first install rewrites the start-up sector and, on the IP35 family, programs the console and a copy of the stock sector into the free tail. The Origin 200 and 2000 first need the rebuilt, compressed PROM ([ip27-compressed-prom](../designs/ip27-compressed-prom.md)).
- SGI's prompt gets a `boot ... nt` switch and the NT console gets a Return to IRIX menu item. Each flips the setting and resets once.
- Ordinary boots never write flash. A switch costs one reset. IRIX to NT clears bit 15 and is program-only. NT to IRIX sets it and erases one sector (D-0032).

The Indy and the O2 are unchanged: their route is a socketed chip and a CPU module, and D-0021 and D-0022 stand for them.

## Replaces

- D-0021, for the reflashable machines: no little-endian build of SGI's PROM, no two builds in one compressed image. The monitor-in-the-big-endian-half rule goes with it, because the big-endian PROM is simply the whole of SGI's PROM. The compression rule stays, because the Origin 200 and 2000 still need it for room.
- D-0022, in part: the setting is still the latch itself and never a stored copy, but on these machines the user's control is the `boot ... nt` switch and the menu item, not a `setenv` variable. The variable stays the surface on the O2 and the Indy.
- The shim's separate `commit` boot of chain-load: install and switch are one program run from either side, and the install is no longer two boots.
- The RAM-staging route on the Origin 200 and 2000 stays only as the proving route until the compressed PROM exists. It is not the target.

## Alternatives rejected

- One image with both builds of the PROM (D-0021): needs a little-endian rebuild NT does not use, and has no room on the IP27 with the rest.
- A stored OS variable the start-up code reads: it can disagree with the latch (D-0022).
- Clearing bit 15 on every NT boot and setting it on every IRIX boot: writes flash on ordinary boots.

## Consequences

- The Origin 300 family fits today: 620,888 bytes are free in the code area and the console is 72,932 (chain-load section 3.3).
- The Origin 200 and 2000 have 8,752 bytes free. The target waits on the rebuilt, compressed IP27 PROM, whose first install is a full reflash of the code area, not one sector. D-0032 says what that does to the risk.
- Every switch from NT to IRIX is a sector erase, not only the install.
- The `boot ... nt` form is open: a stock PROM has no such switch, so on a stock PROM it can only be a volume-header program named `nt`, and on our rebuilt PROM it can be native. The owner picks.
- SGI's `setmodebits` refuses the Fuel's board class. That does not stop our own routine, but whether the Fuel's reset order allows the model is unread, and its chain stops at NT's kernel banner on QEMU for an unrelated reason (ip35-family section 10).

## What settles the unknowns

- That the node replays the mode word at a cold reset (inferred): a hardware run, or the Hub and Bedrock specification. QEMU models it (D-0025).
- Whether the lane reading lets one block run in both orders: the QEMU change in chain-load section 3.2, then hardware.
- Whether IRIX and the IO6 monitor ever enter the vector slots the block replaces: an IRIX boot under the installed block (not run).
- The Origin 200 and 2000 size budget: the first proof in [ip27-compressed-prom](../designs/ip27-compressed-prom.md#7-the-smallest-first-proof).

## Links

- [chain-load](../designs/chain-load.md)
- [authentic-firmware section 11](../designs/authentic-firmware.md#11-two-firmwares-in-one-flash)
- [ip27-compressed-prom](../designs/ip27-compressed-prom.md)
- [D-0020](D-0020-firmware-order-ruling-27.md), [D-0021](D-0021-one-image-dual-boot.md), [D-0022](D-0022-os-choice-is-the-latch.md), [D-0032](D-0032-flash-erase-safety.md)

## Amendment 2026-11-27: the little-endian firmware is a build of SGI's PROM

Decided by: owner.

### What changed

The two-firmware shape stands. The little-endian half changes from a thin NT console to our rebuilt SGI PROM compiled little-endian, with every feature of SGI's: the same menus, command monitor, `hinv`, environment, boot screen and diagnostics. It looks and feels like the SGI PROM running in little-endian mode. NT is one more thing it boots.

| | Decision of 2026-11-26 | Now |
|---|---|---|
| Little-endian firmware | a thin NT console: the ARC stage's front-end and layer, 72,932 bytes on the Origin 200 | the rebuilt SGI PROM built little-endian, the ARC services linked in as a library. It alone carries the "powered" badge ([D-0027](D-0027-boot-badge-variant-7.md)), so the user sees which side booted |
| Big-endian firmware | SGI's PROM until our rebuild replaces it | the same rebuilt PROM built big-endian, identical to stock, with nothing added to its screen; SGI's stock PROM until the rebuild is complete |
| Single image | none: "no little-endian build of SGI's PROM" | one image, the same source built twice and stored compressed |
| ARC stage and devarc | proving tools that retire machine by machine | kept as the bring-up and diagnostics tool for new machines and for diagnosis, never a route |
| Unchanged | the start-up block, the mode word as the only state, the shim as one-time installer, a switch command in each firmware and one reset per switch, [D-0032](D-0032-flash-erase-safety.md) | |

The ARC services are one library (crate name pending the owner, proposed `arc`; today `crates/ntarc`). Each little-endian PROM links it, the bring-up tool is built on it, and the Visual Workstation loader takes its disk readers. The standalone stages fold into `devarc`, which keeps its name and drops the `ntarc` name. That refactor is designed once, in [authentic-firmware section 4](../designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool), and done when the name is settled.

### Why

The owner wants the little-endian side to look and feel exactly like SGI's PROM: in effect a little-endian recompile of the IRIX PROM. Someone who switches to NT sees the PROM they know, not a different menu, and one source built twice keeps the two sides alike.

### What it supersedes

- This record's decision bullets on the NT console, and the first bullet of "Replaces": there is a little-endian build of SGI's PROM after all, and D-0021's one-image rule (the same source built twice, compressed) applies on the reflashable machines too. D-0021's rule that the little-endian half carries no base I/O monitor is open again; see the cost below.
- [D-0020](D-0020-firmware-order-ruling-27.md) and [D-0002](D-0002-emulator-first-and-devarc.md) on retiring the reset-vector stage and devarc.
- [D-0019](D-0019-authentic-firmware-ladder.md): the ladder is the final route on every machine, not a later rung. Until a machine's rebuild is complete its working route is the one it has today.

### What it costs

- A machine reaches the final route only when its rebuild is complete, and the little-endian build needs every function the PROM runs as source, not only the ones a comparison reaches. Status from [prom-rebuilds](../plans/prom-rebuilds.md), 2026-11-27:

| Machine | Rebuild now | Route until then |
|---|---|---|
| Origin 200, 2000 | CPU PROM identical to stock to its last console line (slices 2 to 6; all 433 functions slice 6 runs are in our sources, 30 as assembly equal to SGI's bytes). Compressed layout proven on a hybrid. Base I/O PROM not started | stock PROM, chain loader and the ARC stage, on QEMU |
| Origin 300, 350, Fuel, Tezro | 155 functions rebuilt, slices 1 and 2 captured, 164 slice 2 functions left | the same |
| Indy, Indigo2 | slice 1 started: 107 IP24 functions rebuilt | stock PROM on a modified chip, stub and ARC stage, on iris |
| O2 | big-endian 91 of 91 modules (the 91st is dead code, checked under Unicorn only); little-endian built with the ARC layer inside, at the desktop on the R5000 and R10000 modules | the final route's little-endian half already runs; the switch is the module |
| Octane, Octane2 | slice 1 complete (193 functions of 1,766 rebuilt) | the ARC stage at the reset vector, emulator only |
| Indigo | not started | none |

- Sizes change. The console figures (72,932 bytes; 620,888 free on the IP35 family) are no longer the budget, because the little-endian half is a whole PROM. IP27 estimate in [ip27-compressed-prom](../designs/ip27-compressed-prom.md): about 797,000 bytes of 917,504 with LZMA and no monitor in the little-endian half, and over the part by about 148,000 if it carries its own base I/O monitor. The IP35 family no longer fits "today": the little-endian half alone does not fit the free 620,888 bytes, so both halves are stored compressed (estimate, not measured).
- On the IP27 and IP35 the PROM's menu and command monitor live in the nested base I/O PROM, which is not started. "Every feature" therefore waits on that rebuild, and on a size answer for a second copy of it.
- NT boots through SGI's whole start-up path on the Origins, memory test included, unless the little-endian build skips it by a mark ([authentic-firmware 12.3](../designs/authentic-firmware.md#123-fast-paths-per-machine)). The console skipped it. The stock path is 1,071 million model instructions to the IP27 CPU PROM's last line (a model count, not time).
- The `boot ... nt` question stays open, and the little-endian PROM's switch command is named by the owner.

### What settles the unknowns

- Whether the little-endian half carries its own base I/O monitor, and how the IP27 fits it: the base I/O rebuild's size ([ip27-compressed-prom](../designs/ip27-compressed-prom.md#6-order-of-work), step 4).
- The little-endian build's real size: a build of it, per machine.

## Amendment 2026-11-27, second review of the dual-boot image

Decided by: owner, reviewing [dual-boot-image](../designs/dual-boot-image.md) on the same day. The first amendment left two things open: whether the little-endian half carries its own base I/O monitor, and how the IP27 fits it. This one closes both.

### What changed

1. **No MIPS interpreter.** The little-endian monitor is compiled from our own rebuild. The IP27 base I/O (IO6) monitor rebuild is the next IP27 PROM job. A byte-order-neutral bytecode for the monitor's logic is evaluated as an option, not decided ([dual-boot-image section 6](../designs/dual-boot-image.md#6-a-bytecode-monitor-the-elite-option)).
2. **The base I/O card's flash is not spare space.** Its flash operations work from both modes: IRIX's flash tools and the PROM's own flash commands on the big-endian side, the same PROM commands on the little-endian side, and whatever updater NT needs. Nothing of ours is stored on the card. Everything fits in node flash.
3. **Our bytes.** The IP27 CPU PROM is our rebuild. The base I/O monitor is SGI's gzip stream until its rebuild lands, and regenerating SGI's gzip at unpack is only the interim trick. Once the monitor is rebuilt it is ours, stored and compressed however we like.
4. **The Indy fits without a larger part.** Its PROM runs its early code in place from flash, so it is relinked to keep only the minimal early code raw and run the rest from RAM.
5. **Any space technique is allowed**, ranked by bytes saved and marked measured or estimate: one LZMA stream with the little-endian half delta-compressed against the big-endian half, both halves built with the same settings, procedural boot art, generated tables, a shared string dictionary, overlays, byte-order-neutral data stored once, tuned LZMA settings, minimal raw early code, and the embedded and demoscene techniques that fit.
6. **No visible decode delay.** Unpack only the half being booted, a fast LZ4 codec for start-up-critical parts and LZMA for the bulk, lazy overlay unpacking, and the unpacked image kept in RAM across warm resets.
7. **No dropping code the machine never runs**, for now.

### What it supersedes

- The first amendment's open question: the little-endian half does carry its own base I/O monitor, compiled. [D-0021](D-0021-one-image-dual-boot.md)'s rule that the monitor stays in the big-endian half is gone for good.
- The first version of the design's recommended interpreter on the Origin 200, its storage of the little-endian monitor in the Origin 2000's base I/O card, and its trimming proposal.
- The first amendment's size line ("over the part by about 148,000 if it carries its own base I/O monitor"). The IP27 now fits with the monitor on the node when both halves are built alike, with 87,211 to 93,211 bytes free, and not when they differ (-3,939 at the O2's measured ratio for different optimisation levels). The old Origin 2000 figure of 196,871 bytes free was for a monitor on the card and no longer applies.

### Consequences

- The IO6 rebuild is the next IP27 PROM job after slice 6's remaining functions. Its size is bounded: with both halves built alike a rebuilt monitor can grow about 22 percent in compressed size before the code area is full, and about 0.4 percent if the halves share only as much as the O2's as-built pair.
- The big-endian half keeps SGI's monitor behaviour. On a card-equipped Origin 2000 it runs the card's monitor, as SGI's PROM does. The little-endian half always runs its own from node flash.
- The Indy and Indigo2 fit 512 KiB only with both halves our rebuild built alike, so the Indy's rebuild is on the dual image's path.

### What settles the unknowns

- Whether the finished IP27 rebuilds reach the ratio the O2 shows when both halves are built alike: a little-endian build of the IP27 PROM, then the pair measurement in [dual-boot-image](../designs/dual-boot-image.md#11-unknowns-and-what-settles-them).
- Whether decode meets the no-visible-delay budget: instruction counts per console step from the capture comparison, first on the O2.
- Whether the little-endian side's flash commands for the base I/O card work against the card's flash model, and whether NT needs its own updater.

## Amendment 2026-11-28: space by tuned LZMA, elite packers where they win

Decided by: owner.

1. All our own code is stored in tuned LZMA. Regenerating SGI's gzip stream at unpack was an interim step and goes once our rebuilt parts replace it.
2. The elite packers are adopted where a measurement shows they win on our images. The comparison will be in `docs/research/elite-packers.md`, which has not landed. Until it does, the packer is LZMA.

### Consequences

- The sizes in the amendments above stay estimates until a measured build replaces them.
- Choosing a packer is a measured decision, not a preference: a packer that loses on the measurement is not adopted.
