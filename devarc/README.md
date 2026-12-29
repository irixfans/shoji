# devarc

The bring-up and diagnostics firmware: one ARC firmware for every machine whose PROM is not rebuilt, built on the shared ARC
library ([`crates/arcfw`](../crates/arcfw/README.md)). It presents the interface NT 4.0 MIPS's `osloader`, `setupldr` and `arcinst`
call, with a front-end per machine that does the hardware set-up itself. The call list and the differences from SGI's ARCS are in
[arcs-vs-nt-arc](../docs/research/arcs-vs-nt-arc.md).

Its role (owner decisions 2026-11-26 and 2026-11-27, [D-0031](../docs/decisions/D-0031-two-firmwares-alpha-style.md)): the product firmware
is the rebuilt SGI PROM built little-endian, with the ARC services linked in as that library. devarc is not product firmware and is never
shipped as a route. It runs NT on a machine whose PROM is not rebuilt, at the reset vector, behind the chain loader's shim or behind the
Indy's stub, for bring-up on new machines and for diagnosis: a run with no rebuilt PROM underneath tells a PROM fault from a HAL or driver fault.
Until a machine's rebuild is complete the chain-loaded build is also its working route. The release ships it as a route where it installs NT, which on the Indy (`ip22rom`) is the one route with nothing of SGI's in it. devarc was two things, a small loader that booted from a
RAM disk and the stage that read its disk itself (`ntarc`); they are one now, with the library's ARC core in place of the loader's own
([authentic-firmware section 4](../docs/designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool)).

The logic is the crate [`crates/arcfw`](../crates/arcfw) and runs on the host under `cargo test`:
the 19 calls the loaders make over a byte-granular disk layer, MBR partitions, FAT12/16/32 and
ISO 9660 readers, a configuration tree with ARC 1.2 class and type numbers, the memory list with
ARC 1.2 types, the environment and its stores, and the ECOFF loader. This directory is one front-end
per machine: reset or hand-off, the console, the disks found by probing and the tree built from what
was found.

The RAM-disk mode (feature `ramdisk`, boards `o2`, `ip27` and `ip22`) is the old loader's way of booting: the disk is an MBR image the emulator
puts in RAM (`mkdisk.sh` makes it, `run-qemu.py` loads it), read by the library's `RamDisk`, and the stage drives no controller. The tree
still names the disk as the bench disk NT's own miniport reads (`scsi(0)disk(1)rdisk(0)`, the Indy's at id 2), so NT's ARC names match
the controller-reading build. The image lands at physical 0xdfc000 on the O2 and 0x4000000 on the Origin and the Indy (the stub stages it
there when `chainload/ip22` is built with `ramdisk`), and the memory list keeps it out of NT's free memory. Use it to start a HAL before a controller driver exists, or to tell a stage driver fault from the rest.

| Feature | Machine | How it starts (reset-vector rows are the bring-up tool's) |
|---|---|---|
| `ip27` | Origin 200 (`origin2000`: the one-node Origin 2000) on QEMU | the flash image runs little-endian from the reset vector: its configuration record at 0x60 has mode word bit 15 clear (`flash-conf.py`), which QEMU loads into the processors at every cold reset, a guest restart included. An emulator that puts its own word over a `-bios` image's needs `x-cpu-byte-order little` instead, which `devarc/run-qemu.py` always sets; the reset code copies `.text` to RAM first (`link-ip27-ram.ld`, checked by `check-ramtext.py`), since QEMU runs a little-endian CPU's flash fetches one instruction a block and `-icount` time follows instructions |
| `ip35` | Origin 300 (`origin300`) on QEMU | as `ip27`; the first thing it does is write the Bedrock's memory configuration, without which no RAM answers |
| `ip35` with `pic` (build `ip35chain`, `FEATURES=,pic`) | Origin 350 (`origin350`) on QEMU, behind SGI's stock PROM | as `ip35` with `chain`; the PIC's two heads are brought to little-endian mode, the IOC4 on head 0 is the console and the IO9's ISP12160 the disk. It stops at "nothing to boot" until the HAL and a disk are in |
| `ip30` | Octane and Octane2 (`octane`, `octane2` with `x-heart-bank-wrap`) on QEMU | as `ip27`; the first thing it does is write HEART's bank descriptors with the wrapped base, without which no RAM answers at physical 0 |
| `ip30` with `chain` (build `ip30chain`) | Octane and Octane2 on QEMU, behind the little-endian PROM rebuild (`ip30/prom`, feature `nt-handover`) | the PROM's reset path wraps HEART's banks, brings up the Bridge and the IOC3 console, writes the saved-data record from the bank descriptors and enters this layer at `0xa0411000`, linked in RAM (`link-ip27-chain.ld`) like the Origins'. The layer takes BEV off, installs RAM exception vectors, reads RAM from the record and skips the Bridge and console set-up the PROM did |
| `o2` | O2 (IP32) on QEMU, a bring-up and diagnostics tool: only `o2-blank-iso-setup` boots it, for arcinst's disk writes (every other O2 check starts from the PROM, `o2prom`) | the flash image runs little-endian from the reset vector (the CPU is `big-endian=off`, as `devarc/run-qemu.py` sets it), so there is no byte-order switch |
| `o2prom` | O2 (IP32) on QEMU, as a segment of the little-endian rebuild of SGI's PROM (`ip32/prom`, build option `arcfw`): the library inside the PROM, the O2's final route. Not a bring-up tool: it is built here for the startup, linker script and target it shares, and moves out when the PROM's build makes it itself | the PROM's Start System copies the segment to RAM and calls it; the PROM has done the hardware set-up |
| `ip35` with `chain` and `irix` (every `ip35chain` build, the Fuel's and the PIC machines' too) | the IP35 family on QEMU, behind SGI's stock PROM | the way back to IRIX is part of the layer: a firmware menu where the stage would otherwise stop (nothing to boot, AutoLoad off, a loader that returned) and `OSMODE=irix` at an ARC `Restart` or `Reboot`. See the Origin 300 entry below |
| `ip27` with `chain` (build `ip27chain`) | Origin 200 on QEMU, behind SGI's stock PROM | the chain loader's shim stages this image in RAM and the node flash's dual-order boot block jumps to it after the little-endian restart; it takes the saved record, installs its exception vectors in RAM and restores the Hub's memory configuration. [chain-load](../docs/designs/chain-load.md) |
| `ip22` with `chain` (build `ip22chain`) | Indy (IP24) and Indigo2 (IP22), behind the little-endian PROM rebuild (`ip22/prom`, feature `nt-handover`) | the PROM's reset path places the RAM banks at physical 0, writes the saved-data record from the banks and enters this layer at `0xa0411000`, linked in RAM (`link-ip27-chain.ld`). The layer takes its RAM size from the record, keeps the staged image out of NT's free memory and reads the pages the PROM prepared (host id, no environment seed, no Express files). It needs the memory controller already configured: see [the PROM's README](../ip22/prom/README.md#the-little-endian-build) |
| `ip22rom` (a flash image, not a `ip22` feature) | Indy (IP24) on iris, as the machine's whole PROM | [`ip22/prom`'s little-endian reset path](../ip22/prom/README.md#the-little-endian-build), written by us, brings up the memory controller and Newport, then enters the `ip22chain` layer. The flash holds no SGI code or data: the video timing table is our own (`ip22/prom/tools/mkflash.py`). An R4000 or R4400 that starts big-endian is switched by the flash itself: it rewrites the CPU-config EEPROM's byte-order bits and restarts with `WR_ST` |
| `ip22` | Indy (IP24) on iris | the stub route, behind SGI's stock PROM: no check starts it. SGI's PROM flips a little-endian start back, so the route needed a PROM with a hook written into it; see [the iris dependencies](../docs/status/iris-dependencies.md#findings). The stub and this build stay for the Express board's staging until the little-endian PROM stages those files |

## What each front-end does

- **Origin 200 and 2000.** Maps the Bridge, hands it to the HAL in the state the HAL expects, probes
  the eight PCI slots under a bus-error guard, sizes RAM by guarded reads (on an Origin 2000 of several nodes each node's too, node k from k times 4 GiB, offered to NT as a free block each; the stage first numbers the Hubs through the module's routers and writes the routing tables between them, `crates/hub` `net`), starts each ISP1040
  it finds (polled initiator in `src/isp.rs`) and probes targets 0 to 7 with INQUIRY and READ CAPACITY.
  The tree has a SCSI adapter per card with a disk or CD-ROM controller and peripheral per target
  (`scsi(0)disk(1)rdisk(0)`, `scsi(0)cdrom(4)fdisk(0)`), the IOC3's serial port, the `PCI` bus node NT's
  scsiport looks for, a processor node (with caches and FPU) for each CPU the Hub says it has, and the system node's platform block for the HAL.
  On the Origin 2000 it also looks at the Crossbow's ports past the BaseIO's and the Hub's for a second Bridge (the PCI carrier in XIO slot 2,
  widget 12 on QEMU): it maps that Bridge's small window, hands it to the HAL as it does the first, probes its slots and, for a PsiTech
  RAD4 or RAD4-KM in them, brings the card up as it does on the Origin 200 (BAR2 behind Hub big window 1 aimed at that Bridge). The carrier is a
  second `PCI` node (key 1) with the display controller under it, which is how `videoprt` comes to ask `rad4.sys` about PCI bus 1, and the platform block names its widget and slot mask. The environment is the PROM's
  own store, the Timekeeper NVRAM behind its checksum, read and written in place. `GetTime` reads the M48T35 at the model's
  byte lanes (address XOR 3) with the year counted from 1970; no boot calls it, so only the crate's test covers it.
- **Origin 300.** Writes the Bedrock memory configuration (bank 0, 256 MiB) before it touches RAM, with the other processor waiting
  for it, maps both XBridge heads with one even-odd TLB pair, hands each to the HAL in its default system mode, brings up the
  IO-8's IOC3 on head F for the console, describes a processor node (with caches and FPU) for each of the node's four
  processor positions the Bedrock says is fitted (two at most), probes head E's slots and starts each ISP1040 option card it finds there as the
  Origin 200's stage does. The code sits in `.text`, not at the reset vector: QEMU patches the PROM's configuration block, bytes
  `0x60` to `0xaf` of the image, whatever the image holds. The environment is RAM only: the IP35 PROM keeps its own in boot flash. `GetTime` reads the IO-8's M48T35 the same way with the year from 1968.
  An IOC3 card there (a Cad Duo) gets BAR0, memory and bus-master decode and a device window of its own, so `ioc3kbd.sys` can reach its PS/2 ports.
  Head E's interrupts reach the Bedrock only on a QEMU with commit `2b494d60f2a` (on `sgi-origami`); without it `ql10wnt` cannot finish a command.
  **Count clock**: the stage measures the CPU's Count rate once, against the Bedrock's 1.25 MHz real-time counter (the HAL's method, in `bedrock::rate`), and times its delays, the disk timeouts and the VPro stalls with it. A counter that does not run stops the stage with a message. **Restart blocks**: the stock PROM keeps no ARCS restart blocks, only its own launch blocks (node physical `0x2400 + 0x100 * slice`); the stage never reads them, because the shim's node reset sends every processor back to the stage's reset vector, where each parks on the stage's own restart block. The HAL assigns slot resources on both XBridge heads, keeping the IOC3 at device 4 of head F out of it, and writes each card's Interrupt Line byte as its Bridge pin plus one.
  **RAM**: behind the stock PROM the size comes from the PROM's memory configuration in the saved record; at the reset vector the stage enables all eight banks at 1 GiB, sizes each by where a data pattern wraps (the PROM sizes from directory memory instead) and writes the configuration for what it found. Either way (the banks contiguous from physical 0, then up to three past a gap), each checked by a read of its last word (through KSEG1 up to 512 MiB, through the node-memory window `0x9600...` past it). A size whose top does not answer is not offered, and at most 4080 MiB are in all, wherever the banks sit: with 4092 MiB or more NT's nonpaged pool has no room to expand and kernel start stops 0x0A (`arcfw::memdesc::NT_RAM_BYTES`). Free memory is parted by a kept page at the 512 MiB KSEG0 boundary, because NT's loader joins adjoining free blocks and the kernel's PFN database needs one ending below it.
  **Way back to IRIX** (`irix`, `src/ip35_irix.rs`; every chain-loaded IP35 board, since they share the 6.210 flash layout; only the Origin 300 has run it, and the PIC boards' heads go back to big-endian mode on the inferred sense of Control bit 9). `setenv osmode irix` through ARC's `SetEnvironmentVariable` or the firmware menu's "Restart in IRIX" (the menu appears where the stage would stop, and reads the IOC3's port A) applies at the next `Restart` or `Reboot`: the boot processor parks each other fitted processor by clearing its Bedrock CPU enable (software expectation; QEMU leaves that line unconnected, so it shows nothing), runs `nodeflash::install::switch_to_irix` through the byte-reversing boot window in an arena in the switch region (physical `0x450000`, firmware-permanent), sets the enables again, clears the SPB and resets the node as the shim does. Every refusal comes before the erase and is printed; `OSMODE` goes back to `nt`. NT's HAL reaches the rewrite alone: the stage keeps its environment in a page in the permanent pages (the platform block's last three words give the page, its size and `ip35_irix_entry`), and the HAL stops the other processors itself and calls the entry, which runs on its own stack in the switch region. `check-switch.py` proves at build time that everything the entry reaches is in the staged image or the permanent pages (the panic handler halts silently while it runs).
- **Origin 350.** The same hand-off as the Origin 300's, with a PIC at widget 15 in place of the XBridges (`src/ip53.rs`, over the `pic` and `ioc4` crates): both heads go through `Head::bring_up`, so Control bit 9 is clear and every access after it is little-endian (rule R of the IP35 design, an approximation). The IOC4 is configuration device 1 of head 0; its BAR0 goes behind a device window and UART 0 is the console, at 9600 baud from the bus speed the head reports. Configuration devices 1 to 4 of both heads are read under the bus-error guard, and an ISP12160 found on head 0 is started with the same polled driver as the Fuel's. The Bedrock's widget is read from its widget control register (a value below 8 or a bridge's own stops the stage), the processor count is read as on the Origin 300 and capped at two, the calendar clock is not read, and the platform block is version 5 with board kind 6. A head that is not a little-endian PIC stops the stage with its identity printed. A Tezro's TI PCI2050 (104c:ac28, class 0604) at head 0 device 2 is numbered (bus 16 behind it), given fixed I/O and memory windows and bus mastering, and the devices behind it are read through the head's type-1 window and published in a version 7 platform block, so the HAL can reach the audio chip there. The prefetchable window is off, and which secondary device the chip sits at is inferred.
- **Octane and Octane2.** Adds `0x1f0` to the base of each valid HEART bank descriptor (32-bit words at `0x0ff00020`, byte-reversed for a little-endian CPU)
  before it touches RAM, so the bank lies at physical 0 (QEMU's emulator-only `x-heart-bank-wrap`), clears the Bridge's byte swapping as the Origin stages
  do, points its direct map at HEART with the offset that reaches the wrapped bank, brings up the IOC3's UART, probes the Bridge's four slots (two ISP1040s,
  the IOC3, the audio chip) and starts each ISP1040 as the Origin stage does. Every device is reached through KSEG1. RAM is the banks' size up to
  `0x0ff00000`, where HEART's registers begin. The calendar clock is not read and the environment is RAM only.
- **Indy.** Probes the WD33C93A's targets with the `wd33c93` crate's controller (the code the NT miniport uses)
  and reads through the HPC3's DMA channel. The environment is an NT block in a firmware-permanent
  page, seeded from `ntenv` on the volume-header disk; a `WR_ST` keeps it, a power cycle returns to
  the seed. The Indy HAL reads and writes the same page (`HalGetEnvironmentVariable`,
  `HalSetEnvironmentVariable`, over `arcfw::env` built without the `fw` feature), so a variable NT sets
  is there after NT's restart.

- **O2.** Sets Config.K0 to 3 and initialises the TLB and the caches as the PROM's first stage does (`arcfw::o2cpu`), sizes the CRIME memory banks with the PROM's four-offset probe, packs them as it does (128 MiB parts first, then 32 MiB parts, empty banks as copies of bank 0) and takes the MACE ISA bus out of reset. Finds the two AIC-7880s at PCI
  devices 1 and 2 through the MACE bridge, assigns them as the PROM's slot scan and chip set-up leave them (memory base 0x80001000 and 0x80002000, the I/O base register unassigned, command 0x46, cache line 0x20, latency 0x10; `arcfw::o2scsi`), and drives them through the memory base from `src/aic.rs`, a polled
  initiator written from OpenBSD's `ahc` driver: chip reset, scratch RAM, the on-chip SCB list, the host queues and the sequencer program
  (`src/aic7880_seq.rs`, OpenBSD's firmware with its patch table applied for this part by `aic7880-seq.py`, BSD licence). It probes targets 0 to 6 of the
  first controller and 0 to 15 (not 7, its own) of the second with INQUIRY and READ CAPACITY; an empty target ends in the 32 ms selection
  time-out and a reset and restart of the part. The tree has an `AIC78XX` SCSI adapter per controller (the name
  `osloader` takes the miniport's file from), the `PCI` node NT's scsiport looks for, MACE UART A, and the display under an
  `IP32-Internal Bus` adapter. The GBE comes up as the PROM brings it up for 1024 by 768 at 60 Hz (`src/gbe.rs`, its pixel clock the PROM's 65 MHz).
  The environment is the PROM's own `env` segment at 0x4000 of the boot flash (checksummed header and body, big-endian words), created
  with the PROM's defaults when the flash has none and kept sector by sector. The AT29C040A cannot be read while it programs, so the
  load and the wait run from a RAM routine copied at start, with a RAM exception vector that skips a store the model refuses (it once
  ended a load whose bytes arrived more than 150 us apart, which a busy host causes, and no longer does) and a verify-and-retry in the caller. At
  the loaders' `FlushAllCaches` the data cache is written back and the instruction cache invalidated by index (the PROM's sequence), and the controllers are put back in reset, as they come up at power on, which NT's driver waits for.

- **O2 inside the PROM (`o2prom`).** The layer of [authentic-firmware](../docs/designs/authentic-firmware.md) step 3. It does none of the above
  hardware set-up. It takes the console (the PROM's ARCS `Write` and `Read`, so `console=g` shows the loader on the graphical terminal),
  the disks (the controllers and targets of the PROM's tree, opened by its `dksc` unit code and read through its SCSI layer, which needs no SGI
  volume header), the environment (the PROM's string table and its flash writer) and the display (the PROM's GBE state; the PROM's own bring-up runs first
  when the console is serial) from a table of C functions the PROM passes in (`crates/arcfw/src/promsvc.rs`). It keeps what NT's contract needs and
  the PROM does not leave: the parameter block, vector, tree, memory list and environment in NT's order, the AIC-7880s put back in
  reset after the last read with the PROM's base registers and command restored for the HAL's slot assignment, and the PROM's own pages (the firmware nodes of its
  `GetMemoryDescriptor` list, which the table hands over, 0xd50000 to 0x1400000 on the stock layout) and the layer's data and shadow (to 0x1700000)
  reported firmware-permanent. If `OSLOADER` is not an ARC device path it looks for the NT layout on the disks as the stand-alone stage does
  and keeps the variables in the PROM's environment under names of NT's own (`nt_OSLoader`); with nothing to start it returns and the PROM tries its own candidates. It is built with
  `sh devarc/build.sh o2prom OUT` (`flash-o2prom.bin`, the body of the segment `tools/pack/pack.py --append` adds) and the firmware with
  `ip32/toolchain/build.sh firmware mipsel-r5000-none OUT arcfw`.

When no disk holds an NT system either and a CD holds `\mips\setupldr`, the stage sets `OSLOADER` to it and `AutoLoad` to yes, so the machine
starts NT Setup as the firmware's "run a program" would (the loader and `AutoLoad` stay in RAM; the system partition, the first disk's
partition 1, goes to the store because Setup reads it). NT's boot paths never go into the PROM variables IRIX boots from. The Origin stages
keep them in a RAM page the HAL reads and derive them again at the next restart; the O2 stores them in its flash as `nt_OSLoader` and so on,
and reads back what Setup set, taking the first element of a `new;old` list.
`partition(n)` numbers the primary partitions and then the logical drives of the extended partition, as NT does. On the Origin 200 and 2000 the
tree carries the IOC3's PS/2 keyboard and mouse as `SGI-IOC3-KEYB` and `SGI-IOC3M` (mapped to `ioc3kbd` by the `[[driver]]` table of each `ip27/setup*`), one display
controller named for its board (`SGI-RAD4`, `SGI-KONA` or `SGI-MGRAS`, mapped to our driver the same way) and, for a PCI display card that is not a RAD4, a display
controller named `S3`, the identifier TXTSETUP.SIF maps to stock `vga.sys`. The Origin 300's USB keyboard and pointer nodes are named `SGI-USB-KEYB` and `SGI-USBM`, which the `[[driver]]` table of `ip35/setup` maps to `usbohci`; with an IOC3 card in head E the tree lists the card's `SGI-IOC3-KEYB` and `SGI-IOC3M` instead. Its tree has no serial controller node, for the O2's reason below (observed: STOP 0x2E in `serial.sys` at the node's port).

The O2 and the Indy do the same when no disk holds an NT system and a CD holds `\mips\setupldr`. The O2's tree lists MACE's two UARTs as `MACE-16550` nodes with their
port ranges, which the HAL reports and marks as the debugger's port, so stock `serial.sys`, which Setup installs, leaves them alone (its first access to an unclaimed node
ended in a data bus error, STOP 0x2E, because it reads a node's port as consecutive byte registers and a MACE UART's are 256 bytes apart). The Indy's tree lists the SCC's two
channels the same way (`scc`; the Indigo2's interrupt layout is unknown, so only the Indy lists them). Each tree has one display controller, named for its driver (`SGI-CRIME`,
`SGI-NEWPORT`), which `setupldr` maps through the `[Map.Display]` lines `mktxtsetup` adds to the CD's `TXTSETUP.SIF`: no stand-in node named `G364` goes ahead of it any more.
The O2's tree also has the MACE PS/2 keyboard and mouse and a `MACE-EC` network node, with the six-byte station address in the PROM-carried layer's build. The Indy stage selects 2048-byte blocks on a CD-ROM with MODE SELECT,
because the PROM leaves the drive on SGI's 512-byte setting and the ISO reader and NT's loaders need 2048 (observed on iris: the first probe
read 512).

On a first boot, when `OSLOADER` is not an ARC device path (the PROM's `sash`), the stage looks for
`\os\winnt40\osloader.exe` on a FAT partition and `\WINNT\system32\ntoskrnl.exe` on another and keeps the
variables it derives for NT, in the store where it has room for them beside IRIX's.

## Build and run

```sh
sh devarc/build.sh ip27 OUT                    # FEATURES=,origin2000 for the Origin 2000; ,trace logs every call
sh devarc/build.sh ip35 OUT                    # the Origin 300
sh devarc/build.sh ip30 OUT                    # the Octane and Octane2
sh devarc/build.sh ip30chain OUT               # layer-ip30.bin, entered from the little-endian PROM
FEATURES=,newport sh devarc/build.sh ip22 OUT  # layer-ip22.bin and stub.elf
FEATURES=,newport sh devarc/build.sh ip22chain OUT  # layer-ip22.bin linked for the little-endian PROM's hand-over
FEATURES=,newport sh devarc/build.sh ip22rom OUT    # flash-ip22rom.bin, the Indy's whole PROM image for iris
sh devarc/build.sh o2 OUT                      # flash-o2.bin, bring-up and diagnostics only; needs QEMU's AIC-7880 embedded-CDB fix
```

`tools/bootcheck/boot` runs every desktop check with devarc: it reads the Jazz-made install's `big.img` through the emulated ISP1040,
ISP12160, WD33C93A or AIC-7880. `RAMDISK=1` runs the o2, ip27 and ip22 checks in the RAM-disk mode instead (`FEATURES=,ramdisk`;
`o2-ntdll` is the check of that mode). `sh devarc/mkdisk.sh OUT NTWKS40A.iso [INSTALLED.raw]` makes the RAM disk,
`devarc/run-qemu.py` and `devarc/run-iris.py` run the machines.

When `run-qemu.py` stops on a failed prelude step (`the console never showed ...`), it keeps the console log, `.regs` dump, flash and NVRAM stores and `host.txt` (host, load average, Slurm job and the node's jobs) in `serial.log.failed-TIMESTAMP/` beside the log; the check's next run does not overwrite it. Host test: `python3 -m unittest test_failed_run`.

The `ip22` build (the stub route) is a RAM image: `layer-ip22.bin` (linked at physical 0x20000) and `stub.elf` (the big-endian program SGI's PROM loads). No check starts it
any more. The stub reads `layer` and `ntenv` (or `ramdisk`) through the PROM, turns them into little-endian images (memory is doubleword-invariant, so each doubleword's
words trade places as well as their bytes) in a bank the PROM mapped above 0x10000000, writes MEMCFG so that bank sits at physical 0 and calls the PROM's flip routine, which
restarts the CPU little-endian. SGI's reset path then sees a little-endian CPU and flips it back: nothing of ours runs between the restart and that flip, so the route
needed the PROM's reset path rewritten (a 25-word hook in a reprogrammed chip). `run-iris.py` no longer builds that image: it refuses a run without the one-image flash.
[The hand-off note](../docs/designs/indy-firmware-handoff.md) records the route and says what a product ARC stage must provide.
An Express board (build with `gr2`) also needs the user's console microcode and timing files, which the HAL's text head reads before any driver
exists. The stub stages up to four optional volume-header files into seven firmware-permanent pages at physical `0x64000`: `gr2hq2` and `gr2ge7` (the
console pair, the PROM's or the kernel's, cut out as the gr2 repository's `console-microcode-ip22.md` describes) and `gr2t60` and `gr2t72` (the two 2,176-byte
VC1 timing files). A disk without them boots as before and the head stays dark. The little-endian PROM stages them from its own flash: `tools/pack/ip22dual.py --express DIR` puts the four files in a second slot after the layer's, and the PROM copies them to the same pages and writes the descriptor before it enters the layer, so an Express machine needs no volume-header file.

## Divergences from SGI's firmware and from real hardware

Rated as in the replan: established, observed, software expectation, inferred, approximation, unknown.

| Divergence | Rating |
|---|---|
| The ISP1040 is started without a microcode download. QEMU's model answers the mailbox and rings at the register level and runs no firmware; a real part needs its RISC firmware loaded first, which this stage cannot supply | approximation (emulator only) |
| No cache is initialised and `FlushAllCaches` does nothing on the Origin; the R10000 comes out of reset with undefined cache state | emulator only |
| Primary cache keys are the R10000 family's fixed 32 KiB two-way, 64-byte instruction and 32-byte data lines; QEMU's Config does not carry the size fields. No secondary cache node | software expectation (R10000 manual); not decoded |
| RAM size is found by guarded reads at 1 MiB steps up to 256 MiB, because the model's `MD_MEMORY_CONFIG` is stored only | approximation |
| The PROM route of the Origins and the IP35 family (feature `nt-handover` of the little-endian PROM rebuilds, [authentic-firmware section 1.3](../docs/designs/authentic-firmware.md#13-the-rebuilt-proms-own-hand-over-ip27-and-ip35)) does not use the guarded RAM sizing above: it decodes the memory configuration the PROM programmed, as the chain loader does, and leaves the other processors in the PROM's launch loop for the HAL to launch, instead of the stage's park-and-release. The layer, record and staging are the chain loader's. IP35's launch blocks are chips' reading of the stock PROM. Both PROMs read the layer from a slot the packer writes into their image (IP35: after the payload, which assumes the flash beyond it is free; IP27: the idle flash of the compressed image, named by a table beside the unpacker; [authentic-firmware section 1.3](../docs/designs/authentic-firmware.md#13-the-rebuilt-proms-own-hand-over-ip27-and-ip35)) | inferred (IP35 launch, IP35 free flash) |
| The Indy's secondary cache is the iris model's 1 MiB, not decoded from the CPU-config EEPROM word 17 | approximation |
| Every Indy and Indigo2 check, Setup included, starts from the little-endian PROM (`tools/bootcheck/boot`); the stub route behind SGI's patched PROM is retired, and the little-endian PROM stages the Express board's files from its flash | not a divergence: the route each check takes |
| The Indy stage on the stub route assumes two 128 MiB banks (256 MiB). The PROM route (`ip22chain`) does not: the memory list takes the banks' total from the PROM's record, as packed from physical 0 below the devices at `0x1f000000`; a bank the placement moves above them is not offered, because the stage reaches RAM through KSEG1 only | approximation (stub route); inferred (PROM route) |
| The Origin tree lists its one display controller by the board's own identifier (`SGI-RAD4`, `SGI-KONA` or `SGI-MGRAS`), and the Indy's comes from the `newport` feature; neither is probed | approximation |
| The Origin NVRAM's `COUNTDOWN`, `FWSEARCHPATH`, `LASTKNOWNGOOD` and `LOADIDENTIFIER` have no field and stay in RAM, and NT's other variables sit in SGI's own NVRAM fields (the IP35 keeps all of them in a RAM page). On the IP35 `COUNTDOWN` and `FWSEARCHPATH` are also written to NT's own log (`crates/arcfw/src/flashlog.rs`) in the last two 64 KiB sectors of the boot flash's first position, and the stage reads it back at start; the pair's placement and the little-endian write lane are inferred, and the check restarts the node rather than cutting power. The IP27 has no free sector pair (SGI's own variable log fills sectors 14 and 15), so it writes none | approximation |
| The Octane stage reads the PROM's environment (the DS1687 NVRAM, layout revision 7, and the flash PDS) and writes nothing back: `HalSetEnvironmentVariable` is the writer, so what Setup sets is read at the next start. The little-endian PROM's hand-over record still carries an empty environment, because the hand-over text is one copy in every port; the layer reads the two stores itself, in both the stage and `ip30chain` builds. The DS1687's byte lanes and the flash window's byte order are the HAL's assumptions (a wrong one reads as an invalid store and no variables); the PROM's alternate-bank PDS base is not applied. The `ip30chain` build leaves the NVRAM alone: the little-endian PROM reinitialises a store it rejects (`ip30/prom/src/nvram.rs`), and the layer reports one it still finds invalid. Only the stage writes an empty store itself | inferred |
| The Indy stage keeps the clock fixed (no DS1386 read) | not done |
| `ip22rom`'s video timing is our own VESA 1280 x 1024 table at 60 and 75 Hz ([sources and unknowns](../ip22/prom/README.md#the-little-endian-build)). iris draws it; no real monitor has been tried | untried on hardware |
| The O2 `env` flash segment's short last page is padded with what the flash holds and polled like the others, because the AT29C040A starts its programming cycle when loads stop and a read during it returns toggling bits, so an unpolled page left the flash unreadable to the next load (observed: STOP 0x2E in the HAL at the first read) | inferred from the part's data sheet behaviour and the model's trace |
| The AIC-7880 is started with no SEEPROM or BIOS settings: SCSI ID 7, termination on, 32 ms selection time-out (the part's default is 256 ms), asynchronous narrow transfers, no disconnect or tags | approximation |
| The O2 stage probes each bank as the PROM does (four doublewords through uncached xkphys, KX set only around the access), packs the 128 MiB banks first and the 32 MiB banks after, copies bank 0's control into the empty ones, and hands NT the total the controls give by the PROM's rule: up to 256 MiB at 0 and the rest as one free block at the full window's address (0x50000 pages onward). The GBE's 4 MiB shadow, tiles and tile list sit at the top of the first 128 MiB, or of all the RAM when it is less. The R5000's secondary cache has no node and the stage leaves it disabled (SE clear). Host-tested; not run on a guest | approximation |
| The O2 stage gives each AIC-7880 the base registers the stock PROM leaves (memory 0x80001000 and 0x80002000, I/O unassigned, command 0x46); the HAL assigns the I/O port. Host-tested; `o2-desktop` has booted the stage to the desktop with it on QEMU (2026-12-12) | established (PROM 4.8 and 4.18; chips `ec0741bf`, `66ca2252`); the I/O register's all-ones read-back is inferred |
| The Octane stage replaces the stock PROM and starts at the reset vector in flash after QEMU's byte-order restart, as the Origin stages do; the design's route (the stock PROM netboots a big-endian stage that hands over) is not used. The `ip30chain` layer does not start at the reset vector: the little-endian PROM rebuild's reset path does that and hands over (it keeps the bank wrap, below). It needs `x-heart-bank-wrap`: the bank descriptors it writes put RAM at physical 0, which no evidence says any HEART does | approximation (emulator only) |
| The Octane stage gives NT the RAM below HEART's registers (up to 255 MiB), though a larger bank exists, and reads no calendar clock. The PROM route (`ip30chain`) takes the bank descriptors' total from the PROM's record and carves HEART's registers (`0x0ff00000` to `0x10000000`, firmware-permanent) out of the first 256 MiB, and offers nothing above `0x10000000`: QEMU's XIO widget windows start there and hide the wrapped RAM under them, so a second 256 MiB bank was a STOP 0x2E on the first page-table page NT took from it (`octane-prom-memory`, 2026-12-18). Both routes give NT at most 255 MiB. The size of HEART's register window and the widget windows' start are the model's | approximation (both routes) |
| The RAM-disk mode reads an image of at most the RAM above its load address, whose MBR may record in bytes 0x1b0 to 0x1b3 how much of a bigger disk was loaded (the first 28 MiB of a Jazz-made install); the loader's files and the kernel must lie in that prefix. NT's own miniport reads the rest from the real disk | by design |
| The stage has no menu or command monitor: it autoboots when `AutoLoad` is on and stops otherwise. Finding the NT system on disk turns it on in RAM only, so the PROM's stored setting stays the user's (IRIX autoboots by it) | by design |
| `o2prom` reads the PROM's bank controls for the RAM it hands NT (as the stage does) and marks firmware-permanent every firmware node of the PROM's own memory list (0xd50000 to 0x1400000: its code, heap, tiles and tile list) and the layer's data and the display's shadow frame after them (to 0x1700000, the layer's own link layout); the stage's `FirmwareTemporary` is not used, since the layer re-enters the PROM to halt or restart | approximation (the temporary firmware nodes are described permanent) |
| `o2prom` runs on the R5000 module and, since 2026-12-12, on the R10000 module: `o2-r10000-prom-desktop` reaches the desktop on the Setup disk and winmsd reads `MIPS-R10000`. Earlier, on the R10000 module the kernel and HAL ran but file reads by NT's own driver came back wrong (a different image failed its checksum each run); the stand-alone stage on the R10000 stopped earlier with STOP 0xA in the HAL. The stage never wrote Config.K0 or initialised the caches, which the HAL's entry contract assumes the firmware did; it now does both as the PROM's first stage does. Whether that was the cause is not known: the stand-alone stage has not run on the R10000 module since the change (it is retiring) | observed (`o2prom`); unknown (stand-alone stage) |
| `o2prom` writes the flash `env` segment through the PROM's rewrite routine when it derives boot variables, and waits out the part's 10 ms program cycle after each save: the routine does not, and a rewrite that starts inside the previous one reads a busy header and prints "NO VALID FLASH SEGMENT". The model's busy window is the data sheet's (150 us load timeout, 10 ms write cycle) | the cycle is the AT29C040A data sheet's (chips `devices/at29c040a`); the 11 ms wait is ours |
