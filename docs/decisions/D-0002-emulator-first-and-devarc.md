# D-0002: Emulators first; devarc is a development-only ARC loader, never shipped

- Date: 2026-11-22 (emulator first), 2026-11-23 (devarc)
- Decided by: owner
- Status: in force; amended 2026-11-27 by [D-0031](D-0031-two-firmwares-alpha-style.md): devarc is not retired. It is kept as the bring-up and diagnostics tool, still never shipped as a route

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
- [devarc README](../../devarc/README.md) (the ARC stage's front-ends moved there from `ntarc/`)
- [devarc README](../../devarc/README.md)
