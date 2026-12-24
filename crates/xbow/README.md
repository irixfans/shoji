# xbow

The Origin 2000's Crossbow (XBOW), widget 0. It answers one question: which Crossbow port leads to this node's Hub. The Hub's own widget register only holds a reset value until a PROM writes it, so the code reads the Crossbow's link-status registers and picks the port that is up.

**Hardware.** The Crossbow of the Origin 2000 (IP27 software platform), sitting between the Hub and the BaseIO. Revision not recorded. Exercised on QEMU's Origin 2000 model only.

**Unsure.**
- The link-status layout (a 32-bit read at slot offset 4, byte-reversed) comes from the QEMU model and the design notes.
- The Crossbow error word, which the bus error path may decode, is not used. Its datasheet clearance is still open (OrigiNT design, section 4.9).
- With more than one candidate port, the choice relies on the Hub's own widget register, which the model does not let a read check.

**Sources.** The [OrigiNT design](../../docs/designs/origint-nt-platform.md) for the chip's facts. The probe values in the tests come from QEMU's one-node Origin 2000 run under devarc.

**Build and test.** `tools/build -w DIR check` runs the three host tests.

**Design and notes.** [OrigiNT design](../../docs/designs/origint-nt-platform.md), section 4.9. Notebook: [origint](../../docs/notebooks/origint.md), 2026-11-23 (the Crossbow link-status entries).
