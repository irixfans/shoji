# D-0013: The Octane is an emulator-only target

- Date: 2026-11-23
- Decided by: owner (replan ruling 15)
- Status: in force

## Context

Octane RAM starts at `0x20000000` with a 16 KiB window at 0, and NT needs RAM at physical 0 and at 6 MiB. The byte-order source is unknown. No faithful route exists.

## Decision

Accept the Octane as emulator-only under QEMU's HEART low-memory bank wrap and byte-order restart (QEMU commit `e5dd758b28e`, merged). Report it as emulator-only everywhere.

## Alternatives rejected

Finding a HEART specification first; declaring the Octane out of scope.

## Consequences

The port runs NT to the desktop on QEMU's `octane` and `octane2`. Rebuild steps 1 to 3 still apply and are authentic. The latch and the alias stay declared.

## Links

- [octane design](../designs/octane-nt-platform.md)
- [octane notebook](../notebooks/octane.md)
