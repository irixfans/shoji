# ntsetup

Prepares what unattended NT 4.0 Setup needs on one of our machines, from the user's own NT 4.0 Workstation MIPS CD.
Everything it writes holds Microsoft's files and stays private (replan section 5.1).

| Script | What |
|---|---|
| `prepare OUTDIR` | `OUTDIR/setup.iso` (the CD with our answer file, OEM set, keyboard driver and display miniport laid over it) and `OUTDIR/disk.raw` (a disk as `arcinst` leaves it, with the local source on D:). Environment is listed in its header. |
| `mkiso.sh`, `mkdisk.sh`, `mklocalsrc.sh` | the three steps `prepare` runs |

The answer file and `txtsetup.oem` are per machine:

| Machine | Directory | OEM disk | Display | Keyboard |
|---|---|---|---|---|
| Origin 200, Origin 2000 | `origint/setup` | `origint.dll` (HAL) | QEMU's VGA card, stock `vga.sys` | `ioc3kbd.sys` as `i8042prt.sys` |
| O2 | `windo2/setup` | `windo2.dll`; stock `aic78xx.sys` asked for by name | `gbe.sys` as `jazzg364.sys` | `macekbd.sys` as `i8042prt.sys` |
| Indy | `windy/setup` | `windy.dll`, `wd33c93.sys` | `newport.sys` as `jazzg364.sys` | stock `i8042prt.sys` |

Why the CD carries a driver under a stock name: text-mode Setup loads `i8042prt.sys` and the frame-buffer entry's `jazzg364.sys`
from the CD whatever the machine has, and an OEM disk cannot name a keyboard or display for a machine whose tree matches no
`[Map.*]` line. The stage's tree names the keyboard `PCAT_ENHANCED`, the mouse `PS2 MOUSE` and a display node `G364` (or `S3`
where a VGA card is the display), which stock `TXTSETUP.SIF` maps to those files.

The checks that run it are `origin200-setup`, `origin2000-setup` and `o2-setup` in [`tools/bootcheck`](../bootcheck/README.md).
The research behind each answer-file key is in [setup-unattended-probe](../../docs/research/setup-unattended-probe.md).
