# Setup probes

Throwaway inputs for `tools/ntsetup/probe`, which runs NT 4.0 Setup on the Origin 300 (QEMU `origin300`, the machine `origin300-setup` uses) and
reads what it left on the disk. They answer what MIPS Setup does with OEM inputs; the answers are in
[the unattended-install design](../../../docs/designs/nt-unattended-install.md#13-risks-and-what-is-not-known). They install nothing a machine keeps.
Everything is our own text. The NT CD and what Setup writes from it are Microsoft's and stay private.

| Directory or file | What it is |
|---|---|
| `tree-ls/` | the contents of `$OEM$` for the local source on D: (`CMDLINES.TXT`, `$$`, `C`, `D`, `NET`, `DISPLAY`, an INF and a `.reg` file for `cmdlines.txt` to run, a `.cmd` file and a `RunOnce` one) |
| `tree-cd/` | the same names with different text, laid over the CD's `$OEM$`: a file in both says which tree Setup read |
| `tree-zerokey/` | `CMDLINES.TXT` and an INF that sets Winlogon's `AutoAdminLogon`, `DefaultUserName`, `DefaultPassword` (blank) and `DefaultDomainName` |
| `oembootfiles.sif` | the Origin 300 answer file plus an `[OemBootFiles]` section naming `txtsetup.oem` and the HAL |
| `oembootfiles-missing.sif` | the same section with a third line naming a file the OEM set lacks |
| `zerokey.sif` | the Origin 300 answer file plus `NoWaitAfterGuiMode = 1` |
| `tree-welcome/` | `tree-zerokey` plus an INF that writes `HKCU` (the Welcome box's `Tips\Show`) |
| `origin300.manifest.toml` | a manifest for `checkinstall`: what a disk the Origin 300 Setup check made must hold |
| `ext-kbd-load-key.add`, `ext-kbd-load-id.add`, `ext-mouse-load.add`, `ext-extender.add` | one extra loader section each, added on top of `ext-kbd.add` by `ext2` (a keyboard load list under the map's key, under the identifier, a mouse load list, and the retail `[Extenders.Load]`) |
| `ext-kbd.add`, `ext-disp.add`, `ext-n.add`, `ext-keys.add` | lines `oemprobe.py extend` inserts into the CD's `TXTSETUP.SIF`: our keyboard and pointer entries, a display entry, a file only that list names, a service key in `[KeysToAdd]` |
| `txtsetup-kbd.oem`, `kbd-oem-sif.add`, `txtsetup-q.oem`, `txtsetup-q-bare.oem` | the OEM-disk forms of the same questions: a keyboard entry with `[KeyboardDrivers]` in the answer file, and a computer entry carrying a `driver =` line with and without `[Config]` lines |
| `tree-svc-addreg/`, `tree-svc-addservice/` | `cmdlines.txt` and an INF that copy a driver file and make its service key (`AddReg`, then `AddService`) |
| `oem-cd.manifest.toml`, `oem-cd.installed.toml` | the Origin 300's OEM tree with a `[[driver]]` table for `ioc3kbd` (group `Keyboard Port`, set by `inf/kbdport.inf`) and no stand-in, which `probe oem-cd` builds with `mkoem`, `mktxtsetup` and `mkiso.sh` (the OEM CD builder), and what `checkinstall` then asserts on the disk besides the built manifest's file and service |
| `behaviour`, `behaviour.script`, `ext-display-config.add` | the Origin 200 disk for NT behaviours the answer sets rely on: Setup with a probe build of `ioc3net` and a display entry of our own, then the Display applet by key, then `probecheck --behaviour`; [the OEM install design](../../../docs/designs/oem-driver-install.md#10-probes) has the answers |
| `oemprobe.py`, `test_oemprobe.py` | the text and byte edits the OEM probes make (extend a SIF by inserted lines only, rename a stage identifier, edit a manifest, give a driver table's SIF lines, count a log's lines by phase) and their host tests (`python3 test_oemprobe.py`, which also builds, lints and verifies every probe's CD tree offline with `xorriso`) |

Run one through the slot queue, with the test bench's inputs (`tools/bootcheck/README.md`, "Running a proof") and a `BUILD` that holds
`hals/ip35.dll` and `drivers/ioc3kbd.sys`:

```sh
WORK=$W/work BUILD=$W/build tools/bootslot/bootslot tools/ntsetup/probe tree
```

The OEM-install probes (the design's section 10) are cases of the same script: `oem-stock`, `oem-kbd`, `oem-kbd-unmapped`, `oem-kbd-oem`, `oem-kbd-load-key`, `oem-kbd-load-id`, `oem-mouse-load`, `oem-kbd-extender`, `oem-fileN`, `svc-addreg`, `svc-addservice`, `q-oem`, `q-oem-bare`, `q-keys` and `oem-cd` (the header of `probe` says what each changes; `oem-cd` is the one that uses the builder, not a hand-edited manifest).
`probecheck --cd NT.iso` reads the user's CD for probe B and prints one line per question; it keeps only section names and short quotes.
`probecheck --compare NT.iso BUILT.iso` hashes every file of both CDs; `mkiso.sh` already checks each CD it builds (every Microsoft file but `TXTSETUP.SIF` byte-identical, `TXTSETUP.SIF` plus inserted lines only), and `probe` also calls the compare and keeps its lines in `verdicts.txt`.

`probe behaviour` needs `QEMU`, `NT_KITS` and a `BUILD` with `hals/ip27.dll`, `drivers/ioc3kbd.sys` and `bochsvga.sys` (it builds `ioc3net-probe.sys` there itself); it boots `origin200`, not the Origin 300:

```sh
WORK=$W/work BUILD=$W/build tools/bootslot/bootslot tools/ntsetup/probe behaviour
```

`probe` records every run (`probe.log`, `NAME.mp4`, `NAME.srt`), compares the serial log and the screens with `origin300-setup`, and for the
probes that install runs `probecheck` on the disk: one `probe NAME: question: yes|no (evidence)` line each. Host tests:
`python3 -m unittest test_probecheck test_oemtree` in `tools/ntsetup`, and `python3 test_oemprobe.py` in this directory.
