# hal-common

What every shoji HAL shares. It holds:

- `EXPORT_NAMES`, the 69 HAL exports NT 4.0 MIPS imports, in ordinal order. A test checks the list
  against `hal.def`.
- `irql_table` and `irql_mask`, built from a board's map of the eight Cause lines to IRQLs. The
  kernel reads them through the processor control region.
- `clock`: Count/Compare arithmetic, the stall scale and a 64-bit performance counter.
- `dma`: the physical run behind a virtual address, for `IoMapTransfer` on scatter/gather masters
  that have no map registers.
- `private`: the HAL's private interface for XIO display boards (link reset, widget DMA address, widget
  interrupt, post-driver record), each with a class number and a default that provides nothing.
- `resources`: the CM_RESOURCE_LIST a HAL passes to `IoReportHalResourceUsage` for the ranges it owns (UART
  blocks), built as words and unit tested.
- `target` (bare-metal builds only): the processor control region address, a `KeBugCheckEx` wrapper,
  `report_hal_name` and `report_hal_resources`, a by-value `LARGE_INTEGER`, and the `stubs!` macro for exports not built yet.

## Hardware

Every shoji HAL: `windy` (Indy and Indigo2), `windo2` (O2), `origint` (Origin 200 and 2000) and
`ip35` (Origin 300). The crate has no chip code. The clock functions take the Count rate from the
board.

## Sources

The 69 exports are the shipped HAL's set, as the [origint design](../../docs/designs/origint-nt-platform.md)
records it. The IRQL tables follow the kernel's processor control region layout, as the code
comments describe it. The crate does not carry the kernel's layout itself.

## Build and test

`tools/build host-tests`. The tests check the export list against `hal.def`, the IRQL tables against a
sample line map, the clock arithmetic and the DMA runs.

Design: [origint section 4.7](../../docs/designs/origint-nt-platform.md#4-7-dma-and-coherence) for
DMA. Notebook: [shared, 2026-11-23](../../docs/notebooks/shared.md#2026-11-23).
