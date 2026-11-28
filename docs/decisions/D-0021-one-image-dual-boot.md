# D-0021: Dual-boot is one PROM image, never two full copies; LZMA or better; the BaseIO monitor stays in the big-endian half

- Date: 2026-11-25
- Decided by: owner (authentic-firmware section 11.6, items 2 and 3, and the direction in section 11)
- Status: in force for the Indy, O2 and Octane; on the machines whose PROM is reflashed in place (Origins and IP35 family) it was set aside by [D-0031](D-0031-two-firmwares-alpha-style.md) and its one-image rule returns with the amendment of 2026-11-27 (the same source built twice, compressed); its rule that the little-endian half carries no base I/O monitor is gone: the second amendment of 2026-11-27 makes the little-endian half carry its own, compiled; nothing built

## Context

The owner wants one PROM that starts IRIX (big-endian) or NT (little-endian) on every platform where we rebuild the PROM. A little-endian build cannot be the same binary as the big-endian build.

## Decision

One image holds a byte-order-neutral entry, the big-endian build and the little-endian build with the ARC layer, each stored compressed and expanded by the copy-to-RAM step the PROM already makes. Codec is LZMA or better. The nested base I/O monitor stays in the big-endian half, and the little-endian half carries none, because the ARC layer is NT's menu and offers Start IRIX. Two builds sharing what they can is intended. Storing two full uncompressed copies is ruled out.

## Alternatives rejected

Two full copies; one binary with runtime byte-order accessors (would no longer match SGI's request traces); a delta of the little-endian build against the big-endian one (measured saving 17 percent on the O2).

## Consequences

Measured sizes: O2 about 368 KB of 524,288 with deflate; IP27 about 738 KB of 917,504 with LZMA and no monitor in the little-endian half (deflate misses by 7 KB); IP35 fits with either; IP24 fits only with LZMA and a big-endian half linked to run from RAM, or a larger chip. No decoder, boot block or packed image has been built.

## Links

- [authentic-firmware section 11](../designs/authentic-firmware.md)
- [prom-rebuilds](../plans/prom-rebuilds.md)
