# odsy-modes

Converts the user's VPro (Odyssey) `.vfo` video-format files, from their IRIX media's `usr/gfx/ucode/ODSY/vof/`, into the value
[`odsy.sys`](../../drivers/odsy/README.md) reads its extra modes from. The miniport cannot read files, so disk preparation writes
the value to the registry as `REG_BINARY` `OdsyModes` under the service's `Device0` key.

```sh
odsy-modes -o modes.bin /path/to/vof/1280x1024_72.vfo /path/to/vof/1024x768_60.vfo
odsy-modes --hex FILE.vfo...      # the same value as hex on stdout
odsy-modes --inf ODSYMODE.INF /path/to/vof/*.vfo   # an INF that sets the value
```

`--inf` is the install path: put `ODSYMODE.INF` in the OEM tree's `$OEM$` and run it from `CMDLINES.TXT` as the bench INF is
(`rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\ODSYMODE.INF`). It writes `OdsyModes` as a `REG_BINARY` with the
bytes continued over lines of 32. Not run on a guest: whether setup takes a value this size from an INF is unprobed.

Each file's result goes to stderr: converted with its size and rate, or refused with the reason. Exit 0 when at least one file
converted (`--strict`: when all did), 1 otherwise. At most 32 modes go into one value.

**What is converted.** The 320-byte structure IRIX's board manager loads, filled from the file's symbols by the table in odsy's
`devices/display/README.md` ("The 320-byte structure builder in the X module"), with the frame and line tables inline. The value
format and what is refused are [`odsy::timing`](../../crates/odsy/src/timing.rs)'s, so the tool refuses what the miniport would.
Of the shipped ODSY directory that leaves the formats up to 1280 x 1024 without full-screen stereo or dual-head flags (18 plain files, plus the stereo files that fit; not counted without the media). Refused:

- `2@` dual-head formats (the option board's DAC set-up is not fully published) and full-screen stereo (`1280x492_*s`: the format reader's own usability test refuses them in modes the pages do not name). Plain stereo formats are converted: the loader never reads the stereo bits, so a stereo mode set is the tables plus the data-path word;
- formats larger than 1280 x 1024 (the scan-out surfaces and the drawable pitch are sized for that);
- any file whose structure would need a word nothing published gives a value to (the builder stores 0 in words 92, 188, 204,
  228, 232, 256, 284, 312 and 316, and the miniport refuses a record that has them set).

Words 260, 292 and 304 are computed from the file's achieved pixel clock as `odyssey.so` computes them
([`odsy::timing::dcd`](../../crates/odsy/src/timing.rs)): software expectation, from the loader's constants and divider search.

**Host tests.** In the toolchain image:

```sh
tools/toolchain/ctr $W sh /src/tools/odsy-modes/test.sh
```
