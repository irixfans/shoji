# Scenarios for rec/net_boot.py: each is (name, [operation lines]); see net_boot.py for the operations.
import struct

ENTRY = 0x80610000
PRIV = 0x80611000
IFREC = 0x80612000
FSOP = 0x80614000
BUF = 0x80630000
OUR_IP = 0xC0A80105
OUR_MAC = bytes.fromhex("080069000001")
PEER_MAC = bytes.fromhex("08006900aa09")
SOCKETS, MAC_TEXT, RECORDS = 0x81062380, 0x81062360, 0x8106F788
TRANSMIT, IFACE_IOCTL, IFACE_POLL, DRIVER = 0x80710100, 0x80710110, 0x80710120, 0x80710130


def flat(*ops):
    out = []
    for o in ops:
        if isinstance(o, (list, tuple)):
            out += flat(*o)
        else:
            out.append(o)
    return out


def iface(mtu=1500, flags=0x43):
    return [
        "IFACEREC %#x" % IFREC, "W16 %#x %d" % (IFREC + 2, mtu), "W16 %#x %#x" % (IFREC + 4, flags), "W32 %#x %#x" % (IFREC + 0xC, OUR_IP),
        "BYTES %#x %s" % (IFREC + 0x48, OUR_MAC.hex()), "W32 %#x %#x" % (IFREC + 0x28, TRANSMIT),
        "W32 %#x %#x" % (IFREC + 0x2C, IFACE_IOCTL), "W32 %#x %#x" % (IFREC + 0x30, IFACE_POLL),
    ]


def entry(unit=0, mode=0, priv=PRIV, key=0):
    return ["W32 %#x %#x" % (ENTRY + 0x28, priv), "W32 %#x %d" % (ENTRY + 0x24, unit), "W32 %#x %#x" % (ENTRY + 4, key), "W32 %#x %#x" % (ENTRY + 0x2C, mode)]



def socket_table(*entries):
    ops = []
    for i, (count, port, head) in enumerate(entries):
        ops += ["W32 %#x %d" % (SOCKETS + 12 * i, count), "W16 %#x %#x" % (SOCKETS + 12 * i + 4, port), "W32 %#x %#x" % (SOCKETS + 12 * i + 8, head)]
    return ops


# ---------------------------------------------------------------- the loaders
COMP = 0x80615000
PATHSTR = 0x80616000
ENVSTR = 0x80617000
PKT = 0x80618000
DIRBLK = 0x80619000
SRV_IP = 0xC0A80101
SRV_PORT = 0x6001
BOOT_SCENARIOS = []


def B(name, *ops):
    BOOT_SCENARIOS.append((name, flat(boot_watch(), *ops)))


def boot_watch():
    return [
        "WATCH %#x 0x20" % MAC_TEXT, "WATCH %#x 0x3c" % SOCKETS, "WATCH %#x 0xc0" % RECORDS, "WATCH %#x 0x140" % ENTRY, "WATCH %#x 0x140" % PRIV,
        "WATCH %#x 0x100" % IFREC, "WATCH %#x 0x40" % FSOP, "WATCH %#x 0x400" % BUF, "WATCH %#x 0x2000" % DMA, "WATCH %#x 0x400" % PKT,
        "WATCH %#x 0x400" % DIRBLK,
    ]


DMA = 0x81500000


def string(addr, text):
    return "STR %#x %s" % (addr, text.encode().hex())


def env(name, text, slot):
    return [string(ENVSTR + 0x40 * slot, text), "GETENV %s %#x" % (name, ENVSTR + 0x40 * slot)]


def fsop(unit=0, mode=0, path="host:file", position=0):
    return [
        iface(), entry(unit=unit, mode=mode), "W32 %#x %#x" % (PRIV + 0x134, IFREC), "W16 %#x 0xffff" % (PRIV + 0x102),
        "W32 %#x %#x" % (FSOP + 4, COMP), "W32 %#x 0x25" % (COMP + 4), "W32 %#x %#x" % (FSOP + 8, DRIVER), "W32 %#x %#x" % (FSOP + 0xC, ENTRY),
        "W32 %#x %#x" % (FSOP + 0x10, PATHSTR), string(PATHSTR, path), "W32 %#x %#x" % (ENTRY + 0x18, position),
    ]


def rec(unit=0, block=-1, done=0, data=0, pos=0, left=0, port=0, member_block=0, member_size=0):
    base = RECORDS + 0x30 * unit
    return [
        "W32 %#x %#x" % (base, block & 0xFFFFFFFF), "W32 %#x %d" % (base + 4, done), "W32 %#x %#x" % (base + 8, data), "W32 %#x %#x" % (base + 0xC, pos),
        "W32 %#x %#x" % (base + 0x10, left), "W16 %#x %#x" % (base + 0x14, port), "W32 %#x %#x" % (base + 0x28, member_block), "W32 %#x %#x" % (base + 0x2C, member_size),
    ]


def data_packet(block, payload):
    return struct.pack(">HH", 3, block) + payload


def tftp_error(code, text):
    return struct.pack(">HH", 5, code) + text.encode() + b"\0"


def read(pkt, port=SRV_PORT, ip=SRV_IP):
    return "DRVREAD %s %#x %#x" % (pkt.hex(), port, ip)


def rand(t, lo=0x400, hi=0xFFFF):
    b0, b1, b2, b3 = t & 0xFF, (t >> 8) & 0xFF, (t >> 16) & 0xFF, (t >> 24) & 0xFF
    v = (((b1 * b2) + b0) * b3) & 0xFFFFFFFF
    if v & 0x80000000:
        v -= 1 << 32
    v >>= t & 7
    a = abs(v)
    return a % (hi - lo) + lo


def bootp_reply(xid, yiaddr=0, siaddr=SRV_IP, giaddr=0, sname=b"", file=b"", mac=OUR_MAC, op=2, size=300):
    p = bytearray(size)
    p[0], p[1], p[2] = op, 1, 6
    struct.pack_into(">I", p, 4, xid)
    struct.pack_into(">III", p, 0x10, yiaddr, siaddr, giaddr)
    p[0x1C:0x22] = mac
    p[0x2C:0x2C + len(sname)] = sname
    p[0x6C:0x6C + len(file)] = file
    return bytes(p)


def tpd_block(entries, swapped=False, bad_sum=False):
    blk = bytearray(512)
    struct.pack_into(">I", blk, 0, 0xACED1234)
    for i, (name, start, size) in enumerate(entries):
        o = 0x20 + 0x18 * i
        blk[o:o + len(name)] = name.encode()
        struct.pack_into(">II", blk, o + 0x10, start, size)
    total = sum(struct.unpack(">128I", bytes(blk))) & 0xFFFFFFFF
    struct.pack_into(">I", blk, 4, (-total) & 0xFFFFFFFF if not bad_sum else 0x1234)
    if swapped:
        words = struct.unpack(">128I", bytes(blk))
        blk = bytearray(struct.pack("<128I", *words))
        return bytes(blk)
    return bytes(blk)


def swapped_tpd(entries):
    """A directory of the other byte order: only the header words and the entries' block and size are swapped by the code."""
    blk = bytearray(tpd_block(entries))
    struct.pack_into("<I", blk, 0, 0xACED1234)
    for o in range(4, 0x20, 4):
        struct.pack_into("<I", blk, o, struct.unpack_from(">I", tpd_block(entries), o)[0])
    for i in range(20):
        o = 0x20 + 0x18 * i + 0x10
        struct.pack_into("<II", blk, o, *struct.unpack_from(">II", tpd_block(entries), o))
    return bytes(blk)


# -- registration and dispatch
B("tftp_helper", "W32 %#x 0x1234" % (RECORDS + 0x40), "W32 %#x 0x77" % (RECORDS + 0x30), "CALLV tftp_helper")
B("tftp_init", "CALLV tftp_init")
B("dispatch", fsop(), "W32 %#x 0" % FSOP, "CALL tftp_dispatch %#x" % FSOP, "W32 %#x 0x24" % (COMP + 4), "CALL tftp_dispatch %#x" % FSOP,
  "W32 %#x 4" % FSOP, "CALL tftp_dispatch %#x" % FSOP, "W32 %#x 5" % FSOP, "CALL tftp_dispatch %#x" % FSOP,
  "W32 %#x 9" % FSOP, "CALL tftp_dispatch %#x" % FSOP, "W32 %#x 1" % (ENTRY + 0x14), "CALL tftp_dispatch %#x" % FSOP)
B("get_rand", "TIME 0x2c1f3a55", "CALL get_rand 0x400 0xffff", "ENV debug 1", "TIME 0xd5e0c3f9", "CALL get_rand 0x400 0xffff", "TIME 0x01020307", "CALL get_rand 10 20", "TIME 0",
  "CALL get_rand 0 5")
# -- BOOTP
B("bootp_build", "TIME 0x2c1f3a55", fsop(), string(ENVSTR, "bigserver"), string(ENVSTR + 0x40, "unix.bin"), "CALLV bootp_build %#x %#x %#x %#x 0xc0a80142" % (FSOP, PKT, ENVSTR, ENVSTR + 0x40),
  "TIME 0x44556677", "CALLV bootp_build %#x %#x 0 0 0" % (FSOP, PKT))
XID = rand(0x2C1F3A55)


def accept_case(name, pkt, **kw):
    B(name, "ENV debug 1", "TIME 0x2c1f3a55", fsop(), "SET TRANSACTION %#x" % XID, "BYTES %#x %s" % (PKT, pkt.hex()), "CALL bootp_accept %#x %#x %d" % (FSOP, PKT, kw.get("held", len(pkt))))


accept_case("bootp_accept_good", bootp_reply(XID))
accept_case("bootp_accept_short", bootp_reply(XID), held=100)
accept_case("bootp_accept_not_a_reply", bootp_reply(XID, op=1))
accept_case("bootp_accept_wrong_transaction", bootp_reply(XID + 1))
accept_case("bootp_accept_wrong_address", bootp_reply(XID, mac=PEER_MAC))
B("bootp_accept_quiet", fsop(), "SET TRANSACTION 7", "BYTES %#x %s" % (PKT, bootp_reply(8).hex()), "CALL bootp_accept %#x %#x 300" % (FSOP, PKT))
B("bootp_exchange_answered", "ENV debug 1", "TIME 0x2c1f3a55", fsop(), "TIME 0x2c1f3a55", "CALLV bootp_build %#x %#x 0 0 0" % (FSOP, PKT),
  read(bootp_reply(XID, yiaddr=0xC0A80142, file=b"vmunix")), "IDLE none", "CALL bootp_exchange %#x %#x %#x" % (FSOP, PKT, BUF))
B("bootp_exchange_skips_bad_replies", "ENV debug 1", fsop(), "SET TRANSACTION %#x" % XID, "BYTES %#x %s" % (PKT, bootp_reply(XID).hex()),
  read(bootp_reply(XID + 5)), read(bootp_reply(XID, op=1)), read(bootp_reply(XID)), "IDLE none", "IDLE none", "IDLE none", "CALL bootp_exchange %#x %#x %#x" % (FSOP, PKT, BUF))
B("bootp_exchange_retries", "ENV debug 1", fsop(), "SET TRANSACTION %#x" % XID, "BYTES %#x %s" % (PKT, bootp_reply(XID).hex()),
  read(bootp_reply(XID)), "IDLE timeout", "IDLE timeout", "IDLE none", "CALL bootp_exchange %#x %#x %#x" % (FSOP, PKT, BUF))
B("bootp_exchange_gives_up", "ENV debug 1", fsop(), "SET TRANSACTION %#x" % XID, "BYTES %#x %s" % (PKT, bootp_reply(XID).hex()),
  ["IDLE timeout" for _ in range(8)], "CALL bootp_exchange %#x %#x %#x" % (FSOP, PKT, BUF))

# -- TFTP
def peer(port=SRV_PORT, ip=SRV_IP, dest_ip=SRV_IP, dest_port=0x45):
    return ["W16 %#x %#x" % (PRIV + 0x106, port), "W32 %#x %#x" % (PRIV + 0x108, ip), "W32 %#x %#x" % (PRIV + 0x128, dest_ip), "W16 %#x %#x" % (PRIV + 0x126, dest_port)]


def recv_case(name, pkt, block=-1, held=None, port=0, rpeer=None, debug=1, verbose=1, done=0):
    B(name, "ENV debug %d" % debug, "ENV verbose %d" % verbose, fsop(), peer(**(rpeer or {})), rec(block=block, port=port, done=done),
      "BYTES %#x %s" % (PKT, pkt.hex()), "CALL tftprecv %#x %#x %d" % (FSOP, PKT, len(pkt) if held is None else held))


recv_case("recv_first_block", data_packet(1, bytes(range(256)) * 2))
recv_case("recv_first_block_short", data_packet(1, b"hello"))
recv_case("recv_first_block_from_another_address", data_packet(1, b"hello"), rpeer=dict(dest_ip=0xC0A80177))
recv_case("recv_first_block_wrong_number", data_packet(2, b"hello"))
recv_case("recv_next_block", data_packet(3, b"x" * 512), block=2, port=SRV_PORT)
recv_case("recv_block_from_the_wrong_port", data_packet(3, b"x" * 512), block=2, port=0x7000)
recv_case("recv_block_from_the_wrong_server", data_packet(3, b"x" * 512), block=2, port=SRV_PORT, rpeer=dict(ip=0xC0A80188))
recv_case("recv_old_block", data_packet(2, b"x" * 512), block=2, port=SRV_PORT)
recv_case("recv_short_packet", b"\x00\x03\x00", block=-1)
recv_case("recv_bad_opcode", struct.pack(">HH", 7, 1) + b"x", block=0, port=SRV_PORT)
recv_case("recv_error_packet", tftp_error(1, "File not found"), block=0, port=SRV_PORT)
recv_case("recv_error_busy", tftp_error(2, "Device or resource busy"), block=-1)
recv_case("recv_error_quiet", tftp_error(1, "File not found"), block=0, port=SRV_PORT, verbose=0, debug=0)
recv_case("recv_last_block_quiet", data_packet(4, b"y" * 511), block=3, port=SRV_PORT, debug=2, verbose=0)
recv_case("recv_empty_last_block", data_packet(4, b""), block=3, port=SRV_PORT)
B("ack", fsop(), rec(block=5), "ENV debug 2", "CALLV tftpack %#x" % FSOP, "ENV debug 0", "CALLV tftpack %#x" % FSOP, rec(block=0), "CALLV tftpack %#x" % FSOP,
  rec(block=-1), "ENV debug 1", "CALLV tftpack %#x" % FSOP)
B("abort", fsop(), rec(block=2), "ENV debug 1", "CALLV tftpabort %#x" % FSOP, "ENV debug 0", "CALLV tftpabort %#x" % FSOP)


def wait_case(name, events, packets, debug=1, verbose=0, block=1, port=SRV_PORT):
    B(name, "ENV debug %d" % debug, "ENV verbose %d" % verbose, fsop(), "W32 %#x %#x" % (FSOP + 0x14, DMA), rec(block=block, port=port, data=DMA + 4, left=0), peer(),
      events, packets, "CALL tftp_wait %#x" % FSOP)


wait_case("wait_for_the_next_block", ["IDLE none", "IDLE none"], [read(data_packet(2, b"z" * 512))])
wait_case("wait_ignores_a_stray_packet", ["IDLE none", "IDLE none"], [read(data_packet(9, b"q")), read(data_packet(2, b"z" * 512))])
wait_case("wait_times_out", ["IDLE timeout"], [])
wait_case("wait_spinner", ["IDLE none"], [read(data_packet(2, b"z" * 100))], verbose=1)
wait_case("wait_error_packet", ["IDLE none"], [read(tftp_error(3, "Disk full"))], verbose=1)
B("read_block", "ENV debug 2", fsop(), "W32 %#x %#x" % (FSOP + 0x14, DMA), rec(block=1, port=SRV_PORT, data=DMA + 4), peer(), "IDLE none", read(data_packet(2, b"r" * 512)),
  "CALL tftpread %#x" % FSOP)
B("read_block_after_one_timeout", "ENV debug 2", fsop(), "W32 %#x %#x" % (FSOP + 0x14, DMA), rec(block=1, port=SRV_PORT, data=DMA + 4), peer(), "IDLE timeout", "IDLE none",
  read(data_packet(2, b"r" * 300)), "CALL tftpread %#x" % FSOP)
B("read_block_gives_up", "ENV debug 1", fsop(), "W32 %#x %#x" % (FSOP + 0x14, DMA), rec(block=1, port=SRV_PORT, data=DMA + 4), peer(), ["IDLE timeout" for _ in range(5)],
  "CALL tftpread %#x" % FSOP)
B("read_without_connection", fsop(), rec(block=-1), "CALL tftpread %#x" % FSOP)
B("read_after_the_end", fsop(), rec(block=3, done=1), "CALL tftpread %#x" % FSOP)
B("open_file_transfer", "ENV debug 1", "TIME 0x2c1f3a55", fsop(), peer(), "W32 %#x %#x" % (FSOP + 0x14, 0), string(PRIV, "boot/vmunix"), rec(block=-1),
  "IDLE none", read(data_packet(1, b"abc"), port=0x5001), "CALL tftp_open %#x" % FSOP)
B("open_file_transfer_retries", "ENV debug 1", "TIME 0x2c1f3a55", fsop(), peer(), string(PRIV, "f"), rec(block=-1), "SET TRANSACTION 0x1234",
  "IDLE timeout", "IDLE none", read(data_packet(1, b"x" * 512), port=0x5001), "CALL tftp_open %#x" % FSOP)
B("open_file_transfer_no_answer", "ENV debug 1", "TIME 0x2c1f3a55", fsop(), peer(), string(PRIV, "f"), rec(block=-1), ["IDLE timeout" for _ in range(8)],
  "CALL tftp_open %#x" % FSOP)
B("open_file_transfer_bind_fails", "ENV debug 1", fsop(), peer(), string(PRIV, "f"), rec(block=-1), "DRVRC 16 -1", "CALL tftp_open %#x" % FSOP)
B("open_file_transfer_empty_name", "TIME 7", fsop(), peer(), string(PRIV, ""), rec(block=-1), "IDLE none", read(data_packet(1, b"abc"), port=0x5001), "CALL tftp_open %#x" % FSOP)

# -- reading through the device entry
def readcase(name, position, count, blk=1, left=512, pos=0, member=(0, 0), events=(), packets=(), debug=0, verbose=0, member_name=None):
    B(name, "ENV debug %d" % debug, "ENV verbose %d" % verbose, fsop(position=position), "W32 %#x %#x" % (FSOP + 0x14, DMA),
      rec(block=blk, port=SRV_PORT, data=DMA + 4, left=left, pos=pos, member_block=member[0], member_size=member[1]), peer(),
      "BYTES %#x %s" % (DMA + 4, bytes(i & 255 for i in range(512)).hex()), "W32 %#x %#x" % (ENTRY + 0xC, BUF), "W32 %#x %d" % (ENTRY + 0x10, count),
      list(events), list(packets), "CALL bootpread %#x" % FSOP)


readcase("bootpread_part_of_a_block", 0, 100, blk=1, left=512, pos=0)
readcase("bootpread_cur_pos", 512 - 400 + 0, 50, blk=1, left=400, pos=112)
readcase("bootpread_across_blocks", 0, 600, blk=1, left=512, pos=0, events=["IDLE none"], packets=[read(data_packet(2, b"n" * 512))])
readcase("bootpread_across_blocks_after_a_skip", 400, 300, blk=1, left=512, pos=0, events=["IDLE none"], packets=[read(data_packet(2, b"n" * 512))])
readcase("bootpread_skips_forward", 200, 50, blk=1, left=512, pos=0, debug=1, verbose=1)
readcase("bootpread_backward_seek", 10, 50, blk=1, left=300, pos=212, debug=1, verbose=1)
readcase("bootpread_next_block", 512, 40, blk=1, left=0, pos=512, events=["IDLE none"], packets=[read(data_packet(2, bytes(range(100, 140)) * 12 + bytes(32)))], debug=2)
readcase("bootpread_to_the_end", 512, 600, blk=1, left=0, pos=512, events=["IDLE none", "IDLE none"], packets=[read(data_packet(2, b"m" * 512)), read(data_packet(3, b"e" * 50))])
readcase("bootpread_member_end", 100, 400, blk=3, left=450, pos=62, member=(1, 300), debug=1)
readcase("bootpread_member_eof_on_seek", 400, 10, blk=3, left=450, pos=62, member=(1, 300), debug=1)
readcase("bootpread_nothing_left_to_read", 0, 10, blk=1, left=0, pos=512, events=["IDLE none"] * 2, packets=[], debug=0)
B("read_status_matches", fsop(position=100), rec(block=1, left=412, pos=112, data=DMA + 4), "CALL read_status %#x" % FSOP, "W32 %#x 50" % (ENTRY + 0x18), "CALL read_status %#x" % FSOP,
  rec(block=1, left=0, pos=512), "W32 %#x 0x200" % (ENTRY + 0x18), "CALL read_status %#x" % FSOP)
B("file_information", fsop(position=77), rec(block=1), string(PRIV, "vmunix"), "W32 %#x %#x" % (ENTRY + 0xC, BUF), "CALL file_information %#x" % FSOP,
  rec(block=3, member_block=1, member_size=999), "BYTES %#x %s" % (RECORDS + 0x18, (b"kernel".ljust(16, b"\0") + struct.pack(">II", 1, 999)).hex()),
  "W32 %#x 0x400" % (ENTRY + 0x2C), "CALL file_information %#x" % FSOP)
B("close", "ENV debug 1", fsop(), "W32 %#x %#x" % (FSOP + 0x14, DMA), rec(block=3, done=0), "CALL bootpclose %#x" % FSOP, rec(block=3, done=1), "W32 %#x %#x" % (FSOP + 0x14, DMA),
  "CALL bootpclose %#x" % FSOP, rec(block=0), "CALL bootpclose %#x" % FSOP)

# -- tape directories
ENTRIES = [("kernel", 1, 5000), ("file.a", 11, 1300), ("empty", 20, 0)]
B("tpd_valid", "ENV verbose 1", "BYTES %#x %s" % (DIRBLK, tpd_block(ENTRIES).hex()), "CALL tpd_valid %#x" % DIRBLK, "BYTES %#x %s" % (DIRBLK, tpd_block(ENTRIES, bad_sum=True).hex()),
  "CALL tpd_valid %#x" % DIRBLK, "BYTES %#x %s" % (DIRBLK, bytes(512).hex()), "CALL tpd_valid %#x" % DIRBLK,
  "BYTES %#x %s" % (DIRBLK, swapped_tpd(ENTRIES).hex()), "CALL tpd_valid %#x" % DIRBLK, "CALL tpd_valid %#x" % DIRBLK)
B("tpd_swap", "BYTES %#x %s" % (DIRBLK, (bytes(range(256)) * 2).hex()), "CALLV tpd_swap %#x" % DIRBLK)


def find_case(name, member):
    B(name, "BYTES %#x %s" % (DIRBLK, tpd_block(ENTRIES).hex()), string(ENVSTR, member), "BYTES %#x %s" % (RECORDS + 0x18, bytes(24).hex()),
      "CALL tpd_find %#x %#x %#x" % (ENVSTR, DIRBLK, RECORDS + 0x18))


find_case("tpd_find_by_name", "file.a")
find_case("tpd_find_missing", "nothing")
find_case("tpd_find_in_brackets", "(kernel)")
find_case("tpd_find_in_unclosed_brackets", "(kernel")
find_case("tpd_find_with_a_leading_slash", "/kernel")
find_case("tpd_find_the_root", "/")
find_case("tpd_find_the_root_in_brackets", "(/)")
find_case("tpd_find_prefix_of_a_name", "ker")
B("tpd_list", "BYTES %#x %s" % (DIRBLK, tpd_block(ENTRIES).hex()), "CALLV tpd_list %#x" % DIRBLK)


# -- opening a file
NETADDR, SRVADDR = "192.168.1.5", "192.168.1.1"
T = 0x2C1F3A55


def open_case(name, path="host:boot/vmunix", env_vars=(), events=(), packets=(), debug=1, verbose=1, unit=0, mode=0, extra=(), sock=-1):
    ops = ["ENV debug %d" % debug, "ENV verbose %d" % verbose, "TIME %#x" % T, fsop(unit=unit, mode=mode, path=path)]
    for i, (n, t) in enumerate(env_vars):
        ops.append(env(n, t, i + 1))
    ops += ["W16 %#x %d" % (PRIV + 0x102, sock & 0xFFFF)]
    B(name, ops, rec(block=-1), extra, list(events), list(packets), "CALL bootpopen %#x" % FSOP)


FIRST = data_packet(1, b"abc")
open_case("open_with_addresses_set", env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR)], events=["IDLE none"], packets=[read(FIRST, port=0x5001)])
open_case("open_with_addresses_set_quiet", debug=0, verbose=0, env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR)], events=["IDLE none"], packets=[read(FIRST, port=0x5001)])
open_case("open_with_a_gateway", env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR), ("gateaddr", "192.168.1.254")], events=["IDLE none"], packets=[read(FIRST, port=0x5001)])
open_case("open_with_the_default_netaddr", env_vars=[("netaddr", "192.0.2.1"), ("srvaddr", SRVADDR)], events=["IDLE none"], packets=[read(FIRST, port=0x5001)])
open_case("open_member_of_a_tape_file", path="host:boot/tape(file.a)", env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR)], events=["IDLE none"],
          packets=[read(data_packet(1, tpd_block(ENTRIES)), port=0x5001)])
open_case("open_member_missing", path="boot/tape(nothing)", env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR)], events=["IDLE none"],
          packets=[read(data_packet(1, tpd_block(ENTRIES)), port=0x5001)])
open_case("open_member_not_a_directory", path="host:boot/tape(kernel)", env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR)], events=["IDLE none"],
          packets=[read(data_packet(1, bytes(512)), port=0x5001)])
open_case("open_member_without_a_host", path="boot/tape(nothing)", env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR)], events=["IDLE none"],
          packets=[read(data_packet(1, bytes(512)), port=0x5001)])
open_case("open_by_bootp", path="bigserver:boot/unix", env_vars=[], events=["IDLE none", "IDLE none"],
          packets=[read(bootp_reply(rand(T), yiaddr=0xC0A80142, siaddr=SRV_IP, giaddr=0xC0A801FE, sname=b"bigserver", file=b"boot/unix"), port=0x43), read(FIRST, port=0x5001)])
open_case("open_by_bootp_netaddr_known", path="boot/unix", env_vars=[("netaddr", NETADDR)], events=["IDLE none", "IDLE none"],
          packets=[read(bootp_reply(rand(T), yiaddr=0, siaddr=SRV_IP, sname=b"bigserver", file=b"boot/unix"), port=0x43), read(FIRST, port=0x5001)])
open_case("open_by_bootp_srvaddr_not_valid", path="h:f", env_vars=[("netaddr", NETADDR), ("srvaddr", "nonsense")], events=["IDLE none", "IDLE none"],
          packets=[read(bootp_reply(rand(T), yiaddr=0xC0A80142, siaddr=SRV_IP, file=b"f"), port=0x43), read(FIRST, port=0x5001)])
open_case("open_by_bootp_gateaddr_not_valid", path="h:f", env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR), ("gateaddr", "1.2.3")], events=["IDLE none", "IDLE none"],
          packets=[read(bootp_reply(rand(T), yiaddr=0xC0A80142, siaddr=SRV_IP, file=b"f"), port=0x43), read(FIRST, port=0x5001)])
open_case("open_bootp_gives_no_file", path="h:f", env_vars=[], events=["IDLE none"], packets=[read(bootp_reply(rand(T), yiaddr=0xC0A80142, siaddr=SRV_IP), port=0x43)])
open_case("open_no_server_answers", path="h:f", env_vars=[], events=["IDLE timeout"] * 8, sock=1,
          extra=[socket_table((0, 0, 0), (2, 0x44, 0))])
open_case("open_no_server_answers_quiet", path="h:f", env_vars=[], events=["IDLE timeout"] * 8, debug=0, verbose=0)
open_case("open_tftp_gives_up", env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR)], events=["IDLE timeout"] * 4)
open_case("open_unit_too_high", unit=4)
open_case("open_for_writing", mode=2)
open_case("open_a_directory", mode=0x400)
open_case("open_name_too_long", path="x" * 600)
open_case("open_name_with_unmatched_bracket", path="h:f(abc")
open_case("open_host_name_too_long", path="h" * 64 + ":f")
open_case("open_file_name_too_long", path="h:" + "f" * 128)
open_case("open_netaddr_not_valid", env_vars=[("netaddr", "bogus")])
open_case("open_interface_address_refused", env_vars=[("netaddr", NETADDR), ("srvaddr", SRVADDR)], extra=["DRVRC 16 -1"])
open_case("open_bootp_bind_fails", env_vars=[], extra=["DRVRC 16 -1"])
open_case("open_with_a_buffer_to_free", env_vars=[("netaddr", "bogus")], extra=["W32 %#x %#x" % (FSOP + 0x14, DMA + 0x1000)])
