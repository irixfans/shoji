# D-0029: The multiprocessor STOP 0x3B is a win32k start-up race, not a HAL fault; no HAL change was made

- Date: 2026-11-25
- Decided by: maintainer's call, on the Origin 200 notebook evidence
- Status: in force; the cause is inferred

## Context

Under single-threaded QEMU the two-processor Origin 200 stopped with 0x3B about 65 seconds in (29 of 32 boots), after the desktop was drawn and before Begin Logon. Under MTTCG it happened about 1 in 64 at host load 200.

## Decision

Root cause: a NULL read in `win32k.sys` while winlogon creates its first desktop. The raw input thread must be queued on win32k's lock before winlogon drops it. The kernel gives that thread to the other, idle, processor with no interrupt, so on QEMU it may not be running in the window. Nothing the HAL does is on the path (no IPI, no shootdown, and the shipped multiprocessor HALs idle the same way). No HAL change. The launcher and every check stay on MTTCG.

## Alternatives rejected

Making processor 0 run in the window (needs emulator-specific behaviour or a change to `win32k.sys`); MTTCG campaigns with no change to measure.

## Consequences

Single-threaded 32 of 32 cannot be met in the HAL. Unverified: the cause itself (one gdb stop on processor 1 passed 8 of 8, which fits but does not prove it). The separate STOP 0xA is settled by [D-0040](D-0040-stop-a-image-mapping-race.md).

## Update 2026-11-28

On the two-node Origin 2000 with trunk QEMU, single-threaded runs stopped with 0x3B in 5 of 6 boots (and 5 of 6 with `-icount`), and MTTCG passed 6 of 6. No HAL change was made. See the [notebook entry](../notebooks/origint.md).

## Links

- [origint notebook 2026-11-25](../notebooks/origint.md)
