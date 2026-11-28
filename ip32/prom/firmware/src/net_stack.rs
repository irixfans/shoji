//! The network stack the loaders use: the device entry of the Ethernet interface, mbufs, five UDP
//! sockets, IP and UDP input and output, the Internet checksum and ARP with its duplicate-address
//! warning. Everything is addressed by 32-bit address (see `net_sys`); records keep SGI's layout
//! because the Ethernet driver builds and reads them too.

use crate::net_stack_regs::*;
use crate::net_sys::{self as sys, r16, r32, r8, w16, w32, w8};
use crate::rt::Global;

// Messages. Stock addresses: 0x8104eed0, 0x8104eef4, 0x8104eefc, 0x8104ef0c, 0x8104ef20, 0x8104ef38,
// 0x8104ef58, 0x8104ef6c, 0x8104ef88, 0x8104ef98, 0x8104efb0.
const MSG_TOO_MANY_CARDS: &[u8] = b"too many Ethernet cards: %s %d %s\n\0";
const WORD_AT_MOST: &[u8] = b"at most\0";
const WORD_ARE_SUPPORTED: &[u8] = b"are supported\0";
const MSG_NOT_BOUND: &[u8] = b"socket not bound\n\0";
const MSG_BAD_SOCKET: &[u8] = b"bad socket reference\n\0";
const MSG_OUT_OF_MBUFS: &[u8] = b"ifstrategy: WRITE out of mbufs\n\0";
const MSG_TOO_LARGE: &[u8] = b"datagram too large\n\0";
const MSG_BAD_FUNCTION: &[u8] = b"ifstrategy: bad function\n\0";
const MSG_ALREADY_BOUND: &[u8] = b"already bound\n\0";
const MSG_OUT_OF_SOCKETS: &[u8] = b"out of socket buffers\n\0";
const FMT_MAC: &[u8] = b"%x:%x:%x:%x:%x:%x\0";
// 0x8104f010, 0x8104f040
const MSG_BAD_INDEX: &[u8] = b"_free_socket: %u is not a valid socket index\n\0";
const MSG_NEGATIVE_COUNT: &[u8] = b"_free_socket: ref count < 0\n\0";
// 0x8104f060 to 0x8104f0f8: why a packet is dropped.
const WHY_IP_HEADER_LENGTH: &[u8] = b"ip hdr len\0";
const WHY_IP_CHECKSUM: &[u8] = b"ip cksum\0";
const WHY_IP_LENGTH: &[u8] = b"ip len\0";
const WHY_IP_PACKET_LENGTH: &[u8] = b"ip pkt len\0";
const WHY_IP_OPTIONS: &[u8] = b"ip options\0";
const WHY_IP_FRAGMENTS: &[u8] = b"ip fragments\0";
const WHY_UDP_HEADER_LENGTH: &[u8] = b"udp hdr len\0";
const WHY_UDP_PACKET_LENGTH: &[u8] = b"udp pkt len\0";
const WHY_UDP_CHECKSUM: &[u8] = b"udp cksum\0";
const WHY_UDP_PORT: &[u8] = b"udp port\0";
const WHY_UDP_SOCKET_BUFFER: &[u8] = b"udp sktbuf\0";
// 0x8104f0a8, 0x8104f104, 0x8104f118, 0x8104f144
const MSG_IP_TOO_LARGE: &[u8] = b"ip packet too large to xmit\n\0";
const MSG_UDP_FAILURE: &[u8] = b"udp_output failure\n\0";
const MSG_CKSUM_SHORT: &[u8] = b"in_cksum, ran out of data, %d bytes left\n\0";
const FMT_ERROR: &[u8] = b"%s error\n\0";
// 0x8104fee0, 0x8104fef8, 0x8104ff24
const MSG_CANNOT_ALLOCATE: &[u8] = b"cannot allocate mbuf\n\0";
const MSG_MBUF_MAXIMUM: &[u8] = b"WARNING: internal mbuf maximum exceeded\n\0";
const MSG_MBUF_COUNT_NEGATIVE: &[u8] = b"mbufcnt < 0\n\0";
// 0x81050130, 0x81050158, 0x81050174, 0x8105018c, 0x81050198, 0x810501b8, 0x810501c4, 0x810501f8
const MSG_ARP_GIVE_UP: &[u8] = b"ARP couldn't resolve network address.\n\0";
const MSG_ARP_NO_MBUF: &[u8] = b"arpwhohas: out of mbufs.\n\0";
const FMT_ARP_RESOLVE: &[u8] = b"arpresolve ip %s -> \0";
const MSG_BROADCAST: &[u8] = b"broadcast\n\0";
const MSG_LOCAL_HOST: &[u8] = b"net destination is local host\0";
const FMT_ETHER: &[u8] = b"ether %s\n\0";
const MSG_DUPLICATE_IP: &[u8] = b"duplicate IP address!! sent from ethernet address: \0";
const FMT_SENDER_MAC: &[u8] = b"%x %x %x %x %x %x\n\0";

/// The broadcast Ethernet address (stock 0x8105b5a0).
static BROADCAST_MAC: [u8; 6] = [0xff; 6];

/// Interface slots: the driver in use (its index plus one; stock holds the entry's address) and
/// the unit number of the controller.
pub static IFACES: Global<[u32; 8]> = Global::new([0; 8]);
/// The text `format_mac` builds.
pub static MAC_TEXT: Global<[u8; 32]> = Global::new([0; 32]);
/// The socket table.
pub static SOCKETS: Global<[u32; 15]> = Global::new([0; 15]);
/// The next IP identification, and the sender address a UDP datagram is queued with.
pub static IP_ID: Global<u16> = Global::new(0);
pub static UDP_FROM: Global<[u32; 4]> = Global::new([0; 4]);
/// The mbufs in use, the head of the free list, the free count and a list of heap blocks that
/// crossed a page boundary.
pub static MBUFS_IN_USE: Global<u32> = Global::new(0);
pub static MBUF_FREE_HEAD: Global<u32> = Global::new(0);
pub static MBUF_FREE_COUNT: Global<u32> = Global::new(0);
pub static MBUF_REJECTS: Global<u32> = Global::new(0);
/// The ARP cache, the entry used last, the next entry to give up and the jump buffer the timeout
/// returns through.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
pub static ARP_CACHE: Global<[u32; 285]> = Global::new([0; 285]);
pub static ARP_LAST: Global<u32> = Global::new(0);
pub static ARP_EVICT: Global<u32> = Global::new(0);
pub static ARP_JUMP: Global<[u32; JUMP_BUFFER_WORDS]> = Global::new([0; JUMP_BUFFER_WORDS]);

/// Stock checks the IP header checksum of every packet: its switch holds 1 and nothing sets it.
const IP_INPUT_CHECKSUM: bool = true;

fn s16(a: u32) -> i32 {
    r16(a) as u16 as i16 as i32
}

fn iface_slot(slot: u32) -> u32 {
    sys::addr_of(&IFACES).wrapping_add(slot.wrapping_mul(IFACE_SLOT_BYTES))
}

fn socket_entry(index: u32) -> u32 {
    sys::addr_of(&SOCKETS).wrapping_add(index.wrapping_mul(SOCKET_SIZE))
}

fn arp_base() -> u32 {
    sys::addr_of(&ARP_CACHE)
}

/// Clear the interface table and run each driver's set-up, then the ARP cache's.
pub fn net_init() -> u32 {
    sys::memset_zero(sys::addr_of(&IFACES), IFACE_SLOTS * IFACE_SLOT_BYTES);
    for i in 0..sys::driver_count() {
        (sys::driver(i).init)();
    }
    arp_init();
    0
}

/// The first interface slot with no driver, or 0.
pub fn find_free_interface() -> u32 {
    for slot in 0..IFACE_SLOTS {
        if r32(iface_slot(slot)) == 0 {
            return iface_slot(slot);
        }
    }
    0
}

/// Ask every driver for its controllers and enter each in the interface table.
pub fn probe_interfaces() {
    for d in 0..sys::driver_count() {
        let mut unit = 0;
        loop {
            let found = (sys::driver(d).probe)(unit);
            if found < 0 {
                break;
            }
            if found != 0 {
                let slot = find_free_interface();
                if slot == 0 {
                    sys::printf(MSG_TOO_MANY_CARDS, &[sys::static_addr(WORD_AT_MOST), IFACE_SLOTS, sys::static_addr(WORD_ARE_SUPPORTED)]);
                    return;
                }
                w32(slot, d + 1);
                w32(slot + 4, unit);
            }
            unit += 1;
        }
    }
}

/// The device entry's open: allocate the per-open block, find the controller, let the driver
/// open it and mark the entry for polling.
pub fn net_open(entry: u32) -> u32 {
    if r32(entry + E_PRIVATE) == 0 {
        let block = sys::malloc(PRIVATE_SIZE);
        w32(entry + E_PRIVATE, block);
        if block == 0 {
            w32(entry + E_ERROR, 8);
            return 8;
        }
    }
    let unit = r32(entry + E_UNIT);
    if (unit as i32) >= IFACE_SLOTS as i32 || r32(entry + 4) != 0 {
        sys::free(r32(entry + E_PRIVATE));
        w32(entry + E_ERROR, 0x14);
        return 0x14;
    }
    if r32(iface_slot(0)) == 0 {
        probe_interfaces();
    }
    // A negative unit reads the words before the table in stock; here it finds no driver.
    let slot = if (unit as i32) < 0 { 0 } else { iface_slot(unit) };
    if slot == 0 || r32(slot) == 0 {
        sys::free(r32(entry + E_PRIVATE));
        w32(entry + E_ERROR, 0x14);
        return 0x14;
    }
    w32(entry + 8, 0);
    w32(entry + 4, r32(slot + 4));
    if (sys::driver(r32(slot) - 1).open)(entry) != 0 {
        sys::free(r32(entry + E_PRIVATE));
        return r32(entry + E_ERROR);
    }
    w16(r32(entry + E_PRIVATE) + P_POLLING, 0);
    w32(entry + E_MODE, r32(entry + E_MODE) | MODE_POLLED);
    0
}

/// The poll the wait loops run: let the driver's poll routine look for packets unless it is
/// already running.
pub fn net_poll(entry: u32) {
    let private = r32(entry + E_PRIVATE);
    if s16(private + P_POLLING) == 0 {
        w16(private + P_POLLING, 1);
        sys::call1(r32(r32(r32(entry + E_PRIVATE) + P_IFACE) + IF_POLL), entry);
        let private = r32(entry + E_PRIVATE);
        w16(private + P_POLLING, r16(private + P_POLLING).wrapping_sub(1));
    }
    w32(entry + E_ERROR, 0);
}

/// Read (1) or write (2) a datagram on the bound socket.
pub fn ifstrategy(entry: u32, op: u32) -> u32 {
    let private = r32(entry + E_PRIVATE);
    let index = s16(private + P_SOCKET);
    if index >= 0 {
        let socket = socket_entry(index as u32);
        if (r32(socket) as i32) > 0 {
            return strategy_bound(entry, op, socket, private);
        }
        sys::printf(MSG_BAD_SOCKET, &[]);
    }
    sys::printf(MSG_NOT_BOUND, &[]);
    w32(entry + E_ERROR, 7);
    7
}

fn strategy_bound(entry: u32, op: u32, socket: u32, private: u32) -> u32 {
    if op == 1 {
        if r32(entry + E_MODE) & MODE_NO_WAIT == 0 && r32(socket + SOCKET_QUEUE) == 0 {
            loop {
                sys::idle_poll();
                if r32(entry + E_MODE) & MODE_NO_WAIT != 0 || r32(socket + SOCKET_QUEUE) != 0 {
                    break;
                }
            }
        }
        let m = socket_dequeue(socket);
        if m == 0 {
            w32(entry + 0x10, 0);
            return 0;
        }
        let n = sys::min_signed(s16(m + M_LEN), r32(entry + 0x10) as i32) as u32;
        sys::memmove(m + r32(m + M_OFFSET) + M_DATA, r32(entry + 0xc), n);
        sys::memmove(m + M_FROM, private + P_PEER, 0x10);
        mbuf_free(m);
        w32(entry + 0x10, n);
        return 0;
    }
    if op == 2 {
        let m = mbuf_alloc();
        if m == 0 {
            sys::printf(MSG_OUT_OF_MBUFS, &[]);
            w32(entry + E_ERROR, 8);
            return 8;
        }
        let count = r32(entry + 0x10);
        if (count as i32) >= 0x5dd {
            mbuf_free(m);
            sys::printf(MSG_TOO_LARGE, &[]);
            w32(entry + E_ERROR, 8);
            return 8;
        }
        w32(m + M_OFFSET, M_SEND_OFFSET);
        sys::memmove(r32(entry + 0xc), m + 0x7c, count);
        w16(m + M_LEN, count);
        if (udp_output(entry, r32(r32(entry + E_PRIVATE) + P_IFACE), m) as i32) < 0 {
            return r32(entry + E_ERROR);
        }
        return 0;
    }
    sys::printf(MSG_BAD_FUNCTION, &[]);
    w32(entry + E_ERROR, 8);
    8
}

/// How many bytes the next received datagram holds.
pub fn net_read_status(entry: u32) -> u32 {
    let socket = socket_entry(s16(r32(entry + E_PRIVATE) + P_SOCKET) as u32);
    let queue = r32(socket + SOCKET_QUEUE);
    if queue == 0 {
        w32(entry + E_ERROR, 3);
        return 3;
    }
    w32(entry + 0x10, s16(queue + M_LEN) as u32);
    0
}

/// Device control: bind a port (0x6e01), set the interface address (0x6e03), or whatever the
/// driver understands.
pub fn net_ioctl(entry: u32) -> u32 {
    let command = r32(entry + 0xc);
    let argument = r32(entry + 0x10);
    match command {
        IOCTL_BIND_PORT => {
            let private = r32(entry + E_PRIVATE);
            if s16(private + P_SOCKET) >= 0 {
                sys::printf(MSG_ALREADY_BOUND, &[]);
                w32(entry + E_ERROR, 8);
                return 8;
            }
            w16(private + P_PORT, argument);
            let socket = socket_bind(argument & 0xffff);
            if socket != 0 {
                let index = socket.wrapping_sub(socket_entry(0)) as i32 / SOCKET_SIZE as i32;
                w16(r32(entry + E_PRIVATE) + P_SOCKET, index as u32);
                return 0;
            }
            sys::printf(MSG_OUT_OF_SOCKETS, &[]);
            w32(entry + E_ERROR, 0x10);
            0x10
        }
        IOCTL_SET_ADDRESS => {
            let iface = r32(r32(entry + E_PRIVATE) + P_IFACE);
            sys::memset_zero(iface + IF_ADDRESS, 0x10);
            w16(iface + IF_ADDRESS, 2);
            w32(iface + IF_ADDRESS + 4, r32(argument));
            let iface = r32(r32(entry + E_PRIVATE) + P_IFACE);
            w16(iface + IF_FLAGS, r16(iface + IF_FLAGS) | IF_FLAG_ADDRESS_SET);
            arp_whohas(r32(r32(entry + E_PRIVATE) + P_IFACE), iface + IF_IP);
            0
        }
        _ => sys::call1(r32(r32(r32(entry + E_PRIVATE) + P_IFACE) + IF_IOCTL), entry),
    }
}

/// Close: stop polling, let the driver close, free the socket and the per-open block.
pub fn net_close(entry: u32) -> u32 {
    w32(entry + E_MODE, r32(entry + E_MODE) & !MODE_POLLED);
    let slot = iface_slot(r32(entry + E_UNIT));
    (sys::driver(r32(slot) - 1).close)(entry);
    let mut private = r32(entry + E_PRIVATE);
    let index = s16(private + P_SOCKET);
    if index >= 0 {
        free_socket(index as u32);
        private = r32(entry + E_PRIVATE);
    }
    w16(private + P_SOCKET, 0xffff);
    let private = r32(entry + E_PRIVATE);
    if private != 0 {
        sys::free(private);
        w32(entry + E_PRIVATE, 0);
    }
    0
}

/// The text of an Ethernet address, in a buffer of the stack's.
pub fn format_mac(mac: u32) -> u32 {
    let text = sys::addr_of(&MAC_TEXT);
    let b = |i: u32| r8(mac + i);
    sys::sprintf(text, FMT_MAC, &[b(0), b(1), b(2), b(3), b(4), b(5)]);
    text
}

/// The routine device operations reach: run the operation in the entry's first word.
pub extern "C" fn net_driver_dispatch(_node: u32, entry: u32) -> u32 {
    match r32(entry) {
        OP_INIT => net_init(),
        OP_OPEN => net_open(entry),
        OP_CLOSE => net_close(entry),
        OP_READ => ifstrategy(entry, 1),
        OP_WRITE => ifstrategy(entry, 2),
        OP_READ_STATUS => net_read_status(entry),
        OP_POLL => {
            net_poll(entry);
            u32::MAX
        }
        OP_IOCTL => net_ioctl(entry),
        _ => u32::MAX,
    }
}

/// Forget every socket.
pub fn net_clear_state() {
    sys::memset_zero(sys::addr_of(&SOCKETS), SOCKET_COUNT * SOCKET_SIZE);
}

/// The socket for `port`, with one more reference, or a free one set up for it; 0 when all five
/// are in use.
pub fn socket_bind(port: u32) -> u32 {
    let found = socket_find(port);
    if found != 0 {
        w32(found, r32(found).wrapping_add(1));
        return found;
    }
    for i in 0..SOCKET_COUNT {
        let s = socket_entry(i);
        if (r32(s) as i32) <= 0 {
            w32(s + SOCKET_QUEUE, 0);
            w32(s, 1);
            w16(s + SOCKET_PORT, port);
            return s;
        }
    }
    0
}

/// The socket in use that is bound to `port`, or 0.
pub fn socket_find(port: u32) -> u32 {
    for i in 0..SOCKET_COUNT {
        let s = socket_entry(i);
        if (r32(s) as i32) > 0 && port & 0xffff == r16(s + SOCKET_PORT) {
            return s;
        }
    }
    0
}

/// Drop a reference to socket `index`; the last one frees its queued datagrams.
pub fn free_socket(index: u32) {
    if index >= SOCKET_COUNT {
        sys::printf(MSG_BAD_INDEX, &[index]);
        return;
    }
    let s = socket_entry(index);
    let count = (r32(s) as i32).wrapping_sub(1);
    w32(s, count as u32);
    let mut count = count;
    if count < 0 {
        w32(s, 0);
        sys::printf(MSG_NEGATIVE_COUNT, &[index]);
        count = r32(s) as i32;
    }
    if count == 0 {
        loop {
            let m = socket_dequeue(s);
            if m == 0 {
                break;
            }
            mbuf_free(m);
        }
    }
}

/// Queue a received datagram on the socket, noting where it came from. A socket holds eight;
/// the ninth is dropped (freed) and 0 is returned.
pub fn socket_enqueue(socket: u32, from: u32, m: u32) -> u32 {
    for i in 0..0x10 {
        w8(m + M_FROM + i, r8(from + i));
    }
    w32(m + M_NEXT, 0);
    let mut last = r32(socket + SOCKET_QUEUE);
    if last == 0 {
        w32(socket + SOCKET_QUEUE, m);
        return 1;
    }
    let mut queued = 1;
    while r32(last + M_NEXT) != 0 {
        last = r32(last + M_NEXT);
        queued += 1;
    }
    if queued >= SOCKET_QUEUE_LIMIT as i32 {
        mbuf_free(m);
        return 0;
    }
    w32(last + M_NEXT, m);
    1
}

/// Take the first queued datagram off the socket; 0 when there is none.
pub fn socket_dequeue(socket: u32) -> u32 {
    let m = r32(socket + SOCKET_QUEUE);
    if m != 0 {
        w32(socket + SOCKET_QUEUE, r32(m + M_NEXT));
    }
    m
}

/// A packet arrived from the Ethernet driver: check the IP header and hand a UDP datagram to its
/// socket. Anything else is dropped.
pub fn ip_input(iface: u32, m: u32) {
    let len = s16(m + M_LEN) as u32;
    if len < IP_HEADER_BYTES {
        return drop_packet(m, WHY_IP_HEADER_LENGTH);
    }
    let ip = m + r32(m + M_OFFSET) + M_DATA;
    let header = (r8(ip) & 0xf) * 4;
    if len < header {
        return drop_packet(m, WHY_IP_HEADER_LENGTH);
    }
    if IP_INPUT_CHECKSUM {
        let sum = in_cksum(m, header);
        w16(ip + 0xa, sum);
        if sum & 0xffff != 0 {
            return drop_packet(m, WHY_IP_CHECKSUM);
        }
    }
    let total = r16(ip + 2);
    w16(ip + 2, total);
    let total = s16(ip + 2);
    if total < header as i32 {
        return drop_packet(m, WHY_IP_LENGTH);
    }
    w16(ip + 6, r16(ip + 6));
    w16(ip + 4, r16(ip + 4));
    if s16(m + M_LEN) < total {
        return drop_packet(m, WHY_IP_PACKET_LENGTH);
    }
    w16(m + M_LEN, total as u32);
    if header >= 0x15 {
        return drop_packet(m, WHY_IP_OPTIONS);
    }
    if r32(ip + 0x10) == r32(iface + IF_IP) || s16(iface + IF_FLAGS) & 0x100 != 0 {
        let fragment = s16(ip + 6);
        w16(ip + 2, (s16(ip + 2) - header as i32) as u32);
        if fragment & 0x2000 != 0 || fragment != 0 {
            return drop_packet(m, WHY_IP_FRAGMENTS);
        }
        if r8(ip + 9) == PROTO_UDP {
            return udp_input(iface, m);
        }
    }
    mbuf_free(m);
}

/// Say why a packet is dropped, when debugging, and free it.
fn drop_packet(m: u32, why: &'static [u8]) {
    drop_reason(why);
    mbuf_free(m);
}

/// Fill in and send an IP packet: version and header length, an identification, the sender
/// address if there is none, the length check against the interface and the header checksum.
pub fn ip_output(iface: u32, m: u32, to: u32) -> u32 {
    let ip = m + r32(m + M_OFFSET) + M_DATA;
    let first = r8(ip);
    let fragment = s16(ip + 6) as u32;
    let first = (first & 0xf0) | 5;
    w8(ip, first);
    w8(ip, (first & 0xf) | 0x40);
    w16(ip + 6, fragment & 0x4000);
    w16(ip + 4, u32::from(*IP_ID.get()));
    *IP_ID.get() = IP_ID.get().wrapping_add(1);
    if sys::inet_lnaof(r32(ip + 0xc)) == 0 {
        w32(ip + 0xc, r32(iface + IF_IP));
    }
    let total = s16(ip + 2);
    if s16(iface + IF_MTU) < total {
        sys::printf(MSG_IP_TOO_LARGE, &[0x14]);
        mbuf_free(m);
        return u32::MAX;
    }
    w16(ip + 2, total as u32);
    w16(ip + 6, r16(ip + 6));
    w16(ip + 0xa, 0);
    let sum = in_cksum(m, IP_HEADER_BYTES);
    w16(ip + 0xa, sum);
    sys::call3(r32(iface + IF_TRANSMIT), iface, m, to)
}

/// A UDP datagram: check its length and checksum, strip the headers and queue it on the socket
/// bound to its port.
pub fn udp_input(_iface: u32, m: u32) {
    if (s16(m + M_LEN) as u32) < 0x1c {
        return drop_packet(m, WHY_UDP_HEADER_LENGTH);
    }
    let base = m + r32(m + M_OFFSET);
    let ip = base + M_DATA;
    let udp_length = r16(ip + 0x18);
    let length = udp_length as i32;
    if s16(ip + 2) < length {
        return drop_packet(m, WHY_UDP_PACKET_LENGTH);
    }
    if sys::env_udpcksum() != 0 && r16(ip + 0x1a) != 0 {
        w32(ip + 4, 0);
        w32(ip, 0);
        w8(ip + 8, 0);
        w16(ip + 0xa, udp_length);
        let sum = in_cksum(m, (length + 0x14) as u32);
        w16(ip + 0x1a, sum);
        if sum & 0xffff != 0 {
            return drop_packet(m, WHY_UDP_CHECKSUM);
        }
    }
    w16(m + M_LEN, (length - 8) as u32);
    w32(m + M_OFFSET, r32(m + M_OFFSET) + 0x1c);
    let socket = socket_find(r16(ip + 0x16));
    if socket == 0 {
        return drop_packet(m, WHY_UDP_PORT);
    }
    let from = sys::addr_of(&UDP_FROM);
    w16(from, 2);
    w16(from + 2, r16(ip + 0x14));
    w32(from + 4, r32(ip + 0xc));
    if socket_enqueue(socket, from, m) == 0 {
        drop_reason(WHY_UDP_SOCKET_BUFFER);
    }
}

/// Build the UDP and IP headers (pseudo-header first, for the checksum) around the data an
/// ifstrategy write left in the mbuf, and send it through `ip_output`.
pub fn udp_output(entry: u32, iface: u32, m: u32) -> u32 {
    let length = s16(m + M_LEN) as u32;
    let offset = r32(m + M_OFFSET).wrapping_sub(0x1c);
    w32(m + M_OFFSET, offset);
    if (offset as i32) < 0 {
        sys::printf(MSG_UDP_FAILURE, &[]);
        return u32::MAX;
    }
    w16(m + M_LEN, length.wrapping_add(0x1c));
    let ip = m + offset + M_DATA;
    w32(ip, 0);
    w32(ip + 4, 0);
    w8(ip + 8, 0);
    w8(ip + 9, PROTO_UDP);
    w16(ip + 0xa, (length & 0xffff) + 8);
    let private = r32(entry + E_PRIVATE);
    w32(ip + 0xc, r32(iface + IF_IP));
    w32(ip + 0x10, r32(private + P_DEST_ADDR));
    w16(ip + 0x14, r16(r32(entry + E_PRIVATE) + P_PORT));
    w16(ip + 0x16, r16(r32(entry + E_PRIVATE) + P_DEST_PORT));
    let udp_length = s16(ip + 0xa);
    sys::with_stack_words::<4, u32>(|to| {
        sys::memset_zero(to, 0x10);
        w16(to, 2);
        w32(to + 4, r32(r32(entry + E_PRIVATE) + P_DEST_COPY_ADDR));
        w16(ip + 0x1a, 0);
        w16(ip + 0x18, udp_length as u32);
        if sys::env_udpcksum() != 0 {
            let sum = in_cksum(m, length.wrapping_add(0x1c));
            w16(ip + 0x1a, sum);
            if sum & 0xffff == 0 {
                w16(ip + 0x1a, 0xffff);
            }
        }
        w16(ip + 2, length.wrapping_add(0x1c));
        w8(ip + 8, DEFAULT_TTL);
        ip_output(iface, m, to)
    })
}

/// The Internet checksum of the first `len` bytes of the mbuf's packet (fewer when it holds
/// fewer, which it says), as the complement of the ones-complement sum.
pub fn in_cksum(m: u32, len: u32) -> u32 {
    let held = s16(m + M_LEN);
    let n = if (len as i32) < held { len } else { held as u32 };
    let data = m + r32(m + M_OFFSET) + M_DATA;
    let sum = if data & 1 != 0 {
        sys::swap16(sys::cksum_sum(data, n, 0) & 0xffff)
    } else {
        sys::cksum_sum(data, n, 0)
    };
    let missing = len.wrapping_sub(n);
    if missing != 0 {
        sys::printf(MSG_CKSUM_SHORT, &[missing]);
    }
    !sum & 0xffff
}

/// Under `DEBUG`, say a packet was dropped for `why`.
pub fn drop_reason(why: &'static [u8]) {
    if sys::env_debug() != 0 {
        sys::printf(FMT_ERROR, &[sys::static_addr(why)]);
    }
}

/// Forget every mbuf.
pub fn mbuf_init() {
    *MBUFS_IN_USE.get() = 0;
    *MBUF_FREE_HEAD.get() = 0;
    *MBUF_FREE_COUNT.get() = 0;
}

/// An mbuf: the first free one, or a new block from the heap. One that would cross a 4 KiB
/// boundary is put aside and another is asked for.
pub fn mbuf_alloc() -> u32 {
    let mut m = *MBUF_FREE_HEAD.get();
    if m != 0 {
        *MBUF_FREE_COUNT.get() = MBUF_FREE_COUNT.get().wrapping_sub(1);
        *MBUF_FREE_HEAD.get() = r32(m + M_NEXT);
    } else {
        loop {
            m = sys::malloc_dma(MBUF_SIZE);
            if m == 0 {
                sys::panic(MSG_CANNOT_ALLOCATE);
            }
            if (m + MBUF_SIZE) >> 12 == m >> 12 {
                break;
            }
            w32(m + M_NEXT, *MBUF_REJECTS.get());
            *MBUF_REJECTS.get() = m;
        }
    }
    w16(m + M_LEN, 0);
    w32(m + M_OFFSET, 0);
    w16(m + M_IN_USE, 1);
    w32(m + M_NEXT, 0);
    let used = MBUFS_IN_USE.get().wrapping_add(1);
    *MBUFS_IN_USE.get() = used;
    if (used as i32) >= MBUF_IN_USE_WARN as i32 && (sys::env_debug() != 0 || sys::env_verbose() != 0) {
        sys::printf(MSG_MBUF_MAXIMUM, &[]);
    }
    m
}

/// Give an mbuf back: to the free list while it holds fewer than 40, else to the heap along with
/// the blocks put aside. An mbuf that is not in use is left alone.
pub fn mbuf_free(m: u32) {
    if s16(m + M_IN_USE) == 0 {
        return;
    }
    w16(m + M_IN_USE, 0);
    if (*MBUF_FREE_COUNT.get() as i32) < MBUF_FREE_KEEP as i32 {
        *MBUF_FREE_COUNT.get() += 1;
        w32(m + M_NEXT, *MBUF_FREE_HEAD.get());
        *MBUF_FREE_HEAD.get() = m;
    } else {
        sys::free_dma(m);
        let mut block = *MBUF_REJECTS.get();
        while block != 0 {
            let next = r32(block + M_NEXT);
            sys::free(block);
            block = next;
            *MBUF_REJECTS.get() = next;
        }
    }
    let used = (*MBUFS_IN_USE.get()).wrapping_sub(1);
    *MBUFS_IN_USE.get() = used;
    if (used as i32) < 0 {
        sys::panic(MSG_MBUF_COUNT_NEGATIVE);
    }
}

/// Clear the ARP cache and forget the entry used last.
pub fn arp_init() {
    sys::memset_zero(arp_base(), ARP_TABLE_BYTES);
    *ARP_LAST.get() = 0;
}

/// Clear the address of every entry in use, as `arp_cache_clear`, and forget the one used last.
pub fn arp_flush() {
    for i in 0..ARP_ENTRY_COUNT {
        let entry = arp_base() + i * ARP_ENTRY_SIZE;
        if r8(entry + ARP_STATE) != 0 {
            arp_cache_clear(entry);
        }
    }
    *ARP_LAST.get() = 0;
}

/// The signal handler of the ARP wait: return to where the wait began.
pub extern "C-unwind" fn arp_timeout() {
    sys::longjmp(&ARP_JUMP, 1)
}

/// The bucket an address hashes to: the first of its five entries.
fn arp_bucket(ip: u32) -> u32 {
    let hash = ((ip >> 16) ^ ip) & 0x7fff;
    arp_base() + (hash as i32 % ARP_BUCKETS as i32) as u32 * ARP_WAYS * ARP_ENTRY_SIZE
}

/// The cache entry for `ip` in its bucket, or 0.
fn arp_lookup(ip: u32) -> u32 {
    let mut entry = arp_bucket(ip);
    for _ in 0..ARP_WAYS {
        if r32(entry) == ip {
            return entry;
        }
        entry += ARP_ENTRY_SIZE;
    }
    0
}

/// Forget an entry's address.
pub fn arp_cache_clear(entry: u32) {
    w32(entry, 0);
}

/// A cache entry for the address at `ip`: a free one in its bucket, or the next in turn when
/// all five are in use, marked as used.
pub fn arp_cache_alloc(ip: u32) -> u32 {
    let bucket = arp_bucket(r32(ip));
    let mut entry = bucket;
    let mut tried = 0;
    loop {
        tried += 1;
        if r8(entry + ARP_STATE) == 0 {
            break;
        }
        if tried == ARP_WAYS {
            entry = bucket + *ARP_EVICT.get() * ARP_ENTRY_SIZE;
            *ARP_EVICT.get() = (*ARP_EVICT.get() + 1) % ARP_WAYS;
            arp_cache_clear(entry);
            break;
        }
        entry += ARP_ENTRY_SIZE;
    }
    w8(entry + ARP_STATE, ARP_STATE_USED);
    w32(entry, r32(ip));
    entry
}

/// Broadcast an ARP request for `ip` and wait for the reply to resolve its cache entry, asking
/// again after each two-second timeout. After three the cache is cleared.
pub fn arp_whohas(iface: u32, ip: u32) {
    let our_ip = r32(iface + IF_IP);
    let old_handler = sys::signal_set_handler(SIGNAL_TIMEOUT, sys::code_addr(arp_timeout));
    let old_timeout = sys::timeout_arm(0);
    let mut tries = 0u32;
    loop {
        let finished = sys::jump_guard(&ARP_JUMP, || arp_request_and_wait(iface, ip, our_ip, old_handler, old_timeout));
        if finished {
            return;
        }
        tries = core::hint::black_box(tries) + 1;
        if tries >= ARP_TRIES {
            arp_flush();
            sys::printf(MSG_ARP_GIVE_UP, &[]);
            return;
        }
    }
}

/// One round of `arp_whohas`: send the request, arm the timeout and poll until the entry is
/// resolved.
fn arp_request_and_wait(iface: u32, ip: u32, our_ip: u32, old_handler: u32, old_timeout: u32) {
    let m = mbuf_alloc();
    if m == 0 {
        sys::printf(MSG_ARP_NO_MBUF, &[]);
        return;
    }
    w16(m + M_LEN, ARP_FRAME_BYTES);
    let offset = M_SEND_OFFSET - s16(m + M_LEN) as u32;
    let arp = m + offset + M_DATA;
    w32(m + M_OFFSET, offset);
    sys::memset_zero(arp, ARP_PACKET_BYTES);
    sys::with_stack_words::<4, ()>(|to| {
        sys::memmove(sys::static_addr(&BROADCAST_MAC), to + 2, 6);
        w16(to + 0xe, ETHERTYPE_ARP);
        w16(arp, 1);
        w16(arp + 2, ETHERTYPE_IP);
        w8(arp + 4, 6);
        w8(arp + 5, 4);
        w16(arp + 6, 1);
        sys::memmove(iface + IF_MAC, arp + 8, 6);
        sys::memmove(iface + IF_IP, arp + 0xe, 4);
        sys::memmove(ip, arp + 0x18, 4);
        w16(to, 0);
        sys::call3(r32(iface + IF_TRANSMIT), iface, m, to);
    });
    if our_ip == r32(ip) {
        return;
    }
    sys::timeout_arm(ARP_WAIT_SECONDS);
    loop {
        sys::idle_poll();
        let entry = arp_lookup(r32(ip));
        if entry != 0 && r8(entry + ARP_STATE) & ARP_STATE_RESOLVED != 0 {
            break;
        }
    }
    sys::timeout_arm(0);
    sys::signal_set_handler(SIGNAL_TIMEOUT, old_handler);
    sys::timeout_arm(old_timeout);
}

/// Copy the Ethernet address for `ip` to `out`: the last one used, the broadcast address, or the
/// cache's (asked for when missing). Our own address gives none.
pub fn arp_resolve(iface: u32, ip: u32, out: u32) {
    let last = *ARP_LAST.get();
    if last != 0 && r32(last) == r32(ip) {
        for i in 0..6 {
            w8(out + i, r8(*ARP_LAST.get() + 4 + i));
        }
        return;
    }
    if sys::env_debug() != 0 {
        sys::printf(FMT_ARP_RESOLVE, &[sys::inet_ntoa(r32(ip))]);
    }
    let address = r32(ip);
    // Stock first compares the zero-extended address with -1 and never matches; the host-part
    // test below catches the broadcast address anyway.
    if sys::inet_lnaof(address) == sys::inet_lnaof(u32::MAX) {
        sys::memmove(sys::static_addr(&BROADCAST_MAC), out, 6);
        if sys::env_debug() != 0 {
            sys::printf(MSG_BROADCAST, &[]);
        }
        return;
    }
    if r32(iface + IF_IP) == address {
        if sys::env_debug() != 0 {
            sys::printf(MSG_LOCAL_HOST, &[]);
        }
        return;
    }
    let mut entry = arp_lookup(address);
    if entry == 0 {
        entry = arp_cache_alloc(ip);
    }
    if r8(entry + ARP_STATE) & ARP_STATE_RESOLVED == 0 {
        arp_whohas(iface, ip);
    }
    sys::memmove(entry + ARP_MAC, out, 6);
    *ARP_LAST.get() = entry;
    if sys::env_debug() != 0 {
        sys::printf(FMT_ETHER, &[format_mac(out)]);
    }
}

/// An ARP packet arrived: learn the sender's Ethernet address and answer a request for our
/// address. A packet claiming our own address is reported, and answered when it is a request.
pub fn arp_input(iface: u32, m: u32) {
    if (s16(m + M_LEN) as u32) < ARP_PACKET_BYTES {
        return mbuf_free(m);
    }
    let arp = m + r32(m + M_OFFSET) + M_DATA;
    if r16(arp + 2) != ETHERTYPE_IP {
        return mbuf_free(m);
    }
    sys::with_stack_words::<8, ()>(|frame| {
        // `frame` holds our address, the sender's and the target's, and the destination record.
        let (ours, target, sender, to) = (frame, frame + 4, frame + 8, frame + 0xc);
        w32(ours, r32(iface + IF_IP));
        sys::memmove(arp + 0xe, sender, 4);
        sys::memmove(arp + 0x18, target, 4);
        let sender_mac = arp + 8;
        if sys::memcmp(sender_mac, iface + IF_MAC, 6) == 0 {
            return mbuf_free(m);
        }
        let reply_to;
        if r32(sender) == r32(ours) {
            sys::printf(MSG_DUPLICATE_IP, &[]);
            let b = |i: u32| r8(arp + i);
            sys::printf(FMT_SENDER_MAC, &[b(8), b(9), b(0xa), b(0xb), b(0xc), b(0xd)]);
            if r16(arp + 6) != 1 {
                return mbuf_free(m);
            }
            reply_to = arp + 0x12;
        } else {
            let mut entry = arp_lookup(r32(sender));
            if entry != 0 {
                sys::memmove(sender_mac, entry + ARP_MAC, 6);
                w8(entry + ARP_STATE, r8(entry + ARP_STATE) | ARP_STATE_RESOLVED);
            }
            if r32(target) != r32(ours) {
                return mbuf_free(m);
            }
            if entry == 0 {
                entry = arp_cache_alloc(sender);
                sys::memmove(sender_mac, entry + ARP_MAC, 6);
                w8(entry + ARP_STATE, r8(entry + ARP_STATE) | ARP_STATE_RESOLVED);
            }
            if r16(arp + 6) != 1 {
                return mbuf_free(m);
            }
            reply_to = arp + 0x12;
        }
        // Turn the request around: it goes back to its sender, from us.
        sys::memmove(sender_mac, reply_to, 6);
        sys::memmove(arp + 0xe, arp + 0x18, 4);
        sys::memmove(iface + IF_MAC, sender_mac, 6);
        sys::memmove(ours, arp + 0xe, 4);
        w16(arp + 6, 2);
        sys::memmove(reply_to, to + 2, 6);
        w16(to + 0xe, ETHERTYPE_ARP);
        w16(to, 0);
        sys::call3(r32(iface + IF_TRANSMIT), iface, m, to);
    });
}

// The names the module map gives routines other groups call.
pub use mbuf_alloc as warning_0251ec;
pub use arp_input as net_stack_fn_026e50;
pub use arp_resolve as net_stack_fn_026ba8;
pub use ip_input as net_stack_fn_020ff0;
pub use mbuf_free as net_stack_fn_025314;

/// Host tests: forget the mbufs, the ARP state and the identification counter.
#[cfg(test)]
pub fn reset_for_test() {
    for g in [&MBUFS_IN_USE, &MBUF_FREE_HEAD, &MBUF_FREE_COUNT, &MBUF_REJECTS, &ARP_LAST, &ARP_EVICT] {
        *g.get() = 0;
    }
    *IP_ID.get() = 0;
}
