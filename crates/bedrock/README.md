# bedrock

Register map of the IP35 node's Bedrock, as the HAL sees it through the KX window: the processor interface (interrupt pending and mask registers, real-time counter and compares), the unit blocks (II, LB, NI, XB, MD), the memory configuration register, the node-named register window (`named`, which reaches a chosen processor interface from any processor), the node-named interrupt address, and the local reset.

**Hardware.** The Bedrock of the IP35 family (Origin 300 and the other IP35 machines; IP45 board, R14000). The HAL banner reads Bedrock `0x2c11006c` on QEMU's `origin300` model (model-reported; revision not established).

**Unsure.**
- `REG_SWAP` follows the same rule as `hub`: the QEMU model byte-reverses 64-bit registers for a little-endian CPU, and hardware is inferred to keep the doubleword.
- `NODE_SHIFT` is 39 here (38 on IP27). That comes from OpenBSD and Linux and is not yet checked against a machine.
- `NASID_SHIFT` (33, the node number in a processor's address for the node-named window) comes from OpenBSD's `hub.h`; only node 0 has been used, so the shift is untested. The model answers the node-named window at both interfaces (`+0` and `+0x200000`) from a processor, and the local window reaches the reading processor's own interface (observed in the ip35 notebook, 2026-11-24 later).
- Only the register map and its host tests exist. Nothing in this crate has been run on a real Bedrock.

**Sources.**
- QEMU's IP35 manual pages (`bedrock.rst` and the other hardware pages at `bee53b3eb8f`), cited in the design.
- OpenBSD's `ip27_machdep.c` and Linux's `xtalkaddrs.h`, for the node-number bit in interrupt packets (software expectation).
- The real-time counter rate, 1.25 MHz, from OpenBSD, Linux SN1 and the PROM (software expectation).

**Build and test.** `tools/build -w DIR check` runs the host tests. The `rec` feature exposes the recorder for other crates' tests.

**Design and notes.** [IP35 design](../../docs/designs/ip35-nt-platform.md), sections 2.4 and 3.2. Notebook: [ip35](../../docs/notebooks/ip35.md), 2026-11-24.
