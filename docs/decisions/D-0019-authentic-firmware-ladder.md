# D-0019: Each machine reaches NT by the same four steps: rebuild, little-endian build, ARC layer, hardware latch

- Date: 2026-11-24
- Decided by: design adopted in the replan; the owner's direction is that an invented ARC firmware is the last resort
- Status: in force; the later rung since ruling 27 (D-0020), and the final route on every machine since the amendment of 2026-11-27 to [D-0031](D-0031-two-firmwares-alpha-style.md)

## Context

Every machine reached NT through something SGI's hardware does not have: a patched PROM, an ARC stage at the reset vector, an emulator property that restarts the CPU little-endian.

## Decision

The route is a ladder. Step 1 is a 1:1 Rust rebuild of the stock PROM, proven by device-request traces. Step 2 is the same source built little-endian, with one declared difference per machine. Step 3 is the ARC interface NT needs, layered on top (the ntarc logic, no longer a replacement PROM). Step 4 is a little-endian CPU reached by the hardware's own reset latch, with the emulator modelling the latch. Interim routes stay labelled until their machine's step lands.

## Alternatives rejected

Leaving the ARC stage as a replacement PROM; an invented firmware as the product.

## Consequences

Each machine has a divergence list and a discriminating test per step. The Indy has a real software route at step 4 (the EEPROM and `WR_ST`), the O2's source is a mode ROM software cannot change, and the Origin, Fuel and Octane sources are unknown.

## Links

- [authentic-firmware](../designs/authentic-firmware.md)
- [prom-rust-pipeline](../designs/prom-rust-pipeline.md)
- [prom-rebuilds](../plans/prom-rebuilds.md)
