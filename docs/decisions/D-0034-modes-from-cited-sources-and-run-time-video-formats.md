# D-0034: Modes come from cited sources and from SGI's video format files read at run time

- Date: 2026-11-27
- Decided by: owner
- Status: in force; extends D-0015 (replan ruling 21); nothing built

## Context

The PROM leaves each head in one mode. Offering other resolutions needs timing tables. Published sources give them for the O2's GBE; SGI ships them as data files (video formats) on the IRIX media for IMPACT and VPro, and in kernel data for Express.

## Decision

A head offers only modes it can set from cited sources. SGI's video format files are read from the user's own IRIX media at run time, like microcode, and are never shipped or committed: ruling 21 covers them. The the reverse-engineering effort effort does the reverse engineering of the formats. Every head keeps the PROM's mode as the boot mode the HAL's text uses.

## Alternatives rejected

Shipping SGI's format tables; offering only the PROM's mode everywhere.

## Consequences

The Newport first gains colour depths (a per-window mapper setting) and keeps the PROM's timing; Express has none beyond its monitor code's. The O2 gains GBE timing from published sources. IMPACT and VPro gain new resolutions after the format files are decoded (requests in [graphics section 10](../designs/graphics.md#10-unknowns-and-requests)). Disk preparation copies the files into the NT disk, as it does the microcode.

## Links

- [graphics section 3.3](../designs/graphics.md#33-modes-without-the-proms-mode)
- [big-iron-graphics section 7](../designs/big-iron-graphics.md#7-cross-family-decisions)
- [replan section 10.1](../plans/replan.md)
