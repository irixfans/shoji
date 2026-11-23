# windy

The NT 4.0 platform layer for the SGI Indy (IP24) and Indigo2 (IP22), R4x00: a HAL and, later, the
drivers NT needs. All Rust, `no_std`, built with the toolchain in `tools/toolchain`.

| Crate | What |
|---|---|
| `hal` | `halwindy.dll`: logic modules generic over `ip22hw::hw::Hw`, and the 69 exports |
| `scsi` | `wdhpc3.sys`, the WD33C93A ScsiPort miniport ([README](scsi/README.md)) |
| `net` | `seeqhpc3.sys`, the Seeq 8003 NDIS miniport ([README](net/README.md)) |
| `video` | `newport.sys`, the Newport VideoPort miniport ([README](video/README.md)) |

Shared with the other ports: `crates/ip22hw` (every register access, CACHE and coprocessor 0
operation, and the chip logic, with a recording backend), `crates/hal-common` (export list, IRQL
tables, clock arithmetic, target-only helpers) and `crates/nt-bindings` (DDK structures, generated at
build time).

## Build and test

Unpack the kits once (`tools/toolchain/extract.sh`, see the top-level README), then, with `W` a
scratch directory and `NT_KITS` the mirror:

```sh
tools/toolchain/ctr $W sh /src/windy/test.sh              # HAL host tests
tools/toolchain/ctr $W sh /src/tools/toolchain/test-host.sh .   # ip22hw host tests
tools/toolchain/ctr $W sh /src/windy/build.sh hal         # $W/out/hal/hal.dll
tools/toolchain/ctr $W python3 -I /src/tools/toolchain/check-hal.py /w/out/hal/hal.dll /w/nt4/MIPS
```

The image is `hal.dll`; install it as `halwindy.dll` and name it with `HAL=` in the loader options.

## Running on iris

`run-iris.sh` boots SGI's PROM, the devarc stub and layer, NT's `osloader` and kernel on iris's
R4400SC Indy (iris branch `spike/indy-devarc`) with the HAL you name as `\os\winnt40\hal.dll` in the
RAM disk. Build the layer with `devarc/build.sh ip22 OUT`, the RAM disk with `devarc/mkdisk.sh`
(it needs the NT 4.0 CD and a raw image of an installed MIPS disk), then
`TMPDIR=... IRIS=... DEVARC_OUT=OUT RAMDISK=DIR windy/run-iris.sh hal.dll console.log`. The console
shows the HAL banner, the kernel's version line and `STOP: 0x0000007B` (no boot device driver yet),
which is where the HAL's first milestones end.

## What milestone 1 covers

The 69 exports with the shape, imports and function table of the media HALs, and the logic behind
the ones the first boots need:

- phase 0 of `HalInitSystem` in the design's order, with the banner on serial channel B;
- the byte rules: INT3, the 8254, the SCC and the RTC by byte at word offset +0, MC registers at
  the even word, word stores only to HPC3, and `GIO_MISC` descriptor-little-endian set at init;
- INT3 sources, vectors, IRQLs and the IP2 and IP3 demultiplexers, `HalGetInterruptVector`,
  enable and disable;
- Count calibration against 8254 counter 2, cross-checked against the MC refresh counter;
- cache sweeps, page routines through a temporary TLB entry, and `HalFlushIoBuffers` as
  writeback-invalidate in both directions, for direct-mapped R4000PC and R4400PC, two-way R4600,
  R4700 and R5000 (index operations select the way with address bit log2(way size)), and R4000SC
  and R4400SC with their combined secondary cache;
- the board-level cache of an R4600, R4700 or R5000 module, wiped and disabled in phase 0 and
  never enabled (its size is EEPROM word 17; none means it is not touched);
- uncached common buffers, bus address translation for on-board chips, the DS1386 clock with its
  year pivot, restart through `WR_ST`, return to the PROM through `SIN`, and power-off.

Every export milestone 1 does not need stops the machine with bug check `0x574e4459` ("WNDY") and
its ordinal as parameter 1: adapters and map registers, environment variables, IPIs. A CPU the HAL
has no cache routines for, or an R4000SC or R4400SC whose loader gave no secondary cache size (the
size is not in Config), stops phase 0 the same way, with the cause in parameter 1.

Not built yet: the interrupt and clock entry stubs (the entry convention is read from the kernel at
milestone 4; until then lines IP2 to IP7 are connected to routines that stop the machine and name
the line, and Compare is parked a full Count wrap away), the Newport text path for
`HalDisplayString`, the cache error routine's logging, EISA, and the boot-variable page.
