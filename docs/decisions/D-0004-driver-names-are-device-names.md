# D-0004: Drivers are named for their device, in 8.3 form

- Date: 2026-11-23
- Decided by: owner (replan ruling 2)
- Status: in force, names open to the owner's correction

## Context

Spike drivers were named by port (`originfb`, `originkbd`, `o2kbd`, `wdhpc3`, `seeqhpc3`), and two were one source built twice.

## Decision

Each `.sys` is named for the device or family it drives, as Microsoft named its own (`ql10wnt`, `aic78xx`, `i8042prt`): `rad4`, `gbe`, `newport`, `wd33c93`, `seeq8003`, the `ioc3` family (`ioc3kbd`, `ioc3ser`, `ioc3net`), `ql12160` beside Microsoft's `ql10wnt`. Later additions follow (`macekbd`, `macenet`, `usbohci`).

## Alternatives rejected

A project prefix (`shwd33c93.sys`) and Microsoft-style invented names (`sgiwd.sys`, `sgiisp.sys`).

## Consequences

Keyboard and mouse drivers share one port core (`ps2port`) over chip backends. `originfb` (Bochs VGA) became a test fixture, not a product driver.

## Links

- [replan section 10.1](../plans/replan.md)
- [drivers README](../../drivers/README.md)
