# D-0012: Origin firmware: rebuild the IP27 CPU PROM first, the IO6 PROM after; the rebuilt PROM elects the boot CPU

- Date: 2026-11-23
- Decided by: owner (replan rulings 13 and 14)
- Status: in force as amended

## Context

Origin firmware has two images (the CPU PROM and the nested base I/O PROM). Boot-master election and node numbering are firmware duties on real machines.

## Decision

Rebuild the IP27 CPU PROM first and the IO6 PROM after. The rebuilt PROM numbers the nodes and elects the boot CPU. The HAL consumes the result. Amended 2026-11-26 (ruling 27): the rebuilds come after the chain loader.

## Alternatives rejected

Doing both images together; leaving election to the HAL.

## Consequences

The IP27 rebuild is identical to stock through slice 5 and to the last CPU PROM console line in slice 6. Flash space is nearly spent, which binds the base I/O image's size. In the meantime the ntarc `ip27` stage does the election-equivalent work for the emulator.

## Links

- [prom-rebuilds](../plans/prom-rebuilds.md)
- [replan section 4.3](../plans/replan.md)
- [prom notebook](../notebooks/prom.md)
