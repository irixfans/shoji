# sgimkiso

Builds the SGI CD for one SGI IP family from the Microsoft Windows NT 4.0 for MIPS ISO, for QEMU (sgi-origami) or iris, the way SGI built its own NT 4.0 CD for the Visual Workstation ([the research note](../../docs/research/sgi-oem-cd.md)). One command, the Microsoft ISO and a family in, an ISO out. Microsoft's files are never in this repository or a release: they exist only in the output.

```sh
cargo build --release --locked        # in this directory; one static-linking-friendly binary, no runtime dependency
target/release/sgimkiso --machine ip35 --nt-iso NTWKS40A.iso --drivers BUILT -o ip35.iso
```

`BUILT` is the directory of our built files in the layout `tools/bootcheck/stage-build` leaves: `hals/ipNN.dll` (the family's port) and
`drivers/NAME` for each driver the family's answer set lists. `--machine` takes the machine's IP family, not a machine name. `sgimkiso --list` names them: `ip22` (Indy, Indigo2), `ip27` (Origin 200, Origin 2000),
`ip30` (Octane, Octane2), `ip32` (O2) and `ip35` (Origin 300, Fuel, Origin 350, Tezro, Onyx 350). There is one CD per family and nothing to choose per machine:
no machine name, no display or driver option. Setup finds the machine's HAL, display, SCSI, keyboard and pointer from what the firmware reports. It is one Rust program that reads and writes the ISO 9660 image and the FAT disk itself: no Python, `xorriso` or `mtools`, and no path of ours in it.
The family answer sets (`ipNN/family`) and the INF files they name are compiled in. The tool builds as one static Linux binary: `cargo build --release --locked --target x86_64-unknown-linux-musl` (with `rustup target add x86_64-unknown-linux-musl`) gives a statically linked `sgimkiso`, and the tests pass on that target. macOS and Windows builds are untried.

## What it checks

- The input is an ISO 9660 image with `MIPS/SETUPLDR`, `MIPS/TXTSETUP.SIF` and the tag file `CDROM_W.40`, or the build stops.
- It reads the MIPS kernel's version and the product. Anything but Workstation with kernel 4.0.1381.1 (build 1381 with Service Pack 1, the only service pack
  Microsoft shipped for MIPS, and the final release) is a warning, not a refusal; so is a `SETUPLDR` that is not the loader the answer sets ran with.
- The drivers directory has every file the answer set names, or the build lists the missing ones and stops. Names are checked as `mkoem lint` does (upper case, 8.3, no
  Microsoft file or service name reused, no text-mode map the CD's file already matches); the answer-file keys are linted in CI by `tools/ntsetup/mkoem`.
- The output is read back and checked against the input as `mkoem verify` does, and a CD that fails is deleted: every Microsoft file byte-identical except the edited ones below,
  each edited file the CD's own text or hive plus ours and nothing else (every key and value of the SYSTEM hive still there, `DISPLAY.INF` a superset of the cabinet's `display.inf`), nothing added that the build did not list.
  `tools/ntsetup/checkcd NT.iso SGI.iso SERVICE...` repeats the check with other readers (`isoinfo`, `cabextract`, libhivex), and `tools/bootcheck/boot` runs it on every `*-iso-setup` CD it builds.

## What it changes on the CD

| Where | What |
|---|---|
| `\MIPS\TXTSETUP.SIF` | the CD's file with the lines for our display, keyboard and pointer inserted (the logic of `tools/ntsetup/mktxtsetup`, which a test compares byte for byte for every family), each run of added lines marked `; sgimkiso` |
| `\MIPS\LAYOUT.INF`, `\MIPS\DOSNET.INF` | the CD's files with a line for each of our files (Setup's file lists); the sizes of Microsoft's lines are left as they were, as SGI's CD left them |
| `\MIPS\SYSTEM` | the SYSTEM hive template Setup copies to the new system, with a service key for each of our display drivers and its `Device0` (`InstalledDisplayDrivers`, `VgaCompatible` and the `Config` values of `txtsetup.oem`, less any `DefaultSettings.*` with `--disk` and no `--attended`, where the answer file's `[Display]` sets the mode), added to the hive in place (`src/hive.rs`: new keys in a new bin, subkey lists as `lf` or `ri`, which NT 4.0 reads; it refuses `lh`) |
| `\MIPS\DISPLAY.INF` | replaces `DISPLAY.IN_`: the cabinet's `display.inf` (`src/cab.rs` reads the cabinet) with a section for each of our display drivers added |
| `\MIPS\WINNT.SIF` | with `--disk` and no `--attended`: the machine's answer file, our HAL as the OEM computer type, our drivers as OEM entries, unattended text mode and GUI mode |
| `\MIPS\*.SYS`, `*.DLL` | our display and keyboard drivers under their own names; no Microsoft name is replaced |
| `\$OEM$\TEXTMODE` | `TXTSETUP.OEM`, our HAL and the SCSI miniport, with the family's tag file (`windy.tag`, `windo2.tag`, `origint.tag`, `sindows.tag`) and the disk label `SGI Windows NT Drivers` |
| `\$OEM$` | `CMDLINES.TXT`, INF files and `oemsetup.inf` trees for the drivers installed in GUI mode (serial, network, OpenGL, the Welcome box), each under its own service name; the attended CD leaves out `AUTOLOGN.INF`, the unattended install's logon |
| `\SHOJI` | with `--boot-files`, the built firmware the machine's route needs (below) |

`--set UserData.ComputerName=NT1` changes a key of the answer file (the names, the product id). `--bench` adds the boot checks' extras.

A network `[[driver]]` with `pci = "vendor:device"` is named in a `[PCI]` section the CD carries as `netoemdh.inf` for `%windir%\inf`: NT 4.0's adapter search reads it there before the stock empty one, so Setup detects the adapter. The unattended IP27 and IP35 answer files search (`DetectAdapters`) instead of naming adapters.

The image is plain ISO 9660 with the CD's identifiers as they are. The writer lays the directories and path tables out afresh and keeps data the CD stores once for several names stored once; the x86 El Torito boot record is not carried over, since no MIPS machine reads it.

## Two kinds of CD

With `--disk` (and no `--attended`) the CD is for the prepared disk below: an answer file that runs text mode unattended and an OEM tree that names the HAL and drivers.
Without it the CD is for a blank disk and a user at the keyboard, and it carries no `WINNT.SIF`: any answer file makes GUI mode unattended, and unattended GUI mode stops at once
("Internal Setup data structures are corrupted (phase 0)") because text mode, given an answer file with no `[data]`, writes a `$winnt$.inf` without `MsDosInitiated`, a key GUI mode requires (read from `syssetup.dll`); with no answer file it writes `msdosinitiated = "0"` and GUI mode goes on (both seen on the O2).
`TXTSETUP.SIF` names what the answer file would have named:
each `[[hal]]` table of the answer set becomes a `[Computer]`, `[Map.Computer]`, `[Hal]` and `[Hal.Load]` entry matched on the firmware's system identifier, each
`[[scsimap]]` table a `[Map.SCSI]` line (and, for a miniport of ours, its `[SCSI.Load]`, `[SCSI]` and `[SourceDisksFiles.mips]` lines), and the `[[driver]]` tables keep their display, keyboard and pointer entries. A network `[[driver]]` with `bus = N` gets N as the `BusNumberDefault` of its adapter script on the CD (the IP35 family's IOC3 is on PCI bus 1, and an attended install has no answer to say so).
The HAL file goes to `\MIPS` with the drivers. Every family's answer set (`ipNN/family`) has its `[[hal]]` tables and its storage maps (`[[scsimap]]`, or on IP35 a `[[driver]]` of class `scsi`), keyed on the identifiers the stage trees report
(`SGI-IP22`, `WD33C93`, `SGI-NEWPORT` on the Indy and Indigo2; `SGI-IP27`, `QL10WNT`, `S3`, `SGI-RAD4`, `SGI-MGRAS`, `SGI-KONA` on the Origin 200 and 2000; `SGI-IP35`, `QL12160`, `QL10WNT`, `S3`,
`SGI-IOC3-KEYB`, `SGI-IOC4-KEYB` on the IP35 machines; a test checks each appears in the tree that reports it). The unattended answer file names no OEM storage driver that some machine of the family
lacks: it would load on every machine, and the Origin 300's ISP12160 miniport then took SCSI port 0 ahead of the controller the disk is on. On the O2 text-mode Setup then lists "SGI O2 (IP32)", "SGI CRIME display adapter", "SGI MACE keyboard" and "SGI MACE pointer" as the hardware it found, and recognises the stock AIC-78XX controller, with no key spent on any of them.

The stage's firmware runs `ARCINST` from the CD when the disk has no partition at all (the real route: Configure Partitions, Create System Partition, which formats it),
then `setupldr`. Text mode makes D: from the rest of the disk and formats it.

The display's service key and `Device0` are in the CD's SYSTEM hive template (above), so GUI mode finds our display driver on its first boot: no STOP 0xC0000143, and Setup's own "Detected Display" box names it.
The user answers GUI mode's wizard pages (name, CD key, computer name, administrator password, repair disk, components, network), and the desktop follows; `o2-blank-iso-setup` and `indy-blank-iso-setup` do exactly that by key.
An unattended install on a blank disk is not possible: text mode with an answer file needs a `\$WIN_NT$.~LS` that `arcinst` cannot stage ([the probe, section 9](../../docs/research/setup-unattended-probe.md)), so the unattended install is the `--disk` one.

## The target disk

Unattended text mode needs a local source on the disk it installs to: without `$WIN_NT$.~LS` on a partition, `SpPtDoPartitionSelection` has no target
and Setup stops with 0x3B (the [probe](../../docs/research/setup-unattended-probe.md), section 5, read from `setupdd.sys`). A real MIPS machine gets it from
`winnt32 /b` inside a running NT, so a blank disk cannot start unattended. `--disk` writes the disk the way `arcinst` and `winnt` would have left
it: a 6 MB system partition and a 2 GiB D:, with the CD's `\MIPS` and our OEM tree staged as the local source from the remastered CD. Boot the CD with that disk. The FAT writer is ours and writes plain 8.3 entries: a FAT library that adds long-name entries (even to `.` and `..`) gave NT's file system a directory it refused, and Setup stopped at "unable to copy windo2.dll"; a test runs `fsck.fat` over both partitions.

## An attended prepared disk

```sh
target/release/sgimkiso --machine ip32 --nt-iso NTWKS40A.iso --drivers BUILT -o nt.iso --disk nt.raw --attended
```

`--attended` leaves out the answer file, so Setup asks its own questions on the prepared disk: no CD key or blank password comes with it and nobody is logged on by itself (`AUTOLOGN.INF` is left out too). The CD is the blank-disk CD; the disk has the usual layout, with that CD's `\MIPS` and OEM tree staged on D:. No `arcinst` step is needed, and Setup installs to D:, which is already formatted. `--set` changes the answer file, so it is refused with `--attended`.

## Boot files

Setup starts from the CD because the machine's firmware finds no NT system on the disk and starts `\mips\setupldr` from it. What carries that firmware depends on the machine:

| Machine | `--boot-files` holds | How it runs |
|---|---|---|
| O2 | `prom.bin` (the rebuilt little-endian PROM with the NT layer in its image, `tools/bootcheck/o2prom-image.sh`) | QEMU runs it as the machine's flash |
| Origin 200, Origin 2000 and the IP35 machines | `flash-ip27.bin`, `flash-ip35.bin` (`devarc/build.sh`) | QEMU runs it as the firmware (`-bios`) |
| Origin 200, Origin 2000, the IP35 machines on SGI's stock PROM | `shim.elf`, `layer-ip27.bin` or `layer-ip35.bin` (the chain loader) | `--boot-disk BOOT.img` puts them in a volume-header disk; `boot -f dksc(0,ID,8)shim install` then `commit` |
| Indy, Indigo2 | `stub.elf`, `layer-ip22.bin` (iris's stage) or `flash-ip24.bin` (the little-endian PROM image, made from the user's own IP24 image by `tools/pack/ip22dual.py`) | iris |

Each file present is copied to `\SHOJI` under an 8.3 name; a missing one is a warning. The SGI PROM image is the user's and never ours.

## Displays and kernels by detection

Every family CD registers every display miniport its machines can have, and nothing picks one. `txtsetup.oem` has a `[Display]` entry (with its `Device0` values) for each board and `WINNT.SIF`'s
`[DisplayDrivers]` names them all, so text mode installs the one its loader detected from the stage's display node. The board's `unattend.inf` (`drivers/NAME/unattend.inf`, run from `cmdlines.txt`)
copies its miniport and display DLL to system32 and writes its video service (Group `Video`, Start 1, ErrorControl 0) and `Device0`, so every other board of the family is on the disk and registered too.
Each miniport's `HwFindAdapter` looks for its own hardware and returns `ERROR_DEV_NOT_EXIST` when it is absent, so only the board that is fitted becomes `\Device\Video0`; without one, stock VGA is.
A node whose identifier names another board's miniport is refused (`hal-display`'s `node::names_another_board`), because the family's miniports are all offered every display node.

The firmware names the multiprocessor form of a system only when the machine has more than one processor (`SGI-IP27_mp`, `SGI-IP35_mp`; `Tree::add_system`). Each family's `[[hal]]` tables carry both forms, so
Setup picks the uniprocessor or multiprocessor kernel and HAL by itself (`detect_hal = true` puts them in `TXTSETUP.SIF` on the prepared-disk CD too; the Indy and Indigo2 keep their one OEM HAL).

## Proofs

Each machine that has a bench installs from its family's CD with `tools/bootcheck/boot MACHINE-iso-setup`, which builds the media with this tool and runs Setup to the desktop as `MACHINE-setup` does:
`indy`, `indigo2` (`ip22`), `origin200`, `origin200-mp`, `rad4`, `origin2000`, `origin2000-mp2`, `origin2000-impact`, `onyx2` (`ip27`), `o2` (`ip32`), `origin300`, `fuel`, `fuel-vpro`, `origin350`, `tezro`, `tezro-vpro`,
`onyx350`, `onyx350-vpro` and `onyx350-kona` (`ip35`). `tools/bootcheck/installed/MACHINE-iso-setup.toml` names the family's drivers that machine does not need (`ioc4kbd` on the Origin 300 and Fuel, `ioc3kbd`
on the PIC machines, `ql12160` on the Origin 300), and checkinstall then requires them absent: a driver not named must be installed. Every display miniport of the family is installed on every machine, so
`tools/ntsetup/checkdisplay` confirms each one's files and service, and the check's facts (`HKLM\HARDWARE\DEVICEMAP\VIDEO`, exported by `tools/ntsetup/bench/facts.bat`) name the miniport that is `\Device\Video0` and show no second video device: the
board's service on a machine with a board, `VgaSave` on a VGA-card bench. The identifier and kernel facts show the uniprocessor kernel on one processor and the multiprocessor kernel on two or more.
Not proven in a guest: a board and a VGA card that both start (the RAD4 and the V12 each failed beside QEMU's VGA card, see the notebook), so the board winning `\Device\Video0` rests on `ServiceGroupOrder` (Video before Video Save) in the hive; a headless machine was not run. There is no Octane check: `ip30` has an answer set and no Setup run, so it is not in the release. `o2-blank-iso-setup`, `indy-blank-iso-setup`, the two Indigo2 checks (`indigo2-newport-` and `indigo2-express-blank-iso-setup`), `origin200-`, `origin300-`, `origin350-`, `tezro-` and `onyx350-blank-iso-setup` and the board machines' (`origin2000-impact-`, `onyx2-`, `rad4-`, `fuel-vpro-`, `tezro-vpro-`, `onyx350-vpro-` and `onyx350-kona-blank-iso-setup`, no VGA card) build the CD without `--disk`, boot it with an empty disk and answer `arcinst`, every text-mode screen and every GUI-mode page by key,
to the desktop; the installed disk then goes through checkdisplay and checkinstall. The Indy's screens are hashed at its 1280 x 1024 Newport frame. Every one of them also adds the family's Ethernet adapter on the network page of GUI mode (on the IP27 and IP35 CDs the page's search finds it; on the others it finds none, so "Select from list" and the adapter's name), and requires the installed system to hold that adapter, the display's OpenGL driver and the family's audio driver (`hal2`, `maceaud`, `rad1` on IP27, `ice1724` on IP35). Host tests: `cargo test` in this directory (a synthetic CD built by the tests, no Microsoft file); `tools/toolchain/build-all.sh` runs them.

Every family CD installs its audio driver on every machine. `rad1` and `ice1724` look for their own board; on a machine without one the driver unloads again, with no pop-up and no event-log entry.
