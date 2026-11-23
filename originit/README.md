# originit

The NT 4.0 platform layer for the SGI Origin 200 and Origin 2000 (IP27 software platform,
R10000): a HAL and, later, the drivers NT needs. All Rust, `no_std`, built with the toolchain in
`tools/toolchain`.

| Crate | What |
|---|---|
| `ip27hw` | Every device access (through the KX window), CACHE operation and coprocessor 0 access. The byte-order rules, a hardware backend and a recording backend for host tests |
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports |

Shared with the other ports: `crates/hal-common` (export list, IRQL tables, clock arithmetic and
the target-only helpers) and `crates/nt-bindings` (DDK structures, generated at build time).

## Build and test

Unpack the kits once (`tools/toolchain/extract.sh`, see the top-level README), then, with `W` a
scratch directory and `NT_KITS` the mirror:

```sh
tools/toolchain/ctr $W sh /src/originit/test.sh          # host unit tests
tools/toolchain/ctr $W sh /src/originit/build.sh hal     # $W/out/hal/hal.dll
tools/toolchain/ctr $W python3 -I /src/tools/toolchain/check-hal.py /w/out/hal/hal.dll /w/nt4/MIPS
```

## What milestone 1 covers

Device access through the KX window and wired TLB entry 3 (port I/O pointers for stock
miniports), Hub interrupt tables and dispatch, Count calibration against the Hub real-time
counter, R10000 cache sweeps over both ways, coherent DMA, Bridge device-window allocation and
the calendar clock (BCD, year pivot) and the phase 0 sequence with its banner on the IOC3 UART. Every export milestone 1 does not need
stops the machine with bug check `0x4f524947` ("ORIG") and its ordinal as parameter 1.

Not built yet: the clock and interrupt entry stubs (the entry convention is read from the
kernel at milestone 3), the cache error routine, bus error decoding, environment variables
(the PROM's checksum rule is unread), bus data, `HalAssignSlotResources`, adapters, IPIs.

## Guest run under devarc

Against QEMU's Origin 200 spike branch, which predates the Bridge little-endian change, build
with `FEATURES=spike-model` (Bridge registers at slot offset 4, byte-swapped; the host tests
of `hal` assume the default model, so run only `-p ip27hw` with `--features spike-model`). Copy
`hal.dll` over `\os\winnt40\hal.dll` of the devarc RAM disk (partition 1 starts at sector 32:
`mcopy -i ramdisk.img@@16384`), start it with `devarc/run-qemu.py ip27`, and the console shows
`OrigiNT HAL (IP27): Hub ..., Bridge ... at widget 8, nasid 0, cpu A, Count ... Hz`. The HAL
stops with its own bug check if the Bridge is still in big-endian system mode (Control bit 9):
the stage before it must clear that bit.
