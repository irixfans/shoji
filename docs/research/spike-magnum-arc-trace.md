# NT 4.0 MIPS on QEMU magnum: what the loaders ask of ARC firmware

Spike. Question: what does Windows NT 4.0 for MIPS need from an ARC firmware, watched
on a machine where it works (QEMU `magnum`, MIPS Magnum 4000 / Jazz, little-endian)
with Microsoft's own PROM, so a little-endian ARC firmware for SGI machines has a
tested minimum interface. Companion to
[the static requirements note](nt4-mips-requirements.md) (Ghidra reading of the same
binaries); where this trace and that note differ, the difference is called out.

Ratings: **O** observed in a run or trace here (log named), **I** inferred, **U** unknown.
Full logs are in scratch (`<trace scratch>/logs/`,
see section 8); KB-sized excerpts and every script are in
[magnum-trace/](magnum-trace/).

## 1. Result

* NT 4.0 Workstation (build 1381, `NTWKS40A.iso`, MIPS directory) installed on QEMU
  `magnum` with the stock Jazz PROM and reaches the desktop. O (screenshots
  `shots/b48.png`, `shots/c17.png`).
* From the ARC menu to the desktop and through shutdown and restart, NT's code calls
  **13 firmware entry points** on the boot path (osloader), **14** with setupldr
  (`GetDisplayStatus`), and arcinst adds 5 more (19 distinct in all, with `GetTime`). All
  come from the loaders; none from the kernel or HAL. Every ARC vector entry
  was armed with a logging breakpoint for the whole run, including the private and
  restart paths. After the kernel entry the log contains no firmware call at all
  (boot to logon, logon to desktop, shutdown, restart). O (`09`, `05b`, `04b`).
* "Restart" and "Shut down then Restart" do not call the ARC `Restart` or `Reboot`
  entries. The CPU arrives at the reset vector `0xbfc00000` with every register zero:
  a hardware reset by the HAL. O (`== reset hit` lines). The path that causes it
  (keyboard-controller pulse or a Jazz register) was not observed: I.
* The firmware must fill the vector entry for `GetMemoryDescriptor` only by the time
  a program is invoked: the stock PROM leaves it NULL at the menu and sets it during
  `Load`. O (`FWVEC[18]` appears in the log only after `Execute`).
* The stock PROM image works unpatched on QEMU 11.x with
  `-rtc base=1995-07-08T11:12:13,clock=vm`; the RTC-skipping patched image was not
  needed. O.

## 2. Setup and exact commands

Launcher worktree `<origami worktree>`; QEMU worktree
`magnum-trace` (branch `sgi-origami-magnum-trace`, at `sgi-origami` tip `31bd5b20a13`,
nothing committed). Scratch `S=<trace scratch>`.

### 2.1 Build, and a launcher gap

```sh
tools/launcher worktree new magnum-trace
tools/launcher build qemu --src <qemu worktree>            # build-fast, mips64-softmmu
tools/launcher build qemu --src <qemu worktree> \
        --build build-el --targets mips64el-softmmu                                   # the one that works
tools/launcher build qemu --src <qemu worktree> --image-only   # prints the build image id
```

* **Launcher gap 1.** The default `launcher build qemu` target is `mips64-softmmu`, a
  big-endian CPU. `-M magnum` exists there but boots big-endian (Config0.BE set), the
  little-endian PROM takes an instruction bus error at the reset vector and the
  screendump says "Guest has not initialized the display (yet)". O. The little-endian
  target needs `--targets mips64el-softmmu` into a separate build directory.
* **Launcher gap 2.** `tools/launcher run` has fixed subcommands (`irix`, `linux`, `mdk`,
  `online-diag`, `openbsd`, `prom`, `sash`, `smdk`); none can start `magnum` or a
  non-SGI PROM. The built binary was run in the project build image through
  `tools/container-engine run`, by
  [`run-magnum.sh`](magnum-trace/run-magnum.sh) (no new launcher; it is a one-screen
  wrapper around the documented container call, `--memory 8g`).
* QEMU is `QEMU emulator version 11.1.90 (v11.2.0-rc0-6613-g31bd5b20a136)`. The
  Debian `qemu-system-mips64el` 11.1.2 on the host behaved the same and was used for
  part of text-mode setup (section 2.3).

### 2.2 Firmware and guest

* PROM: Library `firmware/mips-jazz/NTPROM.RAW`, sha256
  `93e41c72f77dcb7271e60c124d793e70800b6536cd8e1adf6d41372ed60e0e30`, banner
  "ARC Multiboot Version 174 (SGI Version 2.6), Copyright (c) 1991,1992 Microsoft
  Corporation" and "JAZZ Setup Program Version 0.17". O. Stock image with the `-rtc`
  option; the patched `NTPROM-patched-tmm-skips-rtc.RAW` was not used.
* Command line (inside the container, `/work` = `S`):

```sh
qemu-system-mips64el -M magnum -m 128 -bios /work/NTPROM.RAW \
  -rtc base=1995-07-08T11:12:13,clock=vm -global ds1225y.filename=/work/nt1.nvram \
  -hda /work/nt4.qcow2 -cdrom /cd.iso -nic user,model=dp83932 -display none \
  -qmp unix:/work/nt1.qmp,server,nowait -gdb unix:/work/nt1.gdb,server,nowait
```

  `-m 128` is the magnum maximum; the disk is a 2 GiB qcow2 (`qemu-img create -f qcow2
  nt4.qcow2 2G`), SCSI id 0; the CD (`NTWKS40A.iso`) is SCSI id 2. Keystrokes and
  screenshots go through QMP (`human-monitor-command sendkey`, `screendump`) with
  [`ntctl.py`](magnum-trace/ntctl.py); `-display none` is enough.
* **QEMU quirk 1: stale display.** After NT's kernel switches the video mode, a
  `screendump` returns an all-black frame until the first keypress reaches the guest;
  the guest is in fact waiting for that key. I spent a while treating this as a hang.
  O (the frame at the "Welcome" screen appeared only after Enter).
* **QEMU quirk 2: no warm reset.** After any guest-initiated reset (leaving the JAZZ
  setup program, NT "Restart", `system_reset` from the monitor) the PROM spins in its
  LED-code loop (PC `0xe10001a4..0xe10001e8`, i.e. PROM offset `0x190..0x1e8`
  executing at the PROM's mapped address `0xe1000000`) and never repaints. A cold start
  of QEMU is required after each restart; NVRAM and disk persist. O. This matches
  QEMU bug 1884425 "MIPS64EL emu hangs at reboot".
* The firmware date shows 2001-07-08 with seconds 66..89 (`GetTime` returned year 2001
  for a 1995 `-rtc` base); NT logon then shows "Invalid System Time". O, not
  investigated. The HAL reads the RTC itself.

### 2.3 Install procedure that worked

1. ARC menu, "Run setup": "Initialize system" > "Set default configuration"
   (800x600, 3.5" 1.44 M floppy, no second floppy, SCSI host id 7); "Set default
   environment" (SCSI hard disk, id 0, partition 1); the program then asks to reset.
   Reset = restart QEMU (quirk 2). Observed screens list the saved variables:
   `CONSOLEIN=multi()key()keyboard()console()`,
   `CONSOLEOUT=multi()video()monitor()console()`,
   `FWSEARCHPATH=scsi()disk(0)rdisk()partition(1)`, `A:=multi()disk()fdisk()`. O.
2. "Run a program": `cd:\mips\arcinst`, "Configure Partitions", "Create System
   Partition" 6 MB (arcinst formats it FAT and sets `SystemPartition`). Trace `01`.
3. "Run a program": `cd:\mips\setupldr`. Text mode: accept the SCSI list and licence
   (Page Down, F8), "MIPS R4000/R4400-based" / "Frame Buffer 364" is detected, make
   the 2042 MB partition D:, format FAT, `\WINNT`, ESC to skip the disk examination,
   Enter to restart. This phase ran on the Debian 11.1.2 binary (same PROM, same
   disk image); the first attempt on the fork build looked hung only because of quirk 1.
4. Cold start. The PROM auto-boots the new "Start Windows NT Workstation Version 4.00"
   entry into GUI setup: Compact, name/organisation, CD key
   `111-1111111`, computer name, empty Administrator password, no repair disk, no
   network, Close the time-zone and display dialogs, wait for the copy, Restart.
5. Cold start; logon `Administrator`, empty password; desktop.

Resulting images, kept in `S`: `nt4-installed-desktop.qcow2` (+ `.nvram`), clean
(shut down from NT), boots to logon; `nt4-stage2-after-textmode.qcow2` (+ `.nvram`).

## 3. Minimum firmware interface

Offsets are ARC vector slots (index x 4). "Caller" is who called through the vector;
calls the firmware makes to itself (its menu polls `GetReadStatus` constantly) are
ignored. Counts are from one boot of the installed system (`09`/`07`, osloader) and
one setupldr run (`08`); arcinst is `01`.

| Entry (slot) | Caller | When | Arguments seen | Result seen | Needed |
|---|---|---|---|---|---|
| GetChild (10, 0x28) | osloader, setupldr, arcinst | whole-tree copy before anything else; 31 calls | `NULL` = root, else Component* | first child or NULL | **yes** O |
| GetPeer (9, 0x24) | same | same; 24 calls | Component* | next sibling or NULL | **yes** O |
| GetConfigurationData (12, 0x30) | osloader, setupldr | once per component whose ConfigurationDataLength is non-zero: 13 calls | (buffer, Component*) | ESUCCESS, `ConfigurationDataLength` bytes copied | **yes** O |
| GetMemoryDescriptor (18, 0x48) | osloader, setupldr (`BlMemoryInitialize`) | three walks, 19 calls in total | `NULL` starts a walk, else previous descriptor | next descriptor, NULL at the end | **yes** O; slot may be NULL until `Load` |
| GetRelativeTime (21, 0x54) | osloader, setupldr | boot-menu timeout loop (126 / 1247 calls), with GetReadStatus | none | a seconds counter (`0xf37f`, `0xf38c`, ...) | **yes** O (counter rate I) |
| Open (23, 0x5c) | all | console, disk partitions, CD | path string, mode 0 (read) or 1 (write, console out); arcinst mode 2 (read/write) | ESUCCESS, file id through the pointer; console ids came back 0 (in) and 1 (out) | **yes** O |
| Close (24, 0x60) | all | after each file system pass | file id | ESUCCESS | **yes** O |
| Read (25, 0x64) | all | all file data: FAT, NTFS, CDFS are done by the loader over raw reads | (id, buffer, n, count*) | ESUCCESS, count = n | **yes** O; see 3.1 |
| Seek (28, 0x70) | all | before every Read | (id, offset*, mode) mode 0 only (absolute) | ESUCCESS | **yes** O |
| GetReadStatus (26, 0x68) | osloader, setupldr | key poll on the console input id | id 0 | EAGAIN (3) when no key | **yes** O |
| Write (27, 0x6c) | all | console output to id 1, 8-bit CSI (0x9b) sequences | see 3.2 | ESUCCESS, count = n | **yes** O |
| GetEnvironmentVariable (30, 0x78) | osloader (`LastKnownGood`), setupldr (`CONSOLEOUT`), arcinst (`SystemPartition`) | once each | name | pointer to a NUL-terminated string in firmware memory (`'False'`, `'multi()video()monitor()console()'`) | **yes** O; NULL for unknown names U |
| FlushAllCaches (34, 0x88) | osloader, setupldr | last firmware call before the kernel is entered | none (registers hold garbage) | ignored | **yes** O |
| GetDisplayStatus (36, 0x90) | setupldr only | once, to size text-mode setup | console output id | pointer to the 14-byte status, see 3.2 | setup only O |
| GetTime (20, 0x50) | arcinst once (FAT format); not osloader, not setupldr | | none | pointer to TIME_FIELDS, `d1 07 07 00 08 00 11 00 15 00 04 00 00 00 06 00` = 2001-07-08 17:21:04 | no for boot, I for FAT writers |
| GetParent (11), GetComponent (15), GetFileInformation (32), SetEnvironmentVariable (31) | arcinst only | partition creation | path / id / name+value | component, FILE_INFORMATION (end = 2 GiB for the disk, type 0x19 = DiskPeripheral), `SystemPartition` extended | no (NT loaders never call) O |
| AddChild (13), DeleteComponent (14), SaveConfiguration (16) | none traced | the PROM's own setup program prints "Clearing/Adding configuration components. Saving the configuration." | | | no O (not called by NT); firmware-internal |
| Load (0), Invoke (1), Execute (2) | the **firmware menu**, not NT | start of every program | see 4.2 | | the firmware's job; the start-up convention matters |
| Halt (3), PowerDown (4), Restart (5), Reboot (6), EnterInteractiveMode (7) | nobody | | | | **not called** in any run O |
| GetSystemId (17), GetDirectoryEntry (22), Mount (29), SetFileInformation (33), TestUnicodeCharacter (35) | nobody | | | | **not called** O |

Cross-check with the static note: its table lists the same set for the loaders and says
`GetTime`, `Restart`, `GetDisplayStatus` are referenced. Here `GetTime` is called only by
arcinst, and `Restart` is not reached: setup's "ENTER=Restart Computer" is a hardware
reset in the kernel/HAL path, not the loader's `Restart` call (the call sites the static
note found are not on this path). O.

### 3.1 Raw disk semantics the loaders rely on

* Paths opened: `scsi(0)disk(0)rdisk(0)partition(0)` (whole disk, mode 0 or 2),
  `...partition(1)` (the ARC system partition), `...partition(2)` (the NT partition),
  `scsi(0)cdrom(2)fdisk(0)` (opened 24 times by setupldr, once per file) and
  `scsi(0)cdrom(2)fdisk(0)partition(0)`; console paths
  `multi()video()monitor()console()` (mode 1) and `multi()key()keyboard()console()`
  (mode 0). O. The ARC path is built from the tree (arcinst `GetParent` walk).
* Everything is byte-addressed, not sector-addressed: of 417 `Seek`s in the installed
  boot, 92 land off a 512-byte boundary, and 84 of 417 `Read`s have a length that is not
  a multiple of 512 (sizes seen: 62, 288, 512, 640, 672, 704, 928, 1024, 1536, 25032,
  32768; 2048 on the CD). The firmware must serve any (offset, length) on a partition
  or the whole disk. O.
* `Seek` mode is always 0. `Read` always returned the full length. O.
* The loaders read FAT (osloader, system partition) and the CD file system themselves;
  the firmware needs no file system for NT beyond `Open`ing the program it starts. O.

### 3.2 Console

* Output id 1 takes 8-bit CSI (byte 0x9b, not `ESC [`) escapes, as logged: `\x9b2J`
  (clear screen), `\x9b1;0H` / `\x9b6;1H` / `\x9b37;3H` (cursor row;column), `\x9bK`,
  `\x9bJ`, `\x9b2K` (erases; 72 of the latter in setupldr), `\x9b0m\x9b37m\x9b44m` and
  `\x9b0m\x9b30m\x9b47m` (attributes, 27 and 26 times in setupldr), plus plain text and
  `\r\n`. A console that only knows 7-bit `ESC [` would garble the loader screens (I). O
  for the sequences.
* `GetDisplayStatus` result (setupldr): `06 00 04 00 64 00 25 00 07 04 01 00 00 ...` =
  cursor (6,4), maximum 100 x 37 (0x64 x 0x25, an 800x600 screen of 8x16 cells),
  foreground 7, background 4, high-intensity 1. O (layout I, per the ARC structure).
* Input id 0: osloader and setupldr only poll `GetReadStatus` (never `Read` the
  console; the "Press spacebar NOW" prompt timed out each time); arcinst reads keys with
  `Read` (16 reads of id 0). O.

## 4. Firmware data NT reads

### 4.1 System Parameter Block (physical `0x1000`, KSEG0 `0x80001000`) and vector

Read at attach time in every run (`09` first lines), identical across runs. O.

| Offset | Field | Value |
|---|---|---|
| 0x00 | Signature | `ARCS` (0x53435241) |
| 0x04 | Length | 0x3c |
| 0x08 | Version / Revision | 1 / 2 |
| 0x0c, 0x10 | RestartBlock, DebugBlock | 0, 0 |
| 0x14, 0x18 | GEVector, UTLBMissVector | 0x8000fa30, 0x8000fa30 |
| 0x1c, 0x20 | FirmwareVectorLength, FirmwareVector | 0x94 (37 entries), 0x8000103c |
| 0x24, 0x28 | PrivateVectorLength, PrivateVector | 0x18 (6 entries), 0x8000128c |
| 0x2c.. | AdapterCount; adapter 0 | 1; type 8 (EisaAdapter), length 0x4c, vector 0x800012ec |

* Vector contents (firmware code lives in low RAM, copied from ROM): Load 0x80018900,
  Invoke 0x8000fd40, Execute 0x8000fd90, Halt and PowerDown 0x80014984, Restart
  0x800149c4, Reboot 0x800149e0, EnterInteractiveMode 0x800149fc, slot 8 NULL, GetPeer
  0x8001513c, GetChild 0x80015100, GetParent 0x8001511c, GetConfigurationData 0x80015210,
  AddChild 0x80014b38, DeleteComponent 0x80014ed8, GetComponent 0x80014f68,
  SaveConfiguration 0x80015230, GetSystemId 0x8001b17c, GetMemoryDescriptor **NULL at the
  menu, 0x8001af0c after Load**, slot 19 NULL, GetTime 0x800187ec, GetRelativeTime
  0x80018858, GetDirectoryEntry 0x80011d6c, Open 0x80011f04, Close 0x80011df8, Read
  0x80011bc8, GetReadStatus 0x80011c30, Write 0x80011d04, Seek 0x80011ca8, Mount
  0x80011bb8, GetEnvironmentVariable 0x80019d2c, SetEnvironmentVariable 0x80019dbc,
  GetFileInformation 0x80011af0, SetFileInformation 0x80011b4c, FlushAllCaches
  0x8001b240, TestUnicodeCharacter 0x80018694, GetDisplayStatus 0x800186d4. O. The
  index-to-name mapping is the ARC one; call-site behaviour (results above) confirms the
  names of every entry that was called. The vector length (0x94) covers
  `FlushAllCaches` and `GetDisplayStatus`; the static note says the loaders test the
  length before calling them. O/I.
* Private vector (6 entries, 0x8001b2d8, 0x8002ffa0, 0x80012880, 0x80018618,
  0x80018308, 0x80018588) and the EISA adapter vector (19 entries, mostly one stub
  `0x8002c808`): never called. O.
* `GEVector` equals `UTLBMissVector`. The kernel installs its own refill handler at
  `0x80000000` (static note); no firmware exception handler was entered. I.
* RestartBlock pointer is NULL; the loaders and the kernel run with it NULL (osloader
  formats the CPU string without PRId/FIR from the block). O.

### 4.2 Program start (what `Execute`/`Load`/`Invoke` hand over)

Firmware menu to program, all three programs behaved the same. O:

* `Execute(path, argc, argv, envp)`, then `Load(path, TopAddress=0x807f0000, &entry,
  &low)` and `Invoke(entry, stack, argc, argv, envp)`.
* osloader: ECOFF, entry `0x8060091c`, stack `0x80600000` (stack top is the load
  base, the first frame is at `0xffffffff805ffff0`). Registers at its first
  instruction (`10b`): `a0 = 8` (argc), `a1 = 0x807f2004` (argv), `a2 = 0x8000ba78`
  (envp), `a3 = 0x807f2004`, `ra = 0x8000fd78` (inside the firmware `Invoke`). arcinst
  is linked in KSEG1 (entry and stack `0xa0600000`); setupldr entry `0x806017f0`.
  Pointers are sign-extended 32-bit KSEG0/KSEG1 addresses (`sp = 0xffffffff805ffff0`).
* The programs are little-endian MIPS ECOFF (magic 0x166), the PROM honours the link
  address (`0x80600000` region, i.e. physical `0x600000`). I (header read from the
  ISO files; the PROM accepted them).

### 4.3 Environment and boot path

* NT never reads the boot variables by name through `GetEnvironmentVariable`; osloader
  and setupldr read them from **argv** by `NAME=` prefix and call
  `GetEnvironmentVariable` only for `LastKnownGood` (osloader), `CONSOLEOUT` (setupldr)
  and `SystemPartition` (arcinst). O.
* osloader's `Execute` (from the "Start" menu entry, installed system):

```
argv[0] scsi(0)disk(0)rdisk(0)partition(1)\os\winnt40\osloader.exe
argv[1] OSLOADER=scsi(0)disk(0)rdisk(0)partition(1)\os\winnt40\osloader.exe
argv[2] SYSTEMPARTITION=scsi(0)disk(0)rdisk(0)partition(1)
argv[3] OSLOADFILENAME=\WINNT
argv[4] OSLOADPARTITION=scsi(0)disk(0)rdisk(0)partition(2)
argv[5] OSLOADOPTIONS=
argv[6] CONSOLEIN=multi()key()keyboard()console()
argv[7] CONSOLEOUT=multi()video()monitor()console()
envp    CONSOLEIN, CONSOLEOUT, FWSEARCHPATH=scsi()disk(0)rdisk()partition(1),
        A:=multi()disk()fdisk(), LOADIDENTIFIER=Windows NT Workstation Version 4.00,
        OSLOADER=<as argv[1]>, OSLOADPARTITION=<as argv[4]>, OSLOADFILENAME=\WINNT,
        SYSTEMPARTITION=scsi(0)disk(0)rdisk(0)partition(1);scsi()disk(0)rdisk()partition(1),
        COUNTDOWN=30, AUTOLOAD=YES, LASTKNOWNGOOD=False
```

  O (`09`). The firmware builds argv from the NVRAM variables of the selected entry
  (entry text from `LOADIDENTIFIER`; the first entry used the first item of the
  `;`-separated `SYSTEMPARTITION` list, I that entry n uses item n), and the
  program receives the whole environment as `envp`. The menu showed two identical
  "Start Windows NT Workstation Version 4.00" entries (arcinst's and setup's), a
  countdown ("Seconds until auto-boot, select another option to override", `COUNTDOWN=30`;
  two screenshots showed 20 and 12) and then boots the first entry.
* setupldr: `Execute('scsi(0)cdrom(2)fdisk(0)\mips\setupldr')`, `argc = 1`; the user's
  `cd:` was expanded to the ARC path by the firmware. The same envp. The loader block
  it builds names `scsi(0)cdrom(2)fdisk(0)` and `\mips\` as the boot device and path. O.
* No `boot.ini`: the ARC boot path lives only in NVRAM variables. Text-mode setup and
  `arcinst` write them. Setup's writes happen from the kernel with no ARC
  `SetEnvironmentVariable` call, so the HAL (or setupdd through it) wrote the NVRAM
  directly; the PROM read it on the next cold start. O (result), I (mechanism; the static
  note reports the same for HALFXS).
* arcinst `SetEnvironmentVariable('SystemPartition',
  'scsi()disk(0)rdisk()partition(1);scsi(0)disk(0)rdisk(0)partition(1)')`. O.

### 4.4 Configuration tree

Walked depth-first with `GetChild`/`GetPeer` by osloader and setupldr; arcinst walks it
twice and also uses `GetParent`/`GetComponent`. Class/Type/Flags/Key/Identifier as
returned (`Version.Revision` 1.2 for firmware components, 0.0 for the SCSI devices; all
`AffinityMask = 0xffffffff`). O (`09` loader walk; `excerpt-config-tree.txt`).

```
System/ArcSystem                'Microsoft-Jazz'
  Processor/CentralProcessor    'Mips-R4000PC'  (osloader later rewrites it 'Mips-R4000PC - Pr 4/0, Fp 5/0')
    Cache/PrimaryICache  key 0x1040001
    Cache/PrimaryDCache  key 0x1040001
  Adapter/MultiFunctionAdapter  'Jazz-Internal Bus'
    Controller/DisplayController   'Mips G364'   (cfg 32 bytes)
      Peripheral/MonitorPeripheral '800x600'     (cfg 26)
    Controller/NetworkController   'SONIC'       (cfg 70)
    Controller/DiskController      'I82077'      (cfg 56)   Peripheral/FloppyDiskPeripheral (cfg 44)
    Controller/KeyboardController  'I8742'       (cfg 40)   Peripheral/KeyboardPeripheral 'PCAT_ENHANCED'
    Controller/PointerController   'I8742'       (cfg 40)   Peripheral/PointerPeripheral 'PS2 MOUSE'
    Controller/SerialController    'COM1', 'COM2' (cfg 64 each)
    Controller/ParallelController  'LPT1'        (cfg 40)
    Controller/AudioController     'MAGNUM'      (cfg 72)
  Adapter/EisaAdapter           'EISA'           (cfg 32)
  Adapter/ScsiAdapter           'ESP216'         (cfg 78)
    Controller/CdromController  key 2, id 'QEMU    QEMU CD-ROM     2.5+'
      Peripheral/FloppyDiskPeripheral   (the CD is `cdrom(2)fdisk(0)`; flags 0x707a6)
    Controller/DiskController   key 0, id 'QEMU    QEMU HARDDISK   2.5+'
      Peripheral/DiskPeripheral         (`disk(0)rdisk(0)`; flags 0x707e0)
```

* The system identifier `Microsoft-Jazz` is what picks the HAL: `TXTSETUP.SIF`
  `[Map.Computer] msjazz_up = *Jazz`, `[Hal] msjazz_up = halfxs.dll`. The kernel
  loader's module list holds `halfxs.dll` (PE timestamp `0x31ee6d42` matches
  `HALFXS.DLL` on the CD; entry RVA `0x8734`). Setup's screen: "Computer: MIPS
  R4000/R4400-based". O. The display driver is chosen the same way: `g364 = *G364`
  against `Mips G364` (`jazzg364.sys`), "Display: Frame Buffer 364". O.
* The cache component Key decodes as the static note says (bits 0-15 log2 of the size
  in 4 KiB units, 16-23 log2 of the line size, 24-31 lines per block): `0x1040001` is
  8 KiB, 16-byte lines, one line per block, and the kernel loader block carries
  `0x2000`/`0x10` for both first-level caches (`+0x60..+0x6c`). O. A missing
  Primary I/D cache component fails the boot (static note, U here: not tried).
* Configuration data (`GetConfigurationData`) is a `CM_PARTIAL_RESOURCE_LIST` (version 1
  revision 2) for the controllers: `decode_cfg.py` output, O:

| Component | Resources |
|---|---|
| SONIC network | port 0x80001000 len 0x1000; interrupt level 4 vector 0x15; device specific 14 bytes `01000200 2324 525400123456 00bc` (contains the Ethernet address) |
| I82077 floppy controller | port 0x80003000 len 0x1000; interrupt 4/0x12; DMA channel 1 |
| I8742 keyboard / pointer | port 0x80005000 len 0x1000; interrupt 4/0x17 and 4/0x18 |
| COM1, COM2 | port 0x80006000 and 0x80007000, len 0x1000; interrupts 4/0x19, 4/0x1a; device specific 8 bytes `01000200 80994000` |
| LPT1 | port 0x80008000; interrupt 4/0x11 |
| MAGNUM audio | port 0x8000c000; interrupt 4/0x13; DMA channels 2 and 3 |
| ESP216 SCSI | memory 0x80002000 len 0x1000; interrupt 4/0x16; DMA channel 0; device specific 6 bytes `010002000728` |
| EISA | list with zero descriptors |
| G364 display (32 bytes, not a resource list) | `01000000 04001400 00000060 00002000 00800060 00100000 00000040 00002000` |
| 800x600 monitor (26 bytes) | `01000000 20033237 6e0ab801 260c5802 12000100 0300 5701 1201` |

  All the I/O addresses are the Jazz local-bus physical addresses `0x80001000` ..
  `0x8000c000`. Whether the HAL reads the data or uses fixed addresses was not traced
  (nothing is read after the kernel starts), so which of these values are required
  needed by the HAL is U; the static note says HALFXS programs the hardware directly. I.

### 4.5 Memory descriptors (128 MB guest)

`GetMemoryDescriptor` is a linked pool in firmware memory: each call returns the next
12-byte descriptor (`Type`, `BasePage`, `PageCount`; 4 KB pages) at stride 0x14 starting
at `0x8003f788`; `NULL` after the last. The loader starts three walks (the first two stop
early, the third runs to `NULL` and also returns the leftover free hole). First walk, O
(`07`/`09`):

| Order | Type | Base (phys) | Size |
|---|---|---|---|
| 1 | FirmwarePermanent | 0x0 | 8 KB (SPB at 0x1000, vector, exception block) |
| 2 | FirmwareTemporary | 0x2000 | 376 KB (the PROM's RAM copy, heap, `0x8003f...` pool) |
| 3 | FreeMemory | 0x60000 | 5760 KB (to 0x600000) |
| 4 | FirmwareTemporary | 0x7f0000 | 60 KB |
| 5 | FirmwareTemporary | 0x7ff000 | 4 KB |
| 6 | FreeMemory | 0x800000 | 122880 KB (to 128 MB) |
| 7 | LoadedProgram | 0x600000 | 284 KB (the osloader, `0x47` pages) |
| 8 (last pass only) | FreeMemory | 0x647000 | 1700 KB (the rest of the 8 MB hole) |

* The firmware lists the loaded program last and only splits the free hole around it
  once the program exists; the loader accepted the unsorted order. O.
* Types used: ARC 0 ExceptionBlock/1 SystemBlock were not returned (page 0-1 are one
  `FirmwarePermanent`), 2 Free, 4 LoadedProgram, 5 FirmwareTemporary, 6
  FirmwarePermanent. Bad(3), FreeContiguous(7), SpecialMemory(8) not seen. O.
* The loader converts these into its own list (kernel loader block, installed boot):
  FirmwarePermanent 0x0/2, FirmwareTemporary 0x2/0x5e, NlsData 0x60/0x24, HalCode
  0x84/0xc, BootDrivers, StartupKernelStack 0xcd/3, PanicStack 0xd0/3, PdrPage 0xd3/3,
  Free 0xd6/0x512, OsloaderHeap 0x5e8/0x10, OsloaderStack 0x5f8/8, LoadedProgram
  0x600/0x47, SystemCode (kernel) 0x647/0x123, HalCode 0x76a/0xa, RegistryData
  0x774/0x72, StartupDpcStack 0x7eb/3, PcrPage 0x7ee/2, FirmwareTemporary 0x7f0/0xf and
  0x7ff/1, Free 0x800/0x7800 (pages, `excerpt-kernel-handoff.txt`). The kernel, HAL,
  hive, drivers and startup pages are all placed below 8 MB, in the firmware-free hole
  around the loader, as the static note's "first 512 MiB, RAM at page 0" implies. O.
* Memory test: the PROM prints "Memory test ... KB." at power-on. O.

### 4.6 What the loader hands the kernel

osloader calls the kernel entry directly after `FlushAllCaches` (nothing between that
call and the entry is a firmware call). Installed boot: kernel image `ntoskrnl.exe`
(PE entry RVA `0x90764`) loaded at `0x80647000`, entered at `0x806d7764` with
`a0 = 0x805e8000` (loader block), `a1 = 0x80001ff0` (purpose U), `a2 = a3 = 0`. Setup boot:
`ntkrnlmp.exe` (RVA `0x906ec`; setup always loads the MP kernel from the CD) at
`0x80060000`. O. The kernel entry is found by the tracer (`find_kernel`), not assumed.

Loader block words seen (offsets and the field names are I: the structure is not in this
trace, the names follow the public loader-block layout and the static note section 4.5;
the values are O):

| Offset | Value (installed boot) | Value (setup boot) | Reading |
|---|---|---|---|
| 0x18 / 0x1c / 0x20 / 0x24 | 0x800d0000 / 0x800d5000 / 0x800d5a60 / 0x800d5c50 | 0x8076f000 / 0x8021e000 / 0x8021ea60 / 0x8021ec50 | kernel stack, PRCB, idle process, idle thread |
| 0x28 / 0x2c | 0x72000 / 0x80774000 | 0x3000 / 0x8066f000 | registry hive length and base (matches RegistryData pages) |
| 0x30 | 0x805e8a00 | 0x805e8208 | configuration tree root; component at +12 |
| 0x34 / 0x38 | `scsi(0)disk(0)rdisk(0)partition(2)` / `...partition(1)` | `scsi(0)cdrom(2)fdisk(0)` / NULL | ARC boot device, ARC HAL device |
| 0x3c / 0x40 / 0x44 | `\WINNT\` / `\os\winnt40\` / `''` | `\mips\` / NULL / `/nodebug` | NT boot path, HAL path, load options |
| 0x54 | 0 | 0x805e8188 | setup loader block (present only in setup) |
| 0x5c | 0x807ee000 | 0x8076c000 | interrupt stack |
| 0x60..0x6c | 0x2000, 0x10, 0x2000, 0x10 | same | first-level cache sizes and fill sizes |
| 0x70 | 0x8073bd88 | 0x80157a98 | GP value |
| 0x74 | 0x800d3000 | 0x8021a000 | panic stack |
| 0x78, 0x7c | 0x7ee, 0xd3 | 0x21a, 0x21c | PCR and PDR page numbers |

The configuration tree the kernel receives is the firmware tree with loader node headers
(Parent, Child, Sibling) in front of each component and a pointer to the data after it;
`Processor` identifier extended with PRId/FIR text. O.

## 5. Phases

| Phase | Firmware calls | Notes |
|---|---|---|
| Power-on to ARC menu | firmware only | "Memory test", optional "NVRAM is out of date" warning, `Actions: Run a program / Run setup` plus one "Start ..." per boot selection; countdown |
| arcinst (`01`) | 13 distinct entries called by the program (plus the firmware's Execute/Load/Invoke); 343 Write, 113 Read, 100 Seek | creates partition, formats FAT through raw writes on `partition(0)`/`(1)`, sets `SystemPartition`, one `GetTime` |
| setupldr (`08`) | 14 distinct entries (plus Execute/Load/Invoke), about 5.7k calls before the kernel | loads setup kernel, HAL, setupdd.sys, boot drivers from the CD |
| osloader (`09`/`07`) | 13 distinct entries (plus Execute/Load/Invoke), about 1.2k calls | "OS Loader V4.00", spacebar prompt, tree walk, memory walk, file reads, hand-off |
| kernel and HAL | none | boot to logon, logon to desktop (`09`), desktop shutdown "It is now safe to turn off your computer" with a Restart button (`05b`): no firmware call; "Restart" = hardware reset |
| setup restart | none | "Press ENTER to restart" in text-mode setup: hardware reset at `0xbfc00000` (`04b`) |

## 6. What this settles and what it does not

Settled by observation:

1. The firmware contract is the 14 loader-side entries of section 3 plus the start-up
   convention of 4.2, the SPB/vector of 4.1, a configuration tree with the shape of 4.4
   and the memory list of 4.5. Everything else in the ARC vector can be a stub that
   returns `EINVAL`/NULL (the stock PROM leaves slots 8 and 19 NULL; a stub is I).
2. After `FlushAllCaches` and the kernel entry no ARC call is needed: not for boot, not
   for display, shutdown or restart, in this configuration (R4000 magnum, HALFXS).
3. The loaders read all files themselves; the firmware only needs raw byte-granular block
   access to partitions and the whole disk, and the ability to run a little-endian ECOFF
   at its link address.
4. The console must understand 8-bit CSI for the loader screens.

Not settled, with what would settle it:

* The reset mechanism NT's HAL uses (I only). A `-trace` on the i8042/Jazz devices, or the
  HALFXS disassembly at its `HalReturnToFirmware`, would name the register.
* Whether an SGI HAL has to keep NVRAM-format compatibility with the firmware: here the
  HAL writes the boot variables to NVRAM itself, so firmware and HAL must agree on the
  store. I (from the trace result plus the static note).
* `GetTime`, `GetFileInformation`, `GetParent`, `GetComponent`, `SetEnvironmentVariable` are
  only exercised by arcinst. Whether NT services ever need them (for example the
  boot-time disk scan) was not seen: not called in the loader or setup runs here. U.
* Behaviour on error paths (missing file, unknown variable, wrong disk) was not tried.
* Only one machine, one HAL (HALFXS), the free 1381 build, UP kernel for the installed
  system, no service pack, no network, 128 MB, R4000 (QEMU model, Config0 `0x00020243`).
  PRId handling is not exercised beyond the loader's string.
* QEMU is not the hardware: the PROM's own use of the RTC, G364 register at `0x102000`
  (an `invalid read` that QEMU prints once) and the warm-reset hang are QEMU-side facts
  and are not claims about the Magnum.
* The optional driver-load check (a clang-built MIPS PE driver started as a service)
  was not run: it needs the compiler image built from the kits and a way to get the file
  into the guest, more than a short detour. The installed disk is ready for it.

## 7. Method (how the trace was taken)

* `gdb-multiarch` from the build image attaches to QEMU's gdbstub. For this mips64el
  target gdb needs `set endian little`, `set architecture mips:isa64`, `set mips abi n64`
  (the default 32-bit register view returns garbage).
* [`arctrace.py`](magnum-trace/arctrace.py) reads the SPB, puts a logging breakpoint on
  every non-NULL vector entry (rescanning the table at each `Execute`/`Load`/`Invoke`,
  which is how `GetMemoryDescriptor` was caught), logs arguments decoded per ARC
  (strings, components, descriptors, environments, display status) and, through a
  breakpoint on the return address, the result. Calls from the firmware's own code
  (`0x80010000-0x80040000`) are counted, not logged, except program-start entries. The
  non-start breakpoints are enabled only while a program is running, because the menu
  polls the keyboard constantly and a breakpoint on each poll slows the guest too much.
  Breakpoints are on KSEG0 virtual addresses; the first attempt to read registers
  through `selected_frame()` printed an unwinder warning on every stop and was replaced
  by `$reg` evaluation.
* Kernel entry: the tracer scans KSEG0 for the largest PE image with ImageBase `0x10000`
  when `FlushAllCaches` is called and breaks on its entry to dump the loader block
  (`DumpBP`). The reset vector `0xbfc00000` has a register-logging breakpoint.
* [`summarize.py`](magnum-trace/summarize.py), [`decode_cfg.py`](magnum-trace/decode_cfg.py)
  and [`excerpt.py`](magnum-trace/excerpt.py) produce the tables and the excerpts here.
* Bug found in the tracer during the spike: `GetConfigurationData` data lengths were first
  taken from the identifier length; fixed (`cfglen` at component offset 24) and the data
  re-taken in run `09`. Earlier logs (`06`, `07`, `08`) carry the truncated data.

Not read: the restricted software store, leaked NT source, the Windows Research
Kernel, IRIX source. External pages consulted: the computernewb, gunkies and tmm.cx
install guides (command lines and ARC steps only); the BetaWiki page returned 403.

## 8. Artifacts

* Note and scripts: `docs/research/windows-nt-mips/magnum-trace/` (`arctrace.py`,
  `run-magnum.sh`, `ntctl.py`, `waitmenu.py`, `gdbrun.sh`, `summarize.py`, `decode_cfg.py`,
  `excerpt.py`, `excerpt-*.txt`).
* Scratch (**do not release**; holds the installed disk):
  `<trace scratch>/`, see its `README.txt`:
  `nt4-installed-desktop.qcow2` + `.nvram` (NT 4.0 installed, FAT, desktop, shut down
  cleanly), `nt4-stage2-after-textmode.*`, `NTPROM.RAW`, the QEMU binary
  `qemu-system-mips64el-sgi-origami-31bd5b20a13`, `logs/` (full traces:
  `01-arcinst`, `08-setupldr`, `09-installed-boot-final`, `07-installed-boot`,
  `10b` osloader entry registers, `05b` shutdown, `04b` setup restart), `shots/`.
* Build image used for QEMU and gdb:
  `sha256:b97771a4d3cdd54731bde0bb93e833efae38ee586640952cb218045713ae7a20`
  (may be pruned; `tools/launcher build qemu --image-only` rebuilds it).
