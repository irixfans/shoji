# D-0011: Indy firmware: patch the stock PROM at load time (interim)

- Date: 2026-11-23
- Decided by: owner (replan ruling 12)
- Status: in force as amended by ruling 27 (D-0020); this is the Indy's primary route and it is built

## Context

The stock IP24 PROM tests Config bit 15 first and flips a little-endian CPU back, so a boot shim cannot keep the CPU little-endian.

## Decision

iris patches the hash-pinned stock IP24 5.3 Rev B10 image in memory at load (a reset-path word and a 24-word hook). A big-endian stub on a volume-header disk calls the PROM's own flip routine, and the hook hands the little-endian restart to the ntarc `ip22` layer. Amended 2026-11-26 (ruling 27): the same words are the image of a modified PROM chip, which ruling 11 as amended allows, and iris loads that image as its PROM.

## Alternatives rejected

A Rust rebuild of IP22/IP24 carrying the hook as a declared divergence (kept as the later step 2).

## Consequences

The Indy reaches the desktop in 10 of 10 boots on iris with a restart that keeps a boot variable. iris's sub-word lane mirror is still an approximation. The hook and the stub go when a rebuilt PROM replaces the chip image, which is the later rung.

## Links

- [indy-firmware-handoff](../designs/indy-firmware-handoff.md)
- [authentic-firmware section 3.1](../designs/authentic-firmware.md)
- [windy design section 7](../designs/windy-nt-platform.md)
