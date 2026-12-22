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
* **The STOP 0x3B is explained and avoided: Setup's unattended mode only works on a disk that already holds a
  local source.** `SpPtDoPartitionSelection` picks its default target from one global, set in only one place: when
  `winnt.sif` has `[data] MsDosInitiated = "1"` and some partition holds a `\$WIN_NT$.~LS` directory, that partition
  becomes the target. Without it the global is NULL and the unattended path reads through it. So `winnt.exe`'s staging
  is not optional here (section 5). With the staging and the answer file
  [`winnt-unattended.sif`](setup-unattended-probe/winnt-unattended.sif), text-mode Setup ran start to finish with no key
  pressed, loaded and installed the OEM HAL and driver, GUI-mode Setup then completed, and the installed system reached the
  logon screen. O.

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
  overlaid by [`mkiso.sh`](../../tools/ntsetup/mkiso.sh). Everything on them is the user's CD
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

## 5. The unattended crash: cause, and what avoids it

Read from the shipped `setupdd.sys` (MIPS, build 1381, `TimeDateStamp 0x325ed08f`) with `mips-linux-gnu-objdump` on its
`.text`, function names from the CD's `SETUPDD.DBG`, and confirmed by running; no source was opened. Offsets are RVAs
(image base `0x10000`).

* **The stop.** Reproduced on a hand-made disk with the crash's conditions (an arcinst-style system partition and a blank
  D:, a `WINNT.SIF` with a plain `[Unattended]` section; [shot](../notebooks/shared/setup-probe/unattended-stop-3b-no-local-source.png)).
  `SpPtDoPartitionSelection` (`0x1e02c`) takes a pointer to a region pointer and, at `+0x60`, loads the
  field at offset 4 of the region it points to; `SpPtPrepareDisks` (`0x22a50`) passes it the address of a local. O.
* **Where the pointer comes from.** In `SpPtPrepareDisks`, when the `[Unattended]` section exists (a flag set by
  `SpIsWinntOrUnattended`, `0x245a0`), the loop skips the menu and feeds the function an Enter key and the global at
  `0x517dc`, "the target region". The interactive path shows the menu with a default instead and the user's choice
  fills the local. I.
* **That global has one writer.** `SpPtDetermineRegionSpace` (`0x1fc34`) stores a region into it when a flag at `0x517c1`
  is set and the region contains a directory named by a string at `0x47f98`, which holds `\$win_nt$.~ls`. The flag is set by
  `SpIsWinntOrUnattended` from `[data] MsDosInitiated` in `winnt.sif` (any non-zero decimal). With the flag clear, or
  no such directory, the global stays NULL and unattended Setup crashes. The strings `msdosinitiated`, `floppyless` and
  `skipmissingfiles` sit together in `setupdd.sys`'s data. O (the crash and the working run), I (the exact
  branch conditions, read from the disassembly, not each one run).
* **So the earlier "empty `\$WIN_NT$.~LS` did not help" is explained**: that answer file had no `MsDosInitiated`.
* **The mode changes where Setup reads from.** With the flag set, the install source is the local source and the CD is
  not consulted for files. Traced with `jazz/gdbtrace.py` (a breakpoint on `SpLoadSetupTextFile`), the paths opened are
  `\device\harddisk0\partition2\$win_nt$.~ls\size.sif`, `...\mips\setupp.ini` and
  `...\$OEM$\TEXTMODE\txtsetup.oem` (partition2 is D:, the first logical partition). Other files come from `...~ls\mips\`
  (`SourceDisksNames` says `\mips`). `KBDUS.DLL` is looked for in `\$WIN_NT$.~LS` itself, not in `\mips`. O.

What must be on D: before Setup starts, each found by a failure ([shots](../notebooks/shared/setup-probe/)):

| Layout | Result |
|---|---|
| `\$WIN_NT$.~LS` empty | past the crash; "Setup was unable to verify drive C:" and D: (autochk is not found), then every file copy fails ([shot](../notebooks/shared/setup-probe/local-source-empty-unable-to-verify-c.png)). The verify failure was seen with an empty source and a partition table with other CHS fields; the two causes were not separated |
| the CD's `\MIPS` files in `\$WIN_NT$.~LS\MIPS` only | "Setup could not load the keyboard layout file KBDUS.DLL" ([shot](../notebooks/shared/setup-probe/local-source-under-mips-only-kbdus-not-found.png)) |
| the files in `\$WIN_NT$.~LS` itself | keyboard layout loads, then "unable to copy the file kbdclass.sys", every file: the copy path adds `\mips` |
| files in `\$WIN_NT$.~LS\MIPS` and `KBDUS.DLL` in `\$WIN_NT$.~LS` | text mode runs to the end |
| as above with `OemPreinstall = yes` and no `\$WIN_NT$.~LS\$OEM$\TEXTMODE` | "A problem exists with the OEM Setup Information File ... Line 1 contains a syntax error" ([shot](../notebooks/shared/setup-probe/local-source-without-oem-dir-syntax-error.png)): text-mode Setup reads `txtsetup.oem` again from the local source, on top of `setupldr` reading it from the CD |

* **The partition table's geometry matters.** A disk made with `sfdisk` (255 heads, 63 sectors) made Setup stop with
  "performed maintenance on your hard disk(s) that requires a reboot"
  ([shot](../notebooks/shared/setup-probe/partition-table-chs-mismatch-maintenance-reboot.png)); the table of an arcinst
  disk (64 heads, 32 sectors, copied entry by entry) did not. [`mkdisk.sh`](../../tools/ntsetup/mkdisk.sh) writes
  that table. O.
* **Hands-off needs two more keys.** After text mode, Setup waits at "This portion of Setup has completed successfully.
  Press ENTER" ([shot](../notebooks/shared/setup-probe/text-mode-done-waits-for-enter.png)) unless `[Unattended]` has
  `NoWaitAfterTextMode = 1` (the key name is in `setupdd.sys`; it works). GUI mode asked only for the Administrator
  password ([shot](../notebooks/shared/setup-probe/gui-administrator-password-page.png)) until `[GuiUnattended]` had
  `OEMBlankAdminPassword = 1` (name from `syssetup.dll`), after `ProductId` under `[UserData]` had answered the CD-key page.
  The final "Windows NT 4.00 has been installed successfully" dialog still waits for a click on Restart Computer; no key
  in either DLL's strings skips it. O.
* **To repeat it.** `mkdisk.sh DISK.raw`, then `mklocalsrc.sh DISK.raw WORKDIR TEXTMODE_DIR` (with `NT_CD` set), a CD made by
  `mkiso.sh` from a stage directory holding `MIPS/WINNT.SIF` and `$OEM$/TEXTMODE/`, then `jazz/start.sh NAME DISK.raw CD.iso` with
  `WORK`, `PROM` (the Jazz PROM) and `NVRAM` (a PROM environment with `SYSTEMPARTITION` set, as `arcinst` leaves it) in the environment.
  `jazz/gdbtrace.py` attaches to the QEMU gdb socket `start.sh` makes. The harness runs the host's `qemu-system-mips64el`, not the
  launcher: `tools/launcher run` has no `magnum` subcommand on `main` (the trace's launcher gap 2).
* **Proof run.** `jazz/start.sh` on `mkdisk.sh` + `mklocalsrc.sh` with the OEM set below and
  [`winnt-unattended.sif`](setup-unattended-probe/winnt-unattended.sif) (`ComputerType` and `MassStorageDrivers` as
  OEM, the stamped marker HAL and marker driver of section 2). After the line `cd:\mips\setupldr` and Enter no key was
  sent to text mode, which copied the files, wrote the boot entry and reset the guest by itself (the Jazz PROM then spins
  in its LED loop, so the next step was a cold start of QEMU, as in the trace's quirk 2). On the disk afterwards,
  `\os\winnt40\hal.dll` on the system partition has the marker HAL's stamp `0x12345678` and `\WINNT\system32\drivers\marker.sys`
  exists. GUI mode needed no key until the closing dialog ([shot](../notebooks/shared/setup-probe/unattended-installed-successfully.png)),
  which one Enter closed; the next cold start reached "Press Ctrl+Alt+Delete to log on"
  ([shot](../notebooks/shared/setup-probe/unattended-install-logon-screen.png)). One shift key was pressed per screenshot
  to wake QEMU's stale display; the guest read no other input. O. The marker driver's service entry in the registry
  was not read back.

Not settled: whether `setupldr` started from the hard disk's local source (the earlier "error 18" run) looks for
`$OEM$` somewhere this pass did not try; whether a non-zero `[data]` flag other than `MsDosInitiated` would also
set the region; that `size.sif`'s absence is harmless (Setup ran without one). U.

## 6. What it means for G

* Step 1 passes, and so does the blocker behind it, with one change to the plan's picture: the CD route needs a
  prepared disk. Text-mode Setup's unattended mode cannot run from the CD alone on the Jazz machine; it needs
  `\$WIN_NT$.~LS` on a partition, with `\MIPS`, `KBDUS.DLL` and `\$OEM$\TEXTMODE` in it, which is what `winnt.exe`
  stages. The CD-preparation tool of step 3 therefore also writes that tree onto the target disk (about 75 MB
  from the CD, plus the OEM set), and still puts `WINNT.SIF` in `\MIPS` and `$OEM$\TEXTMODE` at the CD root (`setupldr` reads those).
  The acceptance "on an empty disk, arcinst makes the system partition" becomes: arcinst (or `mkdisk.sh`'s table) makes it
  and the tool stages the source. Not tried: leaving the stock `NCR 53C9X` line out of `[MassStorageDrivers]`.
* The replan names `ComputerType` matching `[Map.Computer]` as the HAL selector; the OEM override works without touching
  `TXTSETUP.SIF`, which is what principle 3 needs, in the CD layout and in the local-source one.
* The Origin 200 needs the same disk and answer file with its own OEM set; section 7 carries it to the desktop.

## 7. The Origin 200 through ntarc: Setup to the desktop

The same disk, answer file and OEM HAL as the Jazz run, now on the Origin 200 through the NT ARC stage, with no key sent but the
Enter that closes GUI mode's last dialog and the logon keys (`tools/bootcheck/boot origin200-setup`, rated O throughout; QEMU
sgi-origami `fcb8415d77e`, `origin200`, 128 MiB, an ISP1040 with the disk at target 1 and the CD at target 4, QEMU's VGA card in slot 5).
The answer file is [`ip27/setup/winnt.sif`](../../ip27/setup/winnt.sif) and the OEM set one HAL
([`txtsetup.oem`](../../ip27/setup/txtsetup.oem)); [`tools/ntsetup/prepare`](../../tools/ntsetup/prepare) makes the CD copy and the disk.
Console and screenshots: [boot log](../notebooks/shared/setup-probe/origin200-setup.boot.txt).

Each stop on the way, and what fixed it:

* **No loader to start.** On a blank disk the PROM's NVRAM says `OSLOADER=sash`. The stage now starts `\mips\setupldr` from the CD when no disk
  holds an NT layout (the replan's "reset into autoboot"), and the system partition defaults to the first disk's partition 1, where `arcinst`
  makes it.
* **STOP 0x1E in `atdisk.sys`, the question the first attempt left open.** `setupldr` loads `atdisk.sys` from `[DiskDrivers.Load]` whatever the machine
  has. Its start-up asks the HAL to translate the ISA ports `0x1f0` and friends (interface type 1). The Origin HAL refuses ISA, `atdisk` goes
  on with a NULL controller base and `AtControllerPresent` (RVA `0x4ed4`) stores `0xaa` at base + 2: parameters `0xC0000005, ..., 1, 2`, the
  stop of the first attempt. It probes those because the tree names no AT controller (I). Accepting the translation as a
  Bridge window address was tried and the first access to such a port ended in a data bus error (STOP 0x2E), so the machine's honest answer, no ISA
  bus, stays. The fix is the configuration information the HAL owns: `HalReportResourceUsage` sets `AtDiskPrimaryAddressClaimed` and
  `AtDiskSecondaryAddressClaimed`, and text mode goes on ([excerpt](../notebooks/shared/setup-probe/origin200-atdisk-isa-translation.boot.txt)). That the claim is what makes `atdisk` skip its default probe is
  inferred from the effect (the stop is gone), not read from `atdisk`'s disassembly. U.
* **No keyboard.** `setupldr` loads `i8042prt.sys` from the CD; the IOC3 has no 8042, so stock `i8042prt` finds nothing and Setup says "did not find a keyboard"
  ([shot](../notebooks/shared/setup-probe/origin200-setup-keyboard-not-found.png)). The CD copy carries our `ioc3kbd.sys` under that name, and the
  local source on D: copies it from there, so the installed system has it too.
* **No display identifier.** With no display controller in the tree Setup stops at "Value 0 on the line in section [Display] with key VGA."
  ([shot](../notebooks/shared/setup-probe/origin200-setup-display-key-missing.png)); with one whose identifier matches nothing it asks for a video adapter.
  The stage names the PCI display card `S3`, which `[Map.Display]` maps to stock `vga.sys`, and QEMU's VGA card then runs at 640 x 480 on
  Setup's `[Display]` answers. A display miniport on the OEM disk (our `originfb.sys` with `framebuf.dll`, as the boot checks use) was tried
  and stopped Setup with "Illegal or missing file types specified in section Files.Display" until a `dll` line was added, then again with the
  same "VGA" key. The RAD4, the real display, is
  not mapped for Setup yet.
* **STOP 0x3B while copying files.** With no keyboard controller in the tree, `SpAddSectionFilesToCopyList` looks up the keyboard section with a NULL key
  ([log](../notebooks/shared/setup-probe/origin200-setup-stop-3b-no-keyboard-controller.boot.txt)). The tree now has the IOC3's PS/2 keyboard (`PCAT_ENHANCED`)
  and mouse (`PS2 MOUSE`), the identifiers `[Map.Keyboard]` and `[Map.Mouse]` use.
* **Restart.** `HalReturnToFirmware` writes the Hub port reset, which brings the processors back big-endian. `devarc/run-qemu.py` flips
  `x-cpu-byte-order` back each time (the emulator's stand-in for the byte-order the real PROM sets).
* **Boot variables.** Text mode sets eight variables through `HalSetEnvironmentVariable`, as a `new;old` list (`OSLOADER=...\osloader.exe;sash`).
  The Origin HAL stored none (EIO); it now writes the PROM's NVRAM through the stage's own code, and the stage boots the first element of a list.
* **`ntoskrnl.exe` missing.** The installed `\WINNT` is on D:, a logical drive: `partition(2)`. The stage numbered only primary partitions.
  Logical drives now follow the primaries, as NT's numbering has them.

Then GUI mode ran unattended and ended at "Windows NT 4.00 has been installed successfully"
([shot](../notebooks/shared/setup-probe/origin200-setup-install-done.png)); one Enter restarts, the installed system showed the Begin Logon box and, after
Ctrl+Alt+Delete, the Logon Information dialog ([shot](../notebooks/shared/setup-probe/origin200-setup-logon-dialog.png)) and, with the blank Administrator password
the answer file sets, the desktop ([shot](../notebooks/shared/setup-probe/origin200-setup-desktop.png)). `Welcome to Windows NT` opens at first logon;
`OemSkipWelcome` does not cover it.

Not run: the Origin 2000, the Indy and the O2 (the Indy needs CD-ROM support in iris), the interactive path, and Setup with the RAD4 as the
display or the IOC3 Ethernet adapter as a network adapter. The whole check ran start to finish once on the rebased tree and passed; an
earlier full run on the tree before its last rebase matched every marker and the install screen and failed only on a logon crop whose hash was
still a placeholder.

## 8. The Origin 2000, the O2 and the Indy

The same answer file shape and OEM mechanism on the other three machines
([notebook, 2026-11-26](../notebooks/shared.md); [`tools/ntsetup`](../../tools/ntsetup/README.md) lists each machine's media). All rated O
(observed in one run) unless marked.

* **One-node Origin 2000: nothing new.** The Origin 200's stage, HAL, answer file and OEM set run unchanged on QEMU's `origin2000` machine
  with QEMU's VGA card on the BaseIO's bridge, and reach the desktop (`origin2000-setup`).
* **The first logon of a Setup-made system opens the Welcome box over the desktop**, and it drops a first Esc while it is still loading,
  so the proof stage sends Esc twice with a pause.
* **O2.** `ip32/setup` holds its answer file and OEM set: the HAL and, because the media's `[Map.SCSI]` has no `aic78xx` line, a
  `[MassStorageDrivers]` entry that names the stock driver. What the stage's tree and the HAL needed:
  * a display node `G364` ahead of `SGI-CRM, Rev B/C`, carrying the same configuration words: `setupldr` looks the display's identifier up in `[Map.Display]` and, on a
    miss, always shows the video menu (no answer-file key answers it); `G364` maps to `jazzg364.sys` plus `framebuf.dll`, which the media fills with `gbe.sys`. Read from the
    shipped `SETUPLDR`, and observed with the real controller alone (notebook, Setup fixes, 2026-11-26); an OEM display entry would need a floppy device;
  * the MACE PS/2 keyboard and mouse nodes under `PCAT_ENHANCED` and `PS2 MOUSE`;
  * no serial controller node. Stock `serial.sys` stopped with 0x2E at the MACE UART's third register (256-byte spacing); that it reads the node's port as consecutive registers is inferred;
  * the AT disk ports claimed in `HalReportResourceUsage`, as on the Origin (inferred from its effect on the Origin; on the O2 it was added before the first run, so its effect there was not seen on its own);
  * `HalSetEnvironmentVariable` padding and polling the flash `env` segment's short last page (before it, Setup's eight boot-variable writes ended in "cannot add a selection to your computer's list of available operating systems"; inferred cause: a read during the part's programming cycle);
  * a machine reset on the HAL's `windo2 HAL: cold reset` line, done by the bench because the model does not act on CRIME's cold-reset bit (approximation of the bench, not of the guest).

  The check also runs with `-icount` because the flash model's 150 us load window is measured in QEMU's virtual clock, which follows a loaded host without it (observed twice; session `o2` confirmed the model matches the part's data sheet).
* **Indy: text mode stops after the kernel banner (cause found: iris).** The stage reads the CD (after selecting 2048-byte blocks with MODE SELECT) and `setupldr` loads the OEM HAL,
  `wd33c93.sys`, `newport.sys` as `jazzg364.sys` and every boot driver. The kernel then repeats a TLB-invalid load fault at `0xC1040000`, a system-cache view of the NLS
  tables that `Phase1Initialization` maps. iris reports BadVAddr as the effective address XOR 2 for a halfword load in its little-endian lane mode, and the multiprocessor
  kernel `setupldr` always loads compares BadVAddr with the address of the faulting instruction and returns without handling the fault when they differ; the installed
  system's uniprocessor kernel has no such check. With the check bypassed in a private copy of the kernel, Setup ran to the installed system's desktop on iris, after the
  Indy tree dropped its serial controller node (stock `serial.sys` stopped the first boot). Evidence: notebook, Setup fixes, 2026-11-26.

## 9. A blank disk cannot start unattended Setup, even after arcinst (2026-12-21)

The O2 on a 2 GiB empty disk with the CD `sgimkiso` makes with `--disk` (its answer file runs text mode unattended and carries `OemPreinstall`, so
the display driver would be registered). The stage finds no partition and runs `ARCINST` from the CD; the run typed Configure Partitions, Create System
Partition, 6 MB. arcinst reported "Partition successfully created" and "Partition formatted successfully" and returned 0, then the stage started `setupldr`. Rated O
(observed in one run each); the readings of `setupdd.sys` are the reading in section 5, repeated on the user's kernel 4.0.1381.1 image.

| Answer file | Screen of text mode | Picture |
|---|---|---|
| as shipped (`[data] MsDosInitiated = 1`) | "Setup is unable to locate the hard drive partition prepared by the MS-DOS portion of Setup", F3 to exit | [no partition prepared](../notebooks/shared/setup-probe/o2-blank-disk-arcinst-then-unattended-no-partition-prepared.png) |
| `[data]` removed | `*** STOP: 0x0000003B`, with `setupdd.sys` loaded | [stop 3B](../notebooks/shared/setup-probe/o2-blank-disk-arcinst-then-unattended-stop-3b.png) |

Why: text mode takes `OemPreinstall` only when `[Unattended]` exists, so OEM preinstall means unattended text mode. Unattended text mode chooses its target
region only when `[data] MsDosInitiated` is set and a partition holds `\$WIN_NT$.~LS` (`SpPtDetermineRegionSpace`); with none, the region it later
dereferences is NULL (STOP 0x3B). `$WIN_NT$.~LS` is also the install source, so it must hold the whole tree. `arcinst.exe` offers only "Configure
Partitions" and "Exit" (its strings), so it cannot stage that source either. A freshly partitioned disk therefore never meets what unattended Setup
needs, and attended text mode registers only the drivers in Microsoft's registry template, which our display driver is not in. Nothing here was worked
around: no registry edit, no pre-installed display service and no floppy.
