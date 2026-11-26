# D-0030: IP35 PIC machines: build on rule R as an approximation, ship QLogic's public ISP12160 firmware, one HAL for XBridge and PIC

- Date: 2026-11-25
- Decided by: owner (ip35 design section 13, items 1, 3, 6 and 8)
- Status: in force; the PIC machines are designed, not built

## Context

The PIC machines (Origin 350, Onyx 350, Tezro) have no little-endian specification. The ISP12160 needs microcode a stock driver loads.

## Decision

Build stage 3 on rule R now, as an approximation, with the reverse engineering that could confirm it as soon as possible; the PIC machines are emulator-only like the Octane until RE-1 and RE-2 change the rating. Ship the BSD-licensed `qlogic/12160.bin` (version 10.04.42) from linux-firmware with its notice, not IRIX's image. Conventional PCI first, with the HAL reading widget status bit 33 and refusing DMA it cannot place. One HAL for the XBridge and PIC families, named like the PROM (`ip35`), with a model id per board.

## Alternatives rejected

Waiting for a specification; using IRIX's microcode; PCI-X in the first stage.

## Consequences

Open leans: the order within stage 3 (Origin 350 and one-processor Tezro first), whether the IOC4 ATA channel stays out, names (D-0028), and a physical read (none proposed).

## Links

- [ip35 design section 13](../designs/ip35-nt-platform.md)
