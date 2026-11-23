# windo2

The NT 4.0 platform layer for the SGI O2 (IP32, R5000): a HAL and, later, the drivers NT
needs. All Rust, `no_std`, built with the toolchain in `tools/toolchain`.

| Crate | What |
|---|---|
| `o2hw` | Every MMIO access, CACHE operation and coprocessor 0 access. One byte-order rule, a hardware backend and a recording backend for host tests |
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports |
| `ps2` | Scan code set 2 to set 1 translation for the keyboard driver |
| `smoke` | A driver that checks the generated function table by unwinding an exception through it |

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

## Guest tests

Wide registers: the design's rule swaps them (address invariance). The spike QEMU model
(`sgi-origami-o2-le-spike`) keeps the register pattern instead, so for it build with
`FEATURES=wide-native`; the banner's CRIME and MACE values only decode that way.

The smoke driver runs on NT 4.0 under QEMU `magnum`: copy the installed disk to a raw file,
`guest-patch.sh DISK demand` (or `boot`), boot it with `qemu-system-mips64el -M magnum`, wait for
the logon screen, and `guest-patch.sh DISK read` after QEMU exits. `Marker` and `Exception`
in the service key say whether DriverEntry ran and the exception unwound.

Spike-only: the hal feature `pci-io-as-memory` sends PCI I/O ports to a device's memory BAR because
the spike QEMU model has no PCI I/O window. Real hardware has one; drop the feature when the model
gains it. `scsi-boot-disk.sh` builds a SCSI boot disk for a stock miniport (aic78xx today). The o2
model accepts no PCI card beyond its two AIC-7880s, so `symc810.sys` cannot be tried on an
`lsi53c810` yet.
