# ntarc

The NT ARC stage: the ARC firmware interface NT 4.0 MIPS's `osloader`, `setupldr` and `arcinst`
call, as a little-endian stage that sits after a firmware hand-off. It is the product component
of work area D; devarc, which it supersedes machine by machine, stays a bootstrap. The call list
and the differences from SGI's ARCS are in
[arcs-vs-nt-arc](../docs/research/arcs-vs-nt-arc.md).

The logic is the crate [`crates/ntarc`](../crates/ntarc) and runs on the host under `cargo test`:
the 19 calls the loaders make over a byte-granular disk layer, MBR partitions, FAT12/16/32 and
ISO 9660 readers, a configuration tree with ARC 1.2 class and type numbers, the memory list with
ARC 1.2 types, the environment and its stores, and the ECOFF loader. This directory is one front-end
per machine: reset or hand-off, the console, the disks found by probing and the tree built from what
was found.

| Feature | Machine | How it starts |
|---|---|---|
| `ip27` | Origin 200 (`origin2000`: the one-node Origin 2000) on QEMU | the flash image runs little-endian from the reset vector (`x-cpu-byte-order little`, set by `devarc/run-qemu.py`) |
| `ip35` | Origin 300 (`origin300`) on QEMU | as `ip27`; the first thing it does is write the Bedrock's memory configuration, without which no RAM answers |
| `ip22` | Indy (IP24) on iris | SGI's stock PROM, patched at load by iris's `prom_patch` (devarc's hook), loads a big-endian stub from the volume-header disk; the stub stages this image and the environment seed `ntenv` and has the PROM's own flip restart the CPU little-endian |

## What each front-end does

- **Origin 200 and 2000.** Maps the Bridge, hands it to the HAL in the state the HAL expects, probes
  the eight PCI slots under a bus-error guard, sizes RAM by guarded reads, starts each ISP1040
  it finds (polled initiator in `src/isp.rs`) and probes targets 0 to 7 with INQUIRY and READ CAPACITY.
  The tree has a SCSI adapter per card with a disk or CD-ROM controller and peripheral per target
  (`scsi(0)disk(1)rdisk(0)`, `scsi(0)cdrom(4)fdisk(0)`), the IOC3's serial port, the `PCI` bus node NT's
  scsiport looks for, and the system node's platform block for the HAL. The environment is the PROM's
  own store, the Timekeeper NVRAM behind its checksum, read and written in place.
- **Origin 300.** Writes the Bedrock memory configuration (bank 0, 256 MiB) before it touches RAM, with the other processor waiting
  for it, maps both XBridge heads with one even-odd TLB pair, hands each to the HAL in its default system mode, brings up the
  IO-8's IOC3 on head F for the console, probes head E's slots and starts each ISP1040 option card it finds there as the
  Origin 200's stage does. The code sits in `.text`, not at the reset vector: QEMU patches the PROM's configuration block, bytes
  `0x60` to `0xaf` of the image, whatever the image holds. The environment is RAM only: the IP35 PROM keeps its own in boot flash.
  The model's base topology wires no interrupt from head E's slots, so the stage polls and NT's `ql10wnt` cannot finish a command.
- **Indy.** Probes the WD33C93A's targets with the `wd33c93` crate's controller (the code the NT miniport uses)
  and reads through the HPC3's DMA channel. The environment is an NT block in a firmware-permanent
  page, seeded from `ntenv` on the volume-header disk; a `WR_ST` keeps it, a power cycle returns to
  the seed. The Indy HAL reads and writes the same page (`HalGetEnvironmentVariable`,
  `HalSetEnvironmentVariable`, over `ntarc::env` built without the `fw` feature), so a variable NT sets
  is there after NT's restart.

On a first boot, when `OSLOADER` is not an ARC device path (the PROM's `sash`), the stage looks for
`\os\winnt40\osloader.exe` on a FAT partition and `\WINNT\system32\ntoskrnl.exe` on another and keeps the
variables it derives in the store. NT Setup (work area G) writes these itself once it runs here.

## Build and run

```sh
sh ntarc/build.sh ip27 OUT                    # FEATURES=,origin2000 for the Origin 2000; ,trace logs every call
sh ntarc/build.sh ip35 OUT                    # the Origin 300
FEATURES=,newport sh ntarc/build.sh ip22 OUT  # layer-ip22.bin and stub.elf
```

`tools/bootcheck/boot` runs a check with the stage when `STAGE=ntarc` is set, for the Origin checks:
the stage reads the Jazz-made install's `big.img` through the emulated ISP1040, with no RAM disk.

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
| The stage has no menu or command monitor: it autoboots when `AutoLoad` is on and stops otherwise | by design |
