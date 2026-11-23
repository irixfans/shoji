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

## What it covers

Device access through the KX window and wired TLB entry 3 (port-I/O pointers for stock miniports),
Hub interrupt dispatch (IRQL 3 for every Bridge pin, IRQL 7 for the clock, Hub errors and IPIs),
the Count/Compare clock calibrated against the Hub real-time counter, R10000 cache sweeps over both
ways, coherent DMA with a bus-master adapter, PCI configuration data and slot resource assignment
through Bridge device windows, the calendar clock and the phase 0 sequence with its banner on the
IOC3 UART. Every export not built yet stops the machine with bug check `0x4f524947` ("ORIG") and
its ordinal as parameter 1: the adapter-less DMA calls, environment variables (the PROM's checksum
rule is unread).

Not run: the cache-error vector (QEMU models no caches), SMP, the calendar clock on the model.
Known not to work: VideoPort miniports. `videoprt.sys` hands the returned I/O pointer to
`MmGetPhysicalAddress`, which stops the kernel in a page fault; `vga.sys` needs the memory-mapped
refill extension anyway.

## Guest run under devarc

`guest/bigdisk.sh` builds an ISP1040 disk from an installed NT 4.0 MIPS disk, the CD and this HAL
with `ql10wnt.sys` as a boot-start driver, and `guest/run.sh` starts devarc (`ip27`, with feature
`bridge-le` for QEMU's Bridge little-endian mode) on QEMU's Origin 200. With a HAL built with
`FEATURES=trace,tick-log` the console shows the banner, the HAL's bus calls, a `tick` line per
clock interrupt and, with the display drivers removed (`novideo`), STOP `c0000143` for the missing
display driver after the kernel has booted from the SCSI disk.

Against QEMU's Origin 200 spike branch, which predates the Bridge little-endian change, build the
HAL with `FEATURES=spike-model` and devarc without `bridge-le`; stock miniports do not work there
(the model has no natural byte lanes). The host tests of `hal` assume the default model, so run
only `-p ip27hw --features spike-model` for it. The HAL stops with its own bug check if the
Bridge is still in big-endian system mode (Control bit 9): the stage before it must clear that bit.
