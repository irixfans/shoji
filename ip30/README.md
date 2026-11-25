# ip30

The NT 4.0 platform layer for the SGI Octane and Octane2 (IP30 software platform, R10000 and R12000), the
Octane port of [the design](../docs/designs/octane-nt-platform.md). It runs on QEMU's `octane` and `octane2`
with the emulator-only `x-heart-bank-wrap` and the CPU byte-order restart (QEMU an earlier change) and nowhere else:
no real Octane has RAM at physical 0 or runs little-endian. All Rust, `no_std`, built with the toolchain in
`tools/toolchain`.

| Crate | What |
|---|---|
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports |

The chips are crates of their own: `crates/heart` (register map, interrupt vectors, bank descriptors),
`crates/bridge` (built with its `octane-map` feature: widget windows start at `0x10000000`), `crates/ioc3`,
`crates/ds1687` (the calendar clock) and `crates/mmio` (built with `uncached-xkphys`: the Octane's device
accesses go through plain uncached xkphys, `0x9000...`, not the Origins' `0x9200...`). The firmware stage is
`ntarc` with its `ip30` feature.

This HAL began as a copy of `origint/hal`, the Origin 200's, with the Hub, the wired TLB entry and the second
processor taken out: every Octane device sits inside KSEG1, so a device pointer is `0xa0000000 | physical`.

## Build and test

```sh
tools/toolchain/ctr $W sh /src/ip30/test.sh          # host unit tests
tools/toolchain/ctr $W sh /src/ip30/build.sh hal     # $W/out/hal/hal.dll
```

## What it covers

Phase 0 of `HalInitSystem` over the onboard Bridge (widget 15), HEART's counter as the calibration reference for
Count/Compare, interrupt dispatch from HEART's level 0 (a Bridge pin raises HEART vector `8 + pin`), coherent
DMA through the Bridge's direct map, PCI configuration and resource assignment through the Bridge's device
windows, the IOC3's UART as console and its DS1687 as the calendar clock.

## What it does not cover yet

- Restart: the HAL sets HEART's cold-reset bit as Linux does, but QEMU's model has no such bit, so nothing happens.
- A second processor, HEART's other interrupt levels and the timer on IP5.
- The PCI module (a second Bridge at widget 13) and the one-slot PCI adapter. The display fixture is QEMU's VGA
  card in the onboard Bridge's slot 5, which no Octane has.
- Boot variables: `HalGetEnvironmentVariable` reports none and the stage keeps the environment in RAM.
- The IOC3's Ethernet, graphics boards (ImpactSR, VPro), audio.
