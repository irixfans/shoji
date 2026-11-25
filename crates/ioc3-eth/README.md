# ioc3-eth

The IOC3's Ethernet MAC: descriptor rings, transmit and receive, the address filter, the MII link check and the interrupt latch. `drivers/ioc3net` wraps it as the NDIS 3.0 miniport `ioc3net.sys`, and `ndis-eth` supplies the OID answers.

**Hardware.** The IOC3 Ethernet on the Origin 200 (Bridge device 2). Revision not recorded in the code. Run only on QEMU's Origin 200 model so far.

**Observed.** On QEMU's Origin 200 under NT 4.0, `ioc3net.sys` answers ping ten of ten both ways (2026-11-24 notebook).

**Unsure.**
- No datasheet exists. Registers and descriptor layouts follow OpenBSD's `iec(4)` and Linux's `ioc3-eth`, which agree (software expectation).
- The host tests run against a software IOC3 built from those two drivers. They show the driver keeps to that protocol, not that the chip does.
- The OrigiNT design says the IOC3's DMA needs the Bridge swap bits set. Hardware behaviour is not checked.

**Sources.** OpenBSD `iec(4)` (BSD licence) and Linux's `ioc3-eth`.

**Build and test.** `tools/build -w DIR check` runs the 24 host tests.

**Design and notes.** [OrigiNT design](../../docs/designs/origint-nt-platform.md), sections 4.7 and 5.4. Notebook: [origint](../../docs/notebooks/origint.md), 2026-11-24.
