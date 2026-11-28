# ntarc

The NT ARC stage: the ARC firmware interface NT 4.0 MIPS's `osloader`, `setupldr` and `arcinst`
call, with a front-end per machine that does the hardware set-up itself. The call list and the
differences from SGI's ARCS are in [arcs-vs-nt-arc](../docs/research/arcs-vs-nt-arc.md).

Its role (owner decisions 2026-11-26 and 2026-11-27, [D-0031](../docs/decisions/D-0031-two-firmwares-alpha-style.md)): the product firmware
is the rebuilt SGI PROM built little-endian, with the ARC services linked in as a library
([`crates/ntarc`](../crates/ntarc/README.md), crate name pending). This directory is the bring-up and diagnostics
tool built on that library: the front-ends run NT on a machine whose PROM is not rebuilt, at the reset vector, behind the
chain loader's shim or behind the Indy's stub, and they stay for bring-up on new machines and for diagnosis. Until a machine's rebuild is
complete the chain-loaded stage is also its working route. The tool is planned to fold into `devarc`, and the `ntarc` name
to go ([authentic-firmware section 4](../docs/designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool)).

The logic is the crate [`crates/ntarc`](../crates/ntarc) and runs on the host under `cargo test`:
the 19 calls the loaders make over a byte-granular disk layer, MBR partitions, FAT12/16/32 and
ISO 9660 readers, a configuration tree with ARC 1.2 class and type numbers, the memory list with
ARC 1.2 types, the environment and its stores, and the ECOFF loader. This directory is one front-end
per machine: reset or hand-off, the console, the disks found by probing and the tree built from what
was found.

| Feature | Machine | How it starts (reset-vector rows are the bring-up tool's) |
|---|---|---|
| `ip27` | Origin 200 (`origin2000`: the one-node Origin 2000) on QEMU | the flash image runs little-endian from the reset vector (`x-cpu-byte-order little`, set by `devarc/run-qemu.py`) |
| `ip35` | Origin 300 (`origin300`) on QEMU | as `ip27`; the first thing it does is write the Bedrock's memory configuration, without which no RAM answers |
| `ip35` with `pic` (build `ip35chain`, `FEATURES=,pic`) | Origin 350 (`origin350`) on QEMU, behind SGI's stock PROM | as `ip35` with `chain`; the PIC's two heads are brought to little-endian mode, the IOC4 on head 0 is the console and the IO9's ISP12160 the disk. It stops at "nothing to boot" until the HAL and a disk are in |
| `ip30` | Octane and Octane2 (`octane`, `octane2` with `x-heart-bank-wrap`) on QEMU | as `ip27`; the first thing it does is write HEART's bank descriptors with the wrapped base, without which no RAM answers at physical 0 |
| `o2` | O2 (IP32) on QEMU | the flash image runs little-endian from the reset vector (the CPU is `big-endian=off`, as `devarc/run-qemu.py` sets it), so there is no byte-order switch |
| `o2prom` | O2 (IP32) on QEMU, as a segment of the little-endian rebuild of SGI's PROM (`windo2/prom`, build option `nt-arc`): the library inside the PROM, the O2's final route | the PROM's Start System copies the segment to RAM and calls it; the PROM has done the hardware set-up |
| `ip27` with `chain` (build `ip27chain`) | Origin 200 on QEMU, behind SGI's stock PROM | the chain loader's shim stages this image in RAM and the node flash's dual-order boot block jumps to it after the little-endian restart; it takes the saved record, installs its exception vectors in RAM and restores the Hub's memory configuration. [chain-load](../docs/designs/chain-load.md) |
| `ip22` | Indy (IP24) on iris | SGI's stock PROM, patched at load by iris's `prom_patch` (devarc's hook), loads a big-endian stub from the volume-header disk; the stub stages this image and the environment seed `ntenv` and has the PROM's own flip restart the CPU little-endian |

## What each front-end does

- **Origin 200 and 2000.** Maps the Bridge, hands it to the HAL in the state the HAL expects, probes
  the eight PCI slots under a bus-error guard, sizes RAM by guarded reads (on a two-node Origin 2000 the second node's too, from 4 GiB, offered to NT as a second free block), starts each ISP1040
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
  The model's base topology wires head E's interrupts only with QEMU an earlier change; without it `ql10wnt` cannot finish a command.
- **Origin 350.** The same hand-off as the Origin 300's, with a PIC at widget 15 in place of the XBridges (`src/ip53.rs`, over the `pic` and `ioc4` crates): both heads go through `Head::bring_up`, so Control bit 9 is clear and every access after it is little-endian (rule R of the IP35 design, an approximation). The IOC4 is configuration device 1 of head 0; its BAR0 goes behind a device window and UART 0 is the console, at 9600 baud from the bus speed the head reports. Configuration devices 1 to 4 of both heads are read under the bus-error guard, and an ISP12160 found on head 0 is started with the same polled driver as the Fuel's. The Bedrock's widget is assumed to be 0xa (unknown for this board), the processor count is read as on the Origin 300 and capped at two, the calendar clock is not read, and the platform block is version 5 with board kind 6. A head that is not a little-endian PIC stops the stage with its identity printed.
- **Octane and Octane2.** Adds `0x1f0` to the base of each valid HEART bank descriptor (32-bit words at `0x0ff00020`, byte-reversed for a little-endian CPU)
  before it touches RAM, so the bank lies at physical 0 (QEMU's emulator-only `x-heart-bank-wrap`), clears the Bridge's byte swapping as the Origin stages
  do, points its direct map at HEART with the offset that reaches the wrapped bank, brings up the IOC3's UART, probes the Bridge's four slots (two ISP1040s,
  the IOC3, the audio chip) and starts each ISP1040 as the Origin stage does. Every device is reached through KSEG1. RAM is the banks' size up to
  `0x0ff00000`, where HEART's registers begin. The calendar clock is not read and the environment is RAM only.
- **Indy.** Probes the WD33C93A's targets with the `wd33c93` crate's controller (the code the NT miniport uses)
  and reads through the HPC3's DMA channel. The environment is an NT block in a firmware-permanent
  page, seeded from `ntenv` on the volume-header disk; a `WR_ST` keeps it, a power cycle returns to
  the seed. The Indy HAL reads and writes the same page (`HalGetEnvironmentVariable`,
  `HalSetEnvironmentVariable`, over `ntarc::env` built without the `fw` feature), so a variable NT sets
  is there after NT's restart.

- **O2.** Programs the CRIME memory banks and takes the MACE ISA bus out of reset, as devarc does. Finds the two AIC-7880s at PCI
  devices 1 and 2 through the MACE bridge, gives each an I/O window and bus mastering, and drives them from `src/aic.rs`, a polled
  initiator written from OpenBSD's `ahc` driver: chip reset, scratch RAM, the on-chip SCB list, the host queues and the sequencer program
  (`src/aic7880_seq.rs`, OpenBSD's firmware with its patch table applied for this part by `aic7880-seq.py`, BSD licence). It probes targets 0 to 6 of the
  first controller and 0 to 15 (not 7, its own) of the second with INQUIRY and READ CAPACITY; an empty target ends in the 32 ms selection
  time-out and a reset and restart of the part. The tree has an `AIC78XX` SCSI adapter per controller (the name
  `osloader` takes the miniport's file from), the `PCI` node NT's scsiport looks for, MACE UART A, and the display under an
  `IP32-Internal Bus` adapter. The GBE comes up as the PROM brings it up for 1024 by 768 at 60 Hz (`src/gbe.rs`, its pixel clock the PROM's 65 MHz).
  The environment is the PROM's own `env` segment at 0x4000 of the boot flash (checksummed header and body, big-endian words), created
  with the PROM's defaults when the flash has none and kept sector by sector. The AT29C040A cannot be read while it programs, so the
  load and the wait run from a RAM routine copied at start, with a RAM exception vector that skips a store the model refuses (it ends
  a load whose bytes arrive more than 150 us of virtual time apart, which a busy host causes) and a verify-and-retry in the caller. At
  the loaders' `FlushAllCaches` the controllers are put back in reset, as they come up at power on, which NT's driver waits for.

- **O2 inside the PROM (`o2prom`).** The layer of [authentic-firmware](../docs/designs/authentic-firmware.md) step 3. It does none of the above
  hardware set-up. It takes the console (the PROM's ARCS `Write` and `Read`, so `console=g` shows the loader on the graphical terminal),
  the disks (the controllers and targets of the PROM's tree, opened by its `dksc` unit code and read through its SCSI layer, which needs no SGI
  volume header), the environment (the PROM's string table and its flash writer) and the display (the PROM's GBE state; the PROM's own bring-up runs first
  when the console is serial) from a table of C functions the PROM passes in (`crates/ntarc/src/promsvc.rs`). It keeps what NT's contract needs and
  the PROM does not leave: the parameter block, vector, tree, memory list and environment in NT's order, the AIC-7880s put back in
  reset after the last read with an I/O window and bus mastering for the HAL's slot assignment, and the PROM's own pages (0xd50000 to 0x1700000)
  reported firmware-permanent. If `OSLOADER` is not an ARC device path it looks for the NT layout on the disks as the stand-alone stage does
  and keeps the variables in the PROM's environment; with nothing to start it returns and the PROM tries its own candidates. It is built with
  `sh ntarc/build.sh o2prom OUT` (`flash-o2prom.bin`, the body of the segment `tools/pack/pack.py --append` adds) and the firmware with
  `windo2/toolchain/build.sh firmware mipsel-r5000-none OUT nt-arc`.

When no disk holds an NT system either and a CD holds `\mips\setupldr`, the stage sets `OSLOADER` to it and `AutoLoad` to yes, so the machine
starts NT Setup as the firmware's "run a program" would (the loader and `AutoLoad` stay in RAM; the system partition, the first disk's
partition 1, goes to the store because Setup reads it). `HalSetEnvironmentVariable` in the Origin HAL writes the same NVRAM through
`ntarc::env`, so the variables Setup sets are what the stage reads at the next restart, taking the first element of a `new;old` list.
`partition(n)` numbers the primary partitions and then the logical drives of the extended partition, as NT does. On the Origin 200 the
tree carries the IOC3's PS/2 keyboard (`PCAT_ENHANCED`) and mouse (`PS2 MOUSE`) and, for a PCI display card that is not a RAD4, a display
controller named `S3`, the identifier TXTSETUP.SIF maps to stock `vga.sys`.

The O2 and the Indy do the same when no disk holds an NT system and a CD holds `\mips\setupldr`. Three things differ. The O2's tree has no
serial controller node: stock `serial.sys`, which Setup installs, reads a node's port as consecutive byte registers, and a MACE UART's are 256
bytes apart, so its first access ended in a data bus error (STOP 0x2E); the stage's own console needs no node. The Indy's tree has none either: with
the SCC's control and data pair named as ports, the same driver stopped the first boot of the Setup-made system (STOP 0x1E). The O2's and the Indy's trees
carry a display controller named `G364` ahead of the real one, with the same configuration words: `setupldr` takes the display by `[Map.Display]` and
asks the user about an identifier it does not know, with no answer-file key, so the stand-in maps to `jazzg364.sys` plus `framebuf.dll`, the media
carries our `gbe.sys` or `newport.sys` under that name, and each HAL finds its own node by identifier (a stand-in, rated approximation). The O2's tree also has the MACE PS/2 keyboard and mouse. The Indy stage selects 2048-byte blocks on a CD-ROM with MODE SELECT,
because the PROM leaves the drive on SGI's 512-byte setting and the ISO reader and NT's loaders need 2048 (observed on iris: the first probe
read 512).

On a first boot, when `OSLOADER` is not an ARC device path (the PROM's `sash`), the stage looks for
`\os\winnt40\osloader.exe` on a FAT partition and `\WINNT\system32\ntoskrnl.exe` on another and keeps the
variables it derives in the store. NT Setup (work area G) writes these itself once it runs here.

## Build and run

```sh
sh ntarc/build.sh ip27 OUT                    # FEATURES=,origin2000 for the Origin 2000; ,trace logs every call
sh ntarc/build.sh ip35 OUT                    # the Origin 300
sh ntarc/build.sh ip30 OUT                    # the Octane and Octane2
FEATURES=,newport sh ntarc/build.sh ip22 OUT  # layer-ip22.bin and stub.elf
sh ntarc/build.sh o2 OUT                      # flash-o2.bin; needs QEMU's AIC-7880 embedded-CDB fix
```

`tools/bootcheck/boot` runs a check with the stage when `STAGE=ntarc` is set, for the Origin, Indy and `o2-desktop` checks:
the stage reads the Jazz-made install's `big.img` through the emulated ISP1040, WD33C93A or AIC-7880, with no RAM disk.

## Divergences from SGI's firmware and from real hardware

Rated as in the replan: established, observed, software expectation, inferred, approximation, unknown.

| Divergence | Rating |
|---|---|
| The ISP1040 is started without a microcode download. QEMU's model answers the mailbox and rings at the register level and runs no firmware; a real part needs its RISC firmware loaded first, which this stage cannot supply | approximation (emulator only) |
| No cache is initialised and `FlushAllCaches` does nothing on the Origin; the R10000 comes out of reset with undefined cache state | emulator only |
| Primary cache keys are the R10000 family's fixed 32 KiB two-way, 64-byte instruction and 32-byte data lines; QEMU's Config does not carry the size fields. No secondary cache node | software expectation (R10000 manual); not decoded |
| RAM size is found by guarded reads at 1 MiB steps up to 256 MiB, because the model's `MD_MEMORY_CONFIG` is stored only | approximation |
| The Indy's secondary cache is the iris model's 1 MiB, not decoded from the CPU-config EEPROM word 17 | approximation |
| The Origin tree has no display controller node and the Indy's comes from the `newport` feature, not from probing | approximation |
| The Origin NVRAM's `COUNTDOWN`, `FWSEARCHPATH`, `LASTKNOWNGOOD` and `LOADIDENTIFIER` have no field and stay in RAM; the replan's file on the system partition is not built | not done |
| The Indy stage keeps the clock fixed (no DS1386 read) | not done |
| The O2 `env` flash segment's short last page is padded with what the flash holds and polled like the others, because the AT29C040A starts its programming cycle when loads stop and a read during it returns toggling bits, so an unpolled page left the flash unreadable to the next load (observed: STOP 0x2E in the HAL at the first read) | inferred from the part's data sheet behaviour and the model's trace |
| The AIC-7880 is started with no SEEPROM or BIOS settings: SCSI ID 7, termination on, 32 ms selection time-out (the part's default is 256 ms), asynchronous narrow transfers, no disconnect or tags | approximation |
| The O2 stage hands NT 128 MiB (banks 0 and 1 of the eight programmed are not sized by probing) and the GBE's 4 MiB shadow, tiles and tile list at the top of it; the R5000's secondary cache has no node and no cache is initialised | approximation |
| The O2 stage reads no calendar clock (the DS1685 is not touched) and assigns each AIC-7880's I/O BAR at 0x1000 and 0x1100 and leaves its memory BAR for the HAL | not done |
| The Octane stage replaces the stock PROM and starts at the reset vector in flash after QEMU's byte-order restart, as the Origin stages do; the design's route (the stock PROM netboots a big-endian stage that hands over) is not used. It needs `x-heart-bank-wrap`: the bank descriptors it writes put RAM at physical 0, which no evidence says any HEART does | approximation (emulator only) |
| The Octane stage gives NT the RAM below HEART's registers (up to 255 MiB), though a larger bank exists, and reads no calendar clock | approximation |
| The stage has no menu or command monitor: it autoboots when `AutoLoad` is on and stops otherwise | by design |
| `o2prom` hands NT the first 128 MiB and marks 0xd50000 to 0x1700000 (the PROM's code, heap, tiles and tile list, the layer's data and the display's shadow frame) firmware-permanent; the stage's `FirmwareTemporary` is not used, since the layer re-enters the PROM to halt or restart | approximation |
| `o2prom` runs on the R5000 module. On the R10000 module the kernel and HAL run but file reads by NT's own driver come back wrong (a different image fails its checksum each run); the stand-alone stage on the R10000 stops earlier with STOP 0xA in the HAL. Cause not found; `windo2`'s design lists the R10000 as out of scope | unknown |
| `o2prom` writes the flash `env` segment through the PROM's rewrite routine when it derives boot variables. On a loaded host under QEMU that routine hung in its wait for a page (cause not shown: the model ends a page load whose bytes arrive more than 150 us apart), and with `-icount 3` it reported "NO VALID FLASH SEGMENT" and kept the variables in RAM; the check seeds the variables in the image | approximation (emulator timing) |
