# D-0007: The IP27 HAL patches no NT code; user-mode device mappings are given up

- Date: 2026-11-23 (ruling), 2026-11-24 (built)
- Decided by: owner (replan rulings 5 and 6)
- Status: in force

## Context

The spike IP27 HAL rewrote NT's TLB refill handler and stubbed `KeFillLargeEntryTb`, because NT's 32-bit page-table entries cannot express the uncached I/O attribute widget space needs. The stub depended on fixed addresses in build 1381.

## Decision

The HAL returns AddressSpace 1 from `HalTranslateBusAddress` and backs the pointers with wired TLB entries it writes itself. Because the shipped HALs do the same, this is established practice. The HAL reserves its 32 MiB-aligned virtual range with `MmMapIoSpace` at phase 1. DirectDraw-style user mappings of device memory are given up.

## Alternatives rejected

Keeping the refill patch as an opt-in (kept only as a fallback in the history); a fixed kseg2 range (unverified free); a permanently higher Wired count.

## Consequences

Wired stays 5 on the Origin 200, 6 with a PCI carrier. The `wired` module in `mips-cpu` owns every HAL entry and the transient page-flush entry. The route is observed on all four Origin desktop checks.

## Links

- [replan sections 3 and 10.1](../plans/replan.md)
- [origint design 4.3 and 4.8](../designs/origint-nt-platform.md)
- [origint notebook 2026-11-24](../notebooks/origint.md)
