# ip35

The NT 4.0 platform layer for the SGI Origin 300 (IP35 software platform, IP45 board, R14000), the
first IP35 machine of [the design](../docs/designs/ip35-nt-platform.md). All Rust, `no_std`, built with
the toolchain in `tools/toolchain`.

| Crate | What |
|---|---|
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports |

The chips are crates of their own: `crates/bedrock` (the node controller's register map and its byte-order
rule), `crates/bridge` (the XBridge heads use its register map and lane rules), `crates/ioc3`, `crates/m48t35`
and `crates/mmio`. The firmware stage is devarc with its `ip35` feature.

This HAL began as a copy of `ip27/hal`, the Origin 200's, and keeps its module split so the two stay easy
to compare; the logic that does not depend on the node controller (cache sweeps, DMA, the window allocator,
the exports) is the same code until it moves into shared crates.

## Build and test

```sh
tools/toolchain/ctr $W sh /src/ip35/test.sh          # host unit tests
tools/toolchain/ctr $W sh /src/ip35/build.sh hal     # $W/out/hal/hal.dll
```

## What it covers

Phase 0 of `HalInitSystem` over both XBridge heads (head E, widget 14: the option slots NT sees as PCI bus 0;
head F, widget 15: the IO-8's IOC3, ISP12160 and OHCI, PCI bus 1 for configuration reads and address translation), one wired even-odd TLB pair that maps both small
windows, FrameMask (also on the second processor), a second processor on the other Bedrock interface (IPIs and masks through the node-named registers), the Count/Compare clock calibrated against the Bedrock real-time counter, interrupt
dispatch from the Bedrock's first pending bank, coherent DMA through head E's direct map, PCI configuration
and resource assignment through head E's device windows, the IOC3's UART as console and its M48T35 clock (the IOC4's clock too),
and the node's local reset for a restart.

## What it does not cover yet

- Head E's interrupts without QEMU an earlier change: the base `origin300` wired none, so `ql10wnt` waited for a command that
  completed but never interrupted. The drivers here poll the Cad Duo's keyboard, so its own interrupt (INTB, level not routed) is unused.
- Device interrupts on the second processor (they are enabled for the first only), more than two processors, and an IPI or load test.
- IOC3 devices on head F beyond polled drivers: `ioc3ser.sys` and `ioc3kbd.sys` find the IOC3 on bus 1, but its interrupt is not routed and the
  Origin 300's IO-8 has no PS/2 ports. The keyboard is a Cad Duo (an IOC3 card with PS/2 ports) in head E's option slot, which is PCI bus 0: the
  stage sets up its BAR and window, the HAL's bus 0 code serves it unchanged and `ioc3kbd.sys` takes it. No resource assignment for bus 1.
- The PIC family (Origin 350, Tezro, Onyx 350): a platform block of version 5 (board kind 6) names the PIC widget. Phase 0 checks both heads, routes their pins through `crates/pic`, takes the IOC4's BAR0 from head 0, maps UART 0 and prints the banner there; configuration cycles, device windows and slot assignment go through `bridge::pci`'s PIC head. The IOC4's calendar clock is read through the same M48T35 code as the IOC3's (BAR0 + `0x87ff8`, byte lane xor 3, year base 1968). The IOC4's interrupt mask and divisor, a head in PCI-X mode, slot assignment on head 1 and big BARs are not written. The stage's Origin 350 front-end writes the block, and the HAL has run on QEMU's `origin350` to a logged-in desktop (`origin350-prom-desktop`, QEMU an earlier change); nothing ran on a machine. The Origin 3000 is not covered. The Fuel (`Board::Fuel`, platform block board kind 5) runs on the same HAL: the onboard head's pins are routed (Hub levels 24 to 31, bus 1) for `ql12160.sys`.

## Setup answer sets

Each `ip35/setup-*` directory is one machine's unattended Setup: `winnt.sif`, `txtsetup.oem`, a `manifest.toml` of what goes on the OEM tree and an `installed.toml` of what the finished disk must hold. The drivers install under their own service names from the OEM disk "SGI Windows NT Drivers"; no Microsoft file is replaced.

| Directory | Machine and kernel | Beyond the board's disk, keyboard and HAL |
|---|---|---|
| `setup`, `setup-server` | Origin 300, multiprocessor, Cad Duo | the Cad Duo's IOC3 keyboard |
| `setup-origin300-usb` | Origin 300, multiprocessor, no Cad Duo | `usbohci.sys` on the IO-8's OpenHCI controller, `ioc3ser.sys`, a Cirrus CL-GD5446 console |
| `setup-origin350`, `setup-tezro`, `setup-onyx350` (and `-server`) | PIC boards, multiprocessor | `bcm570x.sys`, `ioc4ser.sys` |
| `setup-origin350-up`, `setup-tezro-up`, `setup-onyx350-up` | PIC boards, uniprocessor | the same; the desktop, net and serial checks boot these |
| `setup-onyx350-audio-up` | `setup-onyx350-up` for an Onyx 350 with a DM8 option board in head 1 | `ice1724.sys` and `ice1724.dll`, installed from `cmdlines.txt` by `drivers/ice1724/unattend.inf` |
| `setup-fuel` | Fuel, uniprocessor | `ioc3ser.sys` |
| `setup-fuel-isp` | `setup-fuel` for a Fuel with an ISP1040 option card in head E | the CD's own `ql10wnt.sys`, named `RETAIL`, beside `ql12160.sys` |
| `setup-fuel-audio` | `setup-fuel` for a Fuel with a DM8 option board in head E | `ice1724.sys` and `ice1724.dll`, installed from `cmdlines.txt` by `drivers/ice1724/unattend.inf` |
| `setup-fuel-usb` | `setup-fuel` with the USB controller as the input | `usbohci.sys` on the Fuel's OpenHCI controller (head F device 5) in place of `ioc3kbd.sys`; the stage is built with `usb-input` |
| `setup-tezro-usb` | `setup-tezro-up` with a NEC USB card as the input | `usbohci.sys` on the card's OpenHCI functions in place of `ioc4kbd.sys` (no `usbehci.sys`, as `setup-origin350-usb`); the stage is built with `usb-input` |
| `setup-fuel-vpro`, `setup-tezro-vpro-up`, `setup-onyx350-vpro-up` | the same boards with a V12 | `odsy.sys`, `odsy.dll` and `odsygl.dll` as an OEM display entry on a second OEM disk (`sgiodsy.tag`) |
| `setup-onyx350-kona-up` | `setup-onyx350-up` for an Onyx 350 with an InfiniteReality4 pipe at widget 10 | `kona.sys` and `kona.dll` as the OEM display in place of the Cirrus card's `vga.sys`; the stage is built with `kona-display` |

The headless Origin 300, Origin 350, Tezro and Onyx 350 have a Cirrus CL-GD5446 card as their console. The CD's own `cirrus.sys` keeps no mode for that chip, so the stage names every PCI display `S3`, the entry that loads the CD's `vga.sys` (`stage_nodes::DISPLAY_NAME`). `tools/bootcheck/boot` holds the checks that install and boot each set.
