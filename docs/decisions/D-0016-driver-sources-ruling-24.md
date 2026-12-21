# D-0016: Driver sources (ruling 24): our RE repositories first, then independent sources, never the emulator models

- Date: 2026-11-24
- Decided by: owner (replan ruling 24)
- Status: in force

## Context

A driver written from our own emulator model would only model the model. The the reverse-engineering effort effort keeps reviewed reverse-engineering repositories (chips, kona, odsy, crime, gr2, gr4 and others).

## Decision

First reference for any chip is those repositories. Where they lack a chip, request the reverse engineering there. Beyond them: BSD drivers (adaptable with attribution), Linux (facts only), SGI and third-party shipped IRIX drivers (behaviour only, never copied), vendor datasheets and PROM behaviour. QEMU and iris are test benches. When a driver written from an independent source disagrees with a model, the model is checked and fixed.

## Alternatives rejected

Deriving behaviour from the models; copying IRIX code.

## Consequences

`macenet` came from the MACE specification, OpenBSD and Linux; `usbohci` was checked against the USB 2.0 and HID texts. The numbered RE requests exist because of this rule.

## Links

- [replan section 10.1](../plans/replan.md)
- [AGENTS.md, Sources](../../AGENTS.md)
