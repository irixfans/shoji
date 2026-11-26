# D-0002: Emulators first; devarc is a development-only ARC loader, never shipped

- Date: 2026-11-22 (emulator first), 2026-11-23 (devarc)
- Decided by: owner
- Status: in force; devarc retires machine by machine as ntarc and the PROM rebuilds land

## Context

NT needs an ARC firmware interface no SGI PROM provides. The PROM rebuilds take a long time, and the HALs and drivers could not wait for them.

## Decision

Work starts on QEMU's SGI machines and iris. Real hardware does not drive design until the emulated system works. devarc, a development ARC loader, gives the HALs and drivers an ARC layer in parallel with the PROM rebuild, on the O2 and IP27, and is never shipped. The product ARC layer is the ntarc crate and its per-machine front-ends.

## Alternatives rejected

An invented ARC firmware as the product (kept as the last resort only). Waiting for the PROM rebuild before starting HALs.

## Consequences

Every desktop boot check can run on either stage (`STAGE=devarc` or `STAGE=ntarc`). Interim emulator properties and devarc are labelled scaffolding in every report.

## Links

- [plan.md](../plan.md)
- [replan section 4.1](../plans/replan.md)
- [ntarc README](../../ntarc/README.md)
- [devarc README](../../devarc/README.md)
