# D-0024: The O2 mode-PROM channel extends sdz-mods' own firmware and board; its licence is treated as fine

- Date: 2026-11-26
- Decided by: owner, relayed by the maintainer
- Status: in force; policy only, not a grant from sdz

## Context

On the O2 nothing in software can change the CPU's byte order. The sdz-mods emulator replaces the R5000-class module's serial mode PROM and can send a big- or little-endian stream, but only when a person talks to its USB port. Its repository carries no licence.

## Decision

Leverage sdz-mods directly: extend its firmware and board with two stored profiles and a serial link from the O2, so `setenv` of the OS-choice variable selects the profile and triggers a power cycle. Attribute sdz-mods in the extended files and the README. One message asking sdz to confirm permission costs little and is how an upstream merge would start.

## Alternatives rejected

A clean-room replacement of the emulator.

## Consequences

Phase 1 works with the stock emulator (a message and a manual switch). Phase 2 needs a new board revision. It covers R5000-class modules and not the R10000 or R12000. Nothing was built, flashed or measured.

## Links

- [authentic-firmware 11.8](../designs/authentic-firmware.md)
- [o2-mode-bits-sdz-mods](../research/o2-mode-bits-sdz-mods.md)
