# origin200-desktop proof on origin/main b98de6f1

Passed: `bootcheck: origin200-desktop: ok`, exit 0, one run, through `tools/bootslot/bootslot`.

Command: `WORK=... BUILD=<stage-build of b98de6f1, ip27 HAL rebuilt on it; drivers from 7bfa0b5f, which differs only in rad1> INSTALLED=<raw copy of the magnum-made NT 4.0 install> NT_KITS=<software mirror> QEMU=<sgi-origami build 79ab5a233fa, build-fast> tools/bootslot/bootslot tools/bootcheck/boot origin200-desktop`.

- `origin200-desktop.boot.txt`: the serial console. Lines 31-32 show the G364 stand-in node ahead of `SGI-RAD4`; the HAL then reports `OrigiNT HAL (IP27)` and ioc3kbd comes ready.
- `desktop.png`, `logon-dialog.png`, `sysdm.png`, `winmsd-system.png`, `winmsd-version.png`: the screens the check compares, 1280 x 1024.

Not shown: an earlier pass on 7bfa0b5f, before the G364 stand-in landed, is not evidence for this change and is not kept. QEMU is not the current sgi-origami tip.
