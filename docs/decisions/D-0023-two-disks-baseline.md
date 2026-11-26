# D-0023: Disks: two disks (one per OS) is the baseline; an NT disk inside the SGI volume header is the stretch goal

- Date: 2026-11-25, window placement 2026-11-26
- Decided by: owner (authentic-firmware 11.6 item 4; setup-media-and-disks section 8)
- Status: in force; the stretch goal is designed, not built

## Context

The stock PROM reads only SGI volume headers, NT needs an MBR, and both use sector 0. A hybrid sector 0 collides on the disk signature, three of four partition entries and the label's checksum.

## Decision

Two disks first, with a HAL guard so NT never writes a label disk. The stretch goal puts a complete, position-independent NT disk image inside the SGI label, as a RAW partition (chosen now) or as a volume-directory file (explored, promoted only if measurements on the shipped IRIX tools pass).

## Alternatives rejected

A hybrid sector 0.

## Consequences

With a label disk and an NT disk the kernel's disk matching runs for the first time (as read, not run). The window needs a HAL and a layer that report the label's signature word.

## Links

- [setup-media-and-disks section 4](../designs/setup-media-and-disks.md)
- [authentic-firmware 11.6](../designs/authentic-firmware.md)
