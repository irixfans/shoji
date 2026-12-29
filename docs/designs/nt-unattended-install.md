# Unattended NT 4.0 install: the era's mechanisms, what we use today, and the target

Status, 2026-12-04, against shoji `main` `f19694d7`. A design, written from reading, except [section 13](#13-risks-and-what-is-not-known), which records the probes that ran afterwards on the Origin 300 under QEMU: where a statement below says "unknown" and section 13 settles it, section 13 wins. The "observed" ratings below are readings of shipped media (strings and listings of the user's NT 4.0 Workstation and Server CDs, one SGI recovery disc), a read-only look at disks that `origin200-setup` kept, and the notebooks. Not independently reviewed. Nothing has run on hardware. Emulator results are results of that model.

Ratings are the six of QEMU's SGI manual pages: established, observed, software expectation, inferred, approximation, unknown. Here "software expectation" is what a Microsoft article or guide says the software does. Those texts describe x86 and were not run on MIPS. "Observed" means a binary, a file listing, a kept disk or an emulator run. Microsoft's files were read, never copied into the tree. Every hash and string below is a fact about a file, not a copy of it.

This extends [setup-media-and-disks](setup-media-and-disks.md), which says how Setup runs on each machine today, and [tools/ntsetup](../../tools/ntsetup/README.md), which builds the inputs. The owner's ruling stands: the install media ship first as a private overlay CD (the user's own NT media plus our files as an OEM tree), a merged image later ([program plan](../plans/program.md)).

## 1. Answer first

- **The era's way is already most of what we do.** Microsoft's own OEM preinstall (answer file, `$OEM$\TEXTMODE`, `txtsetup.oem`, `ComputerType = OEM`, `[MassStorageDrivers]`, `[DisplayDrivers]`) is what runs Setup unattended on the Origin 200, Origin 2000, Indy, O2 and Origin 300 in emulation. Microsoft's guidance for third-party video drivers (KB Q166028) is the recipe the Indy and O2 display entries follow.
- **No service pack to apply.** Service Pack 1 is the only NT 4.0 service pack Microsoft shipped for MIPS, and every payload file in it is byte-identical to the file already on the retail Workstation CD (8 of 8) and, for the two checked, on the Server CD. A Setup-made disk already carries `CSDVersion` 0x100. No later MIPS pack exists. Section 3.7.
- **What was missing is everything after text mode, and the probes of section 13 show it works.** We never used `cmdlines.txt`, `$OEM$\$$`, drive-letter folders, `$OEM$\Net` or `[Network]`, so every driver beyond the HAL, the SCSI miniport and the display, and every network adapter, serial port, OpenGL driver and audio driver, is put on the disk by editing it afterwards (`tools/ntsetup/refresh`, `bigdisk.sh`) or by driving the GUI with keystrokes. Those are the patches that should become Setup inputs (section 5).
- **Three keys reach the guest** in every existing Setup check: Return on the closing dialog, Ctrl+Alt+Delete and Return at logon. The earlier probe found no key that skips the closing dialog, but `NoWaitAfterGuiMode = 1` does, and an INF run from `cmdlines.txt` that sets Winlogon's `AutoAdminLogon` skips the logon: an Origin 300 install then reached the desktop with no key in three runs out of three (section 13). The autologon is used once.
- **Sysdiff ships for MIPS; Sysprep does not, as far as we can find.** Sysdiff is for applications and cannot carry drivers (Microsoft says so). Sysprep for NT 4.0 exists (October 1998), but nothing we found says it was built for MIPS. The era's supported way to clone an NT 4.0 install is to image the disk after Setup's second restart and before GUI mode starts (KB Q162001). That is Route B's first snapshot point (section 8).
- **Video and boot logs** come from one recorder around any run: serial text with host time stamps, and screen frames kept only when the screen changes, encoded to a video with the serial lines as captions (section 10).
- **Twelve packages**, each sized for one builder, in section 12. The first four are tooling and probes that settle what this design marks unknown, so the rest are not built on a guess.

## 2. What was read, and how

| Source | What | Rating |
|---|---|---|
| The user's NT 4.0 Workstation MIPS CD (`NTWKS40A`, the same disc the probe hashed, sha256 `5380dfd9…`) | Listing; the files named below; strings of `WINNT32.EXE`, `SETUPDD.SYS`, `SETUPLDR`, `SYSDIFF.EXE`, `SETUPMGR.EXE` and the expanded `SYSSETUP.DLL`; the MIPS sample `UNATTEND.TXT` | observed |
| The NT 4.0 Server CD (`NTSVR40C`) | `NTOSKRNL.EXE` and `SRV.SYS` hashed against Service Pack 1's | observed |
| Service Pack 1 for MIPS (`SP1_400M.EXE`, from the public copy of Microsoft's FTP tree) | Unpacked; its README, `UPDATE.INF`, strings of `UPDATE.EXE`; every file hashed against the CD's | observed |
| A kept `origin200-setup` disk | Read-only: `NTOSKRNL.EXE` hash, the SYSTEM hive's `CSDVersion`, what Setup left on C: and D: | observed |
| SGI's Silicon Graphics Recovery CD-1 v1.1 (x86 Visual Workstation, volume `NTWKS40D`) | Listing and the OPK, SP4 and QLogic OEM-disk files: how SGI itself shipped NT 4.0 | observed |
| Microsoft KB articles Q155197, Q156795, Q162001, Q166028, Q186336, Q195446, Q97597, via the public KB archive | Answer-file keys, sysdiff, duplication policy, OEM video drivers, upgrade limits, Sysprep for NT 4.0, automatic logon | software expectation |
| The 1998 press release for the NT 4.0 System Preparation Tool | What it is and who could get it | software expectation |
| The NT 4.0 Deployment Guide and its Supplement | Reached only through search snippets (two copies refused connections or access); the `$OEM$` layout and `[OemBootFiles]` rule below come from the KB articles and the snippets | software expectation, second-hand |
| The document library (roots `irix-mirrors`, `irix-artifacts`, `irix-extracts`, `techpubs`; no IRIX source root) | Searched for `unattend.txt`, `OemPreinstall`, `cmdlines.txt`, `sysdiff`, `sysprep`, `txtsetup.oem`, the Deployment Guide and the Resource Kit. It holds no NT 4.0 deployment guide or Resource Kit; the hits are the SGI recovery disc's files and unrelated papers | observed (absence in those roots) |

No Windows or IRIX source and no Windows Research Kit was opened. Expanding `SYSSETUP.DL_` (a cabinet) and the hash comparisons ran in the toolchain container. The host got no packages.

## 3. The mechanisms

### 3.1 The answer file

Microsoft called it `unattend.txt`; Setup reads it as `winnt.sif`. `WINNT32.EXE` for MIPS names `\$WIN_NT$.~LS\WINNT.SIF` and `unattended` in its strings (observed), and our runs read `\MIPS\WINNT.SIF` from the CD (observed, [the probe](../research/setup-unattended-probe.md)). Microsoft's MIPS CD carries a 1,147-byte sample `\MIPS\UNATTEND.TXT` with `[Unattended]`, `[UserData]`, `[GuiUnattended]`, `[Display]`, `[Network]`, `[ProtocolsSection]` and `[TCParameters]` (observed).

| Key | Meaning (KB Q155197) | Us today | Rating |
|---|---|---|---|
| `[Unattended] OemPreinstall = yes` | Copy `$OEM$` and honour OEM sections. Required for most below | set | observed |
| `ComputerType = "name", OEM` | Install the OEM HAL; the HAL must also be in `[OemBootFiles]` | set; the HAL loads | observed; the `[OemBootFiles]` part is not applied |
| `[MassStorageDrivers]`, `[DisplayDrivers]`, `[KeyboardDrivers]`, `[PointingDeviceDrivers]` | `"description" = RETAIL` or `OEM`; the description matches `txtsetup.sif` or `txtsetup.oem` | first two used; the last two never tried | observed (two), unknown (two) |
| `[OemBootFiles]` | Files in `$OEM$\Textmode` that Setup's first phase needs: `txtsetup.oem`, the HAL, each SCSI driver | absent from every answer file | observed: no effect on our staged route, accepted whether it names real or missing files; only `WINNT32.EXE` carries the name (section 13) |
| `NoWaitAfterTextMode = 1` | Restart into GUI mode without a key | set | observed |
| `NoWaitAfterGuiMode = 1` | Restart after GUI mode without a key | absent from the checks; works in the probe | observed on the Origin 300: the closing dialog never shows (section 13) |
| `OemSkipEula`, `[GuiUnattended] OemSkipWelcome`, `OEMBlankAdminPassword` | skip the licence, welcome and password pages | set | observed |
| `[UserData] ProductId`, `FullName`, `OrgName`, `ComputerName` | the CD key page and names | set | observed |
| `[Display]` `ConfigureAtLogon`, `BitsPerPel`, `XResolution`, `YResolution`, `VRefresh`, `AutoConfirm` | the installed mode | set | observed with our OEM displays (Indy 1280 x 1024 x 8, O2 1024 x 768 x 8); not applied to stock VGA, which stays 640 x 480 x 4 on the Origin 300 |
| `[Display] InstallDriver`, `InfFile`, `InfOption` | GUI-mode display INF | tried on the Indy, installs nothing unattended | observed |
| `[Network]` (`InstallAdapters`, `DetectAdapters`, protocol and service sections) | adapters and protocols | absent from the `setup*` sets; the Origin family CDs (`ip27/family`, `ip35/family`) set `DetectAdapters = DetectParams` (`DetectCount = 4`), `InstallProtocols` and `JoinWorkgroup` | software expectation |
| `[LicenseFilePrintData]`, `AdvServerType` | Server only | in `ip35/setup-server` | observed |
| `[GuiUnattended] DetachedProgram`, `Arguments` | a program run beside GUI mode | never used | the strings are in `SYSSETUP.DLL` (observed) |
| `FileSystem = ConvertNTFS`, `ExtendOemPartition` | convert or grow the target partition | never used; `SETUPDD.SYS` knows both | unknown on our disks |
| `/udf` (per-machine unique values) | none in MIPS `WINNT32.EXE` (no such string) | n/a | observed (absence) |

`[data] MsDosInitiated = "1"` and a `\$WIN_NT$.~LS` on the target are not Microsoft-documented here: they are the probe's finding that Setup needs a local source to pick its target ([probe](../research/setup-unattended-probe.md), observed).

### 3.2 The `$OEM$` folders

Setup copies `$OEM$` to `$WIN_NT$.~LS\$OEM$` on the target when `OemPreinstall = yes`. The Deployment Guide's layout (software expectation, second-hand):

| Folder | Where it lands |
|---|---|
| `$OEM$\TEXTMODE` | text mode's OEM files: `txtsetup.oem`, HAL, drivers. No subfolders |
| `$OEM$\$$` | `%SystemRoot%`, with the same structure (`$$\System32` is `system32`); `$$RENAME.TXT` renames files from short to long names |
| `$OEM$\<drive letter>` | the root of that drive |
| `$OEM$\Net`, `$OEM$\Display` | files for the network and display parts of GUI mode (Windows 2000 replaced both with `$1`) |
| `$OEM$\CMDLINES.TXT` | commands run at the end of GUI mode |

On our disks C: is the 6 MB system partition and D: is the NT partition, so `$OEM$\$$` is the safe target and a folder named `C` would fill the partition that holds `osloader`. Q156795 says `$OEM$` sits under the platform's source directory and, because Setup's first phase is DOS, paths under it stay within 64 characters. On MIPS the loader read `$OEM$\TEXTMODE` from the CD root, not from `\MIPS\$OEM$` (error 18, observed). Keep every name 8.3 and every path short anyway.

On MIPS: `SETUPDD.SYS` carries `$OEM$\TEXTMODE` and `$$RENAME.TXT`; `WINNT32.EXE` carries `$OEM$` and `$OEMOPT$`; `SYSSETUP.DLL` carries `$OEM$` and `CMDLINES.TXT` (all observed). Before 2026-12-04 only `$OEM$\TEXTMODE` had run here. Text mode copies `$$` and the drive-letter folders from the local source on D:, and GUI mode runs `cmdlines.txt` from `D:\$WIN_NT$.~LS\$OEM$` (section 13).

### 3.3 `txtsetup.oem` and the OEM disk

Microsoft's own MIPS CD carries an example for a MIPS machine: `\DRVLIB\STORAGE\RETIRED\MIPS\TXTSETUP.OEM` with `OEMSETUP.INF` and its driver files (observed). Its sections are the ones we use: `[Disks]` (description, tag file, directory), `[Defaults]`, one list per component (`[scsi]`, `[Display]`, `[Computer]`, `[Keyboard]`, `[Mouse]`), `[Files.<component>.<id>]` with `driver`, `port`, `class`, `dll`, `hal`, `inf` and `detect` entries, and `[Config.<component>.<id>]` registry values. SGI shipped the same shape for the QLogic ISP1080 and ISP1240 on its Visual Workstation recovery disc (observed). KB Q166028 is Microsoft's recipe for a third-party display: `txtsetup.oem` `[Display]` and `[Files.display.X]`, a `[Config]` that writes `InstalledDisplayDrivers` and `VgaCompatible`, `[DisplayDrivers] "..." = "OEM"` and `[OemBootFiles]` (software expectation). Our Indy and O2 entries follow the same recipe (observed)..

### 3.4 What the MIPS loader cannot be told

Four limits, all from the setup notes and the loader's code, none from a manual:

1. The loader picks the display from the ARC tree through `[Map.Display]` and asks the user on a miss. No answer-file key answers it. The stage names the display node `G364` or `S3` so a stock row matches, and the CD carries our miniport under `jazzg364.sys` ([tools/ntsetup](../../tools/ntsetup/README.md)). Observed.
2. Text mode loads `i8042prt.sys` by that name whatever the machine has, so the CD copy carries our keyboard driver under it. Observed.
3. An interactive OEM disk needs `multi(0)disk(0)fdisk(n)` and `\Device\Floppy0`, which none of these machines has. Inferred.
4. There is no `WINNT.EXE` in `\MIPS` (only `\I386` has one) and `WINNT32.EXE /b` runs inside a running NT, so a blank disk gets its local source from the host (`mklocalsrc.sh`). Observed.

### 3.5 `cmdlines.txt` and what runs after text mode

`cmdlines.txt` starts with `[Commands]` and holds one quoted command per line. It runs near the end of GUI mode, before the first restart, from the `$OEM$` directory (relative `.\` paths are the era's habit, as in Q163914's `.\Rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\diff.inf`; software expectation). It is ignored on an upgrade (Q186336; `NtUpgrade` is always `no` here). Ways to register a component from it:

- an INF run with `rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\x.inf`: `SETUPAPI.DLL` and `RUNDLL32.EXE` are on the MIPS CD, and the string is in MIPS `SYSDIFF.EXE` (observed);
- `regedit /s x.reg`: `REGEDIT.EXE` is on the MIPS CD (observed). `REGINI.EXE` and `REG.EXE` are not (observed), since they belong to the Resource Kit;
- `winnt32 /e:command` runs a program at the end of GUI mode on the staged route. We stage by hand, so `cmdlines.txt` is the equivalent (Q186336, software expectation).

`SYSSETUP.DLL` has no `GuiRunOnce` string (observed), though Setup writes a `RunOnce` key and calls `runonce -r`, so first-logon work goes through `RunOnce` entries an INF adds. NT 4.0 allows no password except blank in an answer file (`OEMBlankAdminPassword`, Q155197).

### 3.6 Network adapters

An adapter goes in `$OEM$\Net\<vendor>\` with its `OEMSETUP.INF`, and `[Network]` names it: `InstallAdapters = Section`, `Section: "<INF option>" = <parameter section>, <oem path>` (Intel's NT 4.0 push-install guide, `..\$OEM$\Net\INTEL\`; software expectation). Each adapter driver (`ioc3net`, `macenet`, `seeq8003` and `bcm570x`) has an `oemsetup.inf` in `drivers/<name>/`. The Indy and Indigo2 answer sets (`ip22/setup*/winnt.sif`) install `seeq8003` this way, with the address from DHCP, and `indy-net` and `indigo2-net` passed on the disks they made (2026-12-11, ten of ten echoes). The Origin 200 and O2 sets carry their adapters under `$OEM$\NET` the same way (`ip27/setup/manifest.toml`, `ip32/setup/manifest.toml`).

### 3.7 Service packs

| Fact | Rating |
|---|---|
| SP1 for MIPS is `SP1_400M.EXE`, a self-extractor holding `UPDATE.EXE`, `UPDATE.INF`, `NTOSKRNL.EXE`, `NTKRNLMP.EXE`, `MSAFD.DLL`, `WS2HELP.DLL`, `SRV.SYS`, `SCHANNEL.DLL`, `W3SVC.DLL`, `IEXPLORE.EXE`, `PATCHDLL.DLL` and a README | observed |
| Each of the eight payload files hashed is byte-identical to the file of the same name on the Workstation CD (`NTOSKRNL.EXE` `538c47cc…`, `NTKRNLMP.EXE` `1bbf5787…`, `SRV.SYS` `40813c53…` and the rest); on the Server CD `NTOSKRNL.EXE` and `SRV.SYS` match as well | observed |
| A kept `origin200-setup` disk runs that same `NTOSKRNL.EXE`, and its SYSTEM hive has `Control\Windows\CSDVersion` = `0x100`, which `UPDATE.INF` also writes (`STF_CSDVER = 256`) | observed |
| So the retail MIPS CDs are already at Service Pack 1, and the guests' "Build 1381: Service Pack 1" line is the CD's own. The CD's `PRODSPEC.INI` says `ServicePackNumber=0`; the label is stale or counts differently, and the files are what run | observed |
| Service Pack 2 for MIPS: Microsoft's SP2 disc has only a one-line `readmips.htm` saying MIPS development is being phased out; SP3, SP4, SP5, SP6 and SP6a have no MIPS directory | observed in the 2026-12-02 acquisition report of the evidence store (listings, not runs) |
| Service packs are not slipstreamed on NT 4.0 (`update /slip` is Windows 2000's); the era's way was `cmdlines.txt` running the pack's installer, which "is not a slipstream" and must be reapplied when components change | software expectation (a 2024 NT 4.0 SP6 how-to, the SP1 README) |
| `UPDATE.EXE` of SP1 starts `SETUP.EXE` with `Unattended = TRUE` or `Unattended = TRUE` and `ForceClose = TRUE`; the switch letters that choose them are not in its strings | observed; the letters unknown |

Decision: the tree applies no service pack. `checkinstall` (package 2) asserts `CSDVersion` = 0x100 and the kernel's hash equals SP1's, which also catches a user's CD that is older. If a CD without SP1 shows up, the fallback is SP1 unpacked into `$OEM$\$$\SP1` and `.\SP1\UPDATE.EXE` in `cmdlines.txt`, whose switches package 3 would settle. Nothing about SP2 and later applies to MIPS.

### 3.8 Sysdiff

`SUPPORT\DEPTOOLS\MIPS\SYSDIFF.EXE` (104,720 bytes), `SYSDIFF.INF` and `SETUPMGR.EXE` are on the MIPS CD (observed). Sysdiff takes a snapshot (`/snap`), the difference after an installation (`/diff`) and writes an INF plus an `$OEM$` tree that `cmdlines.txt` applies (`/inf`, `/apply`, `/dump`, `/m` for the default profile). The MIPS binary names `CMDLINES.TXT`, `$OEM$`, `$$RENAME.TXT` and the same `InstallHinfSection` line (observed strings). It is for applications: "does not support installable services or device drivers" and drops per-user registry settings (Q156795, software expectation). So our drivers do not go through it, and the little software we install (OpenGL driver registration, audio, bench programs) is a few files and registry values that a hand-written INF carries, which is what `sysdiff /inf` would emit. Rating: sysdiff on MIPS never run, unknown.

### 3.9 Setup Manager

`SETUPMGR.EXE` for MIPS (543,744 bytes) is the era's answer-file editor (observed). Its strings include `ComputerType = "%s", "OEM"`, `[OEMBootFiles]` and `txtsetup.oem`, so Microsoft's own editor writes an OEM HAL entry and the `[OemBootFiles]` list together, which is the pairing our files lack. It is a GUI program. We write the files by hand and lint them (package 1). Not used.

### 3.10 Sysprep and disk duplication

| Fact | Rating |
|---|---|
| Microsoft's policy (Q162001): no support for systems made by duplicating a fully installed NT; the exception is NT 4.0 duplicated "after the second reboot" and "before the graphical mode portion" of Setup | software expectation |
| Microsoft announced a System Preparation Tool for NT Workstation 4.0 on 1998-10-06 (free to Select and Enterprise customers, imaging by third parties; later Open licence). Q195446 says it makes the image run a mini-setup wizard and regenerate the SID. A forum post lists the download as `WIN_DEPLOY.exe`, for Intel; neither Microsoft text names an architecture | software expectation; Intel-only is second-hand |
| Windows 2000's Sysprep 1.0 and 1.1 are a different tool (`deploy.cab`, `sysprep.inf`) | software expectation |
| We found no MIPS Sysprep, and none on the MIPS CD | observed (the CD), unknown otherwise |

So for MIPS NT 4.0 the supported duplication point is the one in Q162001, and Route B uses it (section 8). NewSID-style SID rewriting is neither supported nor available to us.

### 3.11 What SGI did

SGI's own NT 4.0 install for the Visual Workstation shipped as a recovery disc (volume `NTWKS40D`): the retail NT 4.0 Workstation disc, a Service Pack 4 tree beside it, OEM driver disks for the QLogic ISP1080 and ISP1240 (`txtsetup.oem`, a tag file, `OEMSETUP.INF`), Microsoft's OPK under `SUPPORT\OPK` (`SETUPMGR`, `SYSDIFF`, `DEVPRE`, `OEMINFO.INI`, `ROLLBACK`), and a template answer file with `OemPreinstall = yes` (`DSP.TXT`). That is x86 and a different product, and its `\I386` has no `$OEM$`. It shows the era's shape for an OEM that ships its own hardware: stock disc, OEM drivers on OEM disks, OPK tools. Observed (listing).

## 4. What we do today

| Piece | What it does | Gap against the era's way |
|---|---|---|
| `tools/ntsetup/prepare` | Makes `setup.iso` (the user's CD with our `winnt.sif`, the OEM set under `$OEM$\TEXTMODE`, and the keyboard and display stand-ins in `\MIPS`) and `disk.raw` (`mkdisk.sh`: a 6 MB system partition and a FAT16 D:, arcinst's geometry; `mklocalsrc.sh`: the CD's `\MIPS`, `KBDUS.DLL` and `$OEM$\TEXTMODE` staged on D:) | Reads its inputs from nine environment variables (`HAL`, `KBD`, `OEM_FILES`, `SETUP`, `HAL_NAME`, `DISPLAY_SYS`...); stages only `$OEM$\TEXTMODE`; no `[OemBootFiles]`, no `cmdlines.txt`, no `$$` |
| `ip22/setup`, `ip27/setup*`, `ip32/setup`, `ip35/setup*` | One `winnt.sif` and `txtsetup.oem` per machine variant: Indy (HAL, `wd33c93.sys`, `newport`), O2 (HAL, `crime`, stock `aic78xx` by name), Origin 200 and 2000 (HAL under `SGI_IP27` and `SGI_IP27_MP`, stock VGA; RAD4 variant for the Origin 200), Origin 300 (HAL under `SGI_IP35_MP`, stock VGA; Server variant) | Mostly copies of each other; no `NoWaitAfterGuiMode`, no `[Network]`, no `[OemBootFiles]`; the IP35 answer file asks for 800 x 600 x 16 which stock VGA ignores; no uniprocessor computer id for the IP35 |
| `tools/ntsetup/refresh` | After Setup, host side with mtools and hivex: replaces `hal.dll` (partition 1 and D:), replaces named driver files wherever Setup installed them, and with `--display` writes a display service and `Device0` into the SYSTEM hive, disables the stock `VgaStart` and `VgaSave`, rewrites hivex's `lh` lists as `lf`, and with `--mode` writes `DefaultSettings` | The desktop checks (Origin 200 and 2000 on RAD4, IP35 on `originfb`, O2, Indy) depend on it; every patch below is a hand edit of what Setup would do from an input |
| `tools/ntsetup/checkdisplay` | After a run: the display files are installed, the service starts at system start with the right `InstalledDisplayDrivers`, the stand-in is disabled | Checks one component |
| `tools/bootcheck` setup checks | `origin200-setup`, `origin200-mp-setup`, `origin2000-setup`, `origin2000-mp2-setup`, `origin300-setup`, `origin300-server-setup`, `o2-setup`, `indy-setup`, `rad4-setup`: markers from the serial console, three screen crops, then the proof stage (System Properties, winmsd) | Send three keys (Return at the closing dialog, Ctrl+Alt+Delete, Return); `origin200-mp-setup` never booted its disk (screen hashes borrowed); `rad4-setup` stops with 0x2E; `origin300-server-setup` is outside the required list; nothing checks what Setup installed beyond the display |
| `*-audio-install` checks | Drive the Multimedia applet by keystrokes and read the hives with `installcheck` | GUI scripting; the INF for the driver disc is the right artifact, its install is not unattended |
| `setup-media-and-disks.md` | Media forms A to E; the overlay CD is form B, the OEM-only merge is form C (the owner's order: B now, C later) | Predates `cmdlines.txt`, `$OEM$\$$` and the SP1 finding |

Two things this audit found that earlier notes had wrong or open:

- the probe said no key in `SETUPDD.SYS` or `SYSSETUP.DLL` skips the closing "installed successfully" dialog. `SYSSETUP.DLL` has `NoWaitAfterGuiMode`, and the probe of section 13 shows it skips it.
- the guests' "Service Pack 1" has no explanation in the notebooks. The CD's files are SP1's (section 3.7).

## 5. Which patches become Setup inputs

| Patch today | Era-correct input | Verdict |
|---|---|---|
| `refresh --hal`: replace `hal.dll` | `ComputerType = "..", OEM`, `txtsetup.oem [Computer]`, the HAL in `$OEM$\TEXTMODE` and `[OemBootFiles]` | Already the install input on four machines. `refresh --hal` stays as the rebuild loop, not an install route |
| `--file i8042prt.sys=...`: our keyboard under the stock name (CD copy and installed) | the CD copy cannot change (limit 2 above). For the installed system: `txtsetup.oem [Keyboard]` and `[KeyboardDrivers] = OEM` | CD half cannot. Installed half: unknown, package 7 |
| `--file ql10wnt.sys=ql12160.sys` (IP35 onboard ISP12160) | `txtsetup.oem [scsi]` and `[MassStorageDrivers] = OEM`, the Indy's `wd33c93` pattern | Can; the stage must report the controller so the loader loads it (the service key keeps six characters: a seven-character one stopped the Indy) |
| `--file serial.sys=ioc3ser.sys` and `ioc4ser.sys` | No answer-file section covers serial ports. An INF from `cmdlines.txt` adds the service and the port | Can through an INF; whether our service can sit beside the stock one without the file swap is unknown |
| `sonic.sys` swapped for `ioc3net`, `macenet` (`bigdisk.sh NET_SYS`) | `[Network] InstallAdapters` with `$OEM$\Net\<adapter>\OEMSETUP.INF` | Can; the INFs are to be written |
| `--display NAME=SYS,DLL`: hive service, `Device0`, `VgaStart` and `VgaSave` off | `txtsetup.oem [Display]` with `[Config]`, `[DisplayDrivers] = OEM`, the loader's stand-in | Indy and O2 already do it. Can for the RAD4 once `rad4-setup` passes (it stops with 0x2E); can for `originfb` |
| `--mode`: `DefaultSettings` | `winnt.sif [Display]` values, honoured by an OEM display that offers the mode, or `[Config]` lines writing `DefaultSettings.*` | Can; the `[Config]` route is unverified |
| Disabling `VgaStart` and `VgaSave` | Follows from Setup never installing the stock VGA as the display, which needs the loader stand-in to be the OEM driver's own binary | Unknown until a RAD4 or `originfb` Setup run shows the service list |
| hivex's `lh` to `lf` rewrite | none | Disappears when no hive is edited. It is a tool artefact, not a Setup step |
| `mkdisk.sh` partition table with arcinst's CHS geometry | `arcinst` from the CD, interactive | Cannot become unattended; the host-made disk and local source stay |
| Closing dialog Return, logon keys | `NoWaitAfterGuiMode = 1` and Winlogon `AutoAdminLogon` through an INF | Can: three zero-key installs on the Origin 300 (section 13). The autologon is used once |
| GL driver value, audio services, bench programs added by hand | an INF per component run from `cmdlines.txt`; files in `$OEM$\$$\System32` | Can: an INF's `AddReg` and `regedit /s` ran from `cmdlines.txt`, and `$$` files were copied (section 13); no driver or service was installed this way yet |
| `autochk.exe` replaced by `osmode.exe` for `origin300-return` | a `RunOnce` entry from an INF | Can; it is a bench program, not product |

## 6. The target, per machine family

One OEM tree per family. The answer file differs by variant. Service pack: none for any row (section 3.7). "Today" is what runs.

| Family | HAL and computer id | Mass storage | Display | Keyboard and mouse | Network and the rest | Mechanism for the rest |
|---|---|---|---|---|---|---|
| Indy, Indigo2 (IP22, IP24) on iris | `windy.dll`, `SGI_IP22`; uniprocessor | `wd33c93.sys` as service `wdhpc3`, `[MassStorageDrivers] = OEM` (today) | `newport.sys` and `newport.dll`, OEM display entry, 1280 x 1024 x 8 (today); `newptgl.dll` | stock `i8042prt` | `seeq8003.sys` through `$OEM$\Net`; `sccser` serial; `hal2` audio | INF from `cmdlines.txt`; the Indigo2 has its own set (`ip22/setup-indigo2`), and `indigo2-setup` passed 2026-12-11 |
| O2 (IP32) | `windo2.dll`, `SGI_IP32` | stock `aic78xx.sys` named in `[MassStorageDrivers] = RETAIL` (today) | `crime.sys` and `crime.dll`, OEM entry, 1024 x 768 x 8 (today; 16 and 32 not run); `crimegl.dll` | `macekbd.sys` as the stand-in `i8042prt` | `macenet.sys`; `maceaud` audio | as above |
| Origin 200 (IP27), also Origin 2000 | `origint.dll`, `SGI_IP27`, and `SGI_IP27_MP` for two processors | stock `ql10wnt` on the ISP1040 | the PsiTech RAD4 as an OEM entry for `rad4.sys`, drawn by the CD's own `framebuf.dll` under its real name, 1280 x 1024 x 32 (blocked by `rad4-setup`'s 0x2E; today Setup runs on QEMU's VGA and `refresh` swaps) | `ioc3kbd.sys` as the stand-in | `ioc3net`, `ioc3ser`; `rad1` audio (optional) | as above |
| Origin 300 (headless), Origin 350, Fuel, Tezro, Onyx 350 (IP35) | `sindows.dll`, `SGI_IP35_MP`; a uniprocessor id to add; Server variant exists | stock `ql10wnt` on the option card (today); `ql12160.sys` as an OEM entry for the onboard ISP12160 | the bench `originfb` at 800 x 600 x 16 as an OEM entry; no SGI head here has a driver | `ioc3kbd` (Cad Duo), `ioc4kbd`, `usbohci` | `ioc4ser`; `bcm570x` on the 350 and Tezro | as above |
| Octane, Octane2 (IP30) | the IP30 HAL; no setup directory or id yet | stock `ql10wnt` | the bench VGA card | `ioc3kbd` | `rad1` audio | no Setup run on record |

Software, for every family: our drivers and the registrations above, and nothing else. The bench programs (`gdiscene`, `glscene`, `stopdesk`, `audiotool`, `osmode`) install only when the tree is built with the bench flag, into `$OEM$\$$\System32\bench`. Microsoft components stay at what the CD installs; Internet Explorer 3.0 is the CD's.

Two notes. The Origin 300 and every IP35 machine are headless products ([program plan](../plans/program.md)). The bench display only serves the checks. The Origin 200's RAD4 is accepted as a frame buffer, and until the 0x2E is understood no Setup run installs it.

## 7. Route A: the full installer, unattended, recorded

Goal: Setup runs from power-on to the desktop with no key, on a recorded screen.

1. **Assemble the tree** (`mkoem`, package 1) from the family's committed source, our built binaries and the user's CD. One tree is the input to everything below.
2. **Build the overlay CD and the disk** (`prepare`, package 9): the user's CD copied with the tree laid over it, two Microsoft files replaced (`\MIPS\I8042PRT.SYS` and `\MIPS\JAZZG364.SYS`, the stand-ins), `CDROM_W.40` untouched. And `disk.raw` with the local source staged by `mklocalsrc.sh`, now carrying the whole `$OEM$` tree.
3. **Run it** through `tools/bootcheck/boot <machine>-install`, admitted by `tools/bootslot/bootslot`, with the recorder (section 10) on. The existing markers (CD start, OEM HAL, text-mode restart, osloader from the disk twice) gate it. No keys are sent.
4. **What Setup does**, with the new inputs: text mode loads the OEM HAL and miniports and copies, then the machine restarts. GUI mode installs, runs `cmdlines.txt` (INFs for the GL driver, audio, serial, the autologon and welcome-box registry values, the bench programs when asked), and restarts by itself (`NoWaitAfterGuiMode`). The installed system logs on by itself (`AutoAdminLogon` with a blank password) and reaches the desktop.
5. **Verify** host side on the kept disk with `checkinstall` (package 2): the files and services the tree says it installed, each with the tree's hash, `CSDVersion`, the autologon values, the display (what `checkdisplay` does) and an empty key log from the first restart on.
6. **Evidence**: video, captions, serial log, three screenshots and the disk's manifest into the evidence store, with the check's usual proof screens (System Properties, winmsd).

The Welcome tip box at first logon can be turned off by an INF run from `cmdlines.txt` that writes the tip's per-user value under `HKCU`: the process that runs `cmdlines.txt` has the Default User profile as `HKCU`, and the new user inherits it (section 13). The proof stage's Esc for it is then not needed on a tree that carries that INF.

## 8. Route B: images from the pipeline

Goal: a finished install per family, made once and handed to another pipeline, without running the installer again.

**Snapshot points.** Two, both made by Route A with the recorder on:

| Point | State | Era-correct | Notes |
|---|---|---|---|
| after text mode, before GUI mode | the disk after the second restart is the one Q162001 supports duplicating; clones run GUI mode on first boot | yes (software expectation) | Per-clone names live in `WINNT\system32\$winnt$.inf`, which text mode writes from the answer file and GUI mode reads: editing its `ComputerName` line on a copy of the disk (`tools/ntsetup/setclonename`) gave a clone that installed under the new name (section 13) |
| after GUI mode, at the desktop | the finished install | no: duplicated fully installed NT, same SID on every clone | Acceptable for isolated emulator guests only; recorded as an approximation, never a claim of Microsoft support. No Sysprep for MIPS to make it right |

**Image content rules.** The image holds Microsoft's files, so it stays private like `disk.raw` and the overlay CD. Screenshots and transcripts may be published ([the replan's rule](../plans/replan.md), setup-media-and-disks 3.2). An image is `disk.raw` as the checks keep it today (a 2 GiB sparse raw disk, arcinst's geometry, system partition 1 and D:), with a manifest: the tree's manifest, the CD's hash, our commit, the check that made it and its result. No refresh step follows it for a normal build. A rebuilt HAL or driver means a new image, or `refresh` on a copy in the development loop only.

**The pipeline (from its maintainers, 2026-12-04).** Disk images are made by a separate image pipeline, which today knows only IRIX:

- A recipe, `irix-images/images/NAME.toml`, is built from ordered fragments (`layers/`, `machines/`, `releases/`) with `include`, `base` and `[[steps]]`. A layer builds on `base`, the newest verified build of another image. Media comes from a cache filled by URL and sha256, or from a local software directory; recipes carry hashes, never bytes.
- It runs QEMU or iris (the recipe's `launcher`), resumes after a stop, and ends every build with a media scrub, a log replay, a sysprep step and a verify boot whose script must print named lines.
- It produces a qcow2, a CHD and a build record, published to the private registry as package `irix-<disk>`, versioned by the recipe's hash; publication to the public distribution site is opt-in. Disks are found only through its index.
- NT needs a new step type, not a second pipeline: an `nt-setup` step that runs this design's Route A, an NT verify script and an NT scrub that do not assume an IRIX shell, and `machines/` fragments for the NT targets. The owner approved adding it through a normal reviewed pull request (2026-12-04). The Discreet work is adding post-install recipe steps to the same runner on its own branch, so the two must not collide.

What this design offers it: the finished `disk.raw` with its manifest (above), the recorder's output for the run that made it, and `checkinstall`'s result. Package 11 holds the adapter and stays unstarted until this section is filled.

## 9. The OEM tree and the overlay CD

One source per family, committed text only. Binaries come in at assembly:

```
ip22/oem/                     (likewise ip27/oem, ip32/oem and ip35/oem; ip27 and ip35 hold variants)
  winnt.sif                   answer file for one variant
  txtsetup.oem                HAL, miniports, display, keyboard entries
  cmdlines.txt                [Commands]: one rundll32 line per INF
  inf/*.inf                   one INF per component: GL driver, audio, serial, autologon, bench
  net/<adapter>/oemsetup.inf  adapter INFs
  manifest.toml               every file the assembled tree holds: name, destination, source
                              (a build output, or the user's CD) and, once built, its sha256
```

The assembled tree is laid over the CD root and also staged into the local source:

```
\MIPS\WINNT.SIF                        answer file
\MIPS\I8042PRT.SYS  \MIPS\JAZZG364.SYS the two stand-ins (the only Microsoft names replaced)
\$OEM$\TEXTMODE\                       txtsetup.oem, HAL, miniports, display .sys and .dll
\$OEM$\CMDLINES.TXT
\$OEM$\$$\SYSTEM32\                    DLLs and the INF files
\$OEM$\$$\SYSTEM32\DRIVERS\            .sys files that INFs register
\$OEM$\NET\<ADAPTER>\                  OEMSETUP.INF and the miniport
```

The overlay CD is the user's CD copied by `xorriso` with this laid over it (level 1 names, as `mkiso.sh` does now). A test compares the CD with the user's original and fails on any path that changed or appeared and is not in the manifest, so the overlay stays "their disc plus our files". Merged forms (the OEM-only image of form C) are later and read the same tree. The CD's `CDROM_W.40` tag and `SETUPLDR` hash are checked as before.

## 10. Video and boot logs

A recorder wraps any run. It replaces nothing in `boot`.

- **Text log**: the serial console with a host time stamp on every line (a second copy; the existing `serial.log` is unchanged), plus each marker the check passes with its time. For the PROM-hosted routes, the PROM's own console text is the same stream.
- **Frames**: a poller asks the emulator for a screen dump on a fixed wall-clock cadence (QEMU through QMP `screendump`, as `qctl shot` does, and iris through its monitor's dump, as the Indy checks do), hashes it, and keeps it only when it differs from the last kept frame. QEMU takes the screen dump from the main thread under its lock (the run tool's screendump notes say so), so the cadence is slow by default (one dump per few seconds) and settable. Frames go to the run's scratch directory as PNG.
- **Video**: `ffmpeg` in the `localhost/shoji-video` container turns the kept frames into one video (H.264 in MP4, each frame held for the wall time to the next kept one, capped so a long wait is a few seconds of video). Captions are a WebVTT file of the serial lines and markers, not burned in, so no font is needed and the video stays small.
- **Phases to show**: firmware text, the loader, blue text-mode Setup, the first restart, GUI mode, the second restart, first boot, desktop, then the proof screens. Setup's own screens and the logon box are Microsoft's, so a video is handled like the screenshots in the publication rule: private by default, published on the owner's word. Open decision for the owner.
- **Desktop boots too**: `RECORD=1` on any desktop check records its boot the same way, which gives the "video boot log" for every machine, not only for installs.
- **Evidence**: video, captions, the timed serial log and `frames.csv` (kept-frame times and hashes) go under the evidence store's `<topic-date>/` with a README and `SHA256SUMS`. The text boot log is also committed under `docs/notebooks/` as the repo's rule asks.
- **Cost**: dumps under heavy host load stall a vCPU, and a load average of hundreds is normal on this host. One run records the dump times so a stall is visible, and the cadence is the lever.

Not decided: iris's dump command name and whether it blocks (read from the Indy checks, never measured). Also open: machines whose firmware console is serial only. The video shows nothing there until the display driver starts, and the captions carry the text.

## 11. What changes in `tools/ntsetup` and the checks

- `prepare` takes the assembled tree, not nine variables. The overlay CD and the local source come from one tree. `setup_stamp` hashes the tree's manifest instead of the answer-file directory.
- `mkoem` (new) assembles a tree from committed text, built binaries and user-CD files, and writes the manifest with hashes. It lints `winnt.sif` against the key list in section 3.1, `[OemBootFiles]` against `txtsetup.oem`'s file entries and the TEXTMODE folder, `cmdlines.txt` against the INFs, and every name against 8.3 and 64 characters.
- `mklocalsrc.sh` copies the whole `$OEM$`, not `TEXTMODE` only.
- `refresh` keeps `--hal` and `--file` for the development loop (a rebuilt binary on a copy). `--display` and `--mode` move to a section of its help marked bench-only, and the hive writer is deleted once the RAD4 and `originfb` entries come from Setup (with it goes the `lh` to `lf` repair).
- `checkinstall` (new) supersedes `checkdisplay`: it reads the kept disk and the tree's manifest and asserts each file by hash, each service's `Start`, `Type` and group, `CSDVersion`, the autologon values, the display (the current `checkdisplay` checks), the answer file's leftovers (`setuplog.txt` says Setup finished) and that `$WIN_NT$.~LS` is gone.
- The setup checks: each gains `[install] keys = 0` (the log must show none sent from the first restart on), loses the three `sendkey` lines, and swaps the `install-done` crop (the closing dialog will no longer appear) for a crop of a GUI-mode screen that does. New Setup runs are needed to record those crops. Until then the check gates on markers and the desktop crop only.
- `origin200-mp-setup`, `rad4-setup` and `origin300-server-setup` stay out of the required list until each passes once with its own screen hashes (today `origin200-mp-setup` borrows them).
- The audio and network install checks move from keystrokes to the INF and `[Network]` route and keep `installcheck` as their verifier.

## 12. Packages

Each is one builder's work: one worktree, one owner per file, tests with the change, the diff read as a skeptical maintainer before it lands. Packages 1 to 4 are probes and tooling that settle the unknowns. None of the rest should start on a guess those four can settle.

| # | Package | Files | Acceptance |
|---|---|---|---|
| 1 | The OEM tree and `mkoem`, with the lint and the overlay test: move the Indy's and the O2's files into `ip22/oem` and `ip32/oem`, add `[OemBootFiles]`, build both trees with no change to what is installed | `tools/ntsetup/mkoem`, `prepare`, `mklocalsrc.sh`, `test_oemtree.py`, `ip22/oem`, `ip32/oem` | Host tests pass; the assembled Indy tree equals today's CD overlay plus the new `[OemBootFiles]` lines (a file-list diff); the overlay test fails when a Microsoft path outside the two stand-ins is changed; `indy-setup` and `o2-setup` still pass (they are the proof that `[OemBootFiles]` is harmless, or the finding that it is not) |
| 2 | `checkinstall` | `tools/ntsetup/checkinstall`, its tests | Passes on a kept Indy, O2 and Origin 200 disk with a manifest written for what they hold; fails when a file's hash, a service's `Start`, `CSDVersion` or a leftover is wrong (one failing disk per assertion) |
| 3 | The post-text-mode probe: a `cmdlines.txt`, a `$OEM$\$$` file, a drive-letter file, an INF through `rundll32` and a `RunOnce` entry in a throwaway tree on `origin200-setup`, plus the SP1 `UPDATE.EXE` switch question answered by reading its strings with a disassembler, not by running it | a throwaway tree under `ip27/oem/probe`, the notes in the Origin notebook | The kept disk shows each marker where it should be (read host side), with the running directory, user and drive each ran with; or the notebook says which did not run and what Setup printed. Settles section 3.2's unknown |
| 4 | The snapshot-point probe: stop the Origin 200's run after the second osloader line and read the disk | a small script, the notebook | The notebook lists what is on C: and D: at that point (the answer file's copy, `$WIN_NT$.~LS`), and a clone from that point boots to GUI mode. Settles Route B's per-clone name |
| 5 | Hands-off to the desktop: `NoWaitAfterGuiMode`, `AutoAdminLogon` (an INF, blank password), the Welcome tip, key log, check edits | `ip27/oem` (Origin 200 first), the check's toml, `boot` | `origin200-setup` passes with zero keys sent from the first restart on, run three times; the closing dialog never appears (the recorder shows it) |
| 6 | Network adapters by Setup: `oemsetup.inf` and `[Network]` for `ioc3net` and `macenet`; the checks' `sonic.sys` swap removed | `ip27/oem/net`, `ip32/oem/net`, the two net checks | `origin200-net` and `o2-net` ping both ways on a disk Setup made, with no swapped file; `checkinstall` finds the service and the INF's registry values |
| 7 | The OEM keyboard entry: `[Keyboard]` and `[KeyboardDrivers] = OEM` for the installed system, the stand-in kept for the loader | `ip32/oem`, `ip27/oem`, notebook | The installed `i8042prt` service is our driver with no file swap on a disk Setup made, or the notebook says Setup refused and what it printed (then the swap stays and this row of section 5 reads "cannot") |
| 8 | The IP35 miniport and the display entry: `ql12160.sys` as an OEM `[scsi]` entry for the onboard ISP12160, `originfb` as an OEM display entry with its one mode, a uniprocessor id | `ip35/oem`, `ip35` setup checks | A new `fuel-setup` (or the Origin 300 on the onboard controller) installs and logs on with no `refresh` call and the display at 800 x 600 x 16 |
| 9 | The overlay CD builder and the bench flag: `prepare` on the tree only, the bench programs behind a flag, the manifest on the CD | `tools/ntsetup/prepare`, `mkiso.sh`, the checks' `setup_src` | Every Setup check builds its inputs from a tree; the stamp changes when the manifest changes and not when only a HAL rebuilds |
| 10 | The recorder | `tools/bootcheck/record`, its tests, the container recipe | A two-minute capture of a desktop check yields an MP4 that `ffprobe` reads, a caption file whose first and last cues match the serial log's, a `frames.csv` whose count equals the distinct frames, and a stall figure; a run with a frozen screen yields a video of a few seconds; a missing dump is logged, not fatal |
| 11 | The image maker and the adapter to tezro-iris | `tools/ntsetup/mkimage`, the adapter | Blocked on section 8's blank. Meanwhile `mkimage` writes the image, its manifest and the checks' verdict beside the run; a second `checkinstall` of the image passes |
| 12 | `<machine>-install` wrappers and the full run per family, with video | `tools/bootcheck/boot`, check files | For the Origin 200, Origin 2000, Indy, O2 and Origin 300, one run each, zero keys, video and captions in the evidence store, `checkinstall` passes, and the video's last frame is the desktop |

Status of packages 1 to 5, 2026-12-04, on the Origin 300 (shoji `unattend-probes`): packages 3, 4 and 5 are done as probes and their answers are in section 13, with `prepare` and `mklocalsrc.sh` taking a whole `$OEM$` tree (`OEM_TREE_CD`, `OEM_TREE_LS`). Package 1 is partly done: `[OemBootFiles]` is harmless and inert (section 13) and the tree is staged, but `mkoem`, its lint and overlay test and the `ip22/oem` and `ip32/oem` trees are not written, and `indy-setup` and `o2-setup` were not run (no Indy or O2 bench was set up). Package 2 is partly done: `tools/ntsetup/checkinstall` exists with a test per assertion and passes the kept Origin 300 disks, but it has no manifest for the Indy, O2 or Origin 200 and has not read their disks. Package 5 here is the Origin 300, not the Origin 200, and `origin300-setup`'s own check file still sends its three keys: the check edits are not made.

Packages 5 to 8 may run in parallel after 1 and 3. Package 12 needs 5, 9 and 10. Section 7's unknowns close with packages 3 and 4, and the RAD4's Setup (the 0x2E) is separate work that the Origin 200 and 2000 rows of section 6 wait on.

## 13. Settled by the probes, and what is not known

Every row of the first table is **observed** in an emulator run, except where a row says inferred or read: NT 4.0 Workstation Setup (the user's CD) on QEMU `origin300` with the Origin 300 answer file and OEM set, run by `tools/ntsetup/probe` with the inputs in `tools/ntsetup/probes`, on 2026-12-04. Each run is recorded on video and its disk was read host side by `tools/ntsetup/probecheck`. The evidence store holds the logs, videos and screens in `unattend-probes-20261204/` with a README and `SHA256SUMS`; the [notebook entry](../notebooks/shared.md#2026-12-04-what-setup-does-with-oem-inputs-on-the-origin-300) quotes the lines. Emulator results are results of that model: the Origin 300 is the family used here, and the Origin 200, Indy and O2 were not run. The Setup code is the same MIPS binaries on each, so the copy and `cmdlines.txt` behaviour should carry over, but that is an inference, not a run.

| Question | Answer | Evidence |
|---|---|---|
| Does MIPS Setup copy `$OEM$\$$` and the drive-letter folders? | **Yes.** Text mode does it, from the local source on D: (`$WIN_NT$.~LS\$OEM$`): a file under `$$\PROBE` and `$$\SYSTEM32` reached `D:\WINNT`, `C\` reached the root of C: (the 6 MB system partition), `D\` and a subfolder of it reached the root of D:. All were already on the disk at the first osloader line, before GUI mode | 2 runs of the marker tree; disk at the first osloader line |
| Which `$OEM$` does Setup read, the CD's or the local source's? | **The local source's.** With `MsDosInitiated = "1"` the CD's copy is never read: a file that exists only in the CD's `$OEM$` reached nowhere, a name in both trees came from the local source, and the CD's `CMDLINES.TXT` did not run. The tree must be staged on D: as `mklocalsrc.sh` now does | same runs |
| Do `$OEM$\Net` and `$OEM$\Display` land anywhere? | **No.** Files in them stay in the local source and go with it; nothing copies them unless an INF or the `[Network]` and `[Display]` sections name them | same runs |
| After text mode Setup removes the sources of `$$` and `D\` from the local source and keeps `C\`'s | observed (the listing run by `cmdlines.txt`, `D:\PRBCMD3.TXT`); not understood | one run's listing |
| Does Setup run `cmdlines.txt`? | **Yes**, in GUI mode with the local source still on D:. The running directory is `D:\$WIN_NT$.~LS\$OEM$`, so `.\file` paths work. The environment has `SystemRoot=D:\WINNT`, `USERPROFILE=D:\WINNT\Profiles\Default User`, `COMPUTERNAME=MACHINENAME` and no `USERNAME`. Commands run as written: `cmd /c ... > D:\file` redirects, `rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\X.INF` runs an INF (its `AddReg` wrote a `REG_SZ`), `regedit /s .\X.REG` imports a file, and `cmd /c` runs a `.cmd` file that `$$` copied | 2 runs |
| When does a `RunOnce` value an INF adds run? | **At the end of GUI mode, in the same context as `cmdlines.txt`** (same running directory and environment), not at the first logon. The value is gone from the registry afterwards | 2 runs |
| Does Setup honour `[OemBootFiles]` with `ComputerType = "...", OEM`? | **No, it makes no difference on this route.** A section naming `txtsetup.oem` and the HAL, and one that also names a file the OEM set lacks, both installed exactly as the unchanged control did: the serial logs are equal (timing aside), the file lists are equal, `setuplog.txt` is equal. The section name is a string only in `WINNT32.EXE` (the stager that runs on a running NT), not in `SETUPLDR`, `SETUPDD.SYS` or `SYSSETUP.DLL`. Setup copies the section into `$winnt$.inf` without acting on it. The HAL still needs `ComputerType = "...", OEM` and its `[Computer]` line; nothing else is needed for it | control and two variants; strings of the four binaries |
| Does `NoWaitAfterGuiMode = 1` remove the closing dialog? | **Yes.** With no key sent Setup restarted by itself and the installed system came up at Begin Logon. The dialog's crop was in none of 330 kept video frames, and the same scan found it in 1 of 245 frames of a run that shows it | 1 run alone, 3 with the autologon |
| Does `NoWaitAfterGuiMode` with `AutoAdminLogon` give an install with no key? | **Yes.** `AutoAdminLogon` = 1, `DefaultUserName`, a blank `DefaultPassword` and `DefaultDomainName` written by an INF from `cmdlines.txt` logged Administrator on, with `OEMBlankAdminPassword = 1`, and the run reached the desktop with no key sent: 3 runs of 3 (the closing dialog was absent in all three). Without the INF the same answer file stops at Begin Logon | 3 runs, 1 control |
| Is the autologon permanent? | **No: used once.** After each of the three runs `AutoAdminLogon` reads 0, and a second boot of one of those disks stopped at Begin Logon. Who resets it was not found (Winlogon after the first logon is the reading that fits). A permanent autologon needs more than this INF | 3 disks, one reboot |
| Can an INF turn the Welcome box off? | **Yes.** An INF's `HKCU` value written from `cmdlines.txt` landed in the Default User profile and in Administrator's, which was made from it; with `Explorer\Tips\Show` = 0 the first logon showed no Welcome box (the run without it showed the box) | 1 run, 1 control |
| What is on the disk when the guest restarts into GUI mode, and does a clone from there work? | **A copy of the disk at the first osloader line** (the only restart before GUI mode on this route, since our staging replaces `winnt.exe`'s) has: on C: `os\winnt40` and the `C\` marker; on D: `$WIN_NT$.~LS` with the CD's `\MIPS`, the rest of `$OEM$`, and `WINNT` with `system32\$winnt$.inf`. That file is the answer file's sections in INI form with quoted values plus a `[data]` block (`sourcepath = "\device\harddisk0\partition2\$win_nt$.~ls"`, `MsDosInitiated = "1"`), so it holds `ComputerName`. Booted with no CD, the copy ran GUI mode to the closing dialog and the desktop, and with `ComputerName` edited to `CLONEA` the installed system's name was `CLONEA` (`tools/ntsetup/setclonename`). This is the point Q162001 supports duplicating. At the second osloader line (after GUI mode) the local source is gone, `$winnt$.inf` is still there with `dospath=D:\$WIN_NT$.~LS` added, and C: has `CONFIG.SYS` and `AUTOEXEC.BAT` | 1 run's two copies, 1 clone run |
| Does the finished disk have a `$winnt$.inf`? | **Yes** on the Origin 300 disks here (`WINNT\system32\$winnt$.inf`). The earlier reading of a kept Origin 200 disk (section 8) found none; the two disagree and the Origin 200 disk was not read again | listings of 10 finished disks |
| What does SP1's `UPDATE.EXE` take? | `/U` runs `SETUP.EXE` with `Unattended = TRUE`; `/F` the same plus `ForceClose = TRUE`; `/X` waits for it (inferred from the call's arguments); a `-` works as `/`. Read from the disassembly, not run. Section 3.7's fallback needs only `/U` | read, see the notebook |
| Does the Origin 300's Setup disk run SP1? | **Yes**: `CSDVersion` = 0x100, and the installed `ntoskrnl.exe` (the multiprocessor kernel, as the computer id ends in `_mp`) hashes to `1bbf5787db45...`, the `NTKRNLMP.EXE` that section 3.7 shows is SP1's and the CD's, on the Origin 300 as on the Origin 200 | `checkinstall` and a hash on kept disks |

The remaining rows are not settled.

| Item | Rating |
|---|---|
| An INF run from `cmdlines.txt` installs a driver or a service (the INFs so far only wrote registry values) | unknown; an `AddReg` of a service key and a copied `.sys` are the next probe |
| Whether the MIPS `$OEM$\Net` and `[Network]` route binds an NDIS miniport with the answer file alone | software expectation; never run |
| Setup honours `[KeyboardDrivers] = OEM` and `[Config]`'s `DefaultSettings` lines | unknown (packages 7, 8) |
| `AutoAdminLogon` stays on past the first logon | unknown; observed to be reset (above) |
| The probes' results on the Origin 200, Indy and O2 | inferred from the same Setup binaries; not run |
| Sysdiff and `SETUPMGR` run under emulated MIPS NT | unknown; not needed by this design |
| NT 4.0 Sysprep has a MIPS build | unknown; none found |
| The retail disc a user brings is the one hashed here | the tree checks `SETUPLDR`, `TXTSETUP.SIF`, `CDROM_W.40` and, new, the kernel's hash against SP1's; other discs untested |
| Video of Setup is publishable | decision for the owner |
| Setup's Microsoft-visible behaviour on hardware | none observed; everything is emulation |

Sources: the setup-unattended probe and the Setup-fixes notebook entries (this repository); Microsoft Knowledge Base articles [Q155197](https://jeffpar.github.io/kbarchive/kb/155/Q155197/), [Q156795](https://jeffpar.github.io/kbarchive/kb/156/Q156795/), [Q162001](https://helparchive.huntertur.net/document/45510), [Q166028](https://jeffpar.github.io/kbarchive/kb/166/Q166028/), [Q186336](https://jeffpar.github.io/kbarchive/kb/186/Q186336/), [Q195446](https://jeffpar.github.io/kbarchive/kb/195/Q195446/), [Q97597](https://ftp.zx.net.nz/pub/Patches/ftp.microsoft.com/MISC/KB/en-us/97/597.HTM); Microsoft's [1998 announcement of the System Preparation Tool](https://news.microsoft.com/source/1998/10/06/microsoft-announces-system-preparation-tool-for-windows-nt-workstation-4-0/); Intel's NT 4.0 push-install guide (`pushnt.htm` in a public driver-disc mirror); and an [NT 4.0 SP6 preinstall how-to](https://www.heretical.com/sgs-2024/nt4-sp6.html) for the `cmdlines.txt` shape.
