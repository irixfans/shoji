# D-0015: Graphics scope: framebuf.dll everywhere, no accelerated 2D, deferred microcode, no O2 module photograph

- Date: 2026-11-23, ruling 20 superseded 2026-11-27
- Decided by: owner (replan rulings 20, 21, 22 and 23)
- Status: in force as amended: ruling 20 is superseded by [D-0033](D-0033-own-display-dll-per-head.md); rulings 21 to 23 stand, and ruling 21 also covers SGI's video format files ([D-0034](D-0034-modes-from-cited-sources-and-run-time-video-formats.md))

## Context

Open questions about 2D acceleration, InfiniteReality microcode, uncached-accelerated frame-buffer entries on IP27 and photographing the O2 CPU module.

## Decision

Stock `framebuf.dll` with a shadow push for every head (20). InfiniteReality microcode: the model does not run it, a driver may load it as IRIX does, and the board is deferred (21). Uncached-accelerated entries are skipped because the emulator models no caches (22). The module photograph is deferred, since the goal is hardware-authentic models, not running on hardware (23).

## Alternatives rejected

Our own display DLL (taken up on 2026-11-27, see the amendment); testing uncached entries.

## Consequences

Each big-iron board was a shadow buffer with a refresher. The STOP-screen requirement on every head was added later with the big-iron design.

## Amendment, 2026-11-27

Ruling 20 no longer holds: every head except the RAD4 gets its own display DLL ([D-0033](D-0033-own-display-dll-per-head.md)), with hardware OpenGL ([D-0036](D-0036-full-opengl-icd-on-every-head.md)). Ruling 21 now also covers SGI's video format files ([D-0034](D-0034-modes-from-cited-sources-and-run-time-video-formats.md)). The text above is the original record.

## Links

- [big-iron-graphics](../designs/big-iron-graphics.md)
- [replan section 10.1](../plans/replan.md)
