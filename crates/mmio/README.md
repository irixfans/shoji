# mmio

Register access for the chip crates. `Io` is a read or write of 1 to 8 bytes at a physical address,
and it is all a chip crate needs. `Backend` adds the CPU operations an Origin HAL uses: CACHE,
coprocessor 0, TLB writes, a plain RAM store and a call into the Origin PROM's jump table. `launch`
uses that call to start a processor waiting in the PROM's launch loop, as IRIX does; it reads the
PROM's directory and launch blocks through `UNCACHED_MEMORY`, uncached node memory, in the PROM's
big-endian order. `Lane` is the byte-lane rule a little-endian CPU reaches a big-endian chip through
(pass-through, address XOR 4, reversed); each chip crate finds its own rule with its own probe.

The hardware backend (`Mmio`, feature `kx`) is MIPS assembly. It saves Status, does one access at
the uncached xkphys address through the KX window and restores Status. `rec::Recorder` (feature
`rec`) is the host-test double. It logs every operation and answers reads from a register file, a
queue or a virtual clock.

## Hardware

- Origin boards (IP27 Origin 200 and 2000, IP35 Origin 300), R10000 family: `Mmio` and `Backend`.
- Any machine: `Io` is the only trait a chip crate needs. The Indy and O2 chip crates (`mc`, `ioc2`,
  `ds1386`, `hpc3`, `wd33c93`, `seeq8003`, `newport`, `crime`, `mace`) use it for register access.

## Sources

The KX-window sequence follows the pattern the code comment attributes to NEC's HAL. Our reading of
that HAL is in [halr98b-reading](../../docs/research/halr98b-reading.md). The CACHE and coprocessor 0
encodings are the MIPS manuals', which [mips-cpu](../mips-cpu) cites.

## Build and test

`tools/build host-tests` runs the recorder-based tests. `tools/build check` builds the `Mmio` backend
for MIPS through the ARC stage. Nothing has run on a physical machine; the evidence is QEMU and iris.

Design: [origint section 4.3](../../docs/designs/origint-nt-platform.md#4-3-reaching-devices).
Notebook: [shared, 2026-11-24](../../docs/notebooks/shared.md#2026-11-24).
