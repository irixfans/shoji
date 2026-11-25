# ip35

The NT 4.0 platform layer for the SGI Origin 300 (IP35 software platform, IP45 board, R14000), the
first IP35 machine of [the design](../docs/designs/ip35-nt-platform.md). All Rust, `no_std`, built with
the toolchain in `tools/toolchain`.

| Crate | What |
|---|---|
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports |

The chips are crates of their own: `crates/bedrock` (the node controller's register map and its byte-order
rule), `crates/bridge` (the XBridge heads use its register map and lane rules), `crates/ioc3`, `crates/m48t35`
and `crates/mmio`. The firmware stage is `ntarc` with its `ip35` feature.

This HAL began as a copy of `origint/hal`, the Origin 200's, and keeps its module split so the two stay easy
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
and resource assignment through head E's device windows, the IOC3's UART as console and its M48T35 clock,
and the node's local reset for a restart.

## What it does not cover yet

- Head E's interrupts: the model's base `origin300` wires none, so `ql10wnt` waits for a command that
  completes but never interrupts.
- Device interrupts on the second processor (they are enabled for the first only), more than two processors, and an IPI or load test.
- IOC3 devices on head F beyond polled drivers: `ioc3ser.sys` and `ioc3kbd.sys` find the IOC3 on bus 1, but its interrupt is not routed and the
  Origin 300's IO-8 has no PS/2 ports, so a keyboard needs a USB OHCI driver (design 5.2). No resource assignment for bus 1.
- Fuel, Origin 350, Origin 3000 and the PIC family.
