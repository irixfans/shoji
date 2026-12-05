# ntsetup

Prepares what unattended NT 4.0 Setup needs on one of our machines, from the user's own NT 4.0 Workstation MIPS CD.
Everything it writes holds Microsoft's files and stays private (replan section 5.1).

| Script | What |
|---|---|
| `prepare OUTDIR` | `OUTDIR/setup.iso` (the CD with our answer file, OEM set, keyboard driver and display miniport laid over it) and `OUTDIR/disk.raw` (a disk as `arcinst` leaves it, with the local source on D:). Environment is listed in its header; `OEM_TREE_LS` and `OEM_TREE_CD` add a whole `$OEM$` tree (`CMDLINES.TXT`, `$$`, drive-letter folders) to the local source and the CD. Setup reads the local source's, not the CD's. |
| `mkiso.sh`, `mkdisk.sh`, `mklocalsrc.sh` | the three steps `prepare` runs |
| `mkoem build SRC OUT`, `mkoem lint SRC`, `mkoem verify MANIFEST --cd NT.iso --overlay SETUP.iso` | assembles one machine's OEM tree from the files `SRC/manifest.toml` lists, lints the answer file against `txtsetup.oem`, `cmdlines.txt` and the 8.3 and 64-character limits, and checks an overlay CD is the user's CD plus the manifest's files and nothing else. `prepare` runs build and verify |
| `checkinstall DISK.raw MANIFEST.toml...` | in the toolchain image, on a Setup-made disk after the guest stopped: asserts each file by SHA-256 (the built manifest's `installed` paths), services, `CSDVersion`, registry values and leftovers. `ip35/setup/installed.toml` is the Origin 300's, run by `boot origin300-setup` |
| `refresh DISK.raw [--hal H] [--file NAME=PATH]... [--display NAME=SYS,DLL [--mode WxHxBITS@HZ]]` | on a Setup-made disk, host side: replaces `hal.dll` on partition 1 (`os/winnt40`; hidden, system and read-only there, and the only copy on the Indy's disk, with a `WINNT/system32` copy replaced if Setup left one) and each named driver file wherever Setup installed it, with mtools (attributes are kept), and compares each file's hash read back. A rebuilt HAL or driver then costs no Setup run. `--display` also swaps the installed display: see below |
| `probe NAME`, `probecheck DISK.raw`, `setclonename DISK.raw NAME`, `checkinstall DISK.raw MANIFEST.toml` | the Setup probes: `probe` runs Setup on the Origin 300 with the inputs of [`probes/`](probes/README.md) (an `$OEM$` tree, `[OemBootFiles]`, `NoWaitAfterGuiMode`, an autologon INF), records it and reads the disk with `probecheck` (one yes or no line per question); `setclonename` sets the computer name in the `$winnt$.inf` of a disk stopped after text mode; `checkinstall` fails unless a finished disk matches a manifest (file hashes, services, `CSDVersion`, registry values, leftovers). The answers are in [section 13 of the unattended-install design](../../docs/designs/nt-unattended-install.md#13-settled-by-the-probes-and-what-is-not-known) |
| `checkdisplay DISK.raw NAME` | in the toolchain image, on a Setup-made disk after the guest stopped: fails unless `NAME.sys` and `NAME.dll` are installed, service `NAME` starts at system start with `NAME` as `InstalledDisplayDrivers`, and the stand-in `Jazzg364` is disabled |

`refresh --display NAME=SYS,DLL` is for a disk whose Setup installed a different display than the machine runs, such as the Origin 2000 checks, which install on QEMU's VGA card (`ip27/setup-vga`, stock `vga.sys`) and boot on a RAD4 under `rad4.sys`. It writes `SYS` and `DLL` as `WINNT/system32/drivers/NAME.sys` and `WINNT/system32/NAME.dll` on D: (creating them), and in the SYSTEM hive's `ControlSet001` makes service `NAME` (type 1, system start, group Video, error control 1, `ImagePath`) with `Device0\InstalledDisplayDrivers` = `NAME` and `VgaCompatible` 0, the keys Setup's own OEM display entry makes. Every other service in groups Video, Video Init and Video Save (the stock `VgaStart` and `VgaSave`, which load `vga.sys`) is disabled (Start 4) by changing its dword in place with [`hivepatch.py`](../../ip27/guest/hivepatch.py), because a `hivexsh` edit of an existing Start stopped the Indy (see the [windy notebook](../../docs/notebooks/windy.md)). It needs the `hivex` Python binding (`hivexsh` cannot write the multi-string `InstalledDisplayDrivers`), so run it in the toolchain image, then `checkdisplay DISK.raw NAME` accepts the disk. hivex writes a new key's subkey list as `lh`, which NT 4 does not read (osloader then boots the stale `system.alt`), so the hive's `lh` lists are rewritten as `lf`. `--mode WxHxBITS@HZ` also writes `DefaultSettings` for that mode under `Device0` (the Origin 350 Server check passes `800x600x16@60`, the one mode `originfb` has; Setup's own setting is the stock VGA's 640 x 480 x 4 bits). A second run changes nothing. Nothing else Setup installed is touched, and no `Control\Video` key is written: whether the installed hive carries a persistent one has not been checked. The host test is `python3 -m unittest test_refresh` in this directory, inside the toolchain image for the hive tests (they skip without `hivex`).

The answer file and `txtsetup.oem` are per machine:

| Machine | Directory | OEM disk | Display | Keyboard |
|---|---|---|---|---|
| Origin 200 | `ip27/setup` | `origint.dll` (HAL) | QEMU's VGA card, stock `vga.sys` | `ioc3kbd.sys` as `i8042prt.sys` |
| Origin 200 with a RAD4 | `ip27/setup-rad4` | `origint.dll` (HAL), `rad4.sys`, `rad4.dll` | `rad4.sys` as `jazzg364.sys` for the loader, and the OEM display entry `rad4.sys` with the CD's `framebuf.dll` as `rad4.dll` for the installed system, at 1280 x 1024 x 32 | the same |
| Origin 200, two processors | `ip27/setup-vga-mp` | the HAL under the computer id `SGI_IP27_MP` | QEMU's VGA card, stock `vga.sys` | `ioc3kbd.sys` as `i8042prt.sys` |
| Origin 2000 | `ip27/setup-vga` | `origint.dll` (HAL) | QEMU's VGA card, stock `vga.sys` | the same |
| Origin 2000, two nodes | `ip27/setup-mp` | the same HAL under the computer id `SGI_IP27_MP` | the same | the same |
| O2 | `ip32/setup` | `windo2.dll`; stock `aic78xx.sys` asked for by name | `crime.sys` as `jazzg364.sys` for the loader, and the OEM display entry `crime.sys` with `crime.dll` for the installed system | `macekbd.sys` as `i8042prt.sys` |
| Indy | `ip22/setup` | `windy.dll`, `wd33c93.sys` | `newport.sys` as `jazzg364.sys` for the loader, and the OEM display entry `newport.sys` with `newport.dll` for the installed system | stock `i8042prt.sys` |

Why the CD carries a driver under a stock name: `setupldr` picks the display from the tree's display controller by `[Map.Display]` and, when
the identifier is not there, always asks the user (a menu, not answered by `winnt.sif`). Its "Other" entry reads `txtsetup.oem` from a floppy, so an
OEM display entry needs a floppy device that none of these machines has; `$OEM$\TEXTMODE` and `[DisplayDrivers]` only help text mode after the loader
has chosen. The stage therefore names a display node `G364` (or `S3` where a VGA card is the display), which stock `TXTSETUP.SIF` maps to
`jazzg364.sys` (the CD copy carries our miniport under that name) and `vga.sys`. It is a stand-in, not an SGI display; the real controller is named
next to it. Likewise text-mode Setup loads `i8042prt.sys` from the CD whatever the machine has, so the CD copy carries our keyboard driver under that name
and the tree names the keyboard `PCAT_ENHANCED` and the mouse `PS2 MOUSE`. [The Setup fixes notebook entry](../../docs/notebooks/shared.md) has the evidence.

Setup installs `NTKRNLMP.EXE` as `ntoskrnl.exe` when the OEM computer id ends in `_mp` (`SGI_IP27_MP` in `ip27/setup-mp` and `ip27/setup-vga-mp`; the id without the suffix gets the uniprocessor kernel).

An OEM display entry (the Indy's and the O2's) needs the loader's stand-in as well, and the installed system then runs the entry. Text mode installs `[Display]` entries of `txtsetup.oem` that `winnt.sif`'s `[DisplayDrivers]` selects with `= OEM`, once the loader has loaded a display driver, which the stand-in provides: it copies the entry's `driver` and `dll` files and makes the service, but no `Device0` key, so the entry's `[Config]` lines write `InstalledDisplayDrivers` (without them Win32 stops at `DISPLAY_DRIVER.DLL`). GUI mode then disables the stand-in service. The [notebook](../../docs/notebooks/windy.md) has the screens and the route that did not work.

The checks that run it are `origin200-setup`, `origin200-mp-setup`, `origin2000-setup`, `origin2000-mp2-setup`, `origin300-setup`, `o2-setup` and `indy-setup` in [`tools/bootcheck`](../bootcheck/README.md).
The research behind each answer-file key is in [setup-unattended-probe](../../docs/research/setup-unattended-probe.md).
