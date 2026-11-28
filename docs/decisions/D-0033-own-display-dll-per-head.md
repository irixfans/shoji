# D-0033: Our own NT display driver DLL for every SGI head, on one shared platform

- Date: 2026-11-27
- Decided by: owner
- Status: in force; amends D-0015 (replan ruling 20); nothing built

## Context

Ruling 20 kept stock `framebuf.dll` with a shadow push on every head. The graphics design showed what that costs: the push writes every pixel over uncached buses (newport.sys sends one word per pixel), no head can use its drawing engine, and the NT 4.0 MIPS CD already ships six accelerated display DLLs (`cirrus`, `jzvxl484`, `mga`, `s3`, `tga`, `weitekp9`).

## Decision

Each SGI head gets its own display driver DLL, built on one shared platform: a shared crate holding the display driver interface glue, the cached mirror of the screen and the dirty-rectangle push, with one module per head that does what that head's engine does well and punts the rest. The heads are not separate one-off drivers. The RAD4 stays on `framebuf.dll` (its pixels are CPU-addressable and its engine is unidentified).

## Alternatives rejected

Keeping `framebuf.dll` everywhere (ruling 20); one hand-written DLL per head with no shared code.

## Consequences

Ruling 20 is superseded; rulings 21 to 23 stand. The miniports lose their refresher timers. [graphics](../designs/graphics.md) holds the layers, the order of work and the proofs. The names are in [D-0037](D-0037-graphics-driver-names.md).

## Links

- [graphics](../designs/graphics.md)
- [D-0015](D-0015-graphics-scope.md)
- [replan section 10.1](../plans/replan.md)
