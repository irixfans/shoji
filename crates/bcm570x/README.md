# bcm570x

The BCM5701's Ethernet MAC: the global reset and the boot code's handshake, the buffer manager and the flow-through queues, the standard receive ring, the receive return ring, the send ring and the status block, host coalescing, the receive filter, the PHY through the MII management port (reset, auto-negotiation, speed and duplex) and the interrupt latch. `drivers/bcm570x` wraps it as the NDIS 3.0 miniport `bcm570x.sys`, and `ndis-eth` supplies the OID answers.

**Hardware.** The BCM5701 on the Origin 350, Onyx 350 and Tezro IO9 (head 0 device 4 behind the PIC, PCI `14e4:1645`, chip id `0x0105`, integrated PHY at MII address 1). Run only on QEMU's `origin350` so far.

**Unsure.**
- Sources are the ones the driver rules name, in order: chips' `devices/bcm5701` (IRIX 6.5.30 driver, read by routine: the DMA control words, coalescing, the mode and state-machine writes, the boot code handshake, the station address registers), OpenBSD's `bge(4)` (BSD licence with an advertising clause, notice in `src/lib.rs`; the little-endian host path and the reset, ring and interrupt sequence) and Broadcom's programmer's guide through those pages. Where chips records IRIX's value, the crate uses it; where only `bge(4)` has one (the multicast hash, which the crate does not use), `bge(4)` decides.
- The host tests run against a software BCM5701 written from the same drivers. They show the crate keeps to that protocol, not that the chip does.
- Descriptors and the status block are little-endian host words with the non-frame word swap and the frame byte and word swaps set (`MODE_CTL` `0x34`, `MISC_CTL` word swap), the settings `bge(4)` uses on a little-endian host. That this puts the right bytes on the wire behind a PIC in little-endian mode is the PIC's byte-order rule, an inference.
- The B5 stepping's 32-bit-read and receive-alignment quirks, which `bge(4)` applies and IRIX does not, are not applied. Whether the IO9 needs them is unknown.
- The multicast hash is all ones whenever any multicast interest is set, so NDIS does the filtering. Jumbo frames, checksum offload, VLAN tags, TCP segmentation, the statistics block's contents and more than one send or return ring are not used.
- 64-bit data phases under a swapper are unknown; every register and descriptor field here is 32-bit.

**Build and test.** `tools/build -w DIR check` runs the host tests; alone, `tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p bcm570x`.

**Provenance.** [docs/provenance.md](../../docs/provenance.md).

**Design.** [ip35-nt-platform](../../docs/designs/ip35-nt-platform.md) section 5.4; [ip35-family](../../docs/designs/ip35-family.md).
