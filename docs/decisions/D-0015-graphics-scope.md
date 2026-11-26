# D-0015: Graphics scope: framebuf.dll everywhere, no accelerated 2D, deferred microcode, no O2 module photograph

- Date: 2026-11-23
- Decided by: owner (replan rulings 20, 21, 22 and 23)
- Status: in force

## Context

Open questions about 2D acceleration, InfiniteReality microcode, uncached-accelerated frame-buffer entries on IP27 and photographing the O2 CPU module.

## Decision

Stock `framebuf.dll` with a shadow push for every head (20). InfiniteReality microcode: the model does not run it, a driver may load it as IRIX does, and the board is deferred (21). Uncached-accelerated entries are skipped because the emulator models no caches (22). The module photograph is deferred, since the goal is hardware-authentic models, not running on hardware (23).

## Alternatives rejected

Our own display DLL; testing uncached entries.

## Consequences

Each big-iron board is a shadow buffer with a refresher. The STOP-screen requirement on every head was added later with the big-iron design.

## Links

- [big-iron-graphics](../designs/big-iron-graphics.md)
- [replan section 10.1](../plans/replan.md)
