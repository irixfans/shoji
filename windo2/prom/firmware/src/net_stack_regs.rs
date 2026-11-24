//! Record layouts and sizes of the network stack: the per-open block of a network device, the
//! interface record the Ethernet driver builds, the socket table, mbufs and the ARP cache.

// The file entry (see `arcs_io`) words the stack adds to.
pub const E_ERROR: u32 = 0x20;
pub const E_UNIT: u32 = 0x24;
/// The per-open block of a network device; 0 until the device is opened.
pub const E_PRIVATE: u32 = 0x28;
pub const E_MODE: u32 = 0x2c;
/// Set in the entry's mode while the device is open: the wait loops poll it.
pub const MODE_POLLED: u32 = 0x8;
/// The mode bit of a read that does not wait for a packet.
pub const MODE_NO_WAIT: u32 = 0x4;

// Driver operations (`E_OP`).
pub const OP_INIT: u32 = 0;
pub const OP_OPEN: u32 = 1;
pub const OP_CLOSE: u32 = 2;
pub const OP_READ: u32 = 3;
pub const OP_WRITE: u32 = 4;
pub const OP_READ_STATUS: u32 = 6;
pub const OP_POLL: u32 = 7;
pub const OP_IOCTL: u32 = 0x10;

// The device control requests.
pub const IOCTL_BIND_PORT: u32 = 0x6e01;
pub const IOCTL_SET_ADDRESS: u32 = 0x6e03;

// The per-open block, `PRIVATE_SIZE` bytes. It starts with the name of the file being loaded.
pub const PRIVATE_SIZE: u32 = 0x13c;
pub const P_NAME: u32 = 0x00;
/// The local port, and the socket table index (negative when unbound), both halfwords.
pub const P_PORT: u32 = 0x100;
pub const P_SOCKET: u32 = 0x102;
/// The sender of the last datagram read, 16 bytes: family, port (halfwords), address.
pub const P_PEER: u32 = 0x104;
pub const P_PEER_PORT: u32 = 0x106;
pub const P_PEER_ADDR: u32 = 0x108;
/// A copy of the destination record below, made when the destination is set.
pub const P_DEST_COPY: u32 = 0x114;
pub const P_DEST_COPY_ADDR: u32 = 0x118;
pub const P_DEST_COPY_PAD_A: u32 = 0x11c;
pub const P_DEST_COPY_PAD_B: u32 = 0x120;
/// The destination record: family (halfword), port (halfword), address, 8 zero bytes.
pub const P_DEST_FAMILY: u32 = 0x124;
pub const P_DEST_PORT: u32 = 0x126;
pub const P_DEST_ADDR: u32 = 0x128;
pub const P_DEST_PAD_A: u32 = 0x12c;
pub const P_DEST_PAD_B: u32 = 0x130;
/// The interface record of the Ethernet driver this device sends through.
pub const P_IFACE: u32 = 0x134;
/// Halfword: non-zero while the driver's poll routine is running.
pub const P_POLLING: u32 = 0x138;

// The interface record the Ethernet driver keeps (`P_IFACE` points at it).
/// Halfword: the largest IP packet it sends.
pub const IF_MTU: u32 = 0x02;
/// Halfword of flags: bit 0 the address is set, bit 8 accept any destination.
pub const IF_FLAGS: u32 = 0x04;
pub const IF_FLAG_ADDRESS_SET: u32 = 0x1;
pub const IF_FLAG_PROMISCUOUS: u32 = 0x100;
/// A 16-byte socket address: family (halfword), then the address at +4 once set.
pub const IF_ADDRESS: u32 = 0x08;
/// Our IP address.
pub const IF_IP: u32 = 0x0c;
/// Our Ethernet address, six bytes.
pub const IF_MAC: u32 = 0x48;
/// Routines the driver stored: transmit(iface, mbuf, destination), ioctl(entry, argument), poll(entry).
pub const IF_TRANSMIT: u32 = 0x28;
pub const IF_IOCTL: u32 = 0x2c;
pub const IF_POLL: u32 = 0x30;

// The socket table: five records of a reference count, a port (halfword) and the head of the
// queue of received mbufs.
pub const SOCKET_COUNT: u32 = 5;
pub const SOCKET_SIZE: u32 = 0xc;
pub const SOCKET_PORT: u32 = 4;
pub const SOCKET_QUEUE: u32 = 8;
/// Datagrams a socket queues before it drops the next.
pub const SOCKET_QUEUE_LIMIT: u32 = 8;

// An mbuf: 0x65c bytes that never cross a 4 KiB boundary.
pub const MBUF_SIZE: u32 = 0x65c;
/// Halfword: bytes of packet.
pub const M_LEN: u32 = 0x00;
/// Halfword: 1 while in use.
pub const M_IN_USE: u32 = 0x02;
/// The 16-byte address of the sender of a received packet.
pub const M_FROM: u32 = 0x04;
/// Where the packet starts after `M_DATA`.
pub const M_OFFSET: u32 = 0x14;
pub const M_DATA: u32 = 0x18;
/// Where an outgoing packet starts: room for the Ethernet, IP and UDP headers before the data.
pub const M_SEND_OFFSET: u32 = 0x64;
/// The next mbuf in a free list or socket queue.
pub const M_NEXT: u32 = 0x658;
/// Mbufs in use that make a debug note, and free mbufs kept before the rest go back to the heap.
pub const MBUF_IN_USE_WARN: u32 = 0x100;
pub const MBUF_FREE_KEEP: u32 = 0x28;

// IP and UDP.
pub const ETHERTYPE_IP: u32 = 0x800;
pub const ETHERTYPE_ARP: u32 = 0x806;
pub const PROTO_UDP: u32 = 0x11;
pub const IP_HEADER_BYTES: u32 = 0x14;
pub const UDP_HEADER_BYTES: u32 = 8;
pub const DEFAULT_TTL: u32 = 0xff;

// ARP: 19 buckets of five 12-byte entries (address, Ethernet address, state byte at +10).
pub const ARP_BUCKETS: u32 = 19;
pub const ARP_WAYS: u32 = 5;
pub const ARP_ENTRY_SIZE: u32 = 0xc;
pub const ARP_ENTRY_COUNT: u32 = ARP_BUCKETS * ARP_WAYS;
pub const ARP_TABLE_BYTES: u32 = ARP_ENTRY_COUNT * ARP_ENTRY_SIZE;
pub const ARP_MAC: u32 = 4;
pub const ARP_STATE: u32 = 10;
/// The entry holds a pending request, and the reply has filled it in.
pub const ARP_STATE_USED: u32 = 1;
pub const ARP_STATE_RESOLVED: u32 = 2;
/// Seconds to wait for an ARP reply before asking again, and the tries before giving up.
pub const ARP_WAIT_SECONDS: u32 = 2;
pub const ARP_TRIES: u32 = 3;
pub const ARP_PACKET_BYTES: u32 = 0x1c;
/// The Ethernet header ahead of an ARP packet: 14 bytes.
pub const ARP_FRAME_BYTES: u32 = 0x2a;

/// Interface slots, and the words of each (driver, unit).
pub const IFACE_SLOTS: u32 = 4;
pub const IFACE_SLOT_BYTES: u32 = 8;

/// The signal a timeout raises.
pub const SIGNAL_TIMEOUT: u32 = 14;
/// Words in a jump buffer.
pub const JUMP_BUFFER_WORDS: usize = 13;
