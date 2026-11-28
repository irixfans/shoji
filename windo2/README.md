# windo2

The NT 4.0 platform layer for the SGI O2 (IP32, R5000): a HAL and, later, the drivers NT
needs. All Rust, `no_std`, built with the toolchain in `tools/toolchain`.

| Crate | What |
|---|---|
| `o2hw` | The hardware backend: device access through KSEG1 and the R5000's CACHE, coprocessor 0 and TLB operations. The chips are in `crates/crime` (with the CRIME and MACE byte-order rule) and `crates/mace`; host tests run over `mmio`'s recorder |
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports. `HalDisplayString` also draws the blue boot text on the GBE ([design](../docs/designs/hal-boot-display.md)); `FEATURES=stop-test` bug-checks 15 s of clock ticks after a video driver takes the display, for a STOP screen dump (off in every shipped build) |
| `video` | `crime.sys`, the VideoPort miniport for CRIME and GBE under stock `videoprt.sys`, with `crime.dll` as the display driver (`drivers/crime`, `drivers/crime-dll`) |
| `smoke` | A driver that checks the generated function table by unwinding an exception through it |

Setup: `windo2/setup` holds the answer file and `txtsetup.oem` for unattended NT Setup on the O2 (HAL as the OEM HAL, stock `aic78xx.sys`
asked for by name; [tools/ntsetup](../tools/ntsetup/README.md) prepares the CD and disk, the `o2-setup` check in [tools/bootcheck](../tools/bootcheck/README.md)
runs it). The HAL claims the AT disk ports in `HalReportResourceUsage` for the `atdisk.sys` that `setupldr` always loads, writes the PROM's flash
`env` segment through `HalSetEnvironmentVariable` (the short last page padded and polled), and prints `windo2 HAL: cold reset` before it sets CRIME's
cold-reset bit, a line the bench `devarc/run-qemu.py` waits for to reset QEMU's model, which ignores that bit until QEMU #2416 lands (a labelled stand-in; see the notebook, 2026-11-26).

## Build and test

Unpack the kits once (`tools/toolchain/extract.sh`, see the top-level README), then, with
`W` a scratch directory and `NT_KITS` the mirror:

```sh
tools/toolchain/ctr $W sh /src/windo2/test.sh              # host unit tests
tools/toolchain/ctr $W sh /src/windo2/build.sh hal         # $W/out/hal/hal.dll
tools/toolchain/ctr $W python3 -I /src/tools/toolchain/check-hal.py /w/out/hal/hal.dll /w/nt4/MIPS
```

`build.sh` has rustc write Microsoft MIPS COFF objects, pulls the needed members out of the
Rust archives (LINK32 cannot read them), adds one `.pdata` object, makes the import
library from a generated `.def`, links with `LINK32` under Wine and fixes the header.
Structure layouts come from bindgen over the DDK headers in the kit: nothing from the kits
is committed.

`drivers/crime/build.sh` builds `crime.sys` and `drivers/crime-dll/build.sh` `crime.dll`; install it as the hive's `jazzg364.sys` service with `bigdisk.sh`
(`DISPLAY_SYS=`). The keyboard and mouse driver is `drivers/macekbd`
(`macekbd.sys`, installed over `i8042prt.sys` with `KBD_SYS=`). Run devarc built with `FEATURES=,gbe` for
the display node and the shadow frame.

## Booting from a SCSI disk

`bigdisk.sh` (in `origint/guest`) builds the disk: `MINIPORT=aic78xx MINIPORT_SYS=AIC78XX.SYS`
(the stock driver from the NT CD), `DISPLAY_SYS=crime.sys DISPLAY_DLL=crime.dll KBD_SYS=macekbd.sys`,
`DISABLE_SERVICES=Serial IGNORE_SERVICES=Ncr53c9x`, and `RAMDISK_KIB=18448`: the O2's RAM disk must end
below 32 MiB, where the model's memory ends before CRIME's banks are programmed, and the MBR carries how
much of the disk the RAM disk holds. Attach the full image to the model with
`DEVARC_QEMU_ARGS="-drive if=none,id=d0,file=big.img,format=raw,snapshot=on -device scsi-hd,bus=aic0.0,scsi-id=1,drive=d0"`
and run `devarc/run-qemu.py o2 ... ramdisk.img` with a devarc built `FEATURES=,gbe`. It needs the O2 model's
scatter-gather fix (QEMU `aic-sg-20261123`) and, for devarc's 65 MHz GBE pixel clock, the lazy GBE line counter (`sgi-origami-o2-unified-20261122` at `738ace99c6e` or later). Keys and mouse go in with the monitor's `sendkey` and
`mouse_move`; the logon screen takes `ctrl-alt-delete` and `ret`.

## Guest tests

Wide registers: the HAL and the MACE drivers read the CRIME ID at start-up and follow the byte order it shows (reversed on QEMU's O2 model). The HAL prints which on UART 1 after its banner.

The smoke driver runs on NT 4.0 under QEMU `magnum`: copy the installed disk to a raw file,
`guest-patch.sh DISK demand` (or `boot`), boot it with `qemu-system-mips64el -M magnum`, wait for
the logon screen, and `guest-patch.sh DISK read` after QEMU exits. `Marker` and `Exception`
in the service key say whether DriverEntry ran and the exception unwound.

`scsi-boot-disk.sh` builds a SCSI boot disk for a stock miniport (aic78xx today). The o2
model accepts no PCI card beyond its two AIC-7880s, so `symc810.sys` cannot be tried on an
`lsi53c810` yet.
