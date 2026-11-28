//! The MACE Ethernet controller's registers, the descriptor layout the driver builds in uncached
//! memory, and the PHY identifiers it knows.

/// Register block base (uncached view). Registers are doublewords; the driver reads and writes
/// the low word at +4, and the halfword pointers inside it at +2.
pub const MACE_EC_BASE: u32 = 0xbf28_0000;

/// Low word of the MAC control doubleword.
pub const MAC_CONTROL: u32 = 0x04;
/// Low word of the DMA control doubleword.
pub const DMA_CONTROL: u32 = 0x14;
/// Halfwords of the transmit pointer word: the controller's read position and the one the
/// driver writes after queueing a descriptor.
pub const TX_READ_POINTER: u32 = 0x34;
pub const TX_WRITE_POINTER: u32 = 0x36;
/// Bytes of the receive FIFO fill count (0x45) and of the level the self-test reads (0x46).
pub const RX_FIFO_COUNT: u32 = 0x45;
pub const RX_FIFO_LEVEL: u32 = 0x46;
/// Low words of the PHY data, PHY address and PHY go registers (MDIO access).
pub const PHY_DATA: u32 = 0x64;
pub const PHY_ADDRESS: u32 = 0x6c;
pub const PHY_GO: u32 = 0x74;
/// Doublewords: the station address, the multicast filter and the transmit ring base and
/// the transmit FIFO's physical address.
pub const MAC_ADDRESS: u32 = 0xa0;
pub const MCAST_FILTER: u32 = 0xa8;
pub const TX_RING_BASE: u32 = 0xb0;
pub const TX_FIFO_BASE: u32 = 0xb8;
/// Low word of the receive FIFO: a store hands the controller one buffer's physical address.
pub const RX_FIFO: u32 = 0x104;

/// MAC control bits the driver touches: reset is bit 0, the self-test reads revision bits 31:29.
pub const MAC_RESET: u32 = 1;
pub const MAC_REVISION_SHIFT: u32 = 29;
/// What the open path clears from the control word and what it sets (inter-packet gap and
/// the receive filter, as stock programs them).
pub const MAC_CLEAR_MASK: u32 = 0xffff_ff90;
pub const MAC_SET_BASE: u32 = 0x20;
pub const MAC_SET_CONFIG: u32 = 0x054a_9500;
/// DMA control: transmit and receive enables, cleared again on the last close.
pub const DMA_ENABLE: u32 = 0x9002;
pub const DMA_RX_ENABLE: u32 = 0x8000;

/// PHY registers by number, and the MDIO status bit that says the access is still running.
pub const PHY_STATUS: u32 = 1;
pub const PHY_ID_HIGH: u32 = 2;
pub const PHY_ID_LOW: u32 = 3;
pub const PHY_ADVERTISE: u32 = 4;
pub const PHY_PARTNER: u32 = 5;
pub const PHY_AUTONEG_EXPANSION: u32 = 6;
pub const MDIO_BUSY: u32 = 0x1_0000;
/// Microseconds between MDIO status polls; and the settle waits around PHY set-up.
pub const MDIO_POLL_US: u32 = 25;
pub const PHY_SETTLE_US: u32 = 100_000;
/// Status register bits: link up, auto-negotiation done.
pub const STATUS_LINK: u32 = 0x4;
pub const STATUS_AUTONEG_DONE: u32 = 0x20;
/// Control register 0: auto-negotiation enable, 100 Mb, full duplex, loopback.
pub const CONTROL_AUTONEG: u32 = 0x1000;
pub const CONTROL_100MB: u32 = 0x2000;
pub const CONTROL_FULL_DUPLEX: u32 = 0x100;
pub const CONTROL_LOOPBACK_FULL: u32 = 0x4100;
pub const CONTROL_FORCE_100_FULL: u32 = 0x2100;
/// The number of times the auto-negotiation wait looks at the status register's done bit.
pub const AUTONEG_POLLS: u32 = 30;
/// Link modes the PHY set-up reports, as bits the MAC control word takes: 100 Mb, full duplex.
pub const MODE_100MB: u32 = 8;
pub const MODE_FULL_DUPLEX: u32 = 2;

/// The PHY addresses are 5 bits; the probe walks them all.
pub const PHY_ADDRESS_COUNT: u32 = 0x20;
/// The probe's answer cached in `phy_address` when it found nothing.
pub const PHY_NONE: u8 = 0xff;
/// The PHYs the driver recognises, as the 22 high bits of their identifier registers
/// (register 2 shifted up 12, register 3 shifted down 4).
pub const PHY_ICS1889: u32 = 0x15f41;
pub const PHY_ICS1890: u32 = 0x15f42;
pub const PHY_ICS1892: u32 = 0x15f43;
pub const PHY_QS6612X: u32 = 0x18_1440;
pub const PHY_DP83840: u32 = 0x200_05c0;
/// DP83840 register 0x17 bit set by the probe, per the stock mask and value.
pub const DP83840_CONFIG: u32 = 0x17;
pub const DP83840_CONFIG_BIT: u32 = 0x20;
/// Per-PHY vendor status registers and bits the no-negotiation fallback reads.
pub const ICS_STATUS: u32 = 0x11;
pub const ICS_100MB: u32 = 0x8000;
pub const ICS_FULL_DUPLEX: u32 = 0x4000;
pub const QS_STATUS: u32 = 0x1f;
pub const QS_100MB: u32 = 0x8;
pub const QS_FULL_DUPLEX: u32 = 0x10;
pub const DP_STATUS: u32 = 0x19;
pub const DP_10MB: u32 = 0x40;
/// Partner abilities register (and ours) bits, strongest first.
pub const ABILITY_100_T4: u32 = 0x200;
pub const ABILITY_100_FULL: u32 = 0x100;
pub const ABILITY_100_HALF: u32 = 0x80;
pub const ABILITY_10_FULL: u32 = 0x40;
/// Partner auto-negotiation capable (register 6 bit 0).
pub const EXPANSION_PARTNER_ABLE: u32 = 1;

/// Sizes of the two rings and of the pool carved into 2 KiB packet buffers.
pub const TX_RING_ENTRIES: i32 = 64;
pub const TX_RING_ENTRY_SHIFT: u32 = 7;
pub const TX_BUFFERS: i32 = 16;
pub const RX_BUFFERS: i32 = 16;
pub const TILE_BYTES: u32 = 0x1_0000;
pub const BUFFER_CHUNK: u32 = 0x4000;
pub const BUFFER_BYTES: u32 = 0x800;

/// Descriptor words. A transmit descriptor is 128 bytes: a command word, a second word for a
/// buffer-pointer frame, and inline data packed against the end of the entry.
pub const TX_ENTRY_BYTES: u32 = 0x80;
pub const TX_INLINE_MAX: u32 = 0x3c;
pub const TX_INLINE_LIMIT: u32 = 0x78;
pub const TX_HEADER_OFFSET: u32 = 0x72;
pub const TX_COMMAND_WITH_POINTER: u32 = 0x0272_0000;
pub const TX_SLOT_FREE: u64 = 0x007e_0001;
pub const TX_PHYS_MASK: u32 = 0x1fff_ffff;
/// Status words (transmit and receive): bit 63 is set when the controller is done.
pub const STATUS_DONE: u64 = 1 << 63;
pub const STATUS_LENGTH_MASK: u32 = 0x7fff;
/// Transmit status bits in the low word; bit 23 is set for a clean send.
pub const TX_OK: u32 = 1 << 23;
pub const TX_GIANT: u32 = 1 << 24;
pub const TX_UNDERRUN: u32 = 1 << 25;
pub const TX_EXCESS_COLLISIONS: u32 = 1 << 26;
pub const TX_EXCESS_DEFERRAL: u32 = 1 << 27;
pub const TX_LATE_COLLISION: u32 = 1 << 28;
/// Receive status bits in the low word; bit 23 set sends the frame down the error report.
pub const RX_ERROR: u32 = 1 << 23;
pub const RX_SYMBOL: u32 = 1 << 16;
pub const RX_DRIBBLE: u32 = 1 << 17;
pub const RX_CRC: u32 = 1 << 18;
pub const RX_PREAMBLE: u32 = 1 << 21;
pub const RX_GIANT: u32 = 1 << 22;
pub const RX_CARRIER: u32 = 1 << 24;
/// A received frame's data starts after the 8-byte status and 2 bytes of padding; its
/// length counts the 4-byte CRC the driver cuts off, within these bounds.
pub const RX_DATA_OFFSET: u32 = 0xa;
pub const RX_LENGTH_MAX: i32 = 0x600;
pub const RX_LENGTH_MIN: i32 = 0x40;
pub const RX_CRC_BYTES: i32 = 4;

/// A transmit that has not completed in this many seconds resets the controller.
pub const TX_TIMEOUT_SECONDS: u32 = 6;
/// The close waits at most this long for the transmit ring to drain.
pub const CLOSE_DRAIN_SECONDS: u32 = 6;

/// Ethernet frame header size, types, and the first byte every station address of ours has.
pub const ETHER_HEADER: u32 = 14;
pub const ETHERTYPE_IP: u32 = 0x800;
pub const ETHERTYPE_ARP: u32 = 0x806;
pub const STATION_ADDRESS_FIRST_BYTE: u8 = 8;
/// Socket address families the output path accepts.
pub const AF_UNSPEC: u32 = 0;
pub const AF_INET: u32 = 2;

/// Interface flags: up, broadcast, running.
pub const IFF_UP_BROADCAST_RUNNING: u16 = 0x43;
pub const IFF_CLEAR_ON_CLOSE: u16 = 0xffbc;
pub const IFF_ANY_UP: u16 = 0x43;
/// Largest frame the interface advertises.
pub const ETHER_MTU: u16 = 0x5dc;

/// ARCS open/ioctl block: where the interface ties in and the ioctl command and status words.
pub const IOB_COMMAND: u32 = 0xc;
pub const IOB_STATUS: u32 = 0x20;
pub const IOB_PRIVATE: u32 = 0x28;
pub const PRIVATE_FLAGS: u32 = 0x102;
pub const PRIVATE_INTERFACE: u32 = 0x134;
pub const IOCTL_RESET: u32 = 0x6e02;
pub const IOB_STATUS_INVALID: u32 = 7;
pub const IOB_STATUS_NO_DEVICE: u32 = 8;

/// An mbuf as the driver sees it: length, offset to its data and the data's start.
pub const MBUF_LENGTH: u32 = 0;
pub const MBUF_OFFSET: u32 = 0x14;
pub const MBUF_DATA: u32 = 0x18;
/// A received frame is copied into an mbuf with its data 2 bytes in, so the IP header aligns.
pub const MBUF_RX_OFFSET: u32 = 2;
pub const MBUF_RX_COPY_OFFSET: u32 = 0x1a;

/// Config tree: the data the peripheral component carries.
pub const CONFIG_DATA_BYTES: usize = 0x4c;
pub const MTU_WORD: u32 = 0x5dc;
pub const ADDRESS_BYTES: u32 = 6;
pub const CONTROLLER_CONFIG_BYTES: u32 = 0x4c;
