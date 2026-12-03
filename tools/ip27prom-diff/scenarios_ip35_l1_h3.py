"""Package ip35-l1-h3 of the IP35 PROM rebuild: the controller request builder, reply reader and partition id assignment (0x53ae0,
0x53798, 0x57398) in ip35/prom/src/l1.rs, and the GSN NIC reader and router component builder (0x44f8c, 0x51c74) in
ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; locals live at different stack addresses on the two sides, so a stack address is logged as "stk".
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word
from scenarios_ip35_l1_2 import norm, u32, view

FLASH = 0xC00000001FC00000
KSEG = 0x9600000000000000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def raw(m, a, n):
    return bytes(m.model.read(a, n))


def copy(m, a):
    m.model.write(a[0], raw(m, a[1], a[2]))
    return 0


def fill(m, a):
    m.model.write(a[0], bytes([a[1] & 0xFF]) * a[2])
    return 0


def at_node(off, rec_bits):
    """The address 0x51c74 and 0x44f8c form: the window plus the offset and the node bits, 40 bits wide."""
    return KSEG | ((off + rec_bits) & 0xFF_FFFF_FFFF)


# ---- 0x44f8c: the NIC text of a GSN board
ID = BUF + 0x100
COMP = BUF + 0x200
SUB = BUF + 0x300
GPSLOT = FLASH + 0x86FA8
HEAP = BUF + 0x2000


def nic(text, status, items=(b"\x31", b"\x32")):
    def read(m, a):
        m.model.write(a[1], text + b"\0")
        return status & M64

    def find(m, a):
        k = m.state.get("find", 0)
        m.state["find"] = k + 1
        m.model.write(a[2], items[k % 2] + b"\0")
        return 0
    return read, find


for i, (text, status, flags, kind, sub, heap, node, ident) in enumerate([
        (b"x", 2, 1, 29, SUB, HEAP, 3, 0x12345678), (b"", 1, 1, 29, SUB, HEAP, 3, 0x12345678), (b"abc", 1, 1, 29, SUB, HEAP, 3, 0x12345678),
        (b"abc", 1, 0, 30, SUB, HEAP, 0xFFF5, 0xFF000000), (b"abc", 1, 3, 30, SUB, HEAP, 0x7FFF, 0xAB000000), (b"abcdef", 1, 1, 29, 0, HEAP, 3, 0x1000),
        (b"abcdef", 1, 1, 29, SUB, 0, 0, 0x5A5A5A5A), (b"abc", -1, 0, 29, SUB, HEAP, 3, 7), (b"abc", 0, 1, 0x1FF, SUB, HEAP, 0x8000, M64),
        (b"a" * 100, 1, 0, 28, SUB, 0xFFFFF000, 5, 1 << 40)]):
    read, find = nic(text, status)
    add(Scenario(name="klconfig.read_gsn_nic.%d" % i, function=0x44F8C, args=(ID, COMP, kind, flags), ram=RAM, regs={"gp": GP},
                 init=[(GP - 29016, dword(GPSLOT)), (COMP + 24, b"\xAA" * 8), (COMP + 32, half(node)), (SUB + 56, b"\xAA" * 8)],
                 out=[(COMP + 16, 0x20), (SUB + 56, 8)],
                 stubs={0x49B84: Stub(ret=read, args=2, view=lambda m, a: (a[0], "stk")), 0x45238: Stub(ret=find, args=3, view=lambda m, a: ("stk", a[1], "stk")),
                        0x683B8: Stub(ret=0x1234567890, args=3, view=lambda m, a: ("stk", a[1], a[2])), 0x45208: Stub(ret=0, args=3, view=lambda m, a: (a[0], "stk", a[2])),
                        0x58A88: Stub(ret=sub, args=3), 0x675A0: Stub(ret=len(text), args=1, view=lambda m, a: ("stk",)),
                        0x50934: Stub(ret=heap, args=2), 0x680CC: Stub(ret=0, args=4, view=lambda m, a: norm(m, a[:4]))},
                 note="a bad status is reported; an empty text ends it; the Laser item and Name item, the text copied to the node's heap and recorded"))

# ---- 0x51c74: a router component
ENT = BUF + 0x1000
REC = BUF + 0x1400
CHILD = BUF + 0x1600
POOLSLOT = FLASH + 0x6EFA8
RB = REC & 0xFFFFFFFFFFFFFFFF
for i, (node, off, word_, byte, c) in enumerate([(3, 0x1000, 0x11223344, 0x55, CHILD), (3, 0x1000, M64, 0xFF, 0), (0xFFF5, 0x2000, 7, 0, CHILD),
                                                (3, M64 & 0xFFFFFFFF, 7, 0, CHILD), (5, 0x80000010, 0xCAFE, 0x7F, CHILD), (0x7FFF, 0x3000, 0, 1, CHILD),
                                                (0, 0x1ff0, 0x80000000, 0x80, CHILD)]):
    bits = ((REC >> 33) & 0x7F) << 33
    soff = off - (1 << 32) if off & 0x80000000 else off
    dst = at_node(soff, bits)
    add(Scenario(name="klconfig.build_router_component.%d" % i, function=0x51C74, args=(ENT, REC, word_, byte), ram=RAM + [(dst - 0x100, dst + 0x100)],
                 regs={"gp": GP},
                 init=[(GP - 28944, dword(POOLSLOT)), (REC + 32, half(node)), (CHILD, b"\xAA" * 0xC0), (dst - 0x100, b"\x77" * 0x200)] +
                      [(ENT + 6, half(0xA5F3)), (ENT + 8, dword(0x1122334455667788))] +
                      [(ENT + 40 + 16 * k, dword(0x0101010101010101 * (k + 1))) for k in range(8)],
                 out=[(CHILD, 0xC0), (dst, 0x50)], ret_bits=0,
                 stubs={0x54494: Stub(ret=c, args=2, view=lambda m, a: (a[0], a[1])),
                        0x53FB0: Stub(ret=off, args=3), 0x680CC: Stub(ret=0, args=2)},
                 note="the child record and the port marks, the 88-byte block, its eight doublewords, a message when either allocation fails"))
for i, (node, c, off) in enumerate([(3, 0, 0), (3, CHILD, M64 & 0xFFFFFFFF)]):
    add(Scenario(name="klconfig.build_router_component.f%d" % i, function=0x51C74, args=(ENT, REC, 1, 2), ram=RAM, regs={"gp": GP},
                 init=[(GP - 28944, dword(POOLSLOT)), (REC + 32, half(node)), (CHILD, b"\xAA" * 0xC0)], out=[(CHILD, 0xC0)],
                 stubs={0x54494: Stub(ret=c, args=2), 0x53FB0: Stub(ret=off, args=3), 0x680CC: Stub(ret=0, args=2)},
                 note="the two allocation failures"))

# ---- 0x53798: the reply chain
IO = BUF + 0x100
CUR = BUF + 0x200
NODES = BUF + 0x4000


def feed(packets):
    """A 0x533e4 whose k-th call hands over packets[k] (or fails with the number given); each run keeps its own count."""
    def f(m, a):
        k = m.state.get("pk", 0)
        m.state["pk"] = k + 1
        p = packets[min(k, len(packets) - 1)]
        if isinstance(p, int):
            return p
        m.model.write(a[2], p)
        m.model.write(a[3], word(len(p)))
        return 0
    return f


def pk(kind, count, plen, data):
    body = bytes([0x30, kind & 0xFF, count]) + struct.pack(">H", plen) + data
    return b"\0\0\0\0" + body


def run_reply(name, packets, note, cursor=NODES):
    add(Scenario(name="l1.receive_reply_chain.%s" % name, function=0x53798, args=(0, 0, IO, CUR), ram=RAM, regs={"gp": GP},
                 init=[(GP - 28920, dword(FLASH + 0x6EFA8)), (IO, dword(0x1122)), (IO + 8, word(0x33)), (CUR, dword(cursor)), (NODES, b"\xEE" * 0x400)],
                 out=[(NODES, 0x400), (CUR, 8)],
                 stubs={0x533E4: Stub(ret=feed(packets), args=5, view=lambda m, a: (a[0], a[1], "stk", "stk", a[4])),
                        0x64BE8: Stub(ret=copy, args=3, view=lambda m, a: (a[0], "stk", a[2])), 0x680CC: Stub(ret=0, args=3, view=lambda m, a: norm(m, a[:3]))},
                 note=note))


run_reply("one", [pk(0x3001, 1, 5, b"hello")], "one record in one packet")
run_reply("two", [pk(0x3001, 2, 3, b"abc"), pk(0x3002, 0, 4, b"wxyz")], "a second record starts with kind 0x3002")
run_reply("split", [pk(0x3001, 1, 20, b"0123456789"), pk(0x3003, 0, 0, b"abcde"), pk(0x3003, 0, 0, b"ABCDE")], "a record in three packets")
run_reply("aligned", [pk(0x3001, 2, 8, b"12345678"), pk(0x3002, 0, 8, b"ABCDEFGH")], "records of whole doublewords need no alignment")
run_reply("odd", [pk(0x3001, 3, 1, b"x"), pk(0x3002, 0, 9, b"123456789"), pk(0x3002, 0, 2, b"zz")], "alignment up to 8")
run_reply("none", [pk(0x3001, 0, 0, b"")], "no records")
run_reply("fail", [0x77], "the wait fails: -1 and a message")
run_reply("fail2", [pk(0x3001, 2, 2, b"ab"), -5 & M64], "the wait fails after the first record")
run_reply("kind", [pk(0x3004, 1, 2, b"ab")], "an unknown kind")
run_reply("kind0", [pk(0x3000, 1, 2, b"ab")], "kind 0")
run_reply("restart", [pk(0x3001, 2, 10, b"abcde"), pk(0x3001, 2, 3, b"xyz")], "a record starts before the last is complete")
run_reply("restart2", [pk(0x3001, 2, 10, b"abcde"), pk(0x3002, 0, 3, b"xyz")], "so does a 0x3002")
run_reply("long", [pk(0x3001, 1, 3, b"abcde")], "a packet with more bytes than its record has left")
run_reply("long2", [pk(0x3001, 2, 4, b"ab"), pk(0x3003, 0, 0, b"cdefg")], "a continuation longer than the rest")
run_reply("cursor", [pk(0x3001, 1, 2, b"ab")], "a different start node", cursor=NODES + 0x40)

# ---- 0x53ae0: the request chain
NODE1 = BUF + 0x6000
NODE2 = BUF + 0x7000
NODE3 = BUF + 0x8000
STATE = BUF + 0x100
WORD = BUF + 0x140
ITEMS = BUF + 0x300
SRC = BUF + 0x2000
SLOT = NODE1


def build(name, count, items, node_bits=0, tag=0x1234, byte=0xAB, ids=(0x5A, 0xA55F), word_=0x0BADF00D, extra=(), note="", ret_nodes=(NODE2, NODE3)):
    init = [(STATE + 4, bytes([ids[0]])), (STATE + 6, half(ids[1])), (WORD, word(word_)), (GP - 32032, dword(SLOT)),
            (SRC, bytes((k * 7 + 3) & 0xFF for k in range(3200))), (NODE1, b"\xEE" * 0x500), (NODE2, b"\xEE" * 0x500), (NODE3, b"\xEE" * 0x500)]
    for k, (t, ln, off) in enumerate(items):
        init.append((ITEMS + 16 * k, bytes([t, 0]) + half(ln) + b"\0" * 4 + dword(SRC + off)))
    add(Scenario(name="l1.build_request_chain.%s" % name, function=0x53AE0, args=(STATE, WORD, tag, byte, count, ITEMS), ram=RAM, regs={"gp": GP},
                 init=init + list(extra), out=[(NODE1, 0x500), (NODE2, 0x500), (NODE3, 0x500)],
                 stubs={0x6B5D0: Stub(ret=node_bits, args=0), 0x58948: Stub(ret=fill, args=3), 0x64BE8: Stub(ret=copy, args=3, view=lambda m, a: (a[0], a[1], a[2])),
                        0x680CC: Stub(ret=0, args=2), 0x5354C: Stub(ret=list(ret_nodes), args=2)},
                 note=note))


build("one_word", 1, [(0, 0, 0)], note="an item of type 0 holds a word and no bytes")
build("one_str", 1, [(1, 12, 0)], note="a string item copied into the payload")
build("types", 5, [(0, 0, 0), (1, 5, 0), (2, 8, 100), (9, 3, 200), (10, 17, 300)], note="all five item types")
build("zero_len", 2, [(2, 0, 0), (1, 4, 50)], note="a zero length item has a record number and offset but no bytes")
build("empty", 0, [], note="no items")
build("split", 1, [(1, 1500, 0)], note="an item longer than the room goes on into a second node")
build("split3", 2, [(1, 2100, 0), (2, 40, 3000)], note="three nodes and a later item in the last")
build("exact", 1, [(1, 992, 0)], note="an item that exactly fills the room")
build("exact2", 2, [(1, 984, 0), (2, 8, 1000)], note="the next item starts a new node")
build("bits", 2, [(1, 4, 0), (0, 0, 0)], node_bits=0, tag=0xFFFF, byte=0, ids=(0xFF, 0xFFFF), word_=M64 & 0xFFFFFFFF, note="large header values")
build("many", 125, [(0, 0, 0)] * 125, note="125 items leave no room, and only words")
for i, bad in enumerate((3, 4, 8, 11, 0x80, 0xFF)):
    build("bad%d" % i, 2, [(1, 4, 0), (bad, 4, 0)], note="a type outside 0, 1, 2, 9 and 10 is refused with a message")
build("bad_first", 1, [(5, 4, 0)], note="a bad type in the only item")

# ---- 0x57398: the partition id of a controller
TBL = BUF + 0x1000
CH = BUF + 0x3000


def revision(m, a):
    return 0x4321


def unpack_count(count, r=0):
    def f(m, a):
        if r:
            return r
        m.model.write(a[3], word(count))
        return 0
    return f


def itemview(m, a):
    return norm(m, a[:1]) + (u32(m, a[1]), a[2], a[3], a[4], raw(m, a[5], 16)[:4] + raw(m, a[5], 16)[8:])


for i, (num, fld, e, n, poll, unpack, cnt, build_ok, send, recv, b35, w64) in enumerate([
        (3, 4, 2, 20, 0, 0, 1, 1, 0, 0, 0, 0x77), (0, 0, 2, 20, 0, 0, 2, 1, 0, 0, 0, 0x7FFFFFFF), (0x3FF, 0x3F, 2, 20, 0, 0, 1, 1, 0, 0, 0, 5),
        (M64, M64, 9, 20, 0, 0, 1, 1, 0, 0, 0, 6), (1 << 40, 7, 2, 20, 0, 0, 1, 1, 0, 0, 0, 0x80000000),
        (3, 4, -5, 20, 0, 0, 1, 1, 0, 0, 0, 1), (3, 4, 2, -1, 0, 0, 1, 1, 0, 0, 0, 1), (3, 4, 2, 20, 5, 0, 1, 1, 0, 0, 0, 1),
        (3, 4, 2, 20, -1, 0, 1, 1, 0, 0, 0, 1), (3, 4, 2, 20, 0, -4, 1, 1, 0, 0, 0, 1), (3, 4, 2, 20, 0, 0, 0, 1, 0, 0, 0, 1),
        (3, 4, 2, 20, 0, 0, 1, 0, 0, 0, 0, 1), (3, 4, 2, 20, 0, 0, 1, 1, -1, 0, 0, 1), (3, 4, 2, 20, 0, 0, 1, 1, 1, 0, 0, 1),
        (3, 4, 2, 20, 0, 0, 1, 1, 0, -1, 0, 1), (3, 4, 2, 20, 0, 0, 1, 1, 0, 3, 0, 1), (3, 4, 2, 20, 0, 0, 1, 1, 0, 0, 1, 1),
        (3, 4, 2, 20, 0, 0, 1, 1, 0, 0, 0x80, 1), (3, 4, 2, 20, 0, 0, 1, 1, 0, 0, 0, 0xFFFFFFFF), (3, 4, 2, 20, 0, 0, 1, 1, 0, 0, 0, 0xFFFFFFFE)]):
    add(Scenario(name="l1.assign_controller_partition_id.%d" % i, function=0x57398, args=(TBL, num, fld), ram=RAM,
                 init=[(CH + 35, bytes([b35])), (CH + 64, word(w64))],
                 stubs={0x53DF0: Stub(ret=revision, args=3, view=view(3)), 0x640F4: Stub(ret=e, args=2, view=view(2)),
                        0x63E78: Stub(ret=n, args=7, view=lambda m, a: norm(m, a[:7])), 0x63D38: Stub(ret=poll, args=5, view=lambda m, a: norm(m, a[:4]) + (u32(m, a[4]),)),
                        0x63B24: Stub(ret=unpack_count(cnt, unpack), args=4, view=lambda m, a: norm(m, a[:3])),
                        0x53DDC: Stub(ret=0, args=3, view=lambda m, a: ("stk", a[1], a[2])),
                        0x53AE0: Stub(ret=CH if build_ok else 0, args=6, view=itemview),
                        0x53968: Stub(ret=send, args=4, view=lambda m, a: (norm(m, a[:1])[0], a[1], norm(m, a[2:3])[0], a[3]) + (u32(m, m.r(6) + 8),)),
                        0x53798: Stub(ret=recv, args=4, view=lambda m, a: (norm(m, a[:1])[0], a[1], norm(m, a[2:3])[0], norm(m, a[3:4])[0])),
                        0x63E18: Stub(ret=0, args=2, view=view(2)), 0x53688: Stub(ret=0, args=4)},
                 note="the entry is released on every path; the id is set only for a clean reply with a byte +35 of zero and a word that is not -1"))
