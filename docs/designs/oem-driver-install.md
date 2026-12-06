# Installing our drivers the way an OEM or third-party driver disk did

Status: design of 2026-12-07, revised 2026-12-09 with the owner's rulings of that day, against shoji `main` `81d6ff04`. Not reviewed. Nothing in it has run: every guest behaviour below is a plan or a question for a probe unless a row says observed. Emulator results are results of that model. Nothing has run on hardware.

The owner's ruling of 2026-12-07 is "no hacks, gotta work like a proper OEM driver setup / third party driver setup". In four rules:

1. Each of our drivers is its own service, with its own file name, registry key and device-map entries.
2. Each ships in the OEM driver set (an OEM Setup CD for text mode, `oemsetup.inf` files for the Control Panel applets) and is installed by NT Setup or the applets, as a vendor driver disk would.
3. Each machine's test disk is built by unattended NT Setup on that machine.
4. No stock Microsoft file is ever overwritten. On the Setup CD, Microsoft's files stay byte-identical and `TXTSETUP.SIF` is the one file extended ([ruling 1 of 2026-12-09](#rulings-of-2026-12-09)).

This design says how to get there from [what runs today](#2-what-runs-today). It extends [setup-media-and-disks](setup-media-and-disks.md) and [nt-unattended-install](nt-unattended-install.md), which say how Setup runs and what the probes found. It supersedes their tolerance of two stand-in files, and where their delivery forms or their account of the OEM set disagree with [section 3.3](#33-the-oem-setup-cd), this document governs.

## Basis of each statement

| Basis | Meaning |
|---|---|
| ruling | The owner's word, with its date. Binding until the owner changes it |
| documented | A public Microsoft page, a Microsoft knowledge-base article, or a vendor's published NT 4.0 driver file or manual, read for this design. The link is in the row or in the sources. Microsoft's DDK for NT 4.0 is no longer published, so its pages are cited second-hand where they appear in other material |
| observed | A run of an emulator check, a note in a notebook, a read of a file in this repository, or a read-only look at the user's NT 4.0 CD |
| memory | Recalled by the author, not checked against a document. Each has a probe in [section 10](#10-probes) |
| unknown | Nobody has checked |
| proposal | What this design recommends, not yet ruled on |
| accepted | A proposal of the 2026-12-07 draft that the owner accepted on 2026-12-09 without change |

## Rulings of 2026-12-09

The owner ruled on the draft's open gaps. Each ruling is carried into the sections named.

1. **An OEM-built Setup CD** (gaps 1 and 2), "as NEC, DeskStation and Siemens Nixdorf shipped MIPS NT 4.0". Microsoft's files stay byte-identical. `TXTSETUP.SIF` is extended with our machine identifiers, `[Map.*]` entries and our drivers under their own names. That removes the `jazzg364.sys` and `i8042prt.sys` stand-ins, the fake G364 display nodes and the `PCAT_ENHANCED` and `PS2 MOUSE` names in the ARC trees. The trees describe the real devices with our identifiers. The draft's proposal that the firmware serve a stand-in is dropped. See sections [3.3](#33-the-oem-setup-cd), [4](#4-what-the-arc-tree-owes-setup) and [5](#5-the-oem-set-per-machine-and-how-mkoem-builds-it).
2. **Serial ports** (gap 8): "list the ports and have our driver attach them, can we have the best of both?" The trees list the real ports. Our driver loads before stock `Serial` and claims their resources, so stock `Serial` should skip them. If a probe shows it does not, our install disables the stock service. See [3.1](#31-serial) and [4](#4-what-the-arc-tree-owes-setup).
3. **Refresh** (gap 10): "why not both? we can refresh disks with our correct driver setup right? i just want to remove all the hacks? we can keep a dev short cut if it's needed for bring up." A recorded update path runs our installer's layout. A separately named shortcut stays unrecorded. See [6.3](#63-getting-a-driver-change-onto-a-disk).
4. **Station addresses** (gap 5): "firmware - prom - do what irix does? prom/hardware with overrides as period-correct drivers did it." The drivers read the address from the machine's own source. The registry `NetworkAddress` stays as the user's override. See [3.5](#35-network).
5. **Gaps 3, 4, 6, 7, 9, 11 and 12** go ahead as proposed and are marked accepted 2026-12-09 in [section 9](#9-gaps-and-the-owners-rulings). Gap 3's reason changes with ruling 1.

## 1. Answer first

- **The mechanism is already the era's for the HAL and the display on the Indy, O2 and RAD4.** `txtsetup.oem` with `[Computer]`, `[scsi]` and `[Display]` entries, selected by `winnt.sif`, is how Microsoft's OEM preinstall worked ([KB Q166028](https://jeffpar.github.io/kbarchive/kb/166/Q166028/)) and is what `indy-setup`, `o2-setup` and `rad4-setup` run (observed). The OEM Setup CD below moves the same entries into `TXTSETUP.SIF`.
- **Everything else is a shortcut.** Of 101 check files, 64 boot a disk Setup never made on that machine (installed on QEMU's Magnum, then converted by `bigdisk.sh`), 22 boot a Setup-made disk after `tools/ntsetup/refresh` has overwritten files and edited its registry, and 13 run Setup. Our keyboard, serial, network, display and SCSI drivers go in under Microsoft's file names ([section 2](#2-what-runs-today)).
- **The drivers cannot yet be installed under their own names.** `ps2port` writes its device map as `Services\i8042prt` and `serialport` fixes `\Device\Serial0` and `COM1`. Moving them is driver work first ([section 3](#3-the-nt-40-mechanism-per-driver-class)).
- **Per class, NT 4.0 offers a vendor route** (table in [section 3.0](#30-one-service-per-driver-two-install-phases)): `TXTSETUP.SIF` on an OEM CD for what text mode needs, the Network applet's `oemsetup.inf` for adapters and, by period precedent, for third-party serial hardware, the Display, Mouse and Multimedia applets for their classes, and `$OEM$` plus `cmdlines.txt` for the unattended equivalent. What each applet's INF dialect is, and whether an INF run from `cmdlines.txt` can create a service, are open and are the first probes.
- **Decided: an OEM Setup CD removes the two stand-ins.** Text mode loads `i8042prt.sys` and `jazzg364.sys` by name before any answer file is read, and an OEM set on a floppy cannot reach that point on our machines. The CD route does what the makers of MIPS NT machines did: Microsoft's files untouched, `TXTSETUP.SIF` extended, our files beside them under their own names ([section 3.3](#33-the-oem-setup-cd)).
- **Decided: list the serial ports truthfully, claim them before stock `Serial` does.** What the claim does to stock `Serial` is memory, with a probe and a decided fallback ([section 3.1](#31-serial)).
- **Decided: a NIC's station address comes from the machine**, as IRIX and the period's drivers did. The registry value is the user's override only ([section 3.5](#35-network)).
- **Setup-built test disks are cached by a key over every install-time input**, including the HAL and driver binaries. A driver change gets onto a disk by a new Setup run or by a recorded vendor-style update that applies our installer's layout, never by a stock-file overwrite or a hive edit made for the occasion. A separately named developer shortcut stays for bring-up and marks its disk unrecorded ([section 6](#6-setup-built-test-disks-and-the-cache)). `bigdisk.sh` is deleted at the end.
- **Migration is serial and keyboard, then network and display, then Setup-built disks for every machine**, with probes first and one step in flight per file area ([section 8](#8-migration-order-and-steps)).

## 2. What runs today

### 2.1 Where Microsoft's file names carry our code

| Stock name | Our driver | Where it happens | Rule it breaks |
|---|---|---|---|
| `\MIPS\I8042PRT.SYS` on the CD copy, and so `system32\drivers\i8042prt.sys` | `ioc3kbd`, `macekbd`, `ioc4kbd`, `usbohci` | `manifest.toml` of `ip27/setup*`, `ip32/setup`, `ip35/setup` with `replaces = true`; `mkoem`'s `STAND_INS`; `prepare`'s `KBD`; `checkinstall` and `installed.toml` expect it | 1, 4 |
| `\MIPS\JAZZG364.SYS`, and so `jazzg364.sys` | `newport`, `crime`, `rad4` (and `originfb`, `mgras`, `kona` where they are the loader's display) | `ip22/setup`, `ip32/setup`, `ip27/setup-rad4`; `prepare`'s `DISPLAY_SYS` | 4 |
| `serial.sys` | `ioc3ser`, `ioc4ser`, `maceser` | `bigdisk.sh` `SERIAL_SYS`; `refresh --file serial.sys=` | 1, 4 |
| `sonic.sys` (service `Sonic`, adapter `Sonic1`) | `ioc3net`, `macenet` (`bcm570x` on the 350) | `bigdisk.sh` `NET_SYS` | 1, 4 |
| `ql10wnt.sys` or `$MINIPORT.sys` | `ql12160`, `wd33c93` (as service `wdhpc3`), `aic78xx` | `bigdisk.sh` `MINIPORT_SYS`; `refresh --file ql10wnt.sys=` | 1, 4 |
| `autochk.exe` | `osmode.exe`, `envtest` | `bigdisk.sh` `AUTOCHK`; `refresh --file autochk.exe=` | 4 |
| `framebuf.dll` | our display DLLs | `bigdisk.sh` replaces the string `framebuf` inside the SYSTEM hive's bytes | 1, 4 |

Setup itself refuses one of these: an `ioc3ser.sys` placed at `$OEM$\$$\SYSTEM32\DRIVERS\SERIAL.SYS` was copied to the local source, and the installed `serial.sys` was still the CD's (observed, one run, 2026-12-04). Overwriting a stock name was never a route Setup honours.


Rows 1 and 2's loader-side half (the two stand-ins at `\MIPS\I8042PRT.SYS` and `\MIPS\JAZZG364.SYS`) goes with the OEM Setup CD ([section 3.3](#33-the-oem-setup-cd)). The rest of the table goes with the per-class steps.

### 2.2 Registry and file edits made offline

`bigdisk.sh` and `refresh` edit hives with `hivexsh`, `hivepatch.py` and hivex: they delete the stock display services, set `Start` 4 on `Serial` and `Ncr53c9x`, set `ErrorControl` 0 on the Jazz SCSI and `Sonic` services, write `DefaultSettings.*`, patch `Sonic1\Parameters` `BusType` and `NetworkAddress` (with invented station addresses `080069e10000` and `080069e10020`), rewrite `PagingFiles`, rewrite `Drivers32` for audio, add a `Run` value for test programs, set the Welcome tip counter, and rewrite hive subkey lists from `lh` to `lf`. None of it is a Setup input.

### 2.3 Which checks stand on which disk

Counted from `tools/bootcheck/boot` and `checks/`.

| Disk | Checks | Count |
|---|---|---|
| Installed on QEMU's Magnum, converted by `bigdisk.sh` (`INSTALLED`) | Indy and Indigo2: `indy-audio`, `indy-audio-install`, `indy-gdi-scene`, `indy-gl-scene`, `indy-restart`, `indy-stop`, `indigo2-desktop`, `indigo2-prom-desktop` (8). O2: `o2-audio`, `o2-audio-install`, `o2-gdi-scene-8/16/32`, `o2-gl-scene`, `o2-net`, `o2-ntdll`, `o2-serial`, `o2-stop` (10). Octane and Octane2: audio (2), `octane-desktop`, `octane-impact-desktop`, `octane-impact-stop`, `octane-logon`, `octane-stop7b`, `octane2-desktop`, `octane2-vpro-desktop`, `-gdi-scene`, `-stop`, `-stop-cut` (12). Fuel: `fuel-prom-desktop`, `fuel-vpro-desktop`, `-stop`, `-stop-cut` (4). Origin 200: `origin200-audio`, `-gdi-scene`, `-net`, `-serial` (4). Origin 2000: audio (2), `-impact-gdi-scene`, `-impact-gl-scene`, `-impact-stop`, `-net`, `-rad4-gdi-scene`, `-serial` (8). Onyx2: `onyx2-kona-gdi-scene`, `-stop` (2). Origin 300: `origin300-desktop`, `-logon`, `-mp-logon`, `-os-type`, `-prom-desktop`, `-return`, `-stop7b`, `-usb` (8). Origin 350, Onyx 350, Tezro: `origin350-mp-prom-desktop`, `-net`, `-prom-boot`, `-prom-desktop`, `-serial`, `onyx350-prom-desktop`, `tezro-prom-desktop`, `tezro-two-pic-desktop` (8) | 64 |
| Setup-made, then `refresh` puts the HAL, a keyboard driver, and for some a display service in the hive | the `origin200-*`, `origin2000-*`, `origin2000-mp2-*`, `origin2000-mp4-*` desktop checks and their prom variants and Server variants, `origin200-mp-desktop`, `origin200-mp-prom-desktop`, `origin200-os-type`, `origin2000-impact-desktop`, `onyx2-desktop`, `onyx2-kona-desktop`, `indy-desktop`, `indy-prom-desktop`, `o2-desktop`, `o2-prom-desktop`, `o2-r10000-prom-desktop`, `origin350-mp-prom-desktop-server` | 22 |
| Setup itself, on a disk and a local source the host made | `origin200-setup`, `origin200-mp-setup`, `rad4-setup`, `origin2000-setup`, `origin2000-mp2-setup`, `origin300-setup`, the four Server setups, `o2-setup`, `o2-prom-setup`, `indy-setup` | 13 |
| No NT disk | `origin300-switch`, `origin350-prom-stage` | 2 |

[D-0014](../decisions/D-0014-setup-and-test-policy.md) already says Jazz-made disks retire once Setup works on a machine. Setup works on the Indy, O2, Origin 200, Origin 2000 and Origin 300 (one run each or more, observed). So all but the Octane, Octane 2 and Tezro-family rows are due to retire now, and those wait on a Setup run per machine.

### 2.4 Names inside the drivers

| File | What it fixes | Consequence |
|---|---|---|
| `drivers/ps2port/src/lib.rs` `device_map` (about line 545) | the device-map value data is `...\Services\i8042prt\Parameters`, and the devices are `\Device\KeyboardPort0` and `\Device\PointerPort0` | cannot run under another service name, and cannot sit beside a stock `i8042prt` that finds hardware |
| `drivers/serialport/src/lib.rs` `make_port` (about line 505) | `\Device\Serial0`, `\DosDevices\COM1`, and the `SERIALCOMM` value | cannot sit beside a stock `Serial` that has claimed COM1 |
| `drivers/{ioc3net,macenet,bcm570x}` | station address only from the `NetworkAddress` value | each address is invented by the harness |
| `drivers/glscene` `register_icd` | the test program writes `OpenGLDrivers\newport`, `crime`, `mgras` itself | no driver install registers its own ICD |

## 3. The NT 4.0 mechanism per driver class

### 3.0 One service per driver, two install phases

A driver is a service key `HKLM\SYSTEM\CurrentControlSet\Services\<name>` (type, start, error control, group, image path) and a file `system32\drivers\<name>.sys`. The vendor's disk puts both there. NT 4.0 has two phases at which that happens, and the same driver may take either:

- **Text mode**, from `TXTSETUP.SIF` on our OEM Setup CD (decided, [section 3.3](#33-the-oem-setup-cd)). The retail file's own `[Map.*]` sections, entries and file lists are the format, and the first probe reads them from the user's CD. A machine whose step has not landed keeps its entries in `txtsetup.oem`, the period's route for a vendor disk on a retail CD. From `txtsetup.oem`, Setup copies the entry's files and creates the service. Documented for `computer`, `display`, `keyboard`, `mouse` and `scsi` entries (the sample's header comment lists those five; the Learn page lists the file types `driver`, `dll`, `hal`, `inf`, `catalog` and `detect`, and the sample's header adds `port` and `class`). `[Config.<DriverKey>]` lines write values under `Services\<DriverKey>` as `value = subkey,name,type,data`, and a subkey of `""` is the service key itself ([Files](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/files-hwcomponent-id-section-of-a-txtsetup-oem-file), [Config](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/config-driverkey-section-of-a-txtsetup-oem-file), [Disks](https://learn.microsoft.com/en-us/previous-versions/windows/drivers/install/disks-section-of-a-txtsetup-oem-file), [a vendor's sample file](https://files.mpoli.fi/unpacked/hardware/hdd/dtc/3270nt.zip/txtsetup.oem)). The answer file selects an OEM entry by its description with `"description" = OEM` under `[MassStorageDrivers]`, `[DisplayDrivers]`, `[KeyboardDrivers]` or `[PointingDeviceDrivers]`, and `[OemBootFiles]` lists the files ([KB Q155197](https://jeffpar.github.io/kbarchive/kb/155/Q155197/)).
- **GUI mode and after**, from an INF. The Control Panel applet for the class reads `oemsetup.inf` from the directory the user names with Have Disk: Network, Adapters tab ([KB Q170995](https://jeffpar.github.io/kbarchive/kb/170/Q170995/)); Display, Settings, Display Type, Change ([a vendor's installation guide](https://support.dynabook.com/support/viewContentDetail?contentId=108416)); Mouse, General, Change ([KB Q160458](https://jeffpar.github.io/kbarchive/kb/160/Q160458/)); Multimedia, Devices, Add, Unlisted or Updated Driver (observed on the Octane, [the sound path note](../research/nt4-mips-sound-path.md)). Unattended, Setup stages `$OEM$` into the local source and runs `cmdlines.txt` at the end of GUI mode, with `$OEM$\$$` copied into the system directory, `$OEM$\NET` kept for `[Network]` and an INF run as `rundll32 setupapi,InstallHinfSection` (observed on the Origin 300: [nt-unattended-install, section 13](nt-unattended-install.md#13-settled-by-the-probes-and-what-is-not-known)).

The INF dialect differs by applet. A network adapter's `oemsetup.inf` is the older script form (`[Identification] OptionType = NetAdapter`, `[PlatformsSupported]`, `[Options]`, `[InstallOption]` with calls into `UTILITY.INF`), read in the RTL8139, 3Com 3C589 and Broadcom files cited in 3.5 (documented). The Multimedia applet's is `[Installable.Drivers]` (observed). A vendor's Mouse INF dated 1999 is the setupapi form with `Signature = "$Windows NT$"`, `AddService` and platform-decorated `ExcludeFromSelect.NTMIPS`; whether NT 4.0 or Windows 2000 reads it is not settled ([the Alps GlidePoint INF](https://contents.driverguide.com/content.php?id=488269&path=APOINT.INF), documented as a file, unknown as to which OS reads it). The display applet's dialect is unknown. The first probe reads the INFs the user's own CD carries under `DRVLIB` for network, display, mouse and audio, which settles all of these from Microsoft's own examples (the CD is read-only input, as the other designs read it).

Proposal: the end state is the contract. Whatever route installs a driver (text mode, unattended GUI mode, an applet driven by keys), the disk must end with the same files and registry values, and `checkinstall` asserts them. A driver therefore declares its service once, in the manifest ([section 5](#5-the-oem-set-per-machine-and-how-mkoem-builds-it)), and both the INF and the assertion are checked against that.

Own names (documented and proposal):

| Driver | Service and file | Group | Start | Notes |
|---|---|---|---|---|
| keyboard and mouse ports | `ioc3kbd`, `ioc4kbd`, `macekbd`, `usbohci` | `Keyboard Port` | system (1) | one service serves both devices, as stock `i8042prt` does |
| serial | `ioc3ser`, `ioc4ser`, `maceser` | `Base`, so that it loads before the stock `Serial` service ([section 3.1](#31-serial)) | system (1) | the stock service's own group and start are unread |
| network | `ioc3net`, `macenet`, `seeq8003`, `bcm570x` | NDIS, set by the INF's `AddSoftwareComponent` (memory) | auto | |
| display | `newport`, `crime`, `rad4`, `mgras`, `odsy`, `kona` | `Video` | system (observed in Setup's own entries) | the DLL beside it |
| SCSI | `wd33c93` (see 3.6), `ql12160`, `aic78xx` is stock | `SCSI miniport` | boot (0) | |
| audio | `maceaud`, `hal2`, `rad1` | `Base` as today (`bigdisk.sh`) | system (1) | the user-mode DLL creates the service on `DRV_INSTALL` (documented in the driver's README) |

### 3.1 Serial

Decided 2026-12-09 (owner): "list the ports and have our driver attach them, can we have the best of both?" The ARC tree lists each real serial port truthfully ([section 4](#4-what-the-arc-tree-owes-setup)). Our serial driver loads before the stock `Serial` service and claims the ports' resources. Stock `Serial` should then see a conflict and skip them. How stock `Serial` behaves on a conflict is memory, and the first probe on it decides whether the fallback below is needed.

**What NT 4.0 does.**

| Fact | Basis |
|---|---|
| A serial driver creates `\Device\Serial<m>`, a link `\DosDevices\<PortName>` to it, and a value named `\Device\Serial<m>` with data `<PortName>` under `HARDWARE\DEVICEMAP\SERIALCOMM` (written with `RtlWriteRegistryValue(RTL_REGISTRY_DEVICEMAP, ...)`). `<m>` is not the COM number | documented: [Microsoft's serial driver notes](https://learn.microsoft.com/ko-kr/previous-versions/ff546502(v=vs.85)), [the sample's source](https://github.com/Microsoft/Windows-driver-samples/blob/main/serial/serial/pnp.c) (a later model, same names), [ReactOS's version](https://doxygen.reactos.org/d8/d90/drivers_2serial_2serial_2pnp_8c_source.html) |
| Stock `Serial` takes its ports from `Services\Serial\Parameters\<name>` subkeys (`PortAddress`, `Interrupt`, `InterruptStatus`, `DosDevices`, `ForceFifoEnable`) ([KB Q121372](https://jeffpar.github.io/kbarchive/kb/121/Q121372/), [the legacy COM port page](https://learn.microsoft.com/cs-cz/windows-hardware/drivers/serports/registry-settings-for-a-legacy-com-port)) and, on our machines, from the ARC tree's serial controller nodes | documented, and observed (it found COM1 on the Origin 200's `IOC3-UART` node and reported error 36) |
| A driver claims the ranges it uses with `IoReportResourceUsage`. The call reports whether an overlapping range is already claimed, and with `OverrideConflict` false it does not record the new claim in that case. NT 4.0 had no Plug and Play manager, so this is the era's way for a driver to claim resources | documented for the call's shape and meaning in [ReactOS's header and implementation](https://doxygen.reactos.org/d4/df6/iorsrce_8c.html), a reimplementation. Microsoft's NT 4.0 page was not reachable. That NT 4.0's own call behaves the same is memory |
| Stock `Serial` claims each port with that call before it probes the port, logs an event when it finds a conflict, and skips the port | memory, not checked. The order is the whole point. Stock `Serial` touched our nodes' ports on the Indy and the O2 (observed: STOP 0x1E on the Indy, STOP 0x2E at the MACE UART's third register on the O2, each at the first boot of a Setup-made system), so a claim only protects a port if it comes before that first touch |
| Services start in the order of the service group list. `Base` is eighth, after `boot file system` and before `Pointer Port`. `Extended base` is not in the list that article prints | documented: [KB Q115486](https://ftp.zx.net.nz/pub/archive/ftp.microsoft.com/MISC/KB/en-us/115/486.HTM). Which group and start the stock `Serial` service has is unread, and a group missing from the list loading after the listed ones is memory |
| Third-party multiport serial hardware installed with its own service and its own file through the Network applet (Adapters tab, Have Disk) for Comtrol's RocketPort, and through the Services tab for Digi RealPort | documented: [Comtrol's NT 4.0 guide](https://files.comtrol.com/obsolete/rport/drivers/pci_422/winnt/sw_doc/rckt_winnt.pdf), [Digi's manual](https://ftp1.digi.com/support/documentation/9200220C.pdf) (via search summaries; the PDFs were not read in full, so whether they disable `Serial` is unknown). Their `OptionType` is not known |
| The Ports applet reads `SERIALCOMM`; it has no Have Disk | memory. I found no NT 4.0 page that installs a serial driver through Ports |
| `CreateFile("COM2")`, `mode` and `copy com1` resolve through `\DosDevices` | memory |

**What we build** (proposal, within the ruling).

- Each driver crate names its service (`ioc3ser`, `ioc4ser`, `maceser`) in group `Base`, start system. Before it touches a register, `serialport` claims each port's range with `IoReportResourceUsage` in the tree's own terms (the node's interface type, bus number, address space, start and length, so the I/O manager sees the same range stock `Serial` will ask for), with `OverrideConflict` false. Whether the terms must match exactly for a conflict to show is inferred.
- `serialport` allocates its names: it tries `\Device\Serial0`, `1`, ... until `IoCreateDevice` does not collide, then `\DosDevices\COM1`, `COM2`, ... until `IoCreateSymbolicLink` does not collide, and writes `\Device\Serial<m>` = `COM<n>` under `SERIALCOMM`. The allocator stays because two serial drivers can share a machine (an IOC4 and a Cad Duo's IOC3) and because a port stock `Serial` still owns must not make ours fail. The selection logic is a pure function with a host test. (This is how the stock driver behaves with several ports; the exact stock algorithm is memory.)
- The checks stop assuming COM1. `tools/bootcheck/serialtest` and the guest batch file read the port from `SERIALCOMM`.
- Expected end state, asserted by `checkinstall`: our service present with the manifest's group and start, stock `Serial` still installed with the start Setup gave it, no event from `Serial` other than the conflict event, and no `serial.sys` of ours. A conflict event is an expected entry, not a failure. A different `Serial` error is a failure.

**If a claimed port is still touched** (decided fallback). If probe D shows stock `Serial` probes a port our driver already claimed, our OEM install sets the `Serial` service to disabled, as a vendor's serial-board install would. That is an install-time choice in our INF and never an offline edit. Whether the vendor installers cited above do this is unknown. The disabled start is part of the end state `checkinstall` asserts, and the claim stays, since it costs nothing and covers the port if the service is ever enabled.

**The first boot is the hard part (unknown).** Stock `Serial` starts at the first boot of a Setup-made system, which is before GUI mode runs any INF (observed on the Indy and the O2). Our service and its claim, or the disable, must therefore be in place after text mode, not after GUI mode. Text mode creates services for the computer, SCSI, display, keyboard and mouse classes. Serial is not one of them. One candidate: a hive INF that our `TXTSETUP.SIF` names in its `[HiveInfs.Fresh]` section, which is how Setup's text mode merges registry INFs into the hives (memory; never tried, so even the section's name is unchecked). Such an INF is a Setup input, read by Setup, and so in the spirit of the ruling. If the probe finds no text-mode route to create a serial service, the claim cannot protect the first boot on machines where stock `Serial` crashes (the Indy and the O2), and the owner must hear that before those two trees list their ports. Until then the Indy, O2 and Origin 300 trees keep their omission ([section 4](#4-what-the-arc-tree-owes-setup)).

**Install route** (proposal). One INF per driver, `drivers/ioc3ser/oemsetup.inf` and so on, in whichever dialect the first probe shows the Network applet accepts for a non-network driver (the multiport precedent says Adapters or Services). It copies the driver to `system32\drivers` and creates the service with the manifest's values. For the Setup route the first-boot rule above applies: the service is created in text mode if a route exists, and the INF is then the applet and update form of the same end state. If no text-mode route exists, the fallback is a setupapi INF run from `cmdlines.txt` that adds the service key with `AddReg` (the observed capability) or `AddService` (unknown on NT 4.0), and the machines where stock `Serial` crashes keep their omitted nodes.

### 3.2 Keyboard and mouse port

**What NT 4.0 does.**

| Fact | Basis |
|---|---|
| `kbdclass` and `mouclass` are the class drivers. The port driver creates a keyboard port device and a pointer port device, and writes `HARDWARE\DEVICEMAP\KeyboardPort` and `PointerPort` values (device name as the name, the driver's registry path as the data). The class drivers read those values to find their ports; the Windows subsystem reads the `KeyboardClass` and `PointerClass` values | documented: [KB Q102990](https://ftp.zx.net.nz/pub/Patches/ftp.microsoft.com/MISC/KB/en-us/102/990.HTM) |
| The service groups load in this order: `Base`, `Pointer Port`, `Keyboard Port`, `Pointer Class`, `Keyboard Class`, `Video Init`, `Video`, ... | documented: [KB Q115486](https://ftp.zx.net.nz/pub/archive/ftp.microsoft.com/MISC/KB/en-us/115/486.HTM) (another page lists Keyboard Port first; the order between the two port groups is not material, both precede the classes) |
| The stock `i8042prt` is one service in `Keyboard Port` that serves keyboard and mouse. A vendor's pointing driver that replaces it is also one service in `Keyboard Port` serving both | documented: the Alps GlidePoint INF; [ReactOS's INF](http://hpoussineau.free.fr/reactos/nopnp.diff) |
| A third-party pointing driver installs from Mouse, General, Change, Have Disk. The Keyboard applet has a similar Change; not confirmed | documented ([KB Q160458](https://jeffpar.github.io/kbarchive/kb/160/Q160458/)), memory (Keyboard) |
| `txtsetup.oem` has `[Keyboard]` and `[Mouse]` components, and the answer file has `[KeyboardDrivers]` and `[PointingDeviceDrivers]` | documented: Q155197 and the sample's header |
| What text mode does with an OEM keyboard entry: copies it for the target, or loads it for text mode | unknown. First probe |
| `Services\kbdclass` and `mouclass` need no setting from the port driver | memory |

Our owner's wording names both the `Keyboard Port` and `Pointer Port` groups. A single service can be in one group, and the documented precedent puts the combined driver in `Keyboard Port`, so that is the proposal. A separate pointer-only service would need a separate driver, which we have no reason to build.

**What we build.**

- `ps2port` gains a `Chip::SERVICE` constant and writes the device-map data from it: `\Registry\Machine\System\CurrentControlSet\Services\<SERVICE>` (Q102990 shows the services key; today it writes `...\Parameters`, which the class drivers only count, per the comment in the code. Which they read is unknown).
- The port device names also allocate, as serial does: `\Device\KeyboardPort<m>` and `\Device\PointerPort<m>`, first free.
- Each crate sets its service name: `ioc3kbd`, `ioc4kbd`, `macekbd`, `usbohci`.

Install route. On the OEM CD, `TXTSETUP.SIF` gets our `[Map.Keyboard]` and `[Map.Mouse]` entries and keyboard and mouse entries that name `ioc3kbd`, with group `Keyboard Port` and start system ([section 3.3](#33-the-oem-setup-cd)). Until a machine's step lands, its `txtsetup.oem` carries `[Keyboard]` and `[Mouse]` entries with `[Files.keyboard.<id>]` (`driver = d1,ioc3kbd.sys,ioc3kbd`) and `[Config.ioc3kbd]` with `value = "", Group, REG_SZ, "Keyboard Port"`, named under `[KeyboardDrivers]` and `[PointingDeviceDrivers]`. For the applet route a `drivers/ioc3kbd/oemsetup.inf` in the dialect the Mouse applet reads (first probe). The Indy keeps stock `i8042prt` (its HPC3 keyboard has an 8042's interface: [D-0006](../decisions/D-0006-stock-drivers-stay.md)); no driver of ours is installed there.

### 3.3 The OEM Setup CD

Decided 2026-12-09 (owner): "an OEM-built Setup CD, as NEC, DeskStation and Siemens Nixdorf shipped MIPS NT 4.0." Observed: Microsoft's retail `TXTSETUP.SIF` already carries `[Computer]` entries for those makers' machines ([setup-media-and-disks, section 1](setup-media-and-disks.md#1-what-the-shipped-cd-looks-like)). That their own CDs carried an extended `TXTSETUP.SIF` is the owner's account, which I did not check.

**Why the retail CD plus a floppy cannot work here.** Observed: `setupldr` loads a keyboard driver and a display driver from the CD before any answer file is read. It picks the display by looking the display controller's identifier up in `[Map.Display]` and opens a menu on a miss, and the menu's "Other" reads `txtsetup.oem` from a floppy. Our machines have no G364 and no floppy, and all but the Indy have no 8042. The two ways round that, serving stand-ins at Microsoft's names, are what the ruling removes.

**What the CD holds.**

| Part | Content | Differs from Microsoft's CD? |
|---|---|---|
| Every Microsoft file | as on the user's CD, tag file `\CDROM_W.40` included | no, byte-identical |
| `\MIPS\TXTSETUP.SIF` | every original line, unchanged and in order, with ours inserted | yes, the one extended file. The build proves the difference is added lines only |
| `\MIPS\<our files>` | our HALs, drivers and display DLLs under their own names | new files, no name on Microsoft's list |
| `\MIPS\WINNT.SIF`, `\$OEM$\...` | the unattended inputs, as the overlay CD carries them today | new files |

**What goes into `TXTSETUP.SIF`.** Ours are inserted into the existing sections after their last line, so no section header repeats (whether Setup's parser merges a repeated header is unknown, and this avoids the question).

| Kind | What we add | Basis |
|---|---|---|
| Computer and HAL | a `[Map.Computer]` pattern for our firmware identifier, a `[Computer]` entry and a `[Hal]` entry for our HAL file | the three section names observed on the retail file |
| Display | a `[Map.Display]` line for the identifier our tree reports, a display entry whose driver and DLL are ours | `[Map.Display]` observed. The entry sections, and whether they carry `Device0` values as `txtsetup.oem`'s `[Config]` does, are memory |
| Keyboard and pointer | `[Map.Keyboard]` and `[Map.Mouse]` lines for our identifiers, entries naming our port driver | `[Map.*]` observed. Entries memory |
| Mass storage | entries for `wd33c93`, `ql12160` where Setup must load them | memory |
| File lists | our files with the CD's tag and `\mips` directory | memory |
| Registry for classes text mode has no entry kind for (serial) | an INF named in `[HiveInfs.Fresh]` | memory, never tried ([section 3.1](#31-serial)) |

Where the retail section forms differ from this table, the first probe's read of the user's CD wins. Section names and the answer file's selection keys for retail entries are read from it and from its `UNATTEND.TXT`.

**What leaves.**

- The `jazzg364.sys` and `i8042prt.sys` stand-ins. `STAND_INS` and the manifest's `replaces` flag are deleted, and `lint` fails on any manifest file whose destination is on the CD, except the built `TXTSETUP.SIF`.
- The fake G364 display nodes and the `PCAT_ENHANCED` and `PS2 MOUSE` names ([section 4](#4-what-the-arc-tree-owes-setup)). The stage no longer builds a Setup-mode tree and an installed-mode tree.
- The draft's option of the firmware serving a stand-in from an OEM-only image, and the virtual floppy. Neither is needed.
- The overlay CD of the media design stays the delivery form, and now is the product's CD: the user's disc copied by `xorriso`, our files added, and the one file extended. It contains Microsoft's files, so it is private to the user's own host ([setup-media-and-disks, section 3.2](setup-media-and-disks.md#32-delivery-forms)).

**The installed system.** Setup copies each entry's files for the target, so our drivers arrive under their own names. Whether text mode also copies Microsoft's own `i8042prt.sys` to the target (stock, unused) depends on which entries remain, and is not a problem: `checkinstall` asserts that every file Setup copied from Microsoft hashes as on the CD, that our services have our names, and that none of our files carries a Microsoft name.

**Identifiers are now load-bearing.** The map patterns are substring matches when the map value starts with `*` (observed for `[Map.Display]`). An identifier of ours must match no retail pattern, and no retail identifier may match ours. The CD builder checks this in both directions. Which strings we use is gap 12, still the owner's to name. HALs, drivers and the stage that read a node's identifier today (the O2's display controller identifier is one) change with the tree in the same step.

**What is not known**, each with a probe in [section 10](#10-probes):

- Whether `setupldr` loads the driver our `[Map.Keyboard]` and `[Map.Display]` entries name, or loads `i8042prt.sys` by name as it did with the retail identifiers (probe A).
- Whether text mode accepts a file listed in `TXTSETUP.SIF` but absent from `DOSNET.INF` when it reads from a local source. Our host staging copies from the OEM CD, so the existing route is unaffected. A user who stages with `winnt32 /b` would get the files only if they are copied some other way, such as `$OEM$` (probe N).
- Whether Setup checks `TXTSETUP.SIF` against a size or checksum (memory: it does not). The first Setup run on the extended file answers it.
- Whether an interactive Setup from this CD recognises each machine and asks nothing (memory: it did for the makers' machines). It is not a goal ([gap 3](#9-gaps-and-the-owners-rulings)).

### 3.4 Display

**What NT 4.0 does.**

| Fact | Basis |
|---|---|
| `txtsetup.oem` `[Display]` with `[Files.display.<id>]` (`driver = d1,x.sys,key`, `dll = d1,x.dll`) and `[Config.<key>]` with `device0,InstalledDisplayDrivers,REG_MULTI_SZ,<dll name>` and `device0,VgaCompatible,REG_DWORD,0`; the answer file's `[DisplayDrivers] "desc" = "OEM"`, `[OEMBootFiles]` and `[Display]` mode keys (`BitsPerPel`, `XResolution`, `YResolution`, `VRefresh`, `AutoConfirm = 1`); `NtUpgrade` must not be `yes` | documented: [KB Q166028](https://jeffpar.github.io/kbarchive/kb/166/Q166028/) |
| After Setup, a display driver installs from Display, Settings, Display Type, Change, Have Disk, then a restart | documented: the guide above; NT 3.x display drivers do not work on 4.0 |
| The `[Display] InstallDriver`, `InfFile`, `InfOption` route installs nothing unattended here | observed (Indy, 2026-11-28) |
| `opengl32` finds an ICD by the value `<display driver name> = <ICD name>` under `HKLM\Software\Microsoft\Windows NT\CurrentVersion\OpenGLDrivers`, and the display applet's INF carries `[OpenGLDrivers]` and the ICD's file section | established in [the ICD note](../research/nt-opengl-icd-era.md) from Microsoft's ICD kit documentation |
| The Indy, O2 and RAD4 entries run in Setup: files copied, service made, no `Device0` key unless `[Config]` writes it | observed |

**What we build.**

- Each head's `oemsetup.inf` for the Display applet (dialect from the probe), with `[OpenGLDrivers]` and the ICD's file where there is an ICD.
- Text mode: a `[Map.Display]` line and a display entry in the CD's `TXTSETUP.SIF` for each head's identifier ([section 3.3](#33-the-oem-setup-cd)), carrying the `Device0` values today's `[Config]` lines write (whether the entry can is probe F). A machine whose step has not landed keeps its `txtsetup.oem` entry.
- For the unattended route the ICD registers through a GUI-mode INF run from `cmdlines.txt` (an `AddReg` of the `OpenGLDrivers` value and the ICD file under `$OEM$\$$\SYSTEM32`, both observed to work), never from `glscene.exe`. Whether an extended `TXTSETUP.SIF` display entry offers the answer file's mode keys is probe F.
- The mode a disk comes up in is `winnt.sif [Display]`, honoured by an OEM display that offers it (observed on the Indy and O2). No `DefaultSettings` write after Setup. A check that needs a different mode either has its own answer-file variant (its own cached disk) or changes the mode in the Display applet by keys; gap 6.
- `rad4.dll` is the user's `framebuf.dll` under another name today; gap 7.

### 3.5 Network

**What NT 4.0 does.**

| Fact | Basis |
|---|---|
| An adapter installs from Network, Adapters, Add, Have Disk, then a path holding `OEMSETUP.INF` (or `OEMSETNT.INF`); the user picks the option and sets its parameters | documented: [KB Q170995](https://jeffpar.github.io/kbarchive/kb/170/Q170995/) |
| The INF is the script form: `[Identification] OptionType = NetAdapter`, `[PlatformsSupported]` (bus names such as `ISA`, `PCI`, `PCMCIA` and `"Jazz-Internal Bus"`), `[Options]`, `[FileConstants]` with `UtilityInf = "UTILITY.INF"`, an `[InstallOption]` script that copies files (`AddSectionFilesToCopyList`, `CopyFilesInCopyList`), calls `AddSoftwareComponent` and `AddHardwareComponent`, and writes `Parameters` values (`BusType`, `BusNumber`, `NetworkAddress`...). It has an update section, `[Install-Update]`, which recopies files and resets the version | documented: [RTL8139](https://contents.driverguide.com/content.php?id=1141792&path=Windows+NT%2FOEMSETUP.INF), [3Com 3C589](https://contents.driverguide.com/content.php?id=319233&path=NDIS/3COM/3C589E/OEMSETUP.INF) and [Broadcom](https://contents.driverguide.com/content.php?id=1087674&path=LightPls/NT4/oemsetup.inf) files, read as files |
| Unattended: `[Network] InstallAdapters = Section` with `<option> = <parameter section>, <oem path>`, the OEM path `\$OEM$\NET\<dir>` appended to the source; protocols under `InstallProtocols`; parameter values in decimal (`!AutoNetInterfaceType = 1` is ISA) | documented: [KB Q155197](https://jeffpar.github.io/kbarchive/kb/155/Q155197/) |
| `INTERFACE_TYPE` values: Internal 0, Isa 1, Eisa 2, MicroChannel 3, TurboChannel 4, PCIBus 5 | memory (NT 4.0 `ntddk.h`); our drivers' README for the internal bus asks for 0 |
| `$OEM$\NET` is kept in the local source and nothing copies it unless the answer file or an INF names it | observed |
| Whether MIPS Setup binds an NDIS miniport with the answer file alone | unknown; never run |

**What we build.**

- One `oemsetup.inf` per adapter driver (`ioc3net`, `macenet`, `seeq8003`, `bcm570x`) in that dialect, with `[PlatformsSupported]` `PCI` for the IOC3 and BCM570x and `"Jazz-Internal Bus"` for the MACE and the HPC3's Seeq (the file naming, documented; the choice of bus per chip is ours), and `AutoNetInterfaceType` set accordingly. `BusType` comes from that, not from a hive edit.
- The station address: from the machine, not the harness (below).
- `winnt.sif` gets `[Network] InstallAdapters`, `InstallProtocols` (`TC`) and a `[TCParameters]` for the bench's fixed address. The MIPS CD carries a sample `UNATTEND.TXT` with the three sections (observed), which the first probe copies the key names from.
- No Sonic adapter exists in the result. The Magnum disks with a Sonic adapter and TCP/IP retire with the rest.

**The station address** (decided 2026-12-09, owner: "firmware - prom - do what irix does? prom/hardware with overrides as period-correct drivers did it.").

- The order a driver follows: the user's `NetworkAddress` value if the adapter's key has one (the documented override; `NdisReadNetworkAddress` returning it is memory), else the machine's own source, else the miniport does not start and says why. It never makes an address up.
- The machine's own source is the PROM's `eaddr` through the HAL's environment call, or the chip or NVRAM where that is the machine's source. Whether an NDIS 3.0 miniport may import `HalGetEnvironmentVariable` is unknown (probe O). Where it may not, the stage or PROM puts the same value in the network node's device-specific data, which `seeq8003` already plans to read. Either way the value is the machine's, and which route each machine takes is settled in step 7.
- No check carries an invented address. The PROM images and QEMU supply a per-machine address, and the check reads the address the guest's frames carry from the host side of the link and requires it to equal what the machine's configuration supplied. `lint` fails a check file that sets `NET_MAC` or `NetworkAddress`, except a check named as an override test, which uses a locally administered address and tests only the override. The harness's `080069e10000` and `080069e10020` go.

| Machine and driver | The machine's source | What reaches NT today | Basis |
|---|---|---|---|
| Indy, Indigo2 (`seeq8003`) | PROM NVRAM, 6 bytes at offset 250; the stage already reads `eaddr` through ARCS | the driver reads a 6-byte block in the network node, else `NetworkAddress`. Whether the stage writes that block is unknown | the driver's README (a plan; the driver has never run), [windy-nt-platform](windy-nt-platform.md) |
| O2 (`macenet`) | the DS2502 ID chip. The stock PROM formats it into the read-only `eaddr` at start and forces it, so it is not in the flash environment body | the HAL's environment call reads the flash body, so it would not find `eaddr` (inferred). The driver reads only `NetworkAddress` | [spec-fw-env](../research/specs/spec-fw-env.md), established on the stock 4.18 segment and the model's trace; the driver's source |
| Origin 200, Origin 2000 (`ioc3net`) | the IOC3's one-wire ID part. Whether the stock PROM also publishes `eaddr` here is unknown | the driver reads only `NetworkAddress`; the HAL reads the Timekeeper's environment | the driver's README ("the chip's one-wire part, which is not read yet") |
| Octane, Octane2 (`ioc3net`) | the part the stock PROM reads for its Ethernet address | the HAL reports no variables; the stage's environment is RAM only | [spec-ip30prom-j](../research/specs/spec-ip30prom-j.md), [ip30 README](../../ip30/README.md) |
| Origin 300 family (`bcm570x`) | the chip's own address registers, which the adapter's boot code fills | the driver reads the chip unless `NetworkAddress` overrides; the harness sets none for it that I found | the driver's README |

### 3.6 SCSI miniports

- `txtsetup.oem` `[scsi]`, `[Files.scsi.<id>]` (`driver = d1,file,Key`) and `[Config.<Key>]`; `[MassStorageDrivers] "desc" = OEM` (documented: Q155197 and the Learn pages; the key is required for scsi). The loader prompt is skipped when the answer file names it (observed on the Indy: the SCSI and HAL prompts take the answer; the display prompt does not). On the OEM CD the matching entry goes in `TXTSETUP.SIF` ([section 3.3](#33-the-oem-setup-cd)); `txtsetup.oem` keeps it until that machine's step lands.
- The Indy's `wd33c93` entry is the working pattern (observed). The IP35 onboard `ql12160` gets the same entry; `origin300-setup` installs on an option-card ISP1040 with stock `ql10wnt`, so the onboard controller has no Setup run yet. [D-0006](../decisions/D-0006-stock-drivers-stay.md) keeps stock `ql10wnt` and `aic78xx` where they work.
- The Indy's service is named `wdhpc3` because `wd33c93` once stopped the Indy with STOP 0x1E and "the cause was not found". `ql12160` and `newport` are seven characters and run, so a name-length rule is unlikely; the evidence in the Indy notebook shows a boot that reads a pool buffer at a different offset and fails intermittently. Unknown. A probe runs the Indy's `[scsi]` entry as `wd33c93` three times against three runs under `wdhpc3`. Until then the service keeps the six-character name, a deviation from rule 1 that costs nothing to carry (the file stays `wd33c93.sys`).

### 3.7 Sound

Observed: the Multimedia applet's Add, Unlisted or Updated Driver and a directory holding `oemsetup.inf` installs a driver. `[Installable.Drivers]` names the user-mode DLL, and a section of the same name lists the kernel driver. The applet copies both, opens the DLL and sends `DRV_INSTALL`, and the DLL creates the service and the `Drivers32` entries. The Octane ran this three times with the earlier DLL pair. `maceaud`, `hal2` and `rad1` already ship that INF (`drivers/*/oemsetup.inf`); `*-audio-install` checks drive the applet by keys and `installcheck` reads the result.

What changes: the plain `*-audio` checks stop writing the service and `Drivers32` by hand (`AUDIO_SYS`, `AUDIO_DLL`) and run on a Setup-made disk that the unattended route has installed. The unattended route is a setupapi INF from `cmdlines.txt` writing the same service key and `Drivers32` values (an `AddReg`, observed capable) beside a `$$` file copy; it is a second INF in the driver's directory, `unattend.inf`. `installcheck` and `checkinstall` assert one end state, so both routes must produce it (the contract above). Whether `rundll32` can run the DLL's `DRV_INSTALL` directly is unknown, and would make the second INF unnecessary.

### 3.8 The HAL

Kept: the HAL's `[Computer]` and `[Hal]` entries and `[Map.Computer]` pattern in the OEM CD's `TXTSETUP.SIF` are the era's route, as the makers' were (observed on the retail file for their machines, [section 3.3](#33-the-oem-setup-cd)). Today's `txtsetup.oem [Computer]` entry with `ComputerType = "...", OEM` (documented, observed) stays until a machine's step lands. A HAL is not updated through an applet. A period vendor shipped an installer that replaced `hal.dll` (memory); on our disks a HAL change means a new Setup run, which is why the cache key includes the HAL.

### 3.9 The os_type tool and the bench programs

- **The os_type tool** is an ordinary Win32 console program, `os_type.exe`, that asks for confirmation, enables `SeSystemEnvironmentPrivilege`, calls `NtSetSystemEnvironmentValue` (imported from `ntdll.dll`, as a Win32 program may) and restarts through the normal shutdown call. It is shipped in `$OEM$\$$\SYSTEM32` by the OEM set (a file copy Setup honours, observed) and runs when the user runs it. It does not need the session manager's slot, and `osmode.exe` and `envtest` stop being native programs that stand in for `autochk.exe`. Whether `ntdll` imports from a console program behave as from a native one is memory; step 8 settles it with the existing Origin 300 return check.
- **The bench programs** (`gdiscene`, `glscene`, `stopdesk`, `audiotool`, `serialtest` batch files) are test inputs. They are built into `$OEM$\D\BENCH` only when the tree is built with `--bench`, and start from a `RunOnce` or `Run` value that a bench INF writes at install (observed: an INF's `RunOnce` entry runs at the end of GUI mode). They are not part of the product OEM set.

## 4. What the ARC tree owes Setup

The tree is ours (the stage or rebuilt PROM builds it) and Setup reads it twice: `setupldr` picks drivers by identifier before any answer file, and the installed HAL and drivers read resources from it. Today it carries entries chosen to steer Setup. Decided 2026-12-09 (ruling 1): the tree describes the real devices with our identifiers, and nothing in it exists only to steer Setup. What Setup needs from it, from the notebooks:

| Node | Today | Decision or proposal |
|---|---|---|
| Display controller | a stand-in with a `[Map.Display]` identifier (`G364`, `S3`) ahead of the real node on the Indy, O2, Origin 200 and 2000, Octane and IP35 (`ip22.rs`, `o2tree.rs`, `ip27.rs`, `ip30.rs`, `ip35.rs`). The loader opens a menu on an identifier it does not map and no answer file answers it (observed on the O2, one run) | decided: no stand-in. The real node carries our identifier for that head, and our `[Map.Display]` line maps it to our driver ([section 3.3](#33-the-oem-setup-cd)). A fitted VGA card (QEMU's `S3` fixture, `arcfw/src/tree.rs` `add_vga_display`) is a real device: its node keeps the retail identifier and stock `vga.sys`, and exists only on a machine with a card fitted. Each HAL, driver or stage routine that reads the display node's identifier changes in the same step |
| Keyboard and pointer peripherals | named `PCAT_ENHANCED` and `PS2 MOUSE` on every PS/2 machine, because `SpAddSectionFilesToCopyList` stops 0x3B on a NULL key without them (observed on the Origin 200) | decided: the real peripherals with our identifiers, mapped by our `[Map.Keyboard]` and `[Map.Mouse]` lines. Proposal: the Indy keeps the retail names, because stock `i8042prt` serves its real 8042-interface keyboard ([D-0006](../decisions/D-0006-stock-drivers-stay.md)) and that is no stand-in. The ruling does not name the Indy |
| Serial controllers | omitted on the Indy, O2 and Origin 300; only the console node on the Origin 200, 2000 and Octane. They were left out so stock `serial.sys` does not read them (observed STOP 0x2E on the O2 at the MACE UART's 256-byte spacing, STOP 0x1E on the Indy, STOP 0x2E on the Origin 300 from a node holding the stage's own virtual address) | decided (ruling 2): list every real port, each with a resource list in NT's convention that carries the port's physical address and its real register spacing, and our driver claims them ([section 3.1](#31-serial)). The omission on the Indy, O2 and Origin 300 stays, recorded as deliberate and temporary, until probe D shows stock `Serial` skips a claimed port and a text-mode route protects the first boot. The Origin 200, 2000 and Octane list their other ports when the claim lands |
| SCSI controllers, disk and CD peripherals | real | unchanged: text mode and the loader need them |
| VGA node on the Octane and Origin 300, floppy anywhere | none | unchanged; the machines have none |

No entry is left that exists only for Setup, so the stage builds one tree and not a Setup-mode tree and an installed-mode one.

**What a real SGI PROM lists for the serial ports.** Only the O2 is known.

| Machine | Serial nodes in the stock PROM's tree | Basis |
|---|---|---|
| O2 (stock 4.18 PROM) | two serial controllers, identifier `MACE-16550`, with no configuration data, each with a console peripheral below it. SGI's controller type number there is 19 where NT's is 17 | established from the shipped segment (`build_serial_nodes`) in [spec-fw-console](../research/specs/spec-fw-console.md) and the type table in [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md). Model results, not hardware |
| Indy, Indigo2, Origin 200 and 2000, Octane, Origin 300 family | unknown. This repository holds no capture of those PROMs' trees, and no hinv-archive data. A search of the Library's documents and technical-publication stores for `hinv-archive` found nothing | unknown |

A capture says which devices and identifiers a stock PROM names. It does not give the type numbers ours must carry, since SGI's differ from NT's (the type table above). The O2's own listing carries no resources at all, so an NT resource list in our trees is NT-specific and legitimate. The capture is part of the reference step below, and probe H lists the serial nodes first.

Reference for "truthful": SGI's own PROM tree. The stock PROMs report the real ARCS tree. Probe H captures it per machine (keyboard, serial, Ethernet, SCSI, graphics, their identifiers, classes, types, whether each carries configuration data, and each serial controller's children) by running the stock PROM on the emulator and walking the tree through the PROM's own `hinv` or its component calls, and diffs it against ours. What differs is one of three things: an NT-specific resource list or type number (legitimate: NT's ARC convention wants them), one of our identifiers (decided), or a steering entry (to remove).

The bus-error guard in `crates/bridge/src/pci.rs` `vga_absent`, which refuses the legacy VGA ranges when no VGA card is fitted so that stock `vga.sys` does not fault, goes away when no stock `vga.sys` is ever started on a machine without a VGA card. That is the case once Setup installs each machine's real head (section 6).

## 5. The OEM set per machine and how `mkoem` builds it

The sets. One manifest per machine variant, built from committed text, our built binaries and (for the RAD4 only) a file from the user's CD. It makes two products.

**The OEM Setup CD** ([section 3.3](#33-the-oem-setup-cd)) is the user's CD with our files added and `TXTSETUP.SIF` extended. It serves text mode and the unattended route:

```
\MIPS\TXTSETUP.SIF                                            extended: [Map.*], computer, display, keyboard, mouse and SCSI entries, file lists
\MIPS\<hal>.dll  <scsi>.sys  <display>.sys  <display>.dll  <kbd>.sys     ours, 8.3, under their own names
\MIPS\WINNT.SIF                                               the answer file
\$OEM$\NET\<ADAPTER>\oemsetup.inf  <adapter>.sys              [Network] InstallAdapters
\$OEM$\$$\SYSTEM32\...                                        files Setup copies into the system directory
\$OEM$\CMDLINES.TXT  and its INFs                             the unattended GUI-mode equivalents
```

**The vendor disk** is the tree the Control Panel applets read with Have Disk, and the update route of [section 6.3](#63-getting-a-driver-change-onto-a-disk) reuses it. `mkoem pack` writes it as an ISO whose root is the disk. A floppy image is not made: whether the set fits 1,474,560 bytes was never measured, and none of our machines has a floppy.

```
\NET\<ADAPTER>\oemsetup.inf  <adapter>.sys                    Network applet
\SERIAL\<DRIVER>\oemsetup.inf  <driver>.sys                   serial
\AUDIO\<DRIVER>\oemsetup.inf  <driver>.sys  <driver>.dll      Multimedia applet
\DISPLAY\<HEAD>\oemsetup.inf  <display>.sys  <display>.dll  <icd>.dll   Display applet and the ICD
\KBD\<DRIVER>\oemsetup.inf  <kbd>.sys                         Mouse applet
```

`txtsetup.oem` and `$OEM$\TEXTMODE` stay in both products until each machine's text-mode entries move into `TXTSETUP.SIF`, and the generator for them is deleted with the last machine.

**Per machine, text-mode and GUI-mode contents (proposal).** The text-mode column is what the CD's `TXTSETUP.SIF` gains, with our identifier for each device.

| Machine | Text-mode entries | GUI-mode entries |
|---|---|---|
| Origin 200 (and `_MP`) | HAL `SGI_IP27` or `SGI_IP27_MP`, `ioc3kbd`, display: `rad4` | `ioc3net`, `ioc3ser`, `rad1` (optional), the bench set |
| Origin 2000, two nodes | the same HAL ids, `ioc3kbd`, display: `mgras` once its Setup passes, `rad4` for the RAD4-KM, QEMU's VGA fixture until then (retail entry, stock `vga.sys`) | the same, `rad1` on the MediaIO |
| Onyx2 | as the Origin 2000, display `kona` | as above |
| O2 | HAL `SGI_IP32`, stock `aic78xx` by `RETAIL`, `macekbd`, display `crime` | `macenet`, `maceser`, `maceaud`, `crimegl` |
| Indy, Indigo2 | HAL `SGI_IP22`, `wd33c93` (`[scsi]`), display `newport`; stock `i8042prt` | `seeq8003` (never booted), `hal2`, `newptgl`; serial driver not written |
| Origin 300, Origin 350, Fuel, Tezro, Onyx 350 | HAL `SGI_IP35_MP`, `ql12160` (onboard), `ioc4kbd` or `ioc3kbd` (Cad Duo) or `usbohci`, bench display `originfb` for the headless products | `bcm570x`, `ioc4ser` or `ioc3ser`; the 300's autologon INF is a bench INF |
| Octane, Octane2 | an `ip30/setup` directory, which does not exist yet | `ioc3net`, `ioc3ser`, `rad1` |

`mkoem` changes (extends `tools/ntsetup/mkoem`; the file is one owner's at a time):

- A manifest declares drivers, not files. A `[[driver]]` table has `name`, `class`, a `sys` source (`build:NAME`), `files` (our INFs, resolved against `drivers/` as `drv:NAME/oemsetup.inf`), the `routes` it supports (`text`, `unattended`, `applet`) and the service's expected `type`, `start`, `group`. A text-mode class also gives the `identifier` its tree node reports and the `description` of its entry. `mkoem` expands it into the `[[file]]` entries for each route's destinations and writes the expected end state into the built manifest, from which `checkinstall` reads it. The `installed.toml` files shrink to what is not a driver's.
- A new `tools/ntsetup/mktxtsetup` reads the user's `TXTSETUP.SIF` and the built manifest and writes the extended file: the original bytes in their order with our lines inserted into the existing sections and in the file's own line endings. `mkiso.sh` takes that file in place of the original when it builds the CD. Its tests use a small synthetic file, never the user's.
- `lint` gains these failures: a manifest file or service whose name is on the user's CD (`replaces` and `STAND_INS` are deleted, so the one exception is the built `TXTSETUP.SIF`); an identifier that a retail `[Map.*]` pattern matches or that matches one; a `[[driver]]` whose INF does not name the files and service the table declares; a `txtsetup.oem` file entry the TEXTMODE folder lacks (exists today); `[Network] InstallAdapters` options with no `oemsetup.inf` option of that name.
- `verify` becomes the identity check of [section 3.3](#33-the-oem-setup-cd): every file on the built CD that the manifest does not list equals the user's by SHA-256, and the extended `TXTSETUP.SIF` differs from the original by inserted lines only.
- `prepare` reads the manifest's `build:NAME` list and resolves each to `$BUILD/drivers/`, `$BUILD/hals/` or `$BUILD/tests/`, so adding a driver to a machine edits its setup directory and nothing in `tools/bootcheck/boot`. The `KBD`, `DISPLAY_SYS`, `OEM_FILES` variables go.
- `mkoem pack` writes the vendor-disk ISO.

## 6. Setup-built test disks and the cache

### 6.1 What builds the starting disk

Unattended Setup on these machines starts from a disk the host lays out (`mkdisk.sh`, `mklocalsrc.sh`, `MsDosInitiated = "1"`) because MIPS has no `winnt.exe` and `winnt32 /b` runs inside a running NT (observed). That is a host stand-in for `arcinst` and for the first phase of an install, and the docs' "onto an empty disk" overstates it. Period practice on a MIPS machine without a DOS phase was to install NT once and run `winnt32 /b /u:answer` from it (proposal; memory for the period practice). The owner's rule 3 is met by unattended Setup on the machine from a staged local source; whether the staging is faithful is a probe: run `winnt32 /b /u` once inside the Magnum disk (the last use of that disk), capture the staged tree, boot variables and `$winnt$.inf` it writes, and diff them against `mklocalsrc.sh`'s. Gap 4 records it.

### 6.2 The cache

One cached disk per Setup variant and key. A Setup check (`<machine>-setup`) builds it; every other check on that machine copies it and runs on the copy.

The key is the first 16 hex digits of SHA-256 over these inputs, in this order:

1. a recipe number, bumped when the rules here change;
2. the user's CD image hash, and the built OEM CD's file manifest (each file's path and SHA-256, the extended `TXTSETUP.SIF` included; the ISO's own bytes are not keyed because its timestamps vary);
3. the machine profile: the emulator's machine line, memory, processor count, disk and CD controllers and the disk geometry, as the Setup check file states them;
4. the stage identity: the hash of the stage or PROM binary that builds the ARC tree Setup sees;
5. every file of the built OEM tree by hash, from the built manifest: the answer file, `txtsetup.oem` while it exists, the HAL, the drivers and DLLs, the INFs, `cmdlines.txt`, the bench files;
6. the hashes of `prepare`, `mkoem`, `mkdisk.sh`, `mkiso.sh`, `mklocalsrc.sh` and the `checkinstall` assertions the disk must pass.

This is today's stamp ([`setup_stamp`](../../tools/bootcheck/boot)) with two changes: the HAL and the drivers are inputs (today they are not, because `refresh` reuses the disk), and the stage identity is added. The emulator build is recorded in the disk's provenance and not keyed; a QEMU or iris change that breaks Setup shows as a failing Setup check, and `--rebuild` forces a new disk.

The disk's directory holds `disk.raw`, `provenance.toml` (the key's inputs, the emulator build and arguments, the Setup log's hash, the wall time, the `checkinstall` result, `recorded = true`, and any update steps below) and Setup's `setuplog.txt`. A consumer check recomputes the key, requires `provenance.toml` to carry it, `recorded = true` and a passing `checkinstall`, copies the disk sparsely, and never writes the cached one. An old disk stays until the storage rules prune it. Concurrent runs share a lock per key, as `setup_disk` does.

### 6.3 Getting a driver change onto a disk

Decided 2026-12-09 (owner): "why not both? we can refresh disks with our correct driver setup right? i just want to remove all the hacks? we can keep a dev short cut if it's needed for bring up." So there are recorded routes, which are a new Setup run and an update through our installer's own layout, and one unrecorded shortcut with a name that says so.

1. **Default: a new key, a new Setup run.** Rebuilding any installed binary changes the key. This is the only route for the HAL and for the text-mode entries (SCSI miniport, display, keyboard), which have no applet update.
2. **An update through the install path a vendor update would use, recorded.** It runs on a copy of the base disk. It ends at the end state the manifest declares for the driver, the same one a fresh install gives, and it has two forms:
   - *In the guest.* Our INF or installer runs there, by the applet for the class, driven by keys as `*-audio-install` already does: the Network applet's Update for an adapter (its INF's `[Install-Update]` section recopies the files, documented), Display Type, Change, Have Disk again for a display, Mouse, Change, Have Disk for a keyboard port, the Multimedia applet's Add for sound, the SCSI Adapters applet's Drivers tab for a miniport (memory), and for a serial driver the applet its first probe finds. A service restarts or the system restarts as the driver needs. Probe I measures each.
   - *By layout.* A host tool applies exactly the files and registry values the manifest declares for that driver, which are what our INF writes, and touches nothing else: no stock file, no value outside the manifest, no other service. It is allowed for a driver class only after an equivalence test passes for that class: one disk updated in the guest and one updated by layout give identical `checkinstall` dumps (file hashes, and the service key's values and subkeys). Until then only the in-guest form is recorded. The fallback's disabled `Serial` start is part of the serial class's manifest, so layout applies it the same way the INF does.

   Each update step appends to the derived disk's `provenance.toml`: the driver, the form, the INF or manifest hash, the file hashes before and after, and the `checkinstall` result afterwards. A recorded result may rest on a derived disk when its provenance names the base disk's key and every step, and `checkinstall` passes after the last one. A derived disk is never reused as a base. The route exists only if the probes show it is faster than a full Setup run; it is a later step, not a prerequisite.
3. **Text-mode snapshot (probe).** Setup's own state after text mode is the point Microsoft supports duplicating (KB Q162001, in the unattended design). A disk saved there, with GUI-mode inputs (`$OEM$\NET`, INFs, `cmdlines.txt`) restaged in its local source, would cost a GUI-mode run when only GUI-mode drivers change. Whether those folders survive text mode is observed for `NET` and the INFs; the whole round trip is unknown. If it works, it is recorded on the same terms as route 2.
4. **The developer shortcut, never recorded.** Today's `refresh` keeps its behaviour (it overwrites installed files, writes the SYSTEM hive and rewrites subkey lists) and is renamed `devrefresh`, so every use names itself. It marks the disk `recorded = false` in `provenance.toml` with the reason, and puts `UNRECORDED` in the disk's file name. A check run on such a disk ends with its own verdict, `unrecorded`, in place of `ok`, and exits with a distinct code. The helpers that write status rows refuse it, `checkinstall` fails it, the cache never offers it as a base, and no document cites a result from it. A host test shows that the harness's verdict function cannot return `ok` for a disk marked unrecorded. `lint` fails a check file or a `boot` branch that calls `devrefresh`. It stays as long as bring-up needs it, and deleting it is the owner's call.

This costs time on every driver change until route 2 or 3 exists. The wall time of a Setup run is not recorded in this repository (the checks' time limits are 1,800 s for the Origins and 3,000 s for the O2), so step 10 records it first.

### 6.4 Setup under the machine's real head

The Origin 200 and 2000 Setup checks install stock `vga.sys` on QEMU's VGA card, a card the products do not have, and the desktop checks then swap the display. After this design the Origin 200's Setup is `rad4-setup` (observed passing, 2026-12-05) and each Origin 2000, Onyx2 and Octane head's Setup runs under that head's OEM display entry as `indy-setup` and `o2-setup` do. The Origin 300 family stays on a bench VGA card under stock `vga.sys`: they are headless products and the owner fixed the VGA card as a test fixture ([program plan](../plans/program.md#owner-rulings-2026-12-04), ruling 7).

## 7. Ship and test builds

Test aids ship in production code today (the audit's findings; spot-checked in `crates/gdi-core/src/nt.rs`, `crates/gl-core/src/icd.rs`, `drivers/glscene/src/lib.rs`). The design:

- **One cargo feature, `test-hooks`, off by default**, gates each aid: gdi-core's `ESC_STATS` (0x1F01), `ESC_RESET` and `ESC_SAY` (0x1F03), the `IOCTL_SAY` (0x00232004) handlers in `crime`, `newport`, `kona`, `mgras`, `odsy`, and the ICDs' `glGetOrigamiStats` and `glOrigamiHardware` exports. `ESC_CUT` is already gated by its own feature and folds into this one. The release build of each driver and DLL is the one in the OEM set. A `--bench` tree takes the `test-hooks` builds.
- **Markers come from the machine's state, not from the driver's own banner.** A passing check says what NT did: a service reached `RUNNING` (read from the hive and the event log on the stopped disk), a device object exists, a file was written. A build with `test-hooks` may also print a line to the HAL's debug port for the log, never to the screen; the HAL's own start-up banners through `HalDisplayString` (which takes display ownership) are replaced in the ship build by the debug port. Whether the HAL's stop-test, tick-log, trace and selftest features are off in a ship build is not verified; step 12 reads the build.
- **ICD registration moves to the display install** (section 3.4).
- **Test programs start from an INF-written `Run` or `RunOnce`, in a `--bench` tree only.**

## 8. Migration order and steps

Order, by the owner: serial and keyboard first, then network and display, then Setup-built disks for every machine. A probe batch comes before any step that depends on an unknown, and the tool changes that every driver step needs come before them.

Lanes, with the files each owns. Two steps that share a file run one after the other; steps in different lanes run in parallel.

| Lane | Files |
|---|---|
| Probes | `tools/ntsetup/probes/**`, `tools/ntsetup/probe`, `tools/ntsetup/probecheck`; the shared notebook entry (registry file, last commit) |
| Tools | `tools/ntsetup/{mkoem,mktxtsetup,prepare,checkinstall,mkdisk.sh,mklocalsrc.sh,mkiso.sh,refresh,devrefresh,update}` and their tests |
| Harness | `tools/bootcheck/boot`, `tools/bootcheck/checks/*.toml`, `tools/bootcheck/serialtest` |
| One driver crate each | `drivers/ps2port` with the four keyboard crates; `drivers/serialport` with the three serial crates; each net crate; each display crate; `drivers/<head>-gl` |
| One machine's HAL | `ip22/hal`, `ip27/hal`, `ip30/hal`, `ip32/hal`, `ip35/hal` |
| One machine's answer files | `ip27/setup*`, `ip32/setup`, `ip22/setup`, `ip35/setup*` (a directory belongs to one step) |
| Firmware stage trees | `devarc/src/{ip22,ip27,ip30,ip35,o2tree}.rs`, `crates/arcfw/src/tree.rs` |
| Shared graphics crates | `crates/gdi-core`, `crates/gl-core` |
| Registry files | `tools/bootcheck/README.md`, `docs/status/*`, notebooks: a step's line is its own last commit |

| # | Step | Owns | Needs | Acceptance (fails if) |
|---|---|---|---|---|
| 1 | Probes: what the CD's own `TXTSETUP.SIF` and INFs say, what text mode does with our entries and identifiers, and how stock `Serial` treats a claimed port | Probes lane | none | each question of section 10 has a recorded answer or a recorded "Setup refused, and printed this" |
| 2 | The manifest and the OEM CD: `mkoem` takes `[[driver]]`; `mktxtsetup` extends `TXTSETUP.SIF`; `mkiso.sh` builds the CD; `prepare` reads `build:` names | Tools lane | 1 (the section forms) | a manifest with a driver and no `boot` edit builds a tree, a built manifest listing the expected service, and a CD whose every Microsoft file but `TXTSETUP.SIF` is byte-identical and whose `TXTSETUP.SIF` differs by inserted lines only; `replaces` and `STAND_INS` are gone; lint fails on a stock name and on an identifier that collides with a retail pattern; host tests pass |
| 3 | Keyboard port drivers under their own services | `drivers/ps2port` + 4 crates | none | host tests for name allocation and the device-map data; four `.sys` build |
| 4 | Serial drivers under their own services, claiming their ports before they touch them | `drivers/serialport` + 3 crates | none | host tests of the allocator and of the claim's resource list built from a node; the `.sys` files build; a loopback in a guest is deferred to step 6 |
| 5 | Keyboard and pointer on the Origin 300 through the OEM CD: our identifiers in the tree and in `TXTSETUP.SIF`, no `PCAT_ENHANCED`, no `I8042PRT.SYS` stand-in | `ip35/setup`, `devarc/src/ip35.rs`, `checkinstall` expectations in `ip35/setup/installed.toml` | 1, 2, 3 | `origin300-setup` passes with `checkinstall` finding service `ioc3kbd` in group `Keyboard Port`, no `i8042prt.sys` of ours on the disk, and the CD's identity check passing |
| 6 | Serial on the Origin 200: the node listed with a resource list, the claim, the first-boot route probe D found, the INF, `serialtest` reading `SERIALCOMM` | `drivers/ioc3ser`, `ip27/setup`, `devarc/src/ip27.rs`, `tools/bootcheck/serialtest`, `origin200-serial.toml` | 1, 2, 4 | `origin200-serial` on a Setup-made disk, 4 KiB both ways at both rates, `checkinstall` finding service `ioc3ser`, the `SERIALCOMM` value, stock `Serial` with the start Setup gave it (or disabled, if the fallback applies) and no event from `Serial` but the conflict, and no `serial.sys` of ours |
| 7 | The station address from the machine, one HAL or stage at a time: the PROM's `eaddr` where the machine has one, the chip or NVRAM where it does not | the machine's HAL, `devarc/src/*.rs` for the same machine, the net crate (after the HAL step) | 1 (probe O) | on the machine's net check the guest's frames carry the address the machine's configuration supplied; no `NET_MAC` in the check; a host test of the read order (override, machine, none) |
| 8 | Network: `oemsetup.inf` and `[Network]` for `ioc3net`, then `macenet`, `seeq8003`, `bcm570x` one at a time | the net crate, the machine's setup directory, the net check | 1, 2, 7 for that machine | `origin200-net` pings both ways on a Setup-made disk, no `Sonic` service, no `sonic.sys` of ours, the address from the machine |
| 9 | The os_type tool as a Win32 program | a new `tools/os-type-nt`, `origin300-return.toml`, `origin300-os-type.toml` | 2 | `origin300-return` passes with the tool run from the start menu path (or a `Run` value) and no `autochk.exe` replaced |
| 10 | The Setup-disk cache with provenance, the key of section 6.2, and `setup_disk` taking `--rebuild`; the Setup run's wall time recorded | Harness lane (`boot` setup functions), Tools (`checkinstall` reads provenance) | 2 | changing a driver hash or the answer file changes the key and rebuilds; changing a check's toml that is not a key input does not; a disk with a failing `checkinstall` or `recorded = false` is not reused |
| 11 | The recorded update path (in the guest first, by layout after its equivalence test) and `refresh` renamed `devrefresh` with its unrecorded marking | Tools (`update`, `devrefresh`, `checkinstall`), Harness (`boot`'s verdict) | 10, 8 or 6 for a first class | an updated disk's provenance names its base key and each step; the equivalence test passes before layout is used; a check on a `devrefresh` disk ends `unrecorded` and exits with the distinct code; `lint` finds no `devrefresh` call in a check |
| 12 | Display: the Indy and O2, which already use OEM entries: our identifier on the real node, `[Map.Display]` and the entry in `TXTSETUP.SIF`, ICD by INF, `test-hooks` gating. The Origin family's displays move with their Setup in step 15 | per head: display crate, `drivers/<head>-gl`, `devarc/src/ip22.rs` or `o2tree.rs`, `ip22/setup` or `ip32/setup`, `crates/gdi-core` | 1, 2, 10, probe on display mode | `indy-gl-scene` and `o2-gl-scene` run on Setup-made disks with no stand-in node in the tree, no `jazzg364.sys` of ours, the ICD registered by the install and `glscene` no longer writing a key; a ship build exports no stats entry (checked on the DLL) |
| 13 | SCSI: `ql12160` as an OEM entry for the onboard ISP12160 | `ip35/setup*`, `drivers/ql12160` | 2, 10 | `fuel-setup` or an Origin 300 Setup on the onboard controller installs and logs on, no `ql10wnt.sys` of ours |
| 14 | Ship builds: read what the HAL ship build prints and enables; move markers to state reads | `ip27/hal`, `ip35/hal`, `ip32/hal`, `ip22/hal`, `ip30/hal` (one at a time) | 10 | a ship build prints nothing to the screen that a check depends on |
| 15 | Every machine's checks onto its Setup disk, family by family, then delete `bigdisk.sh`, `hivepatch.py`, `INSTALLED` and the Magnum disk (after the `winnt32` oracle probe) | Harness lane and the family's check files, in this order: Origin 200 (4 checks), Origin 2000 and Onyx2 (10), O2 (10), Indy and Indigo2 (8), Origin 300 family (16), Octane and Octane2 (12, with a new `ip30/setup`), Fuel (4) | 2 to 13 for the classes the family uses, 10, 11 | each moved check passes on a disk whose provenance names a passing Setup check and only recorded update steps; the family's `bigdisk` branch is deleted in the same step; the 22 checks that called `refresh` call neither it nor `devrefresh` |
| 16 | Status rows and vacuous checks: rows that say "installed" for prepared disks, a check file that runs another check's name, crops copied from another check, the Start-button hash shared across machines, the pinned clock | `docs/status/*`, the named check files, `-rtc` lines in `boot` | 15 (the rows follow it) | each row cites a check that boots a Setup-made disk and a log; the clock probe's answer is recorded; no `-rtc base=` remains unless the probe says why |

### First-step briefs

Each brief is what a lane gets, in addition to the standing rules. None may open IRIX source or the files named in the project's clean-room rules, or any Windows source.

Step 1, probes (Probes lane, Origin 300 under QEMU unless a row says otherwise, using `tools/ntsetup/probe` and `probecheck`).
1. Read-only, on the user's CD: dump `\MIPS\TXTSETUP.SIF`'s `[Map.Computer]`, `[Map.Display]`, `[Map.Keyboard]`, `[Map.Mouse]`, the computer, display, keyboard, mouse and SCSI entry sections, their file lists, and any section that names an INF to merge into the hives (`[HiveInfs.*]`). Record the section forms and the keys the answer file uses to select an entry. List and read `DRVLIB\NETCARD`, `DRVLIB\VIDEO`, `DRVLIB\AUDIO` and `DRVLIB\STORAGE` INFs and any mouse or keyboard INF; record the dialect, the section names and which applet reads each. Read `UNATTEND.TXT`'s `[Network]` sections for key names.
2. Build a CD with `TXTSETUP.SIF` extended by hand with a keyboard entry for `ioc3kbd` under its own name and an identifier of ours in `[Map.Keyboard]` and `[Map.Mouse]`, and a stage tree that reports that identifier. Everything else on the CD is Microsoft's. Read the disk afterwards (`probecheck`): is the driver copied, is a service made, in which group and start, is the loader's keyboard ours or Microsoft's, did text mode find a keyboard. Repeat with an identifier no map knows. Repeat for the display with `newport`'s identifier on the Indy and `crime`'s on the O2.
3. A `cmdlines.txt` INF with `AddReg` for a service key and a `CopyFiles` of a `.sys`, then one with `AddService`; read what the disk holds and whether the service starts. Then a hive INF named in `[HiveInfs.Fresh]`: does text mode merge it, and does a service it creates exist at the installed system's first boot.
4. Serial, on the O2 and the Indy (where stock `Serial` stopped the first boot) and on the Origin 200: read the stock `Serial` service's group and start from a Setup-made hive. Install an own-named serial driver that claims its ports with `IoReportResourceUsage` before touching them, with the tree listing the real ports and stock `Serial` enabled. Record whether stock `Serial` skips the port, which event it logs, and whether any stop occurs. Then repeat with stock `Serial` disabled by the INF.
5. Stage a Setup from a local source whose `DOSNET.INF` does not list our files and whose `TXTSETUP.SIF` does, and record whether text mode finds them.
6. A throwaway `ioc3net` build that imports `HalGetEnvironmentVariable` and logs the `eaddr` it gets: does the miniport load, and what does the call return on the Origin 200.
Acceptance: one yes-or-no line per question in `probecheck`, the logs under the evidence store, and a notebook line. Each machine runs once per variable; one change per run.

Step 2, the manifest and the OEM CD (Tools lane; files `mkoem`, `mktxtsetup`, `prepare`, `mkiso.sh` and their tests). The deliverable is a CD whose Microsoft files are untouched.
- `mkoem`: the `[[driver]]` table of section 5, with `identifier` and `description` for the text-mode classes. Delete `STAND_INS` and `replaces`. `lint` and `verify` as section 5 lists them.
- `mktxtsetup USER_TXTSETUP.SIF BUILT_MANIFEST OUT`: insert our lines into the existing sections after their last line, keep every original line and the file's line endings, add no repeated section header. The section forms come from probe 1's record. The tests use a synthetic file with the same section shapes and never the user's.
- `mkiso.sh`: build the CD from the user's CD, the built tree and the extended file, keeping the tag file and the level-1 naming it uses today.
- No guest run. Acceptance as in the table, and a run of `verify` against the user's CD whose output goes to the evidence store.
Code comments are one or two lines.

Steps 3 and 4, own names in the drivers. Code comments are one or two lines.
- `ps2port`: add `Chip::SERVICE`, write `DeviceMap\KeyboardPort` and `PointerPort` with the service key from it, allocate `\Device\KeyboardPort<m>` and `\Device\PointerPort<m>` first-free; each crate sets `SERVICE`. Host tests: allocation with a taken name, the data string for each crate.
- `serialport`: allocate `\Device\Serial<m>` and `COM<n>` first-free and write `SERIALCOMM`; each crate sets its base name. Before any register access, build the claim's resource list from the node and call `IoReportResourceUsage` with `OverrideConflict` false, and refuse a port whose claim conflicts. Host tests as above. No install change in these steps.

Step 5, keyboard on the Origin 300. In `ip35/setup`, add the `[[driver]]` for `ioc3kbd` with our keyboard and pointer identifiers; make `devarc/src/ip35.rs` report them in place of `PCAT_ENHANCED` and `PS2 MOUSE`; delete the `I8042PRT.SYS` manifest line; `installed.toml` expects the `ioc3kbd` service and no `i8042prt.sys` hash of ours. If probe 2 shows the loader still loads `i8042prt.sys` by name whatever the map says, record it and let Microsoft's copy load (it is on the CD untouched), with our driver installed under its own name for the target. Acceptance as in the table.

Step 6, serial on the Origin 200. Write `drivers/ioc3ser/oemsetup.inf` in the dialect the probe found, make `devarc/src/ip27.rs` list every IOC3 port with its resource list, use the first-boot route probe 3 found, make `serialtest` read the port from `SERIALCOMM`, and run `origin200-serial` on the Origin 200's Setup-made disk. If probe 4 shows stock `Serial` touches a claimed port, the INF disables the stock service and the manifest says so. If probe 3 found no text-mode route, stop and report to the owner: the Origin 200 is not the machine where stock `Serial` crashes, but the answer decides the Indy and the O2. Acceptance as in the table.

Step 7, station addresses. For the machine in hand, make its source reachable from the guest as the table in section 3.5 says and put the read order in the net crate. Where probe O shows a miniport cannot import the HAL call, publish the value in the network node's device-specific data from the stage or PROM. Acceptance as in the table.

Step 8, network on the Origin 200. `drivers/ioc3net/oemsetup.inf` (`OptionType = NetAdapter`, `PCI`), `[Network]` in `ip27/setup` with `InstallAdapters`, `InstallProtocols = TC` and fixed address, `origin200-net` on the Setup disk. `checkinstall` finds service `ioc3net`, the adapter's `Parameters\BusType`, and TCP/IP bound to it.

Step 10, the cache. Move `setup_stamp` and `setup_disk` to the key of section 6.2, write `provenance.toml` with `recorded = true`, make every consumer call `setup_disk` and refuse a disk with no provenance. No change to what a check proves.

Other steps are briefed when their dependencies land; each repeats this form.

## 9. Gaps and the owner's rulings

Each gap is a place where NT 4.0 MIPS Setup cannot do what the rules ask without a shortcut. "Period" is what an OEM did. The last column says what was ruled on 2026-12-09, or what the owner accepted unchanged.

| # | Gap | Period | Status and what it means here |
|---|---|---|---|
| 1 | The loader's display driver (`jazzg364.sys`) and the identifier it maps. `setupldr` has no answer-file key for a display, and the "Other" menu needs a floppy | A floppy with `txtsetup.oem` read at the menu, or a retail `TXTSETUP.SIF` that already knew the identifier (Microsoft's merges for NEC and Siemens Nixdorf) | **Decided 2026-12-09 (ruling 1).** The OEM Setup CD: `TXTSETUP.SIF` carries our display identifier, its `[Map.Display]` line and our driver under its own name. The `jazzg364.sys` stand-in and the fake G364 nodes go. Unknown until probe A: that the loader loads the driver the map names |
| 2 | The loader's keyboard driver (`i8042prt.sys`) on a machine with no 8042 | Hardware with an 8042 (memory) | **Decided 2026-12-09 (ruling 1).** The same CD carries our keyboard and pointer identifiers, `[Map.Keyboard]` and `[Map.Mouse]` lines and our port driver. The `i8042prt.sys` stand-in and the `PCAT_ENHANCED` and `PS2 MOUSE` names go. Unknown until probe A: that the loader does not also insist on `i8042prt.sys` by name |
| 3 | No floppy for the interactive OEM disk | A floppy | **Accepted 2026-12-09, reason changed.** Setup stays unattended ([D-0014](../decisions/D-0014-setup-and-test-policy.md)). The CD's maps resolve each machine and class with no floppy, so the interactive HAL-choice screen is not needed. Whether an interactive Setup from the CD works is untested and not a goal |
| 4 | The starting disk and local source are made by the host | Install NT once, then `winnt32 /b /u` | **Accepted 2026-12-09.** Keep the host staging if the oracle probe shows it writes what `winnt32 /b` does; otherwise change `mklocalsrc.sh` until it does. Needs the Magnum disk for that one run. Staging now copies from the OEM CD, and probe N asks whether files named only in `TXTSETUP.SIF` are found |
| 5 | Station addresses are invented | The adapter's ROM, or the firmware's `eaddr` variable on SGI machines (memory) | **Decided 2026-12-09 (ruling 4).** The drivers read the machine's own source as IRIX does: the PROM's `eaddr` through the HAL's environment call, or the chip or NVRAM where that is the source. The registry `NetworkAddress` stays as the user's override. No check carries an invented address ([section 3.5](#35-network)) |
| 6 | A check that needs a mode other than Setup's (the O2 scenes at 8, 16 and 32 bits) | The Display applet | **Accepted 2026-12-09.** A separate answer-file variant, and so a separate cached disk, per mode; or the applet driven by keys on a copy, recorded in the provenance. Prefer the first for the three O2 modes (the only multi-mode checks) |
| 7 | The RAD4's display DLL is the user's `framebuf.dll` under another name | A vendor DLL of its own | **Accepted 2026-12-09.** Keep until a RAD4 DLL of ours exists; it is a copy of a Microsoft file shipped under another name, not an overwrite, and stays private ([D-0033](../decisions/D-0033-own-display-dll-per-head.md) wants our own DLL per head) |
| 8 | Serial controller nodes omitted from the Indy, O2 and Origin 300 trees; the console node stays on the Origin 200, 2000 and Octane | A tree that lists the ports and a driver that claims them | **Decided 2026-12-09 (ruling 2).** List the ports truthfully; our driver loads first and claims them; stock `Serial` should skip them and log an event (memory, probe D). If stock `Serial` still touches a claimed port, our install disables it, as a vendor's serial-board install would, in the INF and never by an offline edit. Unknown: a text-mode route that protects the first boot ([section 3.1](#31-serial)). The omissions stay until it passes |
| 9 | A VGA card as the Setup display on the Origin 2000 (until `mgras` Setup passes) and the headless IP35 machines | Not applicable; real machines had a head or a serial console | **Accepted 2026-12-09.** Keep for the IP35 as the owner ruled; for the Origin 2000 and Octane, replace by each head's Setup as they pass. The card is a fitted device, so its node is truthful with the retail identifier |
| 10 | No `refresh` loop: every driver change costs a Setup run until the snapshot cache exists | Rebuild by an installer | **Decided 2026-12-09 (ruling 3).** Recorded update through our installer's layout, with provenance; a separately named `devrefresh` for bring-up that marks its disk unrecorded and that no verdict or status row may rest on ([section 6.3](#63-getting-a-driver-change-onto-a-disk)) |
| 11 | The Setup answer files are harness choices: `PROBE` names, a fixed `ProductId`, a blank Administrator password, fixed `[Display]` blocks, an autologon INF | An OEM's real answer file looks much the same | **Accepted 2026-12-09.** Name them test fixtures in the files |
| 12 | The `ComputerType` and identifier strings, tag file names | An OEM's own | **Accepted 2026-12-09** as placeholders until the owner names them. Ruling 1 gives them more weight: our identifiers now sit in `[Map.*]` lines and must match no retail pattern, so they need names before the CD goes to anyone else |

## 10. Probes

Every memory item of this design, and each M item in the audit, has a probe. Results go in the shared notebook and in this design's tables.

| Probe | Question | Settles | Where it runs |
|---|---|---|---|
| A. Our entries in `TXTSETUP.SIF` | Does `setupldr` load the keyboard and display driver our `[Map.*]` lines name, or load `i8042prt.sys` by name as with the retail identifiers; does text mode copy our files and make the service with the group and start we gave; does an unmapped identifier still stop 0x3B; does Setup accept the extended file | 3.2, 3.3, gaps 1 and 2, section 4 | Origin 300, Indy and O2 Setup |
| B. The CD's own files | The section forms and file lists of `TXTSETUP.SIF`, any `[HiveInfs.*]`, and which INF dialect each applet reads for network, display, mouse, audio; the section names | 3.0 to 3.5, 3.7 | read-only, on the user's CD |
| C. A service from `cmdlines.txt` | `AddReg` of a service key plus a copied `.sys`; then `AddService`; does the service start | 3.1, 3.7, the unattended route | Origin 300 Setup |
| D. Serial claim and first boot | The stock `Serial` service's group and start; with our driver in `Base` claiming its ports before it touches them and the tree listing them, does stock `Serial` skip them, which event does it log, does any stop occur; if it touches a port, does the INF's disable hold; does any text-mode route (a `[HiveInfs.Fresh]` INF) create a service before the first boot | 3.1, gap 8, section 4 | O2 and Indy (the observed crashes), Origin 200 and 300 Setup |
| E. Unattended adapter | `[Network] InstallAdapters` with our `oemsetup.inf` binds an NDIS miniport; what `BusType` the Internal bus gets | 3.5 | Origin 200 Setup (`ioc3net`) |
| F. Display mode and ICD | A display entry in `TXTSETUP.SIF` writing `Device0` values; whether the answer file's `[Display]` alone sets 8, 16 and 32 bits for it; the ICD registered by an INF from `cmdlines.txt` | 3.4, gap 6 | Indy and O2 Setup |
| G. `winnt32 /b` oracle | What `winnt32 /b /u` stages and sets on the Magnum disk, against `mklocalsrc.sh` | 6.1, gap 4 | the Magnum disk, once |
| H. The stock PROM's tree | The nodes, identifiers, class and type numbers and configuration data SGI's PROM reports per machine, serial controllers and their children first | section 4 | stock PROM on the emulator, per machine |
| I. Update path | Network, Update; Display Type, Change, Have Disk again; Mouse, Change; the SCSI Adapters applet; the time each takes against a Setup run; the equivalence of an in-guest update and a layout apply | 6.3 | keystroke-driven checks as `*-audio-install` |
| J. Text-mode snapshot | A disk kept after text mode, GUI-mode folders restaged, finished by GUI mode alone | 6.3 | Origin 300 Setup |
| K. The Indy service name | `wd33c93` against `wdhpc3`, three runs each | 3.6 | iris `indy/nt` |
| L. `os_type` from a console program | `NtSetSystemEnvironmentValue` imported by `ntdll` from a Win32 console program | 3.9 | `origin300-return` |
| M. The pinned clock | Run an IP35 check unpinned with the guest clock set by `-rtc` to a midnight-hour time on a fixed date; does "Invalid System Time" appear deterministically | the audit's clock item | Origin 350 check |
| N. Files named only in `TXTSETUP.SIF` | Does text mode find our files when the local source's `DOSNET.INF` does not list them | 3.3, gap 4 | Origin 300 Setup |
| O. A miniport importing a HAL call | Does an NDIS 3.0 miniport that imports `HalGetEnvironmentVariable` load, and what does `eaddr` return per machine | 3.5, gap 5 | Origin 200 Setup first, then each machine |

## 11. Audit findings to fold in

The audit of 2026-12-07 (evidence store `nt-install-audit-20261207`, code and docs reading only) reads as follows against this design. Spot-checked here: `ps2port` `device_map`, `serialport` `make_port`, `gdi-core` escapes, `gl-core` stats exports, `glscene` `register_icd`, `arcfw` `add_vga_display`, the `IOC3-UART` node in `ip27.rs`. Other line numbers were not re-read.

| Audit item | Handled in | Note |
|---|---|---|
| 1.1 keyboard under `i8042prt` | 2.1, 3.2, 3.3, steps 3 and 5 | Confirmed. The proper route is the OEM Setup CD (ruling 1 of 2026-12-09), with the text-mode behaviour still unknown: probe A. Its list of four drivers adds `usbohci`; included |
| 1.2 serial under `serial.sys` | 2.4, 3.1, steps 4 and 6 | Confirmed. The audit proposes the Ports applet; I found no Have Disk there. Period precedent is the Network applet (Comtrol, Digi), so the route is probe B and D, not assumed. Ruling 2 settles the design, and probe D settles whether stock `Serial` behaves as it assumes |
| 1.3 network under `sonic.sys`, invented MACs | 3.5, gap 5, steps 7 and 8 | Confirmed. The addresses are in `bigdisk.sh` calls from `tools/bootcheck/boot`. Ruling 4 replaces them with the machine's own |
| 1.4 display under `jazzg364.sys`, hive edits | 2.1, 2.2, 3.4, gaps 1, 6, 7, step 12 | Confirmed. "Only the file-name mapping needs a stand-in" no longer holds: ruling 1 puts the mapping in our own `TXTSETUP.SIF` lines, so no stand-in is needed |
| 1.5 SCSI under `ql10wnt.sys`; the `wdhpc3` smell | 3.6, probe K | The seven-character service `ql12160` runs on IP35, so a name-length cause is doubtful |
| 1.6 audio INFs skipped by the checks | 3.7, step 15 | Confirmed |
| 1.7 HAL route | 3.8 | Kept |
| 2.1 Magnum-made disks | 2.3, 6, step 15 | 64 checks, counted |
| 2.2 Setup disks edited after | 2.3, 6.3, step 15 | 22 checks, counted; `refresh` becomes the unrecorded `devrefresh` |
| 2.3 host-built starting disk; VGA fixture on the Origin 200 and 2000 | 6.1, 6.4, gap 4, probe G | The Origin 200's real-head Setup (`rad4-setup`) already passes |
| 2.4 check files and rows that contradict | step 16 | Not re-read here beyond the audit's list; the step makes each row cite a booting check |
| 2.5 answer-file choices | gap 11 | Accepted as fixtures |
| 3 ARC tree entries | section 4, gaps 1, 2, 8 and 9, steps 5, 6 and 12 | The audit proposes "an OEM `[Map.Display]`": NT 4.0's `txtsetup.oem` has no such section; the map is in `TXTSETUP.SIF` (observed), and ruling 1 adopts it by extending that file. The audit's "the ports exist and should be listed" is adopted by ruling 2, with the observed STOP in stock `Serial` on the Indy and O2 as the risk probe D tests (gap 8). The audit's "Origin 200 lists only console port A" is confirmed (`ip27.rs`); `ioc3ser` finds port B by bus scan |
| 4 test hooks in shipped code | section 7, steps 12 and 14 | Confirmed for the escapes, the ICD exports and `glscene`'s key; the HAL's feature flags are unverified |
| 5 registry, clock and key shortcuts | 3.4, 6.3, step 16, probe M | The harness's Return and Ctrl+Alt+Del presses go with the checks that still send them; `origin300-setup` runs with none |
| 6 vacuous checks | step 16 | The rule: a check proves a driver by state read from the disk or the guest, not by its own marker |

## Sources

- Microsoft Learn, [Disks](https://learn.microsoft.com/en-us/previous-versions/windows/drivers/install/disks-section-of-a-txtsetup-oem-file), [Files.HwComponent.ID](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/files-hwcomponent-id-section-of-a-txtsetup-oem-file) and [Config.DriverKey](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/config-driverkey-section-of-a-txtsetup-oem-file) sections of a `txtsetup.oem` file (the pages describe later Windows versions; the NT 4.0 sample file below shows the older header).
- A vendor's NT-era [`txtsetup.oem`](https://files.mpoli.fi/unpacked/hardware/hdd/dtc/3270nt.zip/txtsetup.oem) (header comment: components `computer, display, keyboard, mouse, scsi`; file types `driver, port, class, dll, hal, inf, detect`).
- Microsoft knowledge base, read at [the KB archive](https://jeffpar.github.io/kbarchive/): [Q155197](https://jeffpar.github.io/kbarchive/kb/155/Q155197/) (unattend.txt keys), [Q166028](https://jeffpar.github.io/kbarchive/kb/166/Q166028/) (OEM video driver), [Q170995](https://jeffpar.github.io/kbarchive/kb/170/Q170995/) (third-party network adapters), [Q160458](https://jeffpar.github.io/kbarchive/kb/160/Q160458/) (mouse driver), [Q121372](https://jeffpar.github.io/kbarchive/kb/121/Q121372/) (a multiport board's serial ports), [Q102990](https://ftp.zx.net.nz/pub/Patches/ftp.microsoft.com/MISC/KB/en-us/102/990.HTM) (mouse and keyboard registry entries), [Q115486](https://ftp.zx.net.nz/pub/archive/ftp.microsoft.com/MISC/KB/en-us/115/486.HTM) (driver load order).
- Microsoft's [serial driver notes](https://learn.microsoft.com/ko-kr/previous-versions/ff546502(v=vs.85)) and the [driver sample](https://github.com/Microsoft/Windows-driver-samples/blob/main/serial/serial/pnp.c), [ReactOS's serial driver](https://doxygen.reactos.org/d8/d90/drivers_2serial_2serial_2pnp_8c_source.html) and [ReactOS's INF](http://hpoussineau.free.fr/reactos/nopnp.diff), for the device, link and `SERIALCOMM` names. [ReactOS's `IoReportResourceUsage`](https://doxygen.reactos.org/d4/df6/iorsrce_8c.html) for the shape of the resource claim (a reimplementation, not Microsoft's NT 4.0 page, which was not reachable).
- Vendor NT 4.0 files read as text: network `OEMSETUP.INF` for the [Realtek RTL8139](https://contents.driverguide.com/content.php?id=1141792&path=Windows+NT%2FOEMSETUP.INF), [3Com 3C589](https://contents.driverguide.com/content.php?id=319233&path=NDIS/3COM/3C589E/OEMSETUP.INF) and [Broadcom BCM57xx](https://contents.driverguide.com/content.php?id=1087674&path=LightPls/NT4/oemsetup.inf); the [Alps GlidePoint INF](https://contents.driverguide.com/content.php?id=488269&path=APOINT.INF); [Comtrol's RocketPort NT 4.0 guide](https://files.comtrol.com/obsolete/rport/drivers/pci_422/winnt/sw_doc/rckt_winnt.pdf) and [Digi's board manual](https://ftp1.digi.com/support/documentation/9200220C.pdf) (cited from search summaries; not read in full); a vendor's [display installation guide](https://support.dynabook.com/support/viewContentDetail?contentId=108416).
- The Library's NT 4.0 DDK holdings were searched (`launcher-docs`, `techpubs`, `usenet-comp`, `irix-mirrors`) for `txtsetup.oem`, `SERIALCOMM` and `oemsetup.inf` and returned no hit; mail search was down. For the revision of 2026-12-09 the same stores were searched for `hinv-archive` (no hit) and `IoReportResourceUsage` (no hit), and public headers and emulators for `SerialController` (type numbers only). No IRIX source, restricted store, leaked Windows source or the Windows Research Kernel was opened. A web search for `IoReportResourceUsage` returned a listing that looks derived from Windows source; it was not opened and nothing from it is used.
- This repository: [setup-media-and-disks](setup-media-and-disks.md), [nt-unattended-install](nt-unattended-install.md), [the unattended probe](../research/setup-unattended-probe.md), [the sound path](../research/nt4-mips-sound-path.md), [the ICD note](../research/nt-opengl-icd-era.md), [the program plan](../plans/program.md), [tools/ntsetup](../../tools/ntsetup/README.md), [tools/bootcheck](../../tools/bootcheck/README.md), `ip27/guest/bigdisk.sh`, the drivers' READMEs, the O2 PROM specs [spec-fw-console](../research/specs/spec-fw-console.md) and [spec-fw-env](../research/specs/spec-fw-env.md), [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md), and the shared and windy notebooks.
