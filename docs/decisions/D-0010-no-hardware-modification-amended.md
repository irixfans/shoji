# D-0010: No hardware modification; amended to allow socketed or plug-in part swaps, then the sdz mod for both PROMs

- Date: 2026-11-23, amended 2026-11-25 and 2026-11-26
- Decided by: owner (replan ruling 11)
- Status: in force as amended

## Context

Dual-boot on the O2 needs a different mode PROM on the CPU module, and on the Indy a different boot PROM chip. The first ruling forbade any modification, which made the O2 and Indy routes unavailable.

## Decision

Swapping socketed or plug-in parts is allowed: a programmed PROM chip on the Indy, an O2 CPU-module mode-PROM emulator such as the sdz-mods one. Board rework (cutting traces, soldering, desoldering) stays forbidden, except as the next paragraph says.

On 2026-11-26 the owner said to assume we can mod both the Indy's and the O2's PROM the way sdz did. The O2's mode PROM is a soldered eight-pin small-outline part (RE-O2-4, observed), so the O2 route desolders it. The owner accepts that.

## Alternatives rejected

Permitting any modification; keeping the original blanket ban (it named the O2 mode PROM as its example).

## Consequences

The O2 and Indy dual-boot routes are open (D-0021, D-0024). The IP27, IP35 and O2 flash are reflashed by SGI's own tools, so a rebuilt image there is not a hardware change. The sdz-mods research note and the O2 text of authentic-firmware (sections 3.2 and 11.2) point here.

## Links

- [replan section 10.1](../plans/replan.md)
- [authentic-firmware, section 11.2.2 note](../designs/authentic-firmware.md)
- [o2-mode-bits-sdz-mods](../research/o2-mode-bits-sdz-mods.md)
