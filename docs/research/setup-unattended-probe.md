# Unattended text-mode Setup on the Jazz machine: what `setupldr` reads from a CD

Probe. Question (work area G, first step of the [replan](../plans/replan.md)): booted from the
NT 4.0 MIPS CD on QEMU's `magnum` machine, do `setupldr` and text-mode Setup read an answer file
(`winnt.sif`) from the CD, run unattended, and honour an OEM HAL and an OEM mass-storage driver
named by `$OEM$\TEXTMODE\txtsetup.oem`? The replan's pass condition: text setup loads the marker
driver with no key pressed.

Ratings: **O** observed in a run here, **I** inferred, **U** not tested or unknown.

## 1. Result

* **Pass condition met.** With `WINNT.SIF` in the CD's `\MIPS` directory and
  `$OEM$\TEXTMODE\` at the CD root, text setup loads the OEM driver and the OEM HAL with no key
  pressed. Both images are resident in the text-mode kernel's memory, found by their
  TimeDateStamps (section 4). O. The fallback in the replan (a floppy-class component, then an
  edited `TXTSETUP.SIF`) is not needed for this step.
* **`winnt.sif` is read from the directory `setupldr` was loaded from** (`\MIPS`), not from the CD
  root. With the file only at the root, Setup shows its Welcome screen, which the unattended runs on a blank disk never showed. O.
* **`$OEM$\TEXTMODE\` is read from the root of the CD**, not from `\MIPS\$OEM$`. With it only under
  `\MIPS`, `setupldr` stops with "File txtsetup.oem caused an unexpected error (18)". O. (18 is
  ENOTDIR in the ARC status list: I.)
* **Each OEM item needs its own line in `winnt.sif`.** `ComputerType = "<name>", OEM` loads the OEM
  HAL and nothing else; `[MassStorageDrivers]` with `"<name>" = OEM` loads the OEM driver and
  nothing else. `[Defaults]` in `txtsetup.oem` does not select either. O.
* **New blocker found: unattended text-mode Setup crashes once a hard-disk system partition
  exists.** STOP 0x3B in `setupdd.sys`, with Microsoft's own sample answer file too. On a disk with
  no partition it stops cleanly at "No valid system partitions". Interactive Setup passes the same
  disk. Root cause not found (section 5). O. This blocks the rest of G (a hands-off install
  through GUI mode) on this model until it is understood.

## 2. Setup

* Launcher: `main` at `b3649ec215c` with the open branch `magnum-run` (Launcher an earlier change, head
  `84e76b84f2f`) merged into a scratch worktree, because `tools/launcher run magnum` is not on
  `main` yet. QEMU: `sgi-origami` at `af6cbf95158`, built as `build-fast-mips64el`
  (`tools/launcher build qemu --build build-fast-mips64el --targets mips64el-softmmu`). The
  stop-3b crash was also run on the Debian 11.1.2 `qemu-system-mips64el` (O).
* PROM: Library `NTPROM.RAW`, sha256 `93e41c72f77dcb72...`, as in the
  [magnum trace](spike-magnum-arc-trace.md). The PROM NVRAM was copied from that trace's installed
  disk, so the boot menu holds its Start entries.
* CD: `NTWKS40A.iso` (sha256 `5380dfd982055d6e...`). Probe CDs are copies with extra files
  overlaid by [`mkiso.sh`](setup-unattended-probe/mkiso.sh). Everything on them is the user's CD
  plus our files; none is published (replan 5.1). Rewriting with `xorriso` kept every name except
  one in a non-MIPS directory (`DUMPLEXBCE.DLL` became `DUMPLEXB.DLL`). O.
* Disk: 2 GiB qcow2 under the launcher's per-run overlay. Blank, or with a 6 MB system partition
  made by `cd:\mips\arcinst` (Create System Partition), or that plus a 2042 MB FAT `D:` made and
  formatted by interactive Setup.
* Run: ARC menu, "Run a program", `cd:\mips\setupldr`; screens by `tools/launcher screendump`,
  keys by `tools/launcher hmp 'sendkey ...'`. Beyond menu navigation and typing the ARC path, the only key sent was a shift press to
  wake QEMU's stale display. The host load average was 300 to 430 throughout, so every wait was
  long; no result depended on timing.
* Answer file [`winnt.sif`](setup-unattended-probe/winnt.sif) and
  [`txtsetup.oem`](setup-unattended-probe/txtsetup.oem) as used. Marker driver: Microsoft's own
  `null.sys` (3280 bytes, from the CD's cabinet `NULL.SY_`) renamed `marker.sys`. Marker HAL: the
  CD's `halfxs.dll` renamed `markhal.dll`, valid on a Jazz. Both had their PE TimeDateStamp
  changed to `0x23456789` and `0x12345678` and their checksum recomputed
  ([`pets.py`](setup-unattended-probe/pets.py)), so each is distinguishable in memory.

## 3. What each run showed

| Layout on the CD | Disk | Seen | Rating |
|---|---|---|---|
| `\MIPS\WINNT.SIF`, `\MIPS\$OEM$\TEXTMODE\*` | blank | "File txtsetup.oem caused an unexpected error (18)" ([shot](../notebooks/shared/setup-probe/oem-dir-under-mips-only-error-18.png)) | O |
| `\MIPS\WINNT.SIF`, `\$OEM$\TEXTMODE\*`, HAL file with a wrong checksum | system partition | "File `\$OEM$\TEXTMODE\markhal.dll` could not be loaded. The error code is 4" ([shot](../notebooks/shared/setup-probe/oem-hal-bad-checksum-error-4.png)); the path is root-relative and the HAL is loaded by `setupldr` | O |
| both `$OEM$` places, `WINNT.SIF` in both places | blank | Setup runs to "No valid system partitions", no Welcome, no licence | O |
| `\MIPS\WINNT.SIF`, `\$OEM$\TEXTMODE\*`, valid files | blank | same screen ([shot](../notebooks/shared/setup-probe/oem-loaded-then-no-system-partition.png)); HAL and driver resident (section 4) | O |
| as above, `ConfirmHardware = yes` | blank | same screen, no hardware list: the system-partition check comes first | O |
| `\WINNT.SIF` only (Microsoft's sample) | partitions | Welcome screen ([shot](../notebooks/shared/setup-probe/winnt-sif-at-cd-root-only-welcome.png)), so the file was not acted on | O |
| no `WINNT.SIF` | partitions | interactive: licence, hardware list ([shot](../notebooks/shared/setup-probe/control-interactive-hardware-list.png)), partition list ([shot](../notebooks/shared/setup-probe/control-interactive-partition-list.png)), format menu, directory prompt | O (Debian binary; the fork build reached the first Setup screen) |

## 4. Which OEM items are honoured

TimeDateStamps are searched in KSEG0 6 to 9 MiB with `tools/launcher gdb` while Setup waits at the
"No valid system partitions" screen ([`stamps.sh`](setup-unattended-probe/stamps.sh)). A hit is a
mapped image header; each stamp was found once, so it is the loaded image and not a second copy of
the file read from the CD.

| `winnt.sif` | HAL stamp | Driver stamp |
|---|---|---|
| `ComputerType = ..., OEM` and `[MassStorageDrivers]` with `OEM` | found | found |
| `[MassStorageDrivers]` with `OEM` only | not found | found |
| `ComputerType = ..., OEM` only | found | not found |

Output: [driver only](setup-unattended-probe/stamps-driver-only.txt),
[HAL only](setup-unattended-probe/stamps-hal-only.txt). The first run's output filter dropped the
"Pattern not found" lines, so the missing HAL stamp there is the absence of a hit, not a printed
line. After text mode the HAL would be copied as `hal.dll`; that step is not reached (section 5).

Not varied: whether `marker.tag`, the `[Config]` and `[HardwareIds]` sections, or the `key_name`
field of the `[scsi]` and `[Computer]` lines are needed. All were present in every run that loaded
the files. U.

## 5. The unattended crash

* Conditions: `\MIPS\WINNT.SIF` present and a hard-disk system partition present. Every answer
  file tried crashes: the full OEM one, a minimal `OemPreinstall = no` one, Microsoft's sample
  `UNATTEND.TXT` ([shot](../notebooks/shared/setup-probe/unattended-stop-3b-microsoft-sample.png)),
  with `ConfirmHardware = yes`, with `WINNT.SIF` also at the root, with a formatted `D:`, with an
  empty `\$WIN_NT$.~LS\MIPS` on `D:`. Both QEMU builds. O.
* The stop is SYSTEM_SERVICE_EXCEPTION (0x3B). Reading the guest with gdb after it: exception code
  0xC0000005, a read of address 4, at `setupdd.sys` RVA `0x1E08C`. The CD's `SETUPDD.DBG` names the
  function `SpPtDoPartitionSelection`, offset `0x60`, called only from `SpPtPrepareDisks`. The
  instruction loads a pointer through its first argument and reads a field of it; the argument
  points at NULL. O.
* So in unattended mode Setup asks for a default target partition and none was supplied. Interactive
  Setup supplies one. What supplies it unattended is unknown: the local-source directory
  `\$WIN_NT$.~LS` that Microsoft's `winnt.exe` creates is a candidate (I), but an empty one did not
  help. U.
* Local source on the hard disk: with a copy of the whole `\MIPS` directory and `WINNT.SIF` in
  `D:\$WIN_NT$.~LS\MIPS`, `setupldr` started from there
  (`scsi(0)disk(0)rdisk(0)partition(2)\$WIN_NT$.~LS\MIPS\setupldr`) reads the `winnt.sif` beside
  it, then fails to find `txtsetup.oem` (error 18) with `$OEM$` at the `D:` root, at the CD root,
  or both ([shot](../notebooks/shared/setup-probe/hdd-source-oem-error-18.png)). Where it looks in
  that layout is unknown. U.

## 6. What it means for G

* Step 1 passes: the replan's CD route (answer file plus `$OEM$\TEXTMODE`, no floppy) loads our HAL
  and our mass-storage driver. The CD-preparation tool must put `WINNT.SIF` in `\MIPS` and
  `$OEM$\TEXTMODE` at the root, with `ComputerType = "<our HAL>", OEM` and one
  `[MassStorageDrivers]` line per OEM driver. The probe kept the stock Jazz adapter as a `RETAIL`
  line there; whether a section without it still finds the disk is untested (U).
* The next question is the partition-selection crash, because step 3's acceptance (a hands-off
  install on an empty disk) cannot pass while it stands. Candidates to try first: what a
  `$WIN_NT$.~LS` and `$WIN_NT$.~BT` pair must contain for the unattended path to pick a region, and
  whether the crash is a model fault (an interactive run reaches the same code with a region).
* The replan names `ComputerType` matching `[Map.Computer]` as the HAL selector; this probe shows
  the OEM override works without touching `TXTSETUP.SIF`, which is what principle 3 needs.
