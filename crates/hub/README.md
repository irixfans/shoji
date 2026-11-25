# hub

Register map of the Origin node's Hub, as the HAL sees it through the KX window: the processor interface (interrupt pending and mask registers, the real-time counter and its compares), the I/O big-window table, and the node-named interrupt address a Bridge puts in its packets. The big-window helpers are used for RAD4's frame buffer (in `bridge`).

**Hardware.** The Hub of the Origin 200, Origin 2000 and Onyx2 (IP27 software platform). The HAL banner reads Hub `0x1c10106d` on QEMU's Origin 200 model. That value is model-reported; the hardware revision is not established.

**Unsure.** `HUB_REG_SWAP` is on because the QEMU model returns 64-bit Hub registers byte-reversed to a little-endian CPU. Whether hardware does the same is unknown (the design infers it keeps the doubleword).

**Sources.** Register addresses follow the chips repository's Hub page (commit `738d9874`, cited in the design). The big-window entry layout is a software expectation from Linux's `asm/sn/io.h` and QEMU's `hub.rst`. The real-time counter rate (1.25 MHz) is a software expectation from OpenBSD and the PROM.

**Build and test.** `tools/build -w DIR check` runs the host tests. The `rec` feature exposes the recorder that `bridge` and `xbow` tests use.

**Design and notes.** [OrigiNT design](../../docs/designs/origint-nt-platform.md), sections 2 and 3. Notebook: [origint](../../docs/notebooks/origint.md), 2026-11-23 and 2026-11-24.
