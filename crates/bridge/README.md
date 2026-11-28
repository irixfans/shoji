# bridge

The Origin Bridge, XIO to PCI: its registers, the PCI device windows, configuration space, interrupt pins, and the resource assignment the HAL does for NT (`HalGetBusData`, `HalAssignSlotResources`, `HalTranslateBusAddress`). It also covers the RAD4 route, a Hub big window onto a BAR too large for a device window, and the translated DMA window: the 128 internal translation entries, which the HAL uses as map registers for pages the 2 GiB direct map does not reach (node 1's RAM on a two-node Origin 2000).

**Hardware.** The Bridge on the Origin 200 node board, at widget 8, with the Origin 200's cards in its device slots (among them the IOC3 and the ISP1040). The Origin 2000's XIO PCI carrier would take a second Bridge; that is not run. The HAL banner reads Bridge `0x4c00206d` on QEMU's Origin 200 model (model-reported; revision not established).

**Unsure.**
- A PIC head (`Slots.head`, `Windows::pic`) goes through the `pic` crate; its facts and unknowns are in that README. Big BARs are not supported on a PIC head.
- Register and configuration lane rules for a little-endian CPU are QEMU's Bridge little-endian change. The design rates them as approximations or inferred (B1 to B5 in the design).
- Whether a little-endian processor stores a translation entry byte-reversed is not in the Bridge specification; `ATE_STORE_REVERSED` follows QEMU's Bridge (approximation).
- The `spike-model` feature selects the older QEMU spike branch, whose Bridge keeps big-endian lanes.

**Sources.**
- Bridge ASIC specification rev 4.0, read from OCR. Table numbers are not checked against page images.
- The chips repository (`738d9874`).
- OpenBSD, for interrupt pin routing and bus levels (software expectation).
- The stock NT 4.0 port libraries, for the address-space contract of `HalTranslateBusAddress` (see the [replan](../../docs/plans/replan.md), section 3.1).

**Build and test.** `tools/build -w DIR check` runs the host tests. The spike variant runs with `--features bridge/spike-model,ioc3/spike-model`, as the check script does.

**Design and notes.** [OrigiNT design](../../docs/designs/origint-nt-platform.md), sections 2, 4.3 and 4.8. Notebook: [origint](../../docs/notebooks/origint.md), 2026-11-24. Design 4.8 still says Hub big windows are unused; the RAD4 route is in the notebook, not yet in that section.
