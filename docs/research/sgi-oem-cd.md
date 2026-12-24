# An SGI Setup CD built the way a vendor's NT 4.0 CD was built

Research note. Question: our tool builds a new NT 4.0 MIPS Setup ISO, the SGI CD, from the Microsoft
NT 4.0 ISO. How should that CD install our HAL and display driver "as if Microsoft shipped
SGI support", using only mechanisms that Microsoft or real OEMs used? And how did NT 4.0 display
drivers get their registry settings?

The files and mechanisms are described in the
[reference page](nt4-setup-media-reference.md), which this note cites by section. Ratings are the
reference page's: **O** observed in a file we hold, **D** stated in a document we hold, **I**
inferred, **U** not tested or unknown. Document paths name files in the project's document library.
No guest was run for this note, and nothing here ran on hardware.

## Summary

- **There is a precedent for exactly this, and it is not the one we assumed.** SGI shipped a complete,
  edited NT 4.0 Workstation CD for its Visual Workstation 320 and 540 (O, reference section 7). SGI
  edited Microsoft's `TXTSETUP.SIF`, `LAYOUT.INF`, `DOSNET.INF`, `DISPLAY.INF` and the `SYSTEM`
  hive template in place and added its own HAL, display driver and other drivers to the I386
  tree. Its manual says stock NT does not install on the machine and the SGI CDs must be used (D).
  It is x86, not MIPS.
- **The display `Device0` keys come from the `SYSTEM` hive template on the CD.** That is how
  Microsoft's own drivers get them, on MIPS as on x86 (O, reference section 3). SGI added its display
  driver's service key and `Device0` to that template. Our attempts to write them from
  `TXTSETUP.SIF` alone could not work, because `[KeysToAdd]` is an upgrade-time list (I).
- **Recommended route:** do what SGI did to the Microsoft NT 4.0 ISO, in a new ISO: edit `TXTSETUP.SIF`,
  `LAYOUT.INF`, `DOSNET.INF`, `DISPLAY.INF` and the `SYSTEM` hive template, and add our files. That
  needs no floppy, no `OemPreinstall`, no `$WIN_NT$.~LS` and no firmware that copies Setup files.
- **Not proven:** that this installs on our guests. The hive edit is the single thing to try first (section 5).
- **Not found:** any public account of an OEM-built Setup CD for any MIPS, Alpha or PowerPC machine.
  The evidence says Microsoft merged those vendors into the retail CD, and the vendors that were
  not merged shipped a diskette. The owner's recollection of NEC, DeskStation and Siemens CDs
  stays unconfirmed.

## 1. What OEMs shipped when Microsoft's CD did not cover them

| Platform and vendor | What the evidence shows | Rating |
|---|---|---|
| MIPS: NEC, DeskStation, Siemens Nixdorf, NeTpower, Jazz and PICA | Already merged into the retail CD: `[Map.Computer]`, `[hal]` and `[Display]` entries and their HALs are there (reference section 2). | O |
| MIPS: DeskStation Tyne | `CD:\MIPS\ARCINST` then `CD:\MIPS\SETUPLDR`; a "Tyne Installation Disk" and "Other" for later systems (`reference/oem-nt/deskstation-tyne-users-manual.pdf`). `haltyne.dll` is on the retail CD. | D |
| MIPS: later NEC and Siemens models | No public text found. | U |
| Alpha: Digital | A system-specific "Windows NT 4.0 Installation diskette" for some boards, picked with "Other"; the video driver disk through Custom Setup (`reference/oem-nt/dec-alpha-motherboard-nt-351-40-installation-guide.pdf`). KB Q172806: the 433a and 500a "will require a custom HAL from Digital", renamed `hal.dll` on a boot floppy. | D |
| Alpha: third parties | A hobbyist ES40 page says no HAL diskette ever existed and one was assembled from a related board's (`reference/oem-nt/zxnet-axpemu-es40-hal-diskette.html`). | D |
| PowerPC: IBM, Motorola, FirePower | HALs in the retail PowerPC `TXTSETUP.SIF` (`drivers/nt4-ppc/TXTSETUP.SIF`). Bull: nothing found. | O, U |
| PowerPC: Power Mac port | A patched CD (rewritten `TXTSETUP.SIF`, edited `\PPC`) was tried and dropped for a normal OEM disk with `txtsetup.oem` (`reference/nt-ports/powermac-nt-hal/STORY.md`). It is a modern hobbyist project, not period practice. | D |
| x86 system builders (IBM ThinkPad and others) | `$OEM$\TEXTMODE`, `$OEM$\DISPLAY`, `OemPreinstall`, a `[Display]` section with `InstallDriver`, `InfFile` and `InfOption`, and an edited I386 directory (a replaced `HAL.DLL`) (`reference/oem-nt/ibm-thinkpad-nt40-sp3-unattended-tip-f37a.html`, KB Q166028). | D |
| x86: SGI Visual Workstation | A whole edited NT CD (reference section 7). | O |

Microsoft's OEM Preinstallation Kit (the OPK, in `SUPPORT\OPK` on SGI's CD) contains `SETUPMGR`,
`SYSDIFF`, `DEVPRE`, `OFDISK`, `OFORMAT`, a branded-help sample, `OEMINFO.INI`, `OEMLOGO.BMP` and
sample answer files (O, reference section 6). It automates and brands an install of Microsoft's
media. It has no tool that edits Setup's own files, so it does not tell us how to add a platform.
SGI's CD sits beside it and shows what an OEM that had edited the media looked like. How SGI
produced its edits is not documented in anything we hold; its `; SGI` comments suggest hand
edits to text files, and the hive template grew by exactly 4096 bytes, one bin (O, I).

The OEM-disk path and the OPK path are both for installs that begin from Microsoft's CD. Neither
makes our case, which is a CD that boots on a machine Microsoft never covered and has to carry
the HAL itself.

## 2. How Microsoft added a platform to the CD

The retail MIPS CD shows the pattern, since its vendors were merged by Microsoft (O, reference
sections 2 and 3). A new platform is a set of lines in the same sections, plus files and a
registry template:

| Layer | Carries | Our tool |
|---|---|---|
| `TXTSETUP.SIF` | Menu entries, which files to load and copy, and where. Sections `[Map.Computer]`, `[hal]`, `[Hal.Load]`, `[Computer]`, `[Map.Display]`, `[Display.Load]`, `[Display]`, `[files.*]`, `[Map.SCSI]`, `[SourceDisksFiles]`. | Does it today for most sections. Text edits, reproducible. |
| `LAYOUT.INF`, `DOSNET.INF` | One line per new file. SGI left old size fields stale and the CD worked (O). `DOSNET.INF` matters only to `winnt.exe` (I). | Text edits, reproducible. |
| `SYSTEM` hive template | The service key and `Device0` for each new driver (reference section 3). | New: add keys to a binary hive. Reproducible with a small Rust writer. |
| `DISPLAY.INF` | The adapter's GUI-mode sections (reference section 5). Shipped as a cabinet `DISPLAY.IN_`. | New: expand the cabinet, append our sections, write the plain file, leave the cabinet out. |
| `SETUPREG.HIV` | Setup's own scratch settings. | Leave alone. SGI left it alone (O). |
| The HAL and drivers | Files under `\MIPS`. | Ours, copied in. |
| `HIVESYS.INF`, `HIVEDEF.INF` and the build scripts | The source side of the hives. Not on the MIPS CD (O). | Not needed. |

Microsoft's build produced those hives from INF sources we do not have, so we cannot regenerate
the template from source. We can edit the binary the Microsoft ISO already carries, as SGI did.

"As if Microsoft shipped it", then, means: every SGI choice is a normal row in `TXTSETUP.SIF`,
every file is listed in `LAYOUT.INF`, the display adapter is in `DISPLAY.INF`, and the template
hive already holds the service key. After that the installed system looks like one Microsoft's own
display drivers produce, with no `txtsetup.oem` in the loop.

## 3. NT 4.0 display drivers: where `Device0` comes from

The full table is in reference section 5. In short:

- **`InstalledDisplayDrivers` and `VgaCompatible`** are never written by the miniport. They come
  from one of three places, each documented: the `SYSTEM` hive template (Microsoft's CD drivers,
  O: `Services\jazzg364\Device0` has `framebuf` and `VgaCompatible=0`); a `txtsetup.oem`
  `[Config.<name>]` (an OEM disk, D: DDK example); or the display INF's
  `<service>_SoftwareDeviceSettings` `AddReg` (GUI mode and the Display applet's "Have Disk",
  D, O: the DDK's `VIDEOINF.EXE` writes that skeleton).
- **`DefaultSettings.*`** are in the DDK's `txtsetup.oem` example and nowhere in SGI's template (O).
  They are optional. The applet writes them when the user applies a mode (I).
- **`HardwareInformation.*`** (`ChipType`, `DacType`, `MemorySize`, `AdapterString`) are written by the
  miniport with `VideoPortSetRegistryParameters`, for the Display applet to show. The DDK's S3
  sample does this at `S3.C` line 1932, and the Cirrus, Dell DGX and ET4000 samples do the same (D).
  The DDK has no MIPS Jazz or G364 miniport source, so the Jazz evidence is the retail hive
  (O). Our drivers should write these values from the miniport.

## 4. Recommendation

Build the CD the way SGI built its Visual Workstation CD, to the Microsoft NT 4.0 ISO, in a
new ISO. Each step has a precedent:

| Step | What `sgimkiso` writes | Precedent |
|---|---|---|
| 1 | In `TXTSETUP.SIF`: our computer in `[Map.Computer]`, `[hal]`, `[Hal.Load]` and `[Computer]`; our display in `[Map.Display]`, `[Display.Load]`, `[Display]` (third field the service name) and `[files.<id>]`; keyboard, pointer and SCSI entries likewise; every new file in `[SourceDisksFiles]`. | Retail MIPS file (O); SGI's file (O). |
| 2 | One line per new file in `LAYOUT.INF`, and in `DOSNET.INF` for completeness. Update the size fields of lines we change, which SGI did not. | SGI's files (O). |
| 3 | Add `Services\<ours>` (`Type 1`, `Start 1`, `Group Video`, `ErrorControl 0`) and `Services\<ours>\Device0` (`InstalledDisplayDrivers`, `VgaCompatible = 0`) to the `SYSTEM` template, and a service key for each other new driver. Keep `DefaultSettings.*` out unless a test wants them. | SGI's hive (O); Microsoft's template (O). |
| 4 | Replace `DISPLAY.IN_` with a plain `DISPLAY.INF` holding the retail text plus our `<mfg>.Mfg`, `[<id>]`, `[<id>.SoftwareSettings]`, `<id>_SoftwareDeviceSettings` and `[<id>.Services]`. | SGI's file (O); DDK `VIDEOINF.EXE` skeleton (D). |
| 5 | Add our HAL, miniport, display DLL and other drivers under `\MIPS`. | SGI's I386 tree (O). |
| 6 | Leave `SETUPREG.HIV` and the rest alone. Do not add `winnt.sif`, `$OEM$` or `$WIN_NT$.~LS` for the attended path. | SGI left them (O). |
| 7 | Keep the `--disk` unattended variant and `$OEM$\TEXTMODE\TXTSETUP.OEM` as they are, for people who want an unattended install. It is the documented OEM route (D) and our probe proved it. | KB Q166028 (D); [setup-unattended-probe](setup-unattended-probe.md) (O). |

What to build:

- A binary-hive appender in Rust: open a `regf` file, add keys and values under
  `ControlSet001\Services`, append a bin, fix the header sizes and checksum. Check it by reading
  the result with an independent hive reader in a container, and by diffing against SGI's hive
  (which differs from retail by the keys listed in reference section 7).
- A cabinet reader for `DISPLAY.IN_` in `sgimkiso`, so the retail text is expanded when the SGI CD is built, from the Microsoft ISO. Nothing from Microsoft is stored in our repository.
- The new sections of `TXTSETUP.SIF`, `LAYOUT.INF`, `DOSNET.INF` and `DISPLAY.INF` as templates
  in our repository, with the Microsoft ISO's text spliced around them.
- A test that builds the CD from a recorded copy of each retail file's structure and checks the
  edited files for the new lines. No Microsoft bytes in the fixtures.

Why not the other routes:

- **A virtual floppy** (set out in an earlier note) works through "Other" and keeps `txtsetup.oem`
  the only carrier of `Device0`, at the cost of a new kernel driver and several prompts per install.
  The Alpha and PowerPC OEMs used physical diskettes, so this has a precedent, but there is none for
  a RAM disk. Keep it as a fallback.
- **The stage copying Setup files to disk** (the staged local source) is not a mechanism any OEM
  used for MIPS, and the owner has rejected it.
- **`OemPreinstall` alone** is real and documented, but it only works unattended and needs a local
  source on the disk (O: our probe).

## 5. What the build and the runs showed

`tools/sgimkiso` builds the CD from the Microsoft NT 4.0 ISO, and the `*-blank-iso-setup` checks of
`tools/bootcheck` install it onto an empty 2 GiB disk, answering every Setup screen by key. They have
run to the desktop on the O2, the Origin 200 and the Origin 300 family (job ids in the notebook entry
for the SGI CD). Against the questions this note left open:

1. **The edited hive template is enough.** GUI mode starts the display miniports from the service keys
   the edited `SYSTEM` hive carries, with no `0xC0000143` stop, on all three machines. The regf
   appender writes `lf` and `ri` subkey lists, and `tools/ntsetup/checkcd` reads the result back with
   `hivexsh`, python's `hivex` and `cabextract`, none of them our code. On the O2 the installed
   system runs `crime.sys` and `crime.dll`. The Origin machines run on the bench's VGA card, which
   none of our miniports claims, so there the check reads the installed disk: every miniport of the
   family has its files and a registered service.
2. **GUI mode applies our `DISPLAY.INF` sections.** On the O2 the "Detected Display" box names
   our adapter. On the Origin machines it names the VGA adapter that is there.
3. **Which of `DISPLAY.IN_` and `DISPLAY.INF` wins** was not tested. The build removes the cabinet and
   writes the plain file, as SGI's CD had it, and Setup read it.
4. **The regf writer** is built and passes the checks above. The boot is the test: a hive Windows
   rejected would have stopped the first GUI-mode start.
5. **The retail loader's MIPS handling** holds: text mode picks "SGI Origin 200 and Origin 2000
   (IP27)", "SGI Origin 300 family (IP35), multiprocessor" and the O2's type from `TXTSETUP.SIF` and the
   firmware's identifiers, with no answer file.

Findings that changed the design while building it:

- An answer file on the CD makes text mode write `unattendedinstall="yes"` into `$winnt$.inf` with no
  `msdosinitiated` key, and GUI mode then stops with "Internal Setup data structures are corrupted".
  `syssetup.dll` returns that error when it finds no `msdosinitiated`. The attended CD therefore
  carries no answer file.
- The CD's `$OEM$\CMDLINES.TXT` runs in an attended install, so the lines that belong to the unattended
  install (the autologon) are left out of the attended CD.
- The CD key page's first box does not pass the focus on after three digits, so the check types
  Tab after them.

Still open:

- **Indy and Indigo2** have no blank-disk check yet: the firmware route there is iris with the
  little-endian PROM, and the check needs the partitioner's menus typed on iris's console.
- **The Microsoft-licence question.** SGI edited Microsoft's files under its own licence, and we
  generate the edited files when the SGI CD is built, from the Microsoft ISO, so we ship none of
  Microsoft's bytes. The owner decides whether that line holds.
- **Public precedent for MIPS.** The claim that NEC, DeskStation or Siemens shipped their own Setup CD
  is not confirmed by anything we found. The route does not depend on it.

## 6. Sources

All held in the Library unless noted. The paths under `reference/` and `drivers/` are manifest
paths, and the manifest rows land with the Library update that goes with this note.

Microsoft documents and files:
- KB Q166028, "Installing 3rd-Party Video Drivers with Txtsetup.oem Unattended":
  `reference/microsoft/kb/Q166028-third-party-video-drivers-txtsetup-oem-unattended.html`
  (https://jeffpar.github.io/kbarchive/kb/166/Q166028/).
- KB Q172806, "Creating a WinNT Boot Floppy for DEC ALPHA RISC Computers":
  `reference/microsoft/kb/Q172806-nt-boot-floppy-dec-alpha.html`
  (https://jeffpar.github.io/kbarchive/kb/172/Q172806/).
- KB Q142642, the Windows NT 4.0 readme part 3:
  `reference/microsoft/kb/Q142642-nt40-readme-part3.html`
  (https://jeffpar.github.io/kbarchive/kb/142/Q142642/).
- NT 4.0 DDK (August 1996): `reference/msdn/nt4-ddk-workstation-aug1996.iso`, files
  `DDK/SRC/SETUP/TXTSETUP.OEM`, `DDK/SRC/SETUP/INF/VIDEO/TXTSETUP.OEM`,
  `DDK/SRC/SETUP/INF/VIDEO/<arch>/VIDEOINF.EXE`, `DDK/SRC/VIDEO/README`, `DDK/SRC/VIDEO/INC/VIDEO.H`,
  `DDK/SRC/VIDEO/MINIPORT/{S3,CIRRUS,DELL_DGX,ET4000}`.
- NT 4.0 Workstation CD `NTWKS40A` (build 1381), the MIPS, Alpha, PowerPC and x86 trees:
  `drivers/nt4-mips/{LAYOUT.INF,DOSNET.INF,SETUPREG.HIV,UNATTEND.TXT,SYSTEM,DISPLAY.INF}`,
  `drivers/nt4-mips/TXTSETUP.SIF`, `drivers/nt4-alpha/TXTSETUP.SIF`, `drivers/nt4-ppc/TXTSETUP.SIF`,
  `drivers/nt4-i386/{TXTSETUP.SIF,LAYOUT.INF,DOSNET.INF,SETUPREG.HIV,SYSTEM}`. Source image: the
  Internet Archive item `ntwks-40-a_202601`.
- NT 4.0 hardware compatibility list, July 1996: `reference/microsoft/nt40-hcl-199607-69727-0796.pdf`.
- Microsoft OPK samples, from SGI's CD: `visws/oemcd/SUPPORT_OPK_*`.

SGI:
- Visual Workstation Recovery CD 1 (Internet Archive item `ntwks-40-a_202508`, file
  `NTWKS40A.BIN`; item page `reference/oem-nt/sgi-vw-drivers-archive-item.html`): the edited files
  `drivers/visws/oemcd/I386_*` and `firmware/visws/oemcd/I386_*`.
- SGI Visual Workstation installation guide 007-3703-002 (root `techpubs`,
  `library/manuals/3000/007-3703-002/pdf/007-3703-002.pdf`; 007-3703-003 beside it) and its HTML,
  `reference/oem-nt/sgi-visws-install-guide-007-3703-002-html-pr01.html`.

Vendors and period documents:
- Digital, "Alpha Microprocessors Motherboard Windows NT 3.51 and 4.0 Installation Guide":
  `reference/oem-nt/dec-alpha-motherboard-nt-351-40-installation-guide.pdf`
  (https://download.majix.org/dec/mb_nt_inst_gde.pdf).
- DeskStation Tyne user's manual: `reference/oem-nt/deskstation-tyne-users-manual.pdf`
  (http://www.bitsavers.org/pdf/tyne/DeskStation_Tyne_Users_Manual.pdf).
- IBM, "TP 600,770 - Windows NT 4.0 SP3 instructions for unattended installation":
  `reference/oem-nt/ibm-thinkpad-nt40-sp3-unattended-tip-f37a.html`
  (http://ps-2.kev009.com/pcpartnerinfo/ctstips/f37a.htm).
- JSI Tip 3518, unattended install with third-party mass storage:
  `reference/oem-nt/jsi-tip-3518-unattended-3rd-party-mass-storage.html`.
- AlphaServer ES40 emulation page, zx.net.nz: `reference/oem-nt/zxnet-axpemu-es40-hal-diskette.html`.
- pappadf/powermac-nt-hal: `reference/nt-ports/powermac-nt-hal/STORY.md`.

Read but not acquired. The NT 4.0 Workstation Deployment Guide, chapter 2 (the answer file's
`[DisplayDrivers]` and `$OEM$\DISPLAY` rules), reached through a document-hosting page that refused
the fetch with HTTP 403; its row is in the manifest as `want`. Nothing above depends on it.
