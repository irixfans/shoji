# windo2

The NT 4.0 platform layer for the SGI O2 (IP32, R5000): a HAL and, later, the drivers NT
needs. All Rust, `no_std`, built with the toolchain in `tools/toolchain`.

| Crate | What |
|---|---|
| `o2hw` | The hardware backend: device access through KSEG1 and the R5000's CACHE, coprocessor 0 and TLB operations. The chips are in `crates/crime` (with the CRIME and MACE byte-order rule) and `crates/mace`; host tests run over `mmio`'s recorder |
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports. `HalDisplayString` also draws the blue boot text on the GBE ([design](../docs/designs/hal-boot-display.md)); `FEATURES=stop-test` bug-checks 15 s of clock ticks after a video driver takes the display, for a STOP screen dump (off in every shipped build) |
| `video` | `crime.sys`, the VideoPort miniport for CRIME and GBE under stock `videoprt.sys`, with `crime.dll` as the display driver (`drivers/crime`, `drivers/crime-dll`) |
| `smoke` | A test driver that checks the generated function table by unwinding an exception through it; not part of any Setup ([guest tests](#guest-tests)) |

Setup: `ip32/setup` holds the answer file and `txtsetup.oem` for unattended NT Setup on the O2 (HAL as the OEM HAL, stock `aic78xx.sys`
asked for by name; [tools/ntsetup](../tools/ntsetup/README.md) prepares the CD and disk, the `o2-setup` check in [tools/bootcheck](../tools/bootcheck/README.md)
runs it). The HAL claims the AT disk ports in `HalReportResourceUsage` for the `atdisk.sys` that `setupldr` always loads, writes the PROM's flash
`env` segment through `HalSetEnvironmentVariable` (the short last page padded and polled), and prints `windo2 HAL: cold reset` (a marker the boot checks look for) before it restarts the machine with a lone `0x800` doubleword store to CRIME's control register, which QEMU's model acts on.

## Build and test

Unpack the kits once (`tools/toolchain/extract.sh`, see the top-level README), then, with
`W` a scratch directory and `NT_KITS` the mirror:

```sh
tools/toolchain/ctr $W sh /src/ip32/test.sh              # host unit tests
tools/toolchain/ctr $W sh /src/ip32/build.sh hal         # $W/out/hal/hal.dll
tools/toolchain/ctr $W python3 -I /src/tools/toolchain/check-hal.py /w/out/hal/hal.dll /w/nt4/MIPS
```

`build.sh` has rustc write Microsoft MIPS COFF objects, pulls the needed members out of the
Rust archives (LINK32 cannot read them), adds one `.pdata` object, makes the import
library from a generated `.def`, links with `LINK32` under Wine and fixes the header.
Structure layouts come from bindgen over the DDK headers in the kit: nothing from the kits
is committed.

`drivers/crime/build.sh` builds `crime.sys` and `drivers/crime-dll/build.sh` `crime.dll`. Setup installs both from the OEM disk: the loader runs `crime.sys` under its own
identifier `SGI-CRIME`, which the stage's display node reports, and the display entry in `txtsetup.oem` makes the installed service. The keyboard and mouse driver is `drivers/macekbd`
(`macekbd.sys`, its own service for the nodes `SGI-MACE-KEYB` and `SGI-MACEM`, so no stock file is replaced).

## Booting from a SCSI disk

The disk is the one Setup makes (`o2-setup`, and `o2-16-setup`, `o2-32-setup` and `o2-server-setup` for the other answer sets): stock `aic78xx.sys` asked for by name, our HAL as the OEM HAL,
no hive or file edited afterwards. The O2 model accepts no PCI card beyond its two AIC-7880s, so `symc810.sys` cannot be tried on an `lsi53c810`. The earlier spike's scripts
(`scsi-boot-disk.sh`, `hive-start.py`, `guest-patch.sh`) edited a hive in place and are gone.
It needs the O2 model's scatter-gather fix (QEMU `aic-sg-20261123`) and, for devarc's 65 MHz GBE pixel clock, the lazy GBE line counter (`sgi-origami-o2-unified-20261122` at `738ace99c6e` or later).
Keys and mouse go in with the monitor's `sendkey` and `mouse_move`; the logon screen takes `ctrl-alt-delete` and `ret`.

The stage's tree (both front-ends) describes the MACE Ethernet as a `MACE-EC` network controller. The PROM-carried layer puts the PROM's `eaddr` in it as a six-byte block when
the ID chip read gave a valid address; the stand-alone stage puts none (it has neither the PROM nor a one-wire reader), and `macenet` then asks the HAL for `eaddr`. A user's
`NetworkAddress` always wins. `NdisMQueryAdapterResources` returns c00000bb for this adapter, so `macenet` reads the node's "Configuration Data" from the hardware description in the registry; `o2-net-node` checks that route.

## Guest tests

Wide registers: the HAL and the MACE drivers read the CRIME ID at start-up and follow the byte order it shows (reversed on QEMU's O2 model). The HAL prints which on UART 1 after its banner.

The smoke driver (`ip32/smoke`) is a test driver: no answer set installs it and it is never in a ship build. On a Setup-made disk, install it in the guest with its own INF
(`rundll32 setupapi,InstallHinfSection DefaultInstall 128 <path>\oemsetup.inf`, which copies `smoke.sys` as `w2smoke.sys` and adds the demand-start service `w2smoke`),
then `net start w2smoke`. `Marker` and `Exception` under `Services\w2smoke` say whether `DriverEntry` ran and the exception unwound; read them from the stopped disk's SYSTEM hive
(`hivexsh`, `cd \ControlSet001\Services\w2smoke`, `lsval`). `python3 -m unittest` in `ip32/smoke` checks the INF against the driver's source. Not run on the O2: the driver last ran on QEMU
`magnum` as a spike, and the INF has not been through setupapi on a guest.
