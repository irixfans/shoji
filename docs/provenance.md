# Provenance

Where code in this repository comes from when it is derived from, or checked against, someone else's work.
Third-party licence texts stay with the code that carries them.

## crates/bcm570x

The BCM5701 Ethernet MAC for the IO9 board of the Origin 350, Onyx 350 and Tezro.

**OpenBSD `bge(4)`**: `sys/dev/pci/if_bge.c` and `if_bgereg.h` (OpenBSD, descended from FreeBSD's `if_bge.c`). Copyright (c) 2001 Wind River Systems;
copyright (c) 1997, 1998, 1999, 2001 Bill Paul. The licence is the BSD licence with the advertising clause ("This product includes software
developed by Bill Paul"); its full text heads `crates/bcm570x/src/lib.rs`. The crate takes from it:

- the order of the global reset: mask the interrupt in the PCI part, write the boot code's handshake word, reset the core clocks through the
  indirect register window, wait, restore the PCI state, cache line and command words, set the swap words, poll for the boot code's answer;
- the little-endian host swap set (`MODE_CTL` `0x34`, `MISC_CTL` word swap) and the descriptor layouts it implies;
- the chip and block bring-up order, the buffer posting and return ring walk, and the state machine enables;
- the MII command encoding and the PHY reset and negotiation start;
- the timer prescaler for a 66 MHz core clock and the station address register layout.

**chips repository, `devices/bcm5701`** (our reverse-engineering notes on what IRIX 6.5.30's `tg` driver programs, at commit `54cbeca0`, stated in our
words): the two DMA control words (`0x765b0480` for conventional PCI, `0x764b0080` for PCI-X), the buffer pool and descriptor pool sizes and
watermarks, host coalescing mode `0x502` and the receive and send tick and frame counts, the local control word `0x9008`, the receive list placement,
data initiator and DMA state machine values, the send and return ring sizes, the receive rule setup, the station address route (the boot code fills
the registers at `0x410`, the driver reads them back and never reads the EEPROM) and the backoff seed. Where chips and `bge(4)` differ the crate
uses chips' value.

**Datasheet and manual page**: QEMU's `docs/system/mips/sgi/hardware/bcm570x.rst`, which cites Broadcom's
*BCM57XX Host Programmer Interface Specification* (57XX-PG105-R). The 32-bit word swap on register access, the status block and descriptor field
positions and the PCI-X capability and PCI state bit 2 rules come from there.

**Not from any of these**: the Rust structure, the `Bus` trait, the fixed shared block layout, the transmit slot queue, the hang check and the
software BCM5701 the host tests run against. The multicast hash is deliberately not computed.

## site/src/fonts

`wine-sserif.ttf` is Wine's `fonts/ms_sans_serif.ttf` at commit `9ecca23a32a1`, unchanged (Copyright (C) 2004 Huw D M Davies and Dmitry
Timoshkov, LGPL 2.1 or later, text in `LICENSE-wine-sserif`). Its source is `fonts/ms_sans_serif.sfd` in the Wine repository. The two
`.woff2` files are its 13 pixel strike turned into outlines, with a synthesized bold, by `site/tools/ntfont.py`, under the same licence. It is
Wine's own drawing: no Microsoft font file is used.
