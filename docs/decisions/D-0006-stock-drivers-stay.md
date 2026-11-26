# D-0006: Stock Microsoft drivers stay where they work

- Date: 2026-11-23
- Decided by: owner (replan ruling 4)
- Status: in force

## Context

Observed: stock `ql10wnt.sys` boots the Origin 200 from its ISP1040, `aic78xx.sys` reads the O2's disk, `i8042prt.sys` drives the Indy's 8042.

## Decision

Microsoft's files stay unedited and stay in use wherever they run. Our drivers cover only chips the CD has no driver for.

## Alternatives rejected

Rust replacements for uniformity.

## Consequences

The HAL and the ARC stage must present what the stock driver expects (PCI ids, registers, DMA byte order). Where a stock driver cannot work (ISP12160, IOC3 UART, Z85C30), we write one.

## Links

- [replan sections 2.1, 2.3 and 10.1](../plans/replan.md)
- [drivers README](../../drivers/README.md)
