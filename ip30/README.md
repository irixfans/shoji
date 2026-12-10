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
devarc with its `ip30` feature.

This HAL began as a copy of `ip27/hal`, the Origin 200's, with the Hub and the wired TLB entry taken out: every Octane device sits inside KSEG1, so a device pointer is `0xa0000000 | physical`.

## Setup

`setup/` is the answer set for unattended NT 4.0 Setup, in the shape of `ip35/setup`: the HAL as `OCTANT.DLL` under the OEM computer ids
`SGI_IP30` and `SGI_IP30_MP` (`winnt.sif` picks the uniprocessor one), and `ioc3kbd` installed from the CD under its own name for the nodes the stage
names `SGI-IOC3-KEYB` and `SGI-IOC3M`. The stage's tree carries no stand-in: a started IMPACT or VPro head is a node under its own identifier
(`SGI-MGRAS`, `SGI-ODSY`), and QEMU's VGA fixture is the retail `S3` for stock `vga.sys`. Setup has an entry for the VGA fixture only; the heads have none
yet, and no guest has run this set. The checks are `octane-setup` and `octane2-setup`; `tools/bootcheck/boot` has no case for them (nor for `octane-mp-desktop`) yet.

## Build and test

```sh
tools/toolchain/ctr $W sh /src/ip30/test.sh          # host unit tests
tools/toolchain/ctr $W sh /src/ip30/build.sh hal     # $W/out/hal/hal.dll
(cd ip30/setup && python3 -m unittest test_setup)    # the answer set
```

## What it covers

Phase 0 of `HalInitSystem` over the onboard Bridge (widget 15), HEART's counter as the calibration reference for
Count/Compare, interrupt dispatch from HEART's level 0 (a Bridge pin raises HEART vector `8 + pin`), coherent
DMA through the Bridge's direct map, PCI configuration and resource assignment through the Bridge's device
windows, the IOC3's UART as console and its DS1687 as the calendar clock and as the store of the other PROM variables (`bootvars.rs`, layout revision 7 with the PROM's checksum). The PCI module and a one-slot PCI adapter as PCI buses 1 and 2: their own Bridge, windows and interrupt vectors (0 to 7, below the onboard Bridge's 8 to 15). A second processor: the stage parks it
on its restart block, `HalStartNextProcessor` releases it, and HEART's per-processor masks carry the IPIs (bit 46 + n).
No two-processor boot has reached the desktop yet: the first run stopped with STOP 0xA, the stop the Origin HALs
show rarely and for which no HAL cause was found.

## What it does not cover yet

- Restart: the HAL sets HEART's cold-reset bit as Linux does (software expectation) and QEMU's model resets the machine on it (qemu `8b351c25dc7`). What a real cold reset restarts, and whether IRIX's reboot uses the bit, are unknown. Not run. `HalReturnToFirmware` restarts for Restart, Reboot and InteractiveMode and halts (the shutdown line, then Status 0) for the rest.
- First-boot protection of the serial ports is untried. The stage lists both IOC3 UARTs as serial nodes at BAR0-relative addresses (A the console, B the one `ioc3ser` takes), the HAL reports both ranges and stores port A in `KdComPortInUse` when the kernel debugger initialises it, but no guest has shown what stock `Serial` does with them (design probe P). `ioc3ser` claims port B without an override, so installing it on the Octane needs its `HAL_REPORTED` set; Setup does not install it here.
- HEART's other interrupt levels and the timer on IP5.
- A boot disk or a display on the PCI module or the adapter: the stage finds their Bridges and cards but sets nothing
  up on them (the ISP1040 boot disk and the display fixture are the onboard Bridge's, the fixture being QEMU's VGA card
  in its slot 5, which no Octane has). The module is PCI bus 1 (widget 13, slots 1 to 3 as devices 1 to 3, inferred) and
  a one-slot adapter (widgets 9 to 12, device 1) the next bus; whether devices 0 and 4 to 7 answer is unknown, so a card
  there is refused. At most two expansions. Host-tested only: no guest has run a card behind either.
- Boot variables in the flash PDS (`OSLoader`, `OSLoadFilename`, `OSLoadPartition`, `OSLoadOptions`, `SystemPartition`, `fastfan`): the flash write sequence is unknown, so the HAL refuses them. `dbaud` (the PROM's valid-rate list is unread) and `os_type` are refused too. `eaddr` reads the IOC3's one-wire ID part (Skip ROM, Read Memory at 0, CRC-8 and the page's CRC-16 checked, two tries) and is read-only; a part that does not answer gives an I/O error. Whether the stock PROM spells the variable `xx:xx:xx:xx:xx:xx` is unknown here (the O2 PROM does).
- The IOC3's Ethernet, graphics boards (ImpactSR, VPro), audio.
