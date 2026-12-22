# D-0005: One ARC identifier per board

- Date: 2026-11-23
- Decided by: owner (replan ruling 3)
- Status: in force

## Context

Setup picks the HAL by matching the ARC root identifier against `[Map.Computer]` in `TXTSETUP.SIF`, and no stock pattern matches an SGI board.

## Decision

One identifier per board: `SGI-IP27` is shared by the Origin 200 and Origin 2000, `SGI-IP22` by the Indy and Indigo2, `SGI-IP32`, `SGI-IP30`, `SGI-IP35`.

Amended 2026-12-21: the firmware names a machine with more than one processor `SGI-IP27_mp`, `SGI-IP30_mp` or `SGI-IP35_mp` (`Tree::add_system`), and each family's `[[hal]]` tables carry both forms, so Setup picks the uniprocessor or multiprocessor kernel and HAL itself instead of every machine of a family getting the multiprocessor kernel. The board identifier is still one per board.

## Alternatives rejected

One identifier per product (separate Origin 200 and 2000 entries).

## Consequences

The same HAL serves every product of a board. The IP35 design adds a model id in the platform block so one HAL serves the XBridge and PIC families (D-0030).

## Links

- [replan section 5 and 10.1](../plans/replan.md)
- [setup-media-and-disks](../designs/setup-media-and-disks.md)
