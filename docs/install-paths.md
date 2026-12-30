# Every way to install NT 4.0 on these machines

Two things decide how NT gets onto a machine: **how the machine's firmware reaches Microsoft's boot loader on the install CD** (the firmware route), and **what is on the CD and the disk when Setup runs** (the install media). They combine freely, so this page lists each on its own and then says which combinations have run, per machine family.

Everything here runs in emulation (QEMU's `sgi-origami` branch, and iris for the Indy and Indigo2). Nothing has run on a real machine. Microsoft's files are never in this repository: every route starts from a Microsoft Windows NT 4.0 Workstation ISO for MIPS (build 1381, Service Pack 1) that you supply, and builds what it needs from it.

## The install media

### 1. The SGI CD, attended

`tools/sgimkiso --machine ipNN --nt-iso NTWKS40A.iso --drivers BUILT -o ipNN.iso` builds the SGI CD for an IP family from the Microsoft NT 4.0 ISO. It does what SGI did for its own NT 4.0 CD for the Visual Workstation ([the research note](research/sgi-oem-cd.md), [the media reference](research/nt4-setup-media-reference.md)): it edits Microsoft's Setup files in place and adds our HAL and drivers under `\MIPS`.

| Setup file | What the SGI CD changes |
|---|---|
| `TXTSETUP.SIF` | adds our computer type and HAL, display, SCSI, keyboard and pointer entries, each run of added lines marked `; sgimkiso` |
| `LAYOUT.INF`, `DOSNET.INF` | adds a line for each of our files |
| `SYSTEM` (the registry hive Setup copies to the new system) | adds a service key for each of our display drivers, with its `Device0` settings |
| `DISPLAY.IN_` | replaced by a plain `DISPLAY.INF` with a section for each of our display drivers |

Boot the machine from the CD with an empty disk. The firmware starts `arcinst` (Microsoft's partitioner), then text mode, which picks our computer type and HAL by itself from what the firmware reports, then GUI mode, which asks its usual questions and finds our display driver registered. The first boot's `cmdlines.txt` installs the display's OpenGL driver and the family's audio driver. There is no floppy, no answer file, no `OemPreinstall` and no firmware that copies Setup files.

- **Pros.** It is what a user at the keyboard does, and what a vendor CD of the period was. No second disk, no host-side disk preparation. One CD per IP family, and Setup finds the machine, its display and its processor count by itself. Every Microsoft file on it is byte for byte Microsoft's, apart from the five above.
- **Cons.** The user answers about a dozen wizard pages and the partitioner's menus. It cannot be unattended on a blank disk: text mode with an answer file needs a local source on the disk that `arcinst` cannot stage ([the probe](research/setup-unattended-probe.md)), and an answer file with no `[data]` section stops GUI mode at once. The network page lists the Ethernet adapter instead of detecting it (the adapter's `OEMNADxx.INF` is on the CD, as Microsoft's own adapter scripts are), so the user picks it from that list.
- **Status.** Runs to the desktop on the O2 (`o2-blank-iso-setup`), the Indy (`indy-blank-iso-setup`), the Origin 200 (`origin200-blank-iso-setup`), the Origin 300 (`origin300-blank-iso-setup`), the Origin 350, the Tezro and the Onyx 350 (`origin350-`, `tezro-` and `onyx350-blank-iso-setup`), on the Indigo2 with a Newport and with an Express board (`indigo2-newport-blank-iso-setup`, `indigo2-express-blank-iso-setup`), and with a display board and no VGA card on the Origin 2000, Onyx2, Origin 200, Fuel, Tezro and Onyx 350 (`origin2000-impact-`, `onyx2-`, `rad4-`, `fuel-vpro-`, `tezro-vpro-`, `onyx350-vpro-` and `onyx350-kona-blank-iso-setup`). The Indigo2 with an IMPACT board runs too (`indigo2-impact-blank-iso-setup`), on the emulator only. See the table below.

### 2. The SGI CD with a prepared disk, unattended

The same CD, built with `--disk DISK.raw`, plus a disk the tool writes with the layout `arcinst` and `winnt` leave behind: a 6 MB system partition, a D: that holds the CD's `\MIPS` and our `$OEM$` tree as the local source. The CD then carries an answer file (`WINNT.SIF`) and the `$OEM$` tree (`TXTSETUP.OEM`, extra INF files), so text mode and GUI mode run without a key, the Administrator password is empty, and the installed system logs on by itself.

- **Pros.** Nothing to type, so it is the bench's route. It installs the extras (OpenGL driver, serial and network drivers) and sets the display mode. Its result is repeatable.
- **Cons.** It needs the prepared disk, so a user has to run our tool against a disk image first; a real machine would need that disk written by something other than `arcinst`. It is not what a Microsoft or SGI CD does.
- **Status.** This is what the `*-iso-setup` checks run, one for each machine that has a bench (the list is in [the tool's README](../tools/sgimkiso/README.md#proofs)). The edits of route 1 are on this CD as well, so its display driver comes from the hive as well as from the answer file.

### 3. The prepared-disk route

The earlier route, still used by the plain `*-setup` checks: `tools/ntsetup/prepare` builds the disk (layout, local source, `$OEM$` tree) and an install CD from the Microsoft CD and the machine's driver set, with the same unattended answer file. The CD's Setup files are Microsoft's untouched, so the HAL and display come in through the answer file's `OemPreinstall` and the OEM tree, not from the CD.

- **Pros.** It is the most exercised route: every machine in the bench has a check for it.
- **Cons.** It is unattended only, needs the prepared disk, and is nothing a real user could do.
- **Status.** Passes for the machines in [the release table](release/features.md); [the design](designs/setup-media-and-disks.md) has the details.

## The firmware routes

Setup starts from the CD because the firmware finds no NT system on the disk and starts `\mips\setupldr` from the CD. What the firmware is differs by machine:

| Route | What it is | Machines | Pros | Cons |
|---|---|---|---|---|
| Bring-up firmware | `devarc`, a firmware stage built from this repository that does what SGI's PROM does (initialises the board, builds the ARC tree) and starts Microsoft's loader. It runs the stage as the machine's firmware. | Origin 200 and 2000, Origin 300 family (installs); O2 (blank-disk SGI CD only); Indy (`ip22rom`, on iris) | Needs no SGI image, writes disks (it runs `arcinst`), quick to change | Not the firmware a real machine has |
| SGI's PROM plus our chain loader | SGI's own PROM stays; a small program we install through its command monitor switches the processors to little-endian and starts our layer, which starts NT's loader | Origin 200 and 2000, Origin 300 family (boot of the installed disk; Setup on the Origin 300) | The real firmware does the work; reversible | Needs SGI's PROM image from you; the flash is rewritten (`install`, `commit`) |
| Our rebuilt PROM | SGI's PROM rebuilt little-endian from our source with the NT layer inside | O2 (the unattended checks), Indy and Indigo2 (with your IP24 image) | The machine's own firmware path from power-on; no separate loader | On the O2 the layer reads disks through the PROM and has no write path yet, so the blank-disk SGI CD still runs on the bring-up firmware. On the Indy the layer after the PROM reads and writes the disk itself, so the blank-disk SGI CD runs on this route and `arcinst` partitions the disk |

[The firmware audit](status/firmware-divergences.md) and [the chain loader design](designs/chain-load.md) say where each route differs from what SGI's PROM does.

## What has run, by family

"Proven" means a bootcheck run on the named check ended with Setup's own screens answered by key (or the answer file), the installed system at its desktop on our display driver, and the check's disk assertions passing. The job ids and dates are in [the notebook entry for the SGI CD](notebooks/shared.md).

| Family | SGI CD, attended (blank disk) | SGI CD with a prepared disk | Prepared-disk route |
|---|---|---|---|
| O2 (IP32) | Proven: `o2-blank-iso-setup`, our display in use | `o2-iso-setup` | `o2-setup` (also 16 and 32 bit) |
| Indy (IP24) | Proven: `indy-blank-iso-setup`, our display in use (Setup's Detected Display box names `newport`) | `indy-iso-setup` | `indy-setup` |
| Indigo2 (IP22) | Proven for three boards: `indigo2-newport-blank-iso-setup` (Detected Display names `newport`), `indigo2-express-blank-iso-setup` (`gr2`) and `indigo2-impact-blank-iso-setup` (`mgras`), all at 1280 x 1024 | `indigo2-iso-setup` | `indigo2-setup`, `indigo2-express-setup` |
| Origin 200 and 2000 (IP27) | Proven: `origin200-blank-iso-setup` (bench VGA card, the family's miniports registered); with our display in use on `origin2000-impact-blank-iso-setup`, `onyx2-blank-iso-setup` and `rad4-blank-iso-setup` | `origin200-iso-setup` and the Origin 2000 variants | `origin200-setup` and variants |
| Origin 300 family (IP35) | Proven: `origin300-`, `origin350-`, `tezro-` and `onyx350-blank-iso-setup` (bench VGA card, same note); with our display in use on `fuel-vpro-`, `tezro-vpro-`, `onyx350-vpro-` and `onyx350-kona-blank-iso-setup` | `origin300-iso-setup` and the family's | `origin300-setup` and the family's |

On the board machines there is no VGA card, so only our miniport can draw: Text mode's hardware list names the board's display, GUI mode's Detected Display box names our adapter (`mgras` for IMPACT, `kona` for the Onyx2 and the Onyx 350's InfiniteReality, `odsy` for a VPro, `rad4` for the RAD4), and the desktop is the board at 1280x1024.

### Runs and evidence

The screens and serial logs of the passing blank-disk runs are kept in the evidence store under the topic named.

| Check | Passing runs | Evidence topic |
|---|---|---|
| `o2-blank-iso-setup` | 2 | `sgi-cd-blank-disk-20261221` |
| `origin200-blank-iso-setup` | 3 | `sgi-cd-blank-disk-20261221` |
| `origin300-blank-iso-setup` | 3 | `sgi-cd-blank-disk-20261221` (the earlier hang at the network page and its processor samples are there too) |
| `indy-blank-iso-setup` | 2 | `sgi-cd-blank-disk-20261221` |
| `origin2000-impact-blank-iso-setup` | 2 | `sgi-cd-blank-disk-20261221` |
| `onyx2-blank-iso-setup` | 2 | `sgi-cd-blank-disk-20261221` |
| `fuel-vpro-blank-iso-setup` | 2 | `sgi-cd-blank-disk-20261221` |
| `origin350-`, `tezro-`, `onyx350-`, `tezro-vpro-`, `onyx350-vpro-` and `onyx350-kona-blank-iso-setup` | 1 each | [the IP35 notebook](notebooks/ip35.md) |
| `rad4-blank-iso-setup` | 2 (one earlier run stopped at Display Settings before the fix) | `rad4-blank-disk-20261222` |
| `indigo2-newport-blank-iso-setup` | 2 | `indigo2-blank-disk` |
| `indigo2-express-blank-iso-setup` | 2 (the first run failed on screen hashes still Newport's) | `indigo2-blank-disk` |

The Indigo2 IMPACT attempt (a diagnostic run) is in `indigo2-blank-disk` as `impact-serial.log`. The lost-key analysis of text-mode Setup is in `text-mode-lost-keys-20261222`.

## Other routes we looked at

- **An OEM floppy, as Digital shipped for some Alpha boards.** Setup reads `TXTSETUP.OEM` from a floppy the user picks under "Other". It would work, but our firmware has no floppy to offer; a RAM disk the firmware presents as a floppy is possible and has not been built ([the research branch's note](research/prior-art-nt-risc-ports.md) covers what other ports did). The SGI CD makes it unnecessary.
- **Having the firmware copy Setup's local source to the disk after `arcinst`.** The stage can write the `$WIN_NT$.~LS` directory itself, so that text mode runs from the disk. It reached the O2's desktop that way and was not kept: it puts a firmware step between the user and Setup that no Microsoft or SGI CD had, and the SGI CD needs no copying.
- **`winnt32 /b` inside a running NT.** What a real MIPS machine did to stage its own local source. It needs NT already installed.
