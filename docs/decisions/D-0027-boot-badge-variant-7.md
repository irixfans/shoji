# D-0027: The rebuilt PROMs' boot screen carries a period "powered" badge, variant 7

- Date: 2026-11-25 (plaque chosen), 2026-11-26 (variant 7)
- Decided by: owner (variant 7 per the maintainer's brief)
- Status: in force for the design; nothing is built

## Context

Three options were mocked over real screendumps of the rebuilt O2 PROM. Option A, a plaque, was picked, then redone as a late-1990s "powered" mark with no OS names and no "boots ..." line.

## Decision

Variant 7: chrome capitals, SHOJI with a horizon-line chrome face, a swoosh and a "powered" tag, 183 by 79 pixels, 1.73 KB of art data, 3 new palette entries, no plate. The on-screen word is the owner's working name.

## Alternatives rejected

Options B (lattice) and C (rail); variants 1 to 6.

## Consequences

The prom-boot-art design still lists all seven variants as open mockups and does not record this choice, which is an inconsistency to fix when the design is next edited. Not checked on a PROM: fill and blit time and the 1,024 by 768 layout.

## Links

- [prom-boot-art](../designs/prom-boot-art.md)
- [authentic-firmware (boot experience)](../designs/authentic-firmware.md)
