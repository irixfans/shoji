# arcfw

The logic of the NT ARC stage: the ARC calls that NT 4.0 MIPS's `osloader`, `setupldr` and `arcinst`
make, as host-testable Rust.

The crate has the ARC calls over a `Platform` trait that a machine implements for its console, clock,
disks and RAM. It also has:

- a byte-granular disk layer with MBR partitions;
- read-only FAT12, FAT16 and FAT32 (short names only) and a read-only ISO 9660 reader. There is no NTFS reader: when no FAT volume
  holds NT, the first NTFS partition is named to `osloader`, which reads NTFS itself;
- an ECOFF loader for ARC `Load`;
- the configuration tree and the memory descriptor list, with ARC 1.2 numbers;
- restart blocks for each CPU;
- a RAM disk (`RamDisk`): an MBR image in memory, for devarc's RAM-disk mode;
- environment stores: `Env` holds the strings, and `NvBlock` (the Indy's firmware-permanent page),
  `Ip27Nvram` (the Origin's PROM variables under a checksum) and `O2Env` (the O2's flash segment) keep
  them.
- `flashlog`: NT's own variable log over two flash sectors, power-cut tested; `nodeflash::log` places it on the Origin 300 family's boot flash and `devarc` writes `COUNTDOWN` and `FWSEARCHPATH` to it (the Origin 200 has no free sector pair).
- `vectors`: the RAM exception vectors a front-end borrows from the PROM it runs behind, for its guarded probes, and gives back (`fw::borrow_vectors`, `fw::return_vectors`).
- `ostype`: the one-byte `os_type` the Origin HALs keep at `0x7c00` of the Timekeeper window, under `Ip27Nvram`'s checksum (HAL side only; no PROM reads it yet).

The default `fw` feature adds the firmware's C entry points over one global stage. The Indy HAL builds
the crate without it, to read and write its environment store.

The machine front-ends are in [`devarc/`](../../devarc/README.md). This crate is the shared ARC library, named `arcfw` (renamed from `ntarc`, [D-0001](../../docs/decisions/D-0001-shoji-repository-and-port-names.md)):
linked into each little-endian rebuilt PROM, the bring-up tool, the Visual Workstation loader (its disk readers, without `fw`) and the Indy and Origin
HALs (the environment store). `fw` is MIPS only, `promsvc` serves the O2 PROM only and each environment store is for one board
([authentic-firmware section 4](../../docs/designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool)).

## Hardware

The stage runs on the Origin 200 and 2000 (IP27), the Origin 300 (IP35), the O2 (IP32) and the Indy
(IP24). The crate has no hardware code. Each front-end supplies its disks, console and RAM.

## Sources

- ARC specification 1.2: status codes (table 4-3) and path mnemonics (section 3.4), as the crate
  comments cite.
- The call list NT's loaders make: the [ARCS comparison](../../docs/research/arcs-vs-nt-arc.md).
- The Origin variable table, layout revision 4: the chips repository's prom-environment note, as
  `env.rs` cites.
- The FAT and ISO 9660 layouts: the crate cites no source for them. This README does not claim one.

## Build and test

`tools/build host-tests`. The tests use an in-memory disk with FAT and ISO builders and a fake
machine (`testutil.rs`). `tools/build check` builds the stage for each machine. The build commands are
in the [devarc README](../../devarc/README.md).

Design: [origint section 4.10](../../docs/designs/origint-nt-platform.md#4-10-restart-rtc-environment-and-console)
for the Origin environment; [IP35 design](../../docs/designs/ip35-nt-platform.md) for the Origin 300
front-end. Notebook: [origint, 2026-11-24](../../docs/notebooks/origint.md#2026-11-24).

Unsure: the crate has no written design of its own. The per-machine store model is spread across the
machine designs.
