# NT 4.0 Setup media and OEM install mechanisms: a reference

What the files on an NT 4.0 Setup CD do, how Microsoft, SGI and other OEMs changed them, and
how a display driver's `Device0` registry values get written. Written for later work to cite;
the design that uses it is [sgi-oem-cd.md](sgi-oem-cd.md).

Ratings: **O** observed in a file we hold, **D** stated in a Microsoft or vendor document we hold,
**I** inferred from strings, import lists or structure, **U** not tested or unknown. Nothing here
ran on hardware, and no source for the NT kernel or Setup was opened.

Library ids are paths under `launcher-docs:library/cache/` unless a root is given. The retail
files are from the NT 4.0 Workstation CD `NTWKS40A` (build 1381), the MIPS tree unless named.

## 1. The files on the CD

Text-mode Setup (`SETUPLDR`, then `SETUPDD.SYS`) is driven by `TXTSETUP.SIF`. GUI-mode Setup is
driven by INF files, with `LAYOUT.INF` telling it where each source file is. The parts, with what
each one decides:

| File | Read by | What it decides |
|---|---|---|
| `TXTSETUP.SIF` | `SETUPLDR`, text-mode `SETUPDD.SYS` | Every menu choice and its files in text mode. See section 2. |
| `SYSTEM` (a registry hive, 188,416 bytes on retail MIPS) | text-mode Setup copies it as the target's new `SYSTEM` hive | Every service key the new system boots with, including `Services\<video driver>\Device0`. See section 3. |
| `SETUPREG.HIV` (12,288 bytes) | text-mode Setup, as its own scratch registry | Setup's own settings. 60 lines of dump, the same on x86, MIPS and SGI's CD. Not where drivers go. |
| `LAYOUT.INF` | GUI-mode Setup, INF `CopyFiles` | Which disk and subdirectory a source file is on, and its size. Names the `[SourceDisksFiles]` for INF copies. |
| `DOSNET.INF` | `winnt.exe`, `winnt32.exe` | Which files to copy to the local source (`$WIN_NT$.~LS`). Unused on a CD boot. |
| `DISPLAY.INF` (`DISPLAY.IN_` on the CD, a cabinet) | GUI mode and the Display applet | Display adapters: manufacturer lists, `Device0` software settings, the service to add. See section 5. |
| `SYSSETUP.INF`, `HARDWARE.IN_`, `INTL.IN_`, and others | `SYSSETUP.DLL` in GUI mode | The GUI-mode install steps. |
| `UNATTEND.TXT` | nothing at boot; a sample | The answer-file keys that `winnt.sif` takes (section 6). |

Compressed files on the CD (`NAME.XX_`) are Microsoft cabinets (header `MSCF`), not the older
`SZDD` form (O: `DISPLAY.IN_`, `DESK.CP_`, `SYSSETUP.DL_`, `WIN32K.SY_`). A file listed in
`TXTSETUP.SIF` as `display.inf` is looked up under its compressed name first (I).

Library ids: `drivers/nt4-mips/TXTSETUP.SIF`, `drivers/nt4-mips/LAYOUT.INF`,
`drivers/nt4-mips/DOSNET.INF`, `drivers/nt4-mips/SETUPREG.HIV`, `drivers/nt4-mips/SYSTEM`,
`drivers/nt4-mips/DISPLAY.INF` (the expanded `DISPLAY.IN_`), `drivers/nt4-mips/UNATTEND.TXT`.
The same set for x86 is under `drivers/nt4-i386/`, and `TXTSETUP.SIF` for Alpha and PowerPC is
under `drivers/nt4-alpha/` and `drivers/nt4-ppc/`.

## 2. `TXTSETUP.SIF`: how a platform is added

Microsoft added a platform's choices with one line each in a fixed set of sections. In the
retail MIPS file (O):

| Section | Line shape | Meaning |
|---|---|---|
| `[Map.Computer]` | `id = "name shown in the menu"` | One entry per HAL, in the computer-type menu. |
| `[hal]` | `id = file.dll,2,hal.dll` | Which file is the HAL, and that it is installed under the name `hal.dll`. |
| `[Hal.Load]` | `id = file.dll` (SGI's x86 CD uses `arcsetup.exe,\` here) | The image `SETUPLDR` loads for the text-mode session. |
| `[Computer]` | `id = "name",files.none` | The same menu in the installed-system lists. |
| `[Map.Display]` | `id = "adapter name"` | The text-mode display menu. |
| `[Display.Load]` | `id = driver.sys` | The miniport `SETUPLDR` loads. |
| `[Display]` | `id = "name",files.<id>,<service name>` | The install list. The third field is the service name (I). |
| `[files.<id>]` | `file,destination-code` lines | What is copied for that adapter. |
| `[Map.SCSI]`, `[SCSI.Load]`, `[SCSI]` | the same trio | Mass-storage adapters. |
| `[Map.Keyboard]`, `[Keyboard]`, `[Map.Mouse]`, `[Mouse]` | the same | Input devices. |
| `[SourceDisksNames]`, `[SourceDisksFiles]` | `file = disk,,,,,,,dir,0,0` | The disk and destination for every file. |
| `[Files.NewHives]` | `system, 3, systnew` | Copies the CD's `SYSTEM`, `SOFTWARE._` and `DEFAULT._` as the target's hives. |
| `[KeysToAdd]`, `[Values.*]`, `[KeysToDelete]` | a key per line, and value-name lists | Upgrade-time only (I): our own `[KeysToAdd]` test on a fresh install wrote nothing. They list value names to carry over, not data. |

The retail MIPS file already carries every vendor Microsoft merged before the 4.0 release (O).
`[Map.Computer]` has Jazz and PICA; DeskStation (Tyne, Evolution, UniFlex and Raptor); NEC
(RISCstation R94, R96, R98 and others); NeTpower Falcon; and Siemens Nixdorf (RM200, RM300,
RM400). `[hal]` names `haldti`, `halduomp`, `halfxs`, `halacr`, `haltyne`, `halr94a`,
`halnecmp`, `halr96b`, `halr98mp`, `halr98b`, `halfxspc`, `halntp`, `halflex`, `halsnip` and
`halsni4x`. `[Display]` carries "NEC Built-in (Cirrus-based)", "NEC RISCstation 2200 Graphics
adapter" and a Siemens Nixdorf Cirrus, Matrox and Weitek entry. The retail PowerPC file has HALs
for IBM, Motorola and FirePower machines (`halcaro`, `haleagle`, `halfire`, `halppc`, `halps`,
`halvict`, `halwood`), and the Alpha file has one HAL per supported board. In every case the
vendor's files went into Microsoft's own disc.

Microsoft also used the OEM-disk path itself. The 4.0 readme (KB Q142642,
`reference/microsoft/kb/Q142642-nt40-readme-part3.html`) says the retired storage drivers sit in
`\drvlib\storage\retired\<CPU_TYPE>` on the CD (X86, MIPS or ALPHA). The user copies them to a
floppy labelled "Drivers disk", presses S twice at the adapter prompt, and picks "Other" (D).

## 3. The `SYSTEM` hive template and `Device0`

The file named `SYSTEM` on the CD is a registry hive (header `regf`). Text mode copies it to the
new system's `config\system` via `[Files.NewHives]`, so whatever service keys it holds are there
at first boot, before any INF runs (O: the retail file, and the sizes in `LAYOUT.INF`).

This is how a Microsoft-shipped display driver gets `Device0`. The retail MIPS template holds
about 25 video services with `Services\<driver>\Device0` keys (O). Two examples:

| Key | Values |
|---|---|
| `Services\jazzg364\Device0` | `VgaCompatible = 0`, `Monitor = "drivers\jazz.bvp"`, `InstalledDisplayDrivers = framebuf` |
| `Services\s3\Device0` | `InstalledDisplayDrivers = s3`, `VgaCompatible = 0` |

The text-mode file `HIVESYS.INF` that builds these hives is on the x86 source side only, and is
not on the MIPS CD (O). So the template is a compiled artifact: for Microsoft it came from a
build step, and for us it is a file we hold the bytes of and may edit.

## 4. OEM disks: `txtsetup.oem`

A third party that Microsoft had not merged supplied a disk with `txtsetup.oem`. The DDK documents
the format in `DDK/SRC/SETUP/TXTSETUP.OEM` (Library root `launcher-docs`, path
`reference/msdn/nt4-ddk-workstation-aug1996.iso/DDK/SRC/SETUP/TXTSETUP.OEM`) (D):

- `[Disks]` names each disk and its tag file; `[Defaults]` the default entry per component.
- `[computer]`, `[display]`, `[scsi]`, `[keyboard]`, `[mouse]` and so on list the entries.
- `[Files.<component>.<id>]` lines have a type: `driver`, `port`, `class`, `dll`, `hal`, `inf`,
  `detect`. A `hal` file is copied as `hal.dll`. An `inf` file is renamed so a later
  maintenance Setup can use it.
- `[Config.<service>]` lines `value = key,name,type,data` are written into the new registry. This is the
  only way the disk itself supplies `Device0`.

The DDK's display example writes exactly the values the retail template carries:

```
[Config.xyzdisp]
value = "",MyVal,REG_DWORD,7
value = Device0,VgaCompatible,REG_DWORD,0
value = Device0,InstalledDisplayDrivers,REG_MULTI_SZ,xyzdisp
value = Device0,DefaultSettings.BitsPerPel,REG_DWORD,8
value = Device0,DefaultSettings.XResolution,REG_DWORD,500
value = Device0,DefaultSettings.YResolution,REG_DWORD,400
value = Device0,DefaultSettings.VRefresh,REG_DWORD,3c
value = Device0,DefaultSettings.Interlaced,REG_DWORD,0
```

The DDK's per-vendor samples in `DDK/SRC/SETUP/INF/VIDEO/TXTSETUP.OEM` repeat this for each mode
(`InstalledDisplayDrivers = oem, oem256`; 640 by 480 as `280` and `1e0` in hex).

The disk is read from a floppy: in a text-mode `SETUPLDR` prompt after "Other", and again by
`SETUPDD.SYS` through `\device\floppy0` (O, strings of both).

Digital's Alpha guide documents this flow (D,
`reference/oem-nt/dec-alpha-motherboard-nt-351-40-installation-guide.pdf`): some boards need
the system-specific "Windows NT 4.0 Installation diskette", and the user chooses "other" at the
computer-type prompt after inserting it. The video driver disk goes through Custom Setup, with
display type Other. Microsoft's KB Q172806 says the 433a and 500a "will require a custom HAL
from Digital", and gives the boot-floppy recipe with the HAL renamed `hal.dll`
(`reference/microsoft/kb/Q172806-nt-boot-floppy-dec-alpha.html`). A hobbyist page says the same
for an ES40 that no HAL diskette existed for
(`reference/oem-nt/zxnet-axpemu-es40-hal-diskette.html`).

## 5. GUI mode: `DISPLAY.INF`, the Display applet, `$OEM$\DISPLAY`

`DISPLAY.INF` is the GUI-mode counterpart. In the retail MIPS file (O) it has a `[Manufacturer]`
list, a `<mfg>.Mfg` model list per vendor (with empty placeholders for FirePower, Motorola,
Siemens and NEC, and `[Mips.Mfg]` with Frame Buffer 300 and 364 and VXL484), a `[detect.Services]`
section keyed by `*_COMPAT` ids, and per-adapter sections. A driver `x` has:

```
[x]                       ; CopyFiles=x.Miniport, x.Display
[x.SoftwareSettings]      ; AddReg=x_SoftwareDeviceSettings
[x_SoftwareDeviceSettings]
HKR,, InstalledDisplayDrivers, %REG_MULTI_SZ%, x
HKR,, VgaCompatible,           %REG_DWORD%,    0
[x.Services]              ; AddService = x, 0x2, ...
```

The DDK ships `VIDEOINF.EXE` (per architecture, `DDK/SRC/SETUP/INF/VIDEO/<arch>/`), which asks
for the manufacturer and driver names and writes exactly this skeleton, including
`[%s.OpenGLSoftwareSettings]` (D, O on its strings; Library root `launcher-docs`, path
`reference/msdn/nt4-ddk-workstation-aug1996.iso/DDK/SRC/SETUP/INF/VIDEO/I386/VIDEOINF.EXE`).
So an OEM display INF with these sections is what the DDK told a vendor to write.

What the applet does with it, from the retail `desk.cpl` strings (I): it opens `display.inf` and
a `$OEM$\DISPLAY` directory; reads `detect.Services`; builds `%ws.Services`,
`%ws.SoftwareSettings`, `%ws.OpenGLSoftwareSettings` and `%ws.GeneralConfigData`; writes
`System\CurrentControlSet\Services\%ws\Device%d`; keeps `GraphicsDrivers\{DetectDisplay,
NewDisplay,InvalidDisplay}`; and takes the unattended `[Display]` keys `ConfigureAtLogon`,
`BitsPerPel`, `XResolution`, `YResolution`, `VRefresh`, `AutoConfirm`, `InstallDriver`, `InfFile`
and `InfOption` (O: the last three are in `DESK.CP_` on the MIPS CD). It is not seen to run on
our machines (U).

Unattended GUI-mode display install was documented by Microsoft and used by OEMs. KB Q166028
(`reference/microsoft/kb/Q166028-third-party-video-drivers-txtsetup-oem-unattended.html`, D)
gives `$OEM$\Textmode` with `txtsetup.oem`, `OemPreinstall = Yes`, `[DisplayDrivers]` and
`[OEMBootFiles]`, and warns that `NtUpgrade` must not be `Yes`. IBM's ThinkPad 600 and 770 tip
(`reference/oem-nt/ibm-thinkpad-nt40-sp3-unattended-tip-f37a.html`, D) adds the GUI-mode half: the
display driver disk is copied to `$OEM$\DISPLAY`, and the answer file's `[Display]` names
`InstallDriver = 1`, `InfFile = TRIDENT.INF` and `InfOption = "<adapter name>"`. The same tip
modifies Microsoft's I386 directory for that machine: it renames `HAL.DL_` to `HAL.OR_` and
copies the Service Pack's `HAL.DLL` into I386 so GUI mode can install an AGP display. The
x86 system builders' documented route to their hardware was this one, on top of Microsoft's own
media (D).

### Who writes which `Device0` value

| Value | Written by | Evidence |
|---|---|---|
| `InstalledDisplayDrivers`, `VgaCompatible` | the hive template, `txtsetup.oem` `[Config]`, or the display INF `AddReg`. Never the miniport. | O: retail template; D: DDK example; O: `VIDEOINF.EXE` skeleton |
| `DefaultSettings.BitsPerPel`, `.XResolution`, `.YResolution`, `.VRefresh`, `.Interlaced` | `txtsetup.oem` `[Config]` or the applet when the user applies a mode. The miniport does not write them. Optional: SGI's template has none | D: DDK example; O: SGI hive |
| `HardwareInformation.ChipType`, `.DacType`, `.MemorySize`, `.AdapterString` | the miniport, from `HwFindAdapter` or `HwInitialize`, with `VideoPortSetRegistryParameters` | D: S3 sample `S3.C` line 1932 and following; also `CIRRUS.C`, `DELL_DGX.C`, `ET4000.C` in the DDK |
| `HardwareInformation.BiosString` | the miniport if it wants one; `desk.cpl` reads it for display | I: strings of `DESK.CP_` |
| the `Monitor` value on `jazzg364` | the template | O |

The DDK's prototype is in `DDK/SRC/VIDEO/INC/VIDEO.H` at line 994 (`VideoPortSetRegistryParameters`), and its
miniport samples are S3, Cirrus, Dell DGX and ET4000. It ships no MIPS Jazz or G364 miniport
source, so the Jazz values above come from the retail hive, not from a DDK sample. The video
README states the other half: "USER will dynamically load all display drivers associated with a
miniport (based on the InstalledDisplayDrivers key in the registry)" (`DDK/SRC/VIDEO/README`).
`win32k.sys` is the reader (I, strings): `DefaultSettings.*`, `InstalledDisplayDrivers`, `VgaCompatible`.

## 6. OEM preinstallation: `OemPreinstall`, `$OEM$`, the OPK

The unattended route Microsoft documented for OEMs preinstalling a machine (D, I; the sample file
`SUPPORT/OPK/SAMPLES/UNATTEND.TXT` is on SGI's CD, held below):

```
[Unattended]
OemPreinstall = yes
ComputerType = MyCustomHAL version 1.0, OEM
[MassStorageDrivers]
"MySCSI1" = OEM
[DisplayDrivers]
"MyDisplay" = OEM
[OEMBootFiles]
txtsetup.oem
MyHAL.dll
[Display]
ConfigureAtLogon = 1
BitsPerPel = 8
XResolution = 640
YResolution = 480
VRefresh = 60
AutoConfirm = 1
```

`$OEM$\TEXTMODE` holds `txtsetup.oem` and the OEM's text-mode files, with no subdirectories (JSI
Tip 3518, `reference/oem-nt/jsi-tip-3518-unattended-3rd-party-mass-storage.html`, D); `$OEM$\DISPLAY` holds display
files. `OemPreinstall` is read only in unattended mode, and unattended mode needs a local source
on the disk, which `winnt.exe` makes on x86 (our probe, [setup-unattended-probe](setup-unattended-probe.md), O).

The OEM Preinstallation Kit sits in `SUPPORT\OPK` on the NT 4.0 Workstation CD (O, listing of
SGI's CD):

| Directory | Contents |
|---|---|
| `DSP/` | `DSP.TXT` (a sample unattended file with `OemPreinstall = yes`), `OEMINFO.INI`, `ROLLBACK`, `SYSDIFF` |
| `I386/` | `DEVPRE.EXE` and `DEVPRE.INF` (preinstall PnP devices from an INF), `ROLLBACK`, `SETUPMGR.EXE` (builds an answer file), `SYSDIFF` |
| `SAMPLES/` | `OEM.HLP` and `OEM.RTF` (a branded help file), `OEMINFO.INI`, `OEMLOGO.BMP` (the support information shown in System Properties), `OFDISK.EXE`, `OFORMAT.COM` (disk preparation), `UNATTEND.TXT` |

The kit brands and automates installs of Microsoft's media. It contains no tool for building a
Setup CD, no `TXTSETUP.SIF` editor and no hive tool (O). Nothing in it changes `TXTSETUP.SIF`, the
`SYSTEM` hive or `DISPLAY.INF`.

Library ids: `visws/oemcd/SUPPORT_OPK_DSP_DSP.TXT`, `.../SUPPORT_OPK_DSP_OEMINFO.INI`,
`.../SUPPORT_OPK_I386_DEVPRE.INF`, `.../SUPPORT_OPK_I386_SYSDIFF.INF`,
`.../SUPPORT_OPK_SAMPLES_OEM.RTF`, `.../SUPPORT_OPK_SAMPLES_UNATTEND.TXT`.

## 7. The one OEM-built NT CD we have: SGI's Visual Workstation Recovery CD 1

The SGI Visual Workstation 320 and 540 shipped with a Recovery CD set (title "Silicon Graphics 540
Visual Workstation Recovery CD v1.1 Disc 1"), a complete NT 4.0 Workstation CD that SGI edited in
place. SGI's own manual says the stock Microsoft NT "does not install and operate correctly" on it and
that the SGI CDs must be used (007-3703-002, root `techpubs`, path
`library/manuals/3000/007-3703-002/pdf/007-3703-002.pdf`; the HTML copy is
`reference/oem-nt/sgi-visws-install-guide-007-3703-002-html-pr01.html`). The machine is Intel
(the CD's files are the `I386` tree), so it is a precedent for what to edit and not for ARC or MIPS (O).

We read it from the image the Internet Archive holds (`reference/oem-nt/sgi-vw-drivers-archive-item.html`
for the item; the disc itself is `NTWKS40A.BIN`, raw 2352-byte sectors, ISO 9660 inside). SGI marked
nearly every edit with `; SGI` (O):

| File | What SGI changed |
|---|---|
| `TXTSETUP.SIF` | `[Map.Computer]` `sgiborg_up = "SGI-320_ARCx86"` and an `_mp` form, plus the 540 variants. `[hal]` `sgiborg_up = halbrgup.dll,2,hal.dll` and `sgiborg_mp = halborg.dll,2,hal.dll`. `[Hal.Load]` both load `arcsetup.exe`. `[Computer]` `"SGI up/mp",files.none`. `[Map.Display]` `sgcomp = "Cobalt Graphics"`, `[Display.Load]` `sgcomp = sgcomp.sys`, `[Display]` `sgcomp = "Cobalt",files.sgcomp`, and `[files.sgcomp]` with `sgcomp.sys,4` and `sgcodd.dll,2`. USB keyboard and mouse entries, the Qlogic SCSI trio, `[SourceDisksFiles]` for each new file, `[Strings] wkscd`, the other architectures' sections commented out, and a `[KeysToAdd]` line plus `[Values.sgcomp.Device0]` (value names only). |
| `LAYOUT.INF` | A block of `; SGI Files.` lines for the same files, with the same field format. File sizes in existing lines are left stale (the `SYSTEM` entry still says 188,416 for a 192,512-byte file). |
| `DOSNET.INF` | Matching lines in an "SGI Changes" block. |
| `DISPLAY.INF` | Uncompressed in the I386 directory (no `DISPLAY.IN_`). Adds `[SGI.Mfg] %SGI% Cobalt = sgcomp`, `[sgcomp]` (`CopyFiles=sgcomp.Miniport, sgcomp.Display, sgcomp.oglICD`), `[sgcomp.SoftwareSettings]` with `HKR,, InstalledDisplayDrivers, %REG_MULTI_SZ%, sgcodd` and `HKR,, VgaCompatible, %REG_DWORD%, 0`, and `[sgcomp.Services]` with `AddService = sgcomp,0x2,...`. Not added to `[detect.Services]`. |
| `SYSTEM` hive | 192,512 bytes against 188,416: adds `Services\sgcomp` (`Type 1`, `Start 1`, `Group Video`, `ErrorControl 0`) and `Services\sgcomp\Device0` (`InstalledDisplayDrivers = sgcodd`, `VgaCompatible = 0`, no `DefaultSettings`), `Services\sgiusb00`, `Services\atapi\Device`, and event-log entries. |
| `SETUPREG.HIV` | Unchanged apart from one trivial binary value. |
| `SYSSETUP.INF` | `iexplore.inf,DefaultInstall ; -- Removed by SGI`. |
| New or replaced files | `halborg.dll`, `halbrgup.dll`, `arcldr.exe`, `arcsetup.exe`, `sgcomp.sys`, `sgcodd.dll`, `sgiusb00.sys`, `ql1080.sys`, `ql1240.sys`, and modified `setupdd.sys`, `winnt32.exe`, `rdisk.exe`, `ntvdm.exe`, `sysdm.cpl`, `atapi.sys`. |

SGI put its own display adapter in all three places that Microsoft's own adapters occupy:
`TXTSETUP.SIF` for text mode, the hive template for first-boot `Device0`, and `DISPLAY.INF` for GUI
mode. It also kept the upgrade-style `[KeysToAdd]` list, which was neither necessary nor sufficient
by itself. That the CD, installed by its owner, produced a working workstation is SGI's own claim in its manual (D);
we have not installed from it (U).

Library ids for these files (root `launcher-docs`): `drivers/visws/oemcd/I386_TXTSETUP.SIF`,
`I386_LAYOUT.INF`, `I386_DOSNET.INF`, `I386_SETUPREG.HIV`, `I386_SYSTEM`, `I386_display.inf`,
`I386_syssetup.inf`, `I386_halborg.dll`, `I386_halbrgup.dll`, `I386_sgcodd.dll`, `I386_sgcomp.sys`,
`I386_sgiusb00.sys`, `I386_ql1080.sys`, `I386_ql1240.sys`, and `firmware/visws/oemcd/I386_arcldr.exe`,
`I386_arcsetup.exe`.

## 8. What others did

- **Digital (Alpha).** A system-specific installation diskette per board, used through "Other"
  (D, section 4). No evidence of a Digital-built CD with a changed `TXTSETUP.SIF` (U).
- **DeskStation (MIPS).** The Tyne manual starts `CD:\MIPS\ARCINST`, then `CD:\MIPS\SETUPLDR`, and
  for later systems says to insert a "Tyne Installation Disk" and choose Other
  (`reference/oem-nt/deskstation-tyne-users-manual.pdf`, bitsavers; D). `haltyne.dll` is on the
  retail CD.
- **NEC and Siemens Nixdorf (MIPS).** Their HALs and displays are on the retail CD (O). We found no
  public text on either shipping its own Setup CD (U).
- **PowerPC.** The retail CD has HALs for IBM, Motorola and FirePower (O). The one modern attempt we
  know, `pappadf/powermac-nt-hal`, tried a patched CD (a rewritten `TXTSETUP.SIF` and `\PPC`
  edits) and replaced it with a normal OEM disk using `txtsetup.oem` `[Computer]`, `[Hal.Load]`,
  `[hal]` and `[SCSI]` sections (`reference/nt-ports/powermac-nt-hal/STORY.md`, D).
- **x86 system builders (IBM ThinkPad, Compaq, HP and others).** `$OEM$`, `OemPreinstall` and
  a modified I386 directory, as in section 5 (D). We found no public description of how IBM
  ServerGuide, Compaq SmartStart or HP NetServer Navigator worked inside (U).
- **SGI (x86).** Section 7.
