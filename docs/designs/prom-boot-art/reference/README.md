# Reference screendumps of the dual-order image's graphical menu

Made by `ip32/prom/tools/run/run-dual-g.sh SHOJI_DIR menu` (console=g, AutoLoad=No, monitor=h, 1280 x 1024) on the current ship art: the stand-in badge,
little-endian half only. The later art packages regenerate them.

| File | CPU order | sha256 of the PNG (first 16) |
|---|---|---|
| `o2-dual-be-menu.png` | big-endian: equal to stock's menu, no art yet | a5847afa2b757c8d |
| `o2-dual-le-menu.png` | little-endian: stock's menu with the badge | d587ad43db5007c9 |

Build that made them: shoji `6b8c517c54590b921edd285558b35bf173ac161b` (the firmware sources are unchanged by the runner), image `prom.bin`
sha256 `a2f661ee044467011a946012aac00373ac7c4cf00e03dbf09f423b51b9feaed4`, little-endian `firmware.bin` `51a5b00d0278ae053ba17e0126136ec35cad1202f1e2339e081e0c1e14e35edb`,
big-endian `firmware.bin` (-Oz) `2dceae32e6c0d5a4dac3a393e753f6bf469b434ca7fb429730e86cf2d85c7073`, SGI PROM 4.18 unpack `11230c35...`, QEMU O2 branches `7c422cb2fc8`
(`build-fast`), Launcher `8f6807f8c15`, stop at 2,000,000,000 instructions (`--icount 3`).

```sh
SHOT=$WORK/dual-g/menu/shot-le.png; R=docs/designs/prom-boot-art
uv run --script $R/render.py --check $SHOT docs/notebooks/prom/o2-prom-stock-4.18-menu-20261123.png badge   # nothing outside the badge box differs from stock
uv run --script $R/render.py --check $SHOT $R/reference/o2-dual-le-menu.png none                          # this build, exactly
uv run --script $R/render.py --verify $SHOT                                                               # the badge against the mockup
uv run --script $R/render.py --check $WORK/dual-g/menu/shot-be.png docs/notebooks/prom/o2-prom-stock-4.18-menu-20261123.png none   # big-endian: stock's menu
```

`--check` is exact outside its box, which is `badge` (`ART_BOX` in `render.py`: the free corner under WELCOME TO, with room for the cube and flag), `none` or `X0,Y0,X1,Y1`. `test_render_check.py` has its tests.

To prove the glint, take two screendumps of one boot at different instruction counts and run `render.py --glint SHOT_A SHOT_B` (exit 0 when they differ only inside `ART_BOX`, and the count inside is printed; 1 on any pixel outside; 2 when the sizes differ). `render.py --glint-any SHOT...` compares each shot with the first and also fails when none differs inside the box, so an animation that never moves is a failure.
