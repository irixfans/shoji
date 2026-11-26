# D-0009: Reading the shipped IP35 setmodebits writer and the IP27 and IP35 reset paths is approved

- Date: 2026-11-23
- Decided by: owner (replan ruling 10)
- Status: done; its answers are partial

## Context

Nobody knew which agent drives the Origin CPUs' mode bits at reset, and no emulator latch should be written ahead of the answer.

## Decision

Trace the shipped binaries. Results go into the chips repository with grades.

## Alternatives rejected

Waiting for a physical read on real hardware.

## Consequences

The trace left the Origin source unknown: replay of the flash word at `+0x64` is inferred, a board strap is disfavoured but not excluded. Open questions are authentic-firmware requests RE-6 to RE-9.

## Links

- [byte-order-reset-ip27-ip35](../research/byte-order-reset-ip27-ip35.md)
- [authentic-firmware section 7](../designs/authentic-firmware.md)
