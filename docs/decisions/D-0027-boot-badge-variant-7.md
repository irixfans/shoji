# D-0027: The rebuilt PROMs' boot screen carries a period "powered" badge, variant 7

- Date: 2026-11-25 (plaque chosen), 2026-11-26 (variant 7)
- Decided by: owner, 2026-11-26
- Status: in force, amended 2026-11-28 (real logos, glint, and the art in every ship build; not built). Variant 7 is built into the O2 PROM rebuild behind the `boot-art` feature (the Indy rebuild has the switch, off)

## Context

Three options were mocked over real screendumps of the rebuilt O2 PROM. Option A, a plaque, was picked, then redone as a late-1990s "powered" mark with no OS names and no "boots ..." line.

## Decision

Variant 7: chrome capitals, SHOJI with a horizon-line chrome face, a swoosh and a "powered" tag, 183 by 79 pixels, 1.73 KB of art data, 3 new palette entries, no plate. The on-screen word is the owner's working name.

## Alternatives rejected

Options B (lattice) and C (rail); variants 1 to 6.

## Consequences

The prom-boot-art design records this choice; the other six variants stay in it for comparison. Not checked on a PROM: fill and blit time and the 1,024 by 768 layout.

## Links

- [prom-boot-art](../designs/prom-boot-art.md)
- [authentic-firmware (boot experience)](../designs/authentic-firmware.md)

## Amendment 2026-11-28: real logos, the art in every ship build, animated glint

Decided by: owner.

1. Every rebuilt PROM carries our boot artwork. It is not optional, and no machine opts out.
2. Badge 7 shows the real logos, not stand-ins: the classic SGI "tube cube" on the big-endian firmware, and an era-correct Windows NT logo (the NT 4.0-era flag) on the little-endian firmware. Where each mark sits on the badge is for the design to set.
3. Both marks get a procedural chrome glint, palette cycling or a procedural sweep, drawn by code and not stored as frames. It animates only while the PROM already waits (the unpack and the autoboot countdown) and adds no boot delay.
4. Each PROM builds twice. The proof build has no art and is compared with stock. The ship build has it. The art is the one declared divergence from stock.

### Consequences

- The "no SGI marks" default in [prom-boot-art](../designs/prom-boot-art.md#questions-for-the-owner) is replaced by item 2.
- Nothing here is built. The badge on the O2 has neither logo nor glint.
- This record does not clear trademark use of either logo.
