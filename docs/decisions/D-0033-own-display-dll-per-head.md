# D-0033: Our own NT display driver DLL for every SGI head, on one shared platform

- Date: 2026-11-27
- Decided by: owner
- Status: in force; amends D-0015 (replan ruling 20); nothing built. The amendment of 2026-11-29 is itself amended on 2026-12-17: the RAD4 has no `rad4gl.dll`, and its display DLL is `rad4disp.dll`

## Context

Ruling 20 kept stock `framebuf.dll` with a shadow push on every head. The graphics design showed what that costs: the push writes every pixel over uncached buses (newport.sys sends one word per pixel), no head can use its drawing engine, and the NT 4.0 MIPS CD already ships six accelerated display DLLs (`cirrus`, `jzvxl484`, `mga`, `s3`, `tga`, `weitekp9`).

## Decision

Each SGI head gets its own display driver DLL, built on one shared platform: a shared crate holding the display driver interface glue, the cached mirror of the screen and the dirty-rectangle push, with one module per head that does what that head's engine does well and punts the rest. The heads are not separate one-off drivers. The RAD4 stayed on `framebuf.dll` when this was decided (its pixels are CPU-addressable and its engine is unidentified); the amendment below ends that.

## Alternatives rejected

Keeping `framebuf.dll` everywhere (ruling 20); one hand-written DLL per head with no shared code.

## Consequences

Ruling 20 is superseded; rulings 21 to 23 stand. The miniports lose their refresher timers. [graphics](../designs/graphics.md) holds the layers, the order of work and the proofs. The names are in [D-0037](D-0037-graphics-driver-names.md).

## Amendment, 2026-11-29: the RAD4 is in the run's definition of done

Decided by owner.

1. The RAD4 no longer stays on `framebuf.dll`. The run's definition of done includes a RAD4 display DLL on `gdi-core`, and a `gl-core`-backed OpenGL driver for it, `rad4gl.dll`. The names are [D-0037](D-0037-graphics-driver-names.md)'s pattern; the DLL's own name is still the owner's.
2. The RAD4 has no drawing engine. Its display DLL draws every call on the mirror and pushes the rectangle, so `rad4gl.dll` is `gl-core` with a name and a swap, not a board ICD: it has no geometry or raster back end to drive and no escape stream. [D-0036](D-0036-full-opengl-icd-on-every-head.md)'s exclusion of the RAD4 stands for a hardware ICD.
3. Every head ships on our own display DLL, so stock `framebuf.dll` stays in the tree only as the reference build: the baseline of the card's accesses and the screen hash our DLL has to match run against it, and `rad4.sys` keeps working under it. It is not a shipped configuration.
4. Order of work and proofs stay as [graphics-rad4](../designs/graphics-rad4.md) sets them. The first step is the stock-`framebuf.dll` baseline of its access to the card ([origint notebook](../notebooks/origint.md)), which says what the DLL has to beat.

## Amendment, 2026-12-17: no `rad4gl.dll`; the display DLL is `rad4disp.dll`

Decided by owner (the DLL's name on 2026-12-10, the OpenGL ruling on 2026-12-17).

Items 1 and 2 of the amendment of 2026-11-29 are replaced; items 3 and 4 stand.

1. The RAD4's display DLL is `rad4disp.dll` on `gdi-core` ([D-0037](D-0037-graphics-driver-names.md)'s amendment of the same date), built in `drivers/rad4disp-dll`. That settles "the DLL's own name is still the owner's".
2. There is no `rad4gl.dll`. The RAD4 has no drawing engine, and its OpenGL is NT's own software OpenGL. [D-0036](D-0036-full-opengl-icd-on-every-head.md)'s exclusion of the RAD4 stands, and the definition of done asks for no RAD4 ICD.

## Links

- [graphics](../designs/graphics.md)
- [D-0015](D-0015-graphics-scope.md)
- [replan section 10.1](../plans/replan.md)
