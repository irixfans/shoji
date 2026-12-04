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

Run one through the slot queue, with the test bench's inputs (`tools/bootcheck/README.md`, "Running a proof") and a `BUILD` that holds
`hals/ip35.dll` and `drivers/ioc3kbd.sys`:

```sh
WORK=$W/work BUILD=$W/build tools/bootslot/bootslot tools/ntsetup/probe tree
```

`probe` records every run (`probe.log`, `NAME.mp4`, `NAME.srt`), compares the serial log and the screens with `origin300-setup`, and for the
probes that install runs `probecheck` on the disk: one `probe NAME: question: yes|no (evidence)` line each. Host tests:
`python3 -m unittest test_probecheck test_oemtree` in `tools/ntsetup`.
