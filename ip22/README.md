# windy

The NT 4.0 platform layer for the SGI Indy (IP24) and Indigo2 (IP22), R4x00: a HAL and, later, the
drivers NT needs. All Rust, `no_std`, built with the toolchain in `tools/toolchain`.

| Crate | What |
|---|---|
| `hal` | `halwindy.dll`: logic modules generic over `ip22hw::hw::Hw`, and the 69 exports |

The Indy's drivers (`wd33c93.sys`, `seeq8003.sys`, `newport.sys`) are in [`drivers`](../drivers/README.md).

Shared with the other ports: `crates/ip22hw` (the `Hw` trait with its hardware and recording backends), `crates/mips-cpu` (CACHE, coprocessor 0 and the wired TLB loops), the chip crates (`hpc3`, `wd33c93`, `seeq8003`, `newport`, `eeprom`, `mc`, `ioc2`, `ds1386`), `crates/hal-common` (export list, IRQL
tables, clock arithmetic, target-only helpers) and `crates/nt-bindings` (DDK structures, generated at
build time).

Setup: `ip22/setup` holds the answer file and `txtsetup.oem` for unattended NT Setup on the Indy (HAL and `wd33c93.sys` as OEM files, `newport.sys`
as the frame-buffer entry's miniport; [tools/ntsetup](../tools/ntsetup/README.md) prepares the CD and disk). `ip22/run-iris.sh` takes the CD as `DEVARC_CDROM`.
Runs on iris `indy/nt` (the unaligned loads and stores report the effective address in BadVAddr): the `indy-setup` check goes from `setupldr` on the CD through text mode, GUI mode and two restarts to the installed desktop and the proof screens ([notebook](../docs/notebooks/windy.md), 2026-11-28). It does not run on iris `spike/indy-ps2-tab`.

Indigo2: the same HAL names the board from the IOC's system ID (`Windigo2 HAL (IP22 Indigo2)`). The checks `indigo2-desktop` and `indigo2-prom-desktop` run it on iris `indigo2_ip22` through the Indigo2's own PROM ([running](../docs/running.md#indigo2-ip22-on-iris)).

## Build and test

Unpack the kits once (`tools/toolchain/extract.sh`, see the top-level README), then, with `W` a
scratch directory and `NT_KITS` the mirror:

```sh
tools/toolchain/ctr $W sh /src/ip22/test.sh              # HAL host tests
tools/toolchain/ctr $W sh /src/tools/toolchain/test-host.sh .   # ip22hw host tests
tools/toolchain/ctr $W sh /src/ip22/build.sh hal         # $W/out/hal/hal.dll
tools/toolchain/ctr $W python3 -I /src/tools/toolchain/check-hal.py /w/out/hal/hal.dll /w/nt4/MIPS /src/ip22/hal-debug-strings.txt
```

The image is `hal.dll`; install it as `halwindy.dll` and name it with `HAL=` in the loader options.

## Running on iris

`run-iris.sh` boots our little-endian PROM (the one-image flash, `DEVARC_LE_FLASH`), the devarc layer, NT's `osloader` and kernel on iris's
R4400SC Indy (iris branch `indy/nt`) with the HAL you name as `\os\winnt40\hal.dll` in the
RAM disk. Build the layer with `devarc/build.sh ip22 OUT`, the RAM disk with `devarc/mkdisk.sh`
(it needs the NT 4.0 CD and a raw image of an installed MIPS disk), then
`TMPDIR=... IRIS=... DEVARC_OUT=OUT DEVARC_LE_FLASH=FLASH RAMDISK=DIR ip22/run-iris.sh hal.dll console.log`. The console
shows the HAL banner, the kernel's version line and `STOP: 0x0000007B` (no boot device driver).

To boot from a disk, `ip27/guest/bigdisk.sh` once built one (`MINIPORT=wd33c93
MINIPORT_SYS=wd33c93.sys`, an installed NT 4.0 MIPS disk, the CD and the HAL); it is gone from the tree, and the Setup-built disks of
`ip22/setup*` (see [ntsetup](../tools/ntsetup/README.md)) replace it. The spike ran with `DISK=DIR` (iris `spike/indy-nt-disk`): without a display driver NT loads the miniport and stops at the
missing display driver. With `DISPLAY_SYS=newport.sys`, `DISABLE_SERVICES=Serial` (stock `serial.sys`
crashes on the Zilog controller) and `IGNORE_SERVICES=Ncr53c9x` (the Jazz SCSI driver fails to load here, which
raises a Service Control Manager box) the same boot reaches the logon screen, and the desktop after a
Ctrl+Alt+Delete (iris `spike/indy-nt-display` adds `ps2 key delete`); the layer needs `FEATURES=,newport`
for the display node and the shadow frame. `DEVARC_AFTER=N` with `DEVARC_MON="ps2 enter;wait 5;shot FILE"`
drives the run by the clock, since the console is silent once Win32 starts.
To see the screen, build the layer with `FEATURES=,newport` and set `DEVARC_SHOT=file.png`:
iris runs with `--ci` and saves its screen, where the HAL's `HalDisplayString` text appears white on
blue (the font comes from the loader block and the display node from the layer's tree; with no node
or one the HAL has no head for, it is serial-only).

## What milestone 1 covers

The 69 exports with the shape, imports and function table of the media HALs, and the logic behind
the ones the first boots need:

- phase 0 of `HalInitSystem` in the design's order, with the banner on serial channel B;
- the byte rules: INT3, the 8254, the SCC and the RTC by byte at word offset +0, MC registers at
  the even word, word stores only to HPC3, and `GIO_MISC` descriptor-little-endian set at init;
- INT3 sources, vectors, IRQLs and the IP2 and IP3 demultiplexers, `HalGetInterruptVector`,
  enable and disable;
- the interrupt entries: the kernel calls `InterruptRoutine[irql]` with the trap frame in s8 and
  takes an ordinary return, so each entry is a stub that moves it to a0. IP2 and IP3 serve one INT3
  source per entry (the line stays up while others wait) by calling the routine the kernel connected
  to its vector with the routine's own address in a0; a local dispatch with nothing enabled behind it
  is counted. IP4 and IP5 (the parked 8254 timers) are acknowledged and counted, never fatal. IP6
  decodes the MC's bus error and stops the machine. IP7 is the system clock: Count against Compare,
  10 ms, armed in phase 1, calling `KeUpdateSystemTime`;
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

Not built yet: the cache error routine's logging and EISA. `HalDisplayString` draws on Newport, Express or
IMPACT through the shared boot console ([design](../docs/designs/hal-boot-display.md)). The IMPACT head is proven
only on iris, which ignores the board's endian bits ([its limits](../crates/mgras/README.md#host-layouts)).

## Checking the clock and interrupts on iris

`FEATURES=selftest` (pass it through `tools/toolchain/ctr $W env FEATURES=selftest sh
/src/ip22/build.sh hal`) builds a HAL that prints `tick N` on the console for every clock
interrupt, N being the RTC's seconds, so a run shows ticks per RTC second. In phase 1 it connects a
handler to five vectors (`0x21`, `0x23`, `0x29`, `0x2d`, `0x34`), prints `selftest: ready` and waits
up to a minute for them. The handler prints the vector and the IRQL the kernel entered at, then masks
the source. The iris monitor raises them (`ioc raise`: group 0, 1 or map, then the status bit), and
mappable bit 0 raises a spurious 8254 interrupt:

```sh
DEVARC_AT="selftest: ready" DEVARC_UNTIL="STOP: 0x0000007B" \
DEVARC_MON="ioc raise 0 1;ioc raise 0 3;ioc raise 1 1;ioc raise 1 5;ioc raise map 4;ioc raise map 0" \
  ip22/run-iris.sh hal.dll console.log
```

Expect `irq vector 0x21 irql 3`, `0x23` 3, `0x29` 4, `0x2d` 4, `0x34` 3, `irq 8254 spurious, total 1`,
and then the usual `STOP: 0x0000007B`. Tick lines and the kernel's own console output can interleave
once the clock runs.
