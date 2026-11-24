# bootcheck

Boot checks stand in for golden transcripts. A check file in `checks/` names a machine's boot and what
must be true of it: marker lines the serial console shows in order, and the SHA-256 of a pixel crop
of each named screenshot (the Logon Information dialog, the taskbar's Start button). The crops avoid
anything that changes between runs: clocks, the pointer, the dialogs that follow first logon.

| Check | Machine | Emulator |
|---|---|---|
| `origin200-desktop` | Origin 200, uniprocessor kernel | QEMU |
| `origin200-mp-desktop` | Origin 200, two processors | QEMU |
| `origin2000-desktop` | one-node Origin 2000 | QEMU |
| `origin2000-mp2-desktop` | two-node Origin 2000, one processor per node | QEMU |
| `indy-desktop` | Indy | iris |
| `o2-ntdll` | O2: stock `aic78xx.sys` reads the disk, Win32 starts, stops for want of a display driver | QEMU O2 branches |

- `bootcheck verify CHECK --log SERIAL.LOG --shot NAME=IMAGE` compares one boot with a check file;
  `bootcheck hash IMAGE x,y,w,h` prints the digest to put in one; `bootcheck png` converts a screenshot.
- `boot CHECK` runs the whole thing with the existing launchers: devarc, `origint/guest/bigdisk.sh`
  on a Jazz-made install, `devarc/run-qemu.py` or `windy/run-iris.sh`, then `verify`. The header of the
  script lists the environment it needs. A run takes about eight minutes. `QEMU_O2` names a build of the O2 branches (`sgi-origami-o2-unified-20261122`).
- `stage-build WORK BUILD` builds each port's HAL and the drivers the checks install.
- `imgcmp A B` says whether two PE images differ in anything but the linker's time stamp and
  checksum. A change that only moves code between crates should leave every HAL and driver identical.

Run with `localhost/shoji-kits` as `TOOLCHAIN_IMAGE` and leave `TMPDIR` unset for the container steps,
which makes wine segfault. QEMU's VGA card needs `vgamem_mb=1` to fit a Bridge device window. Boots
recorded from main are in `docs/notebooks/shared/bootcheck/`.
