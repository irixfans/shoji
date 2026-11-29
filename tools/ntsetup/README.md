# ntsetup

Prepares what unattended NT 4.0 Setup needs on one of our machines, from the user's own NT 4.0 Workstation MIPS CD.
Everything it writes holds Microsoft's files and stays private (replan section 5.1).

| Script | What |
|---|---|
| `prepare OUTDIR` | `OUTDIR/setup.iso` (the CD with our answer file, OEM set, keyboard driver and display miniport laid over it) and `OUTDIR/disk.raw` (a disk as `arcinst` leaves it, with the local source on D:). Environment is listed in its header. |
| `mkiso.sh`, `mkdisk.sh`, `mklocalsrc.sh` | the three steps `prepare` runs |
| `checkdisplay DISK.raw NAME` | in the toolchain image, on a Setup-made disk after the guest stopped: fails unless `NAME.sys` and `NAME.dll` are installed, service `NAME` starts at system start with `NAME` as `InstalledDisplayDrivers`, and the stand-in `Jazzg364` is disabled |

The answer file and `txtsetup.oem` are per machine:

| Machine | Directory | OEM disk | Display | Keyboard |
|---|---|---|---|---|
| Origin 200 | `ip27/setup` | `origint.dll` (HAL), `rad4.sys` | `rad4.sys` as `jazzg364.sys` for the loader, and the OEM display entry `rad4.sys` with the CD's `framebuf.dll` as `rad4.dll` for the installed system | `ioc3kbd.sys` as `i8042prt.sys` |
| Origin 2000 | `ip27/setup-vga` | `origint.dll` (HAL) | QEMU's VGA card, stock `vga.sys` | the same |
| Origin 2000, two nodes | `ip27/setup-mp` | the same HAL under the computer id `SGI_IP27_MP` | the same | the same |
| O2 | `ip32/setup` | `windo2.dll`; stock `aic78xx.sys` asked for by name | `crime.sys` as `jazzg364.sys` (with the CD's `framebuf.dll`, which draws into the shadow `crime.sys` maps for it) | `macekbd.sys` as `i8042prt.sys` |
| Indy | `ip22/setup` | `windy.dll`, `wd33c93.sys` | `newport.sys` as `jazzg364.sys` for the loader, and the OEM display entry `newport.sys` with `newport.dll` for the installed system | stock `i8042prt.sys` |

Why the CD carries a driver under a stock name: `setupldr` picks the display from the tree's display controller by `[Map.Display]` and, when
the identifier is not there, always asks the user (a menu, not answered by `winnt.sif`). Its "Other" entry reads `txtsetup.oem` from a floppy, so an
OEM display entry needs a floppy device that none of these machines has; `$OEM$\TEXTMODE` and `[DisplayDrivers]` only help text mode after the loader
has chosen. The stage therefore names a display node `G364` (or `S3` where a VGA card is the display), which stock `TXTSETUP.SIF` maps to
`jazzg364.sys` (the CD copy carries our miniport under that name) and `vga.sys`. It is a stand-in, not an SGI display; the real controller is named
next to it. Likewise text-mode Setup loads `i8042prt.sys` from the CD whatever the machine has, so the CD copy carries our keyboard driver under that name
and the tree names the keyboard `PCAT_ENHANCED` and the mouse `PS2 MOUSE`. [The Setup fixes notebook entry](../../docs/notebooks/shared.md) has the evidence.

Setup installs `NTKRNLMP.EXE` as `ntoskrnl.exe` when the OEM computer id ends in `_mp` (`SGI_IP27_MP` in `ip27/setup-mp`; the id without the suffix gets the uniprocessor kernel).

An OEM display entry (the Indy's) needs the loader's stand-in as well, and the installed system then runs the entry. Text mode installs `[Display]` entries of `txtsetup.oem` that `winnt.sif`'s `[DisplayDrivers]` selects with `= OEM`, once the loader has loaded a display driver, which the stand-in provides: it copies the entry's `driver` and `dll` files and makes the service, but no `Device0` key, so the entry's `[Config]` lines write `InstalledDisplayDrivers` (without them Win32 stops at `DISPLAY_DRIVER.DLL`). GUI mode then disables the stand-in service. The [notebook](../../docs/notebooks/windy.md) has the screens and the route that did not work.

The checks that run it are `origin200-setup`, `origin2000-setup`, `origin2000-mp2-setup`, `o2-setup` and `indy-setup` in [`tools/bootcheck`](../bootcheck/README.md).
The research behind each answer-file key is in [setup-unattended-probe](../../docs/research/setup-unattended-probe.md).
