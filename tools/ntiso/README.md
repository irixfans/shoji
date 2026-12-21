# ntiso

Remasters the user's own Windows NT 4.0 for MIPS CD into an install CD for one SGI machine, for QEMU (sgi-origami) or iris. One command, the user's
CD and a machine name in, a CD out. Microsoft's files are never in this repository or a release: they exist only in the output.

```sh
cargo build --release --locked        # in this directory; one static-linking-friendly binary, no runtime dependency
target/release/ntiso origin300 --nt-iso NTWKS40A.iso --drivers BUILT -o origin300.iso --disk origin300.raw
```

`BUILT` is the directory of our built files in the layout `tools/bootcheck/stage-build` leaves: `hals/ip35.dll` (the machine's port) and
`drivers/NAME` for each driver the answer set lists. `ntiso --list` names the machines and their answer sets: `indy`, `o2`, `origin200`, `origin2000`,
`origin300`, `fuel`, `origin350`, `tezro` and `onyx350`. It is one Rust program that reads and writes the ISO 9660 image and the FAT disk itself: no Python, `xorriso` or `mtools`, and no path of ours in it.
The answer sets and the INF files they name are compiled in. The tool builds as one static Linux binary: `cargo build --release --locked --target x86_64-unknown-linux-musl` (with `rustup target add x86_64-unknown-linux-musl`) gives a statically linked `ntiso`, and the tests pass on that target. macOS and Windows builds are untried.

## What it checks

- The input is an ISO 9660 image with `MIPS/SETUPLDR`, `MIPS/TXTSETUP.SIF` and the tag file `CDROM_W.40`, or the build stops.
- It reads the MIPS kernel's version and the product. Anything but Workstation with kernel 4.0.1381.1 (build 1381 with Service Pack 1, the only service pack
  Microsoft shipped for MIPS, and the final release) is a warning, not a refusal; so is a `SETUPLDR` that is not the loader the answer sets ran with.
- The drivers directory has every file the answer set names, or the build lists the missing ones and stops. Names are checked as `mkoem lint` does (upper case, 8.3, no
  Microsoft file or service name reused, no text-mode map the CD's file already matches); the answer-file keys are linted in CI by `tools/ntsetup/mkoem`.
- The output is read back and checked against the input as `mkoem verify` does, and a CD that fails is deleted: every Microsoft file byte-identical, `TXTSETUP.SIF` the CD's
  lines plus ours and nothing else, nothing added that the build did not list.

## What it changes on the CD

| Where | What |
|---|---|
| `\MIPS\TXTSETUP.SIF` | the CD's file with the lines for our display, keyboard and pointer inserted (the logic of `tools/ntsetup/mktxtsetup`, which a test compares byte for byte for every machine) |
| `\MIPS\WINNT.SIF` | the machine's answer file: our HAL as the OEM computer type, our drivers as OEM entries, unattended text mode and GUI mode |
| `\MIPS\*.SYS`, `*.DLL` | our display and keyboard drivers under their own names; no Microsoft name is replaced |
| `\$OEM$\TEXTMODE` | `TXTSETUP.OEM`, our HAL and the SCSI miniport, with the family's tag file (`windy.tag`, `windo2.tag`, `origint.tag`, `sindows.tag`) and the disk label `SGI Windows NT Drivers` |
| `\$OEM$` | `CMDLINES.TXT`, INF files and `oemsetup.inf` trees for the drivers installed in GUI mode (serial, network, OpenGL, the Welcome box), each under its own service name |
| `\SHOJI` | with `--boot-files`, the built firmware the machine's route needs (below) |

`--set UserData.ComputerName=NT1` changes a key of the answer file (the names, the product id). `--answer-set ip27/setup-mp` takes another answer set of the
repository for the machine, with `--bench` adding the boot checks' extras.

The image is plain ISO 9660 with the CD's identifiers as they are. The writer lays the directories and path tables out afresh and keeps data the CD stores once for several names stored once; the x86 El Torito boot record is not carried over, since no MIPS machine reads it.

## Two kinds of CD

With `--disk` the CD is for the prepared disk below: an answer file that runs text mode unattended and an OEM tree that names the HAL and drivers.
Without it the CD is for a blank disk and a user at the keyboard. `WINNT.SIF` then loses its `[data]`, `[Unattended]`, `[MassStorageDrivers]` and
`[DisplayDrivers]` sections (any `[Unattended]` makes text mode unattended, and that needs the local source), and `TXTSETUP.SIF` names what the answer file named:
each `[[hal]]` table of the answer set becomes a `[Computer]`, `[Map.Computer]`, `[Hal]` and `[Hal.Load]` entry matched on the firmware's system identifier, each
`[[scsimap]]` table a `[Map.SCSI]` line for a stock storage driver, and the `[[driver]]` tables keep their display, keyboard and pointer entries. The HAL file goes to `\MIPS`
with the drivers. So far only the O2's answer set (`ip32/setup`) has `[[hal]]` and `[[scsimap]]` tables. On the O2 text-mode Setup then lists "SGI O2 (IP32)", "SGI CRIME display adapter", "SGI MACE keyboard" and "SGI MACE pointer" as the hardware it found, and recognises the stock AIC-78XX controller, with no key spent on any of them.

The stage's firmware runs `ARCINST` from the CD when the disk has no partition at all (the real route: Configure Partitions, Create System Partition, which formats it),
then `setupldr`. Text mode makes D: from the rest of the disk and formats it.

What the blank-disk route does not do yet: reach the desktop. Text mode cannot create the service key or `InstalledDisplayDrivers` of a display driver that Microsoft's registry
template lacks: they come from the `Config` lines of an OEM `txtsetup.oem`, which text mode reads only when `OemPreinstall` is set (so unattended) or from a floppy the user picks
under "Other". `TXTSETUP.SIF`'s own `[KeysToAdd]` did not write them on a fresh install either (tried, and removed), nor did the display entry's third field. The first
GUI-mode boot therefore stops with 0xC0000143, DISPLAY_DRIVER.DLL missing. `setupldr` also ignores `SetupSourceDevice` for the local source an unattended run needs (tried on the O2: it
still wants `autochk.exe` and the files on the disk). So the install that reaches the desktop is today the `--disk` one.

## The target disk

Unattended text mode needs a local source on the disk it installs to: without `$WIN_NT$.~LS` on a partition, `SpPtDoPartitionSelection` has no target
and Setup stops with 0x3B (the [probe](../../docs/research/setup-unattended-probe.md), section 5, read from `setupdd.sys`). A real MIPS machine gets it from
`winnt32 /b` inside a running NT, so a blank disk cannot start unattended. `--disk` writes the disk the way `arcinst` and `winnt` would have left
it: a 6 MB system partition and a 2 GiB D:, with the CD's `\MIPS` and our OEM tree staged as the local source from the remastered CD. Boot the CD with that disk. The FAT writer is ours and writes plain 8.3 entries: a FAT library that adds long-name entries (even to `.` and `..`) gave NT's file system a directory it refused, and Setup stopped at "unable to copy windo2.dll"; a test runs `fsck.fat` over both partitions.

## Boot files

Setup starts from the CD because the machine's firmware finds no NT system on the disk and starts `\mips\setupldr` from it. What carries that firmware depends on the machine:

| Machine | `--boot-files` holds | How it runs |
|---|---|---|
| `o2`, `origin200`, `origin2000`, `origin300` and the other IP35 machines | `flash-o2.bin`, `flash-ip27.bin`, `flash-ip35.bin` (`devarc/build.sh`) | QEMU runs it as the firmware (`-bios`) |
| `origin200`, `origin2000`, the IP35 machines on SGI's stock PROM | `shim.elf`, `layer-ip27.bin` or `layer-ip35.bin` (the chain loader) | `--boot-disk BOOT.img` puts them in a volume-header disk; `boot -f dksc(0,ID,8)shim install` then `commit` |
| `indy` | `stub.elf`, `layer-ip22.bin` (iris's stage) or `flash-ip24.bin` (the little-endian PROM image, made from the user's own IP24 image by `tools/pack/ip22dual.py`) | iris |

Each file present is copied to `\SHOJI` under an 8.3 name; a missing one is a warning. The SGI PROM image is the user's and never ours.

## Proofs

`tools/bootcheck/boot indy-iso-setup`, `o2-iso-setup`, `origin200-iso-setup` and `origin300-iso-setup` build their media with this tool, then run Setup to
the desktop as `*-setup` does. `o2-blank-iso-setup` builds the CD without `--disk`, boots it with an empty disk and answers `arcinst` and every text-mode screen by key,
to the restart and the first GUI-mode boot (see above for why it stops there). Host tests: `cargo test` in this directory (a synthetic CD built by the tests, no Microsoft file); `tools/toolchain/build-all.sh` runs them.
