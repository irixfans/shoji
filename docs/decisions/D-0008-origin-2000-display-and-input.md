# D-0008: Origin 2000 display and input: RAD4 in the XIO PCI carrier, IOC3 PS/2 on an authentic BaseIO

- Date: 2026-11-23
- Decided by: owner (replan rulings 7, 8 and 9)
- Status: in force; built 2026-11-25

## Context

The Origin 2000 has no PCI slot of its own. QEMU already modelled RAD4 and RAD4-KM and the Hub big windows.

## Decision

The display is a RAD4 in the XIO-PCI card cage (the PCI carrier). Input is IOC3 PS/2 on an authentic BaseIO (IO6G). A CADDuo and the RAD4-KM, PsiTech's own Origin 2000 card, are acceptable alternatives. `rad4.sys` is a new miniport, and the HAL aims a Hub big window at BAR2 as IRIX does.

## Alternatives rejected

A PCI shoehorn; extending the QEMU Hub model beyond big-window entry 0 (not needed, the model already allows seven entries).

## Consequences

QEMU's catalogue slots `io2-pci-0` to `io2-pci-2` (QEMU commit `017bd61a8a8`, merged) carry the card. NT sees the carrier's Bridge as PCI bus 1. Both Origin 2000 desktop checks run on a RAD4-KM there.

## Links

- [replan sections 2.5 and 10.1](../plans/replan.md)
- [origint notebook 2026-11-25](../notebooks/origint.md)
