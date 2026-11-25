# mace-eth

The O2's MACE Ethernet MAC-110: the transmit ring, the receive cluster FIFO, the address filter, the MII link check and the interrupt latch. `drivers/macenet` wraps it as the NDIS 3.0 miniport `macenet.sys`, and `ndis-eth` supplies the OID answers and the multicast hash.

**Hardware.** The MAC-110 inside the MACE I/O ASIC of the O2 (IP32), MAC control revision 1 (`0x1f280000`, CRIME cause 3). Run only on QEMU's O2 model so far, with its ICS1890 PHY at MII address 8 (QEMU's manual page says published O2 boot reports show a different PHY, a DP83840, at that address; not checked here).

**Observed.** On QEMU's O2 under NT 4.0, `macenet.sys` answers ping ten of ten both ways at 32 and 1400 bytes (2026-11-24 windo2 notebook, `o2-net`).

**Established** (the MACE I/O ASIC specification, rev 2.0, Ethernet chapter, pp. 69 to 81): the register map and bit fields, the 128-byte transmit entries (command word, three concatenation pointers, inline data back-filled to an 8-byte boundary, status vector written over the command word), the 16-entry FIFO of 4 KiB cluster addresses, the receive status vector and the 2-byte pad, the PHY registers and the filter modes.

**Software expectation** (OpenBSD `if_mec.c` and Linux `meth.c`): the station address keeps its first byte in bits 47:40 (the chapter's prose says bits 7:0), a received frame's length counts the FCS, mode 1 of the destination filter is the one that accepts broadcast, and the receive interrupt is armed with the threshold at 16 and switched off in the handler.

**Unsure.**
- Descriptors are read and written big-endian by byte address (`crime::rule::be64`). No source says how an O2 with a little-endian CPU shows them (approximation).
- The host tests run against a software MAC built from the specification. They show the driver keeps to that protocol, not that the chip does.
- Speed and duplex follow the PHY's advertisement registers; the MAC's reaction to them was not read on hardware.
- The transmit pointer and ring-reset sequence (disable, reset pulse, ring base, enable) is the drivers' habit; the chapter does not say how the read pointer returns to zero.

**Sources.** The specification above, OpenBSD `if_mec.c` and `if_mecreg.h` (BSD licence) and Linux `meth.c` (facts only).

**Build and test.** `tools/build -w DIR check` runs the 19 host tests; alone: `tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p mace-eth`.

**Design and notes.** Notebook: [windo2](../../docs/notebooks/windo2.md), 2026-11-24. Driver: [macenet](../../drivers/macenet/README.md).
