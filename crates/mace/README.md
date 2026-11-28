# mace

The O2's MACE (IP32). It has four parts.

- The PCI bridge: revision, control, the configuration address and data ports, a 32 MiB I/O window at physical
  `0x18000000`, and a high memory window.
- The ISA interrupt block: miscellaneous control, and the ISA status and mask.
- The byte-wide devices in the ISA window: UART 1, UART 2 and the RTC. Register `n` of each device sits in lane 7
  of its own doubleword, 256 bytes apart.
- The two PS/2 ports (`ps2`). Their registers are 64-bit big-endian; accesses follow the rule `crime::rule` detected. The layout and the
  transmit sequence come from the shipped PROM's keyboard code and Linux `maceps2.c`.

Wide registers follow `crime::rule`. The crate also gives the boot flash's PROM environment address.

**Hardware.** MACE on the O2 (IP32). The windo2 design cites the MACE 2.0 specification.

Unsure: the PCI DMA view base. The model's view 0 is an approximation, and the hardware answer is unknown
(`DMA_VIEW_BASE`). The comment on the I/O window says the QEMU model reverses bytes within each word, so
stock port reads need its little-endian mode. Hardware behaviour there is unknown.

**Consumers.** `drivers/macekbd`, which builds `macekbd.sys`, the PS/2 keyboard and mouse port driver, and
the O2 HAL.

Chips reading repository: the commit the windo2 design pins (`815f5956`). The pages were not re-read for this README.

**Build and test.** The crate's six tests are in `lib.rs` and `ps2`:

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p mace
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windo2-nt-platform.md](../../docs/designs/windo2-nt-platform.md) (section 4) and
[o2-little-endian.md](../../docs/designs/o2-little-endian.md). The move out of the port crates is in
[shared.md](../../docs/notebooks/shared.md) (2026-11-24).
