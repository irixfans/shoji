"""Package router-2 of the IP35 PROM rebuild: the routing table printer, the shortest route search, the deadlock check, the
record comparison and the id table fill in ip35/prom/src/router.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs, except the nibble setter the router table print is built on and the deadlock check's own recursion.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def gp_slots(debug=None, pool=None, flag=None, shift=None):
    """The PROM's global pointer table slots these routines read: debug word, string pool, flag word and the shift word at +7244."""
    dbg, pl, flg, sh = BUF + 0x1100, BUF + 0x8000, BUF + 0x1200, BUF + 0x9000 + 0x400
    pooled = pl + 7244
    out = [(GP - 31536, dword(dbg)), (GP - 31560, dword(0xC000_0000_1FC6_EFA8)), (GP - 31576, dword(flg)), (GP - 31528, dword(pl))]
    out += [(dbg, word(debug or 0)), (flg, word(flag or 0)), (pooled, word(shift if shift is not None else 7))]
    return out


# ---- 0x21934: two records compared
A, B = BUF + 0x2000, BUF + 0x2100
for i, (a6, b6, a2, b2, shift) in enumerate([
        (0, 0, 0x1234, 0x1234, 7), (0, 0, 0x1234, 0x4321, 7), (1, 0, 0, 0, 3), (0, 1, 0, 0, 0), (0x8001, 0x0002, 0, 0, 31), (0x3, 0x1, 0x8000, 0x0001, 5),
        (0xFFFF, 0xFFFE, 1, 2, 32), (0xFFFF, 0xFFFF, 0xFFFF, 0x7FFF, 1), (1, 0, 0, 0, -1), (2, 0, 0x8001, 0x8001, 4), (1, 0, 0, 0, 33)]):
    add(Scenario(name="router.compare_router_records.%d" % i, function=0x21934, args=(A, B), ram=RAM, regs={"gp": GP},
                 init=gp_slots(shift=shift) + [(A + 6, half(a6)), (B + 6, half(b6)), (A + 2, half(a2)), (B + 2, half(b2))],
                 note="bit 0 of the halfwords at +6 differing gives a mask for the shift word's bit number; otherwise the halfwords at +2 exclusive-ored"))

# ---- 0x229bc: a table of ids from the records
BASE = BUF + 0x2000
OUT = BUF + 0xA000


def id_case(tag, count, types, flag, shift, ids, bits=None, note=""):
    init = gp_slots(flag=flag, shift=shift) + [(BASE + 8, word(count))]
    for n in range(8):
        init += [(BASE + 1024 * n + 32, bytes([types[n % len(types)]])), (BASE + 1024 * n + 34, half(ids[n % len(ids)])),
                 (BASE + 1024 * n + 38, half((bits or [0])[n % len(bits or [0])]))]
    init += [(OUT, b"\xA5" * 64)]
    add(Scenario(name="router.fill_router_id_table.%s" % tag, function=0x229BC, args=(BASE, OUT), ram=RAM, regs={"gp": GP}, ret_bits=0, init=init,
                 out=[(OUT, 64)], note=note or "a word for each record: -1 unless it is a type 2 router, else its id shifted down"))


for k, count in enumerate((0, -3, 1, 2, 5, 8)):
    id_case("count.%d" % k, count, [2], 0, 7, [0x1234, -0x1234, 0x7F80, 0x0080, 0xFFFF])
for k, flag in enumerate((0, 1, 0x80000000)):
    id_case("flag.%d" % k, 8, [2, 1, 2, 3, 2, 0, 2, 2], flag, 3, [0x1234, 0x8001, 0xFFFF, 0x0400], bits=[0, 1, 0, 3, 2, 0, 1, 0],
            note="with the flag clear a record whose halfword at +38 has bit 0 set gives -1 and the id is shifted by the shift word; set, by 7")
for k, shift in enumerate((0, 1, 7, 15, 31, 32, 33, -1)):
    id_case("shift.%d" % k, 6, [2], 0, shift, [0x1234, 0xF234, 0x8000, 0x0001], bits=[0, 2])

# ---- 0x20ad0: the shortest route search
RECS = BUF + 0x2000


def search_stub(found_at, lefts, value=0x321):
    """0x20950: -1 until the call for depth `found_at`; each call leaves the next of `lefts` in the skip word it is given."""
    def f(m, a):
        n = m.state.get("s", 0)
        m.state["s"] = n + 1
        m.model.write(a[5], word(lefts[min(n, len(lefts) - 1)] & 0xFFFFFFFF))
        return value if n + 1 == found_at else M64
    return f


def route_case(tag, node, target, skip, types=None, ids=None, found_at=0, lefts=(0,), note="", **kw):
    types, ids = types or {}, ids or {}
    init = []
    for n in range(8):
        init += [(RECS + 1024 * n + 32, bytes([types.get(n, 2)])), (RECS + 1024 * n + 48, half(ids.get(n, 0xFFFF)))]
    add(Scenario(name="router.find_shortest_route.%s" % tag, function=0x20AD0, args=(RECS, node, target, skip), ram=RAM, init=init, out=[(BUF + 0x100, 8)],
                 stubs={0x20950: Stub(ret=search_stub(found_at, list(lefts)), args=6, view=lambda m, a: a[:5]), 0x20920: Stub(ret=lambda m, a: a[0] ^ 0xABC, args=1)},
                 note=note or "the search for each depth from 1 up to 14, the skip count handed over each time", **kw))


route_case("same", 3, 3, 0, note="the same node twice: -1 at once")
route_case("neighbour_zero", 1, 2, 0, types={2: 2}, ids={}, note="a link to the target needs no search")
route_case("link_remap", 1, 5, 0, types={1: 1}, ids={1: 5}, note="a type 1 record leads to the node its halfword at +48 names; its target is reached at once")
route_case("link_remap_skip", 1, 5, 2, types={1: 1}, ids={1: 5}, found_at=1, note="a skip count other than 0 goes on to search")
route_case("link_negative", 1, 5, 0, types={1: 1}, ids={1: 0xFFFF}, note="a negative link: -1")
route_case("link_to_link", 1, 4, 0, types={1: 1, 2: 1}, ids={1: 2, 2: 3}, found_at=1, note="the node reached is itself type 1: -1 after the first remap")
route_case("target_link", 3, 4, 0, types={4: 1}, ids={4: 7}, note="a target that is type 1 is searched for as it is")
for d in (1, 2, 3, 7, 14, 15):
    route_case("found.%d" % d, 0, 6, 0, found_at=d, lefts=(0,), note="found at depth %d (none beyond 14)" % d)
for k, (skip, lefts) in enumerate([(1, (1, 1, 1)), (1, (0,)), (2, (2, 2, 1)), (3, (3, 2)), (0, (0, -1)), (-1, (-1, -2)), (5, (5, 5, 5, 5, 6)), (2, (7,))]):
    route_case("left.%d" % k, 0, 6, skip, found_at=99, lefts=lefts, note="not found: the skip word left lower than it went in stops the search, else it goes to depth 14")
for k, skip in enumerate((0x7FFFFFFF, -0x80000000, -5, 1)):
    route_case("skip.%d" % k, 2, 6, skip, found_at=2, lefts=(skip,), note="the skip count passed whole as a 32-bit word")
route_case("skip_wide.0", 2, 6, 1 << 32, found_at=2, lefts=(0,), note="a skip count past 32 bits is compared whole by SGI's code and truncated to a word by the rebuild when it is 0",
           expect_divergence="the rebuild takes the skip count as 32 bits; no caller passes more")
route_case("skip_wide.1", 6, 6 + 0, 3 << 32, note="the same node: -1 before the count is looked at")
route_case("skip_wide.2", 1, 5, 1 << 32, types={1: 1}, ids={1: 5}, found_at=1, lefts=(0,),
           note="the remapped node is the target and the count is 2**32: SGI's code goes on to search, the rebuild takes the count for 0 and returns 0",
           expect_divergence="the rebuild takes the skip count as 32 bits; no caller passes more")

# ---- 0x20be4: the deadlock check over the channel graph
NB = BUF + 0x2000
TBL = BUF + 0x6000
LNK = BUF + 0x7000
NODES = 4


def deadlock_graph(r):
    img = bytearray(1024 * NODES)
    for n in range(NODES):
        img[1024 * n + 32] = 2 if r.random() < 0.85 else r.choice((0, 1, 3))
        struct.pack_into(">H", img, 1024 * n + 34, r.getrandbits(16))
        for k in range(8):
            struct.pack_into(">H", img, 1024 * n + 64 + 16 * k, r.randrange(NODES))
            img[1024 * n + 66 + 16 * k] = r.randrange(1, 9)
    table = bytes(r.choice((0, 0, 0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 3, 0x81)) for _ in range(NODES * 9))
    links = b"".join(half(r.getrandbits(16)) for _ in range(NODES * 81 + 2))
    return bytes(img), table, links


PRINT_ARGS = {0xC000_0000_1FC7_4B98: 7, 0xC000_0000_1FC7_4BF0: 2, 0xC000_0000_1FC7_4C08: 4, 0xC000_0000_1FC7_4C30: 3}


def print_view(m, a):
    """The text pointer and the arguments its conversions take; the registers past them hold what the caller left."""
    return a[:PRINT_ARGS.get(a[0], 1)]


def deadlock_case(tag, r, node, port, depth, debug, start=None, note=""):
    img, table, links = deadlock_graph(r)
    if start is None:
        # An entry the walk may come back to: a neighbour record's port address.
        n2, p2 = r.randrange(NODES), r.randrange(1, 9)
        start = NB + (n2 << 10) + (p2 << 4) + 48
    add(Scenario(name="router.check_route_deadlock.%s" % tag, function=0x20BE4, args=(NB, node, port, depth, start, TBL, LNK), ram=RAM, regs={"gp": GP},
                 init=gp_slots(debug=debug) + [(NB, img), (TBL, table), (LNK, links)], out=[(TBL, NODES * 9)], budget=2_000_000,
                 stubs={0x67D4C: Stub(ret=0, args=7, view=print_view), 0x680CC: Stub(ret=0, args=1)},
                 note=note or "the channel bits cleared one by one on the way and the entry restored on the way back; a return to the start entry is a cycle"))


rr = random.Random(0x20BE4)
for i in range(30):
    deadlock_case("random.%d" % i, rr, rr.randrange(NODES), rr.randrange(1, 9), rr.randrange(0, 5), i % 2)
for i in range(4):
    deadlock_case("depth.%d" % i, rr, rr.randrange(NODES), rr.randrange(1, 9), (0, -1, 1 << 31, 0x7FFFFFFF)[i], 1, note="the depth indents the trace by three columns a level, in 32 bits")
for i in range(6):
    deadlock_case("port.%d" % i, rr, rr.randrange(NODES), (1, 8, 9, 0, 33, -1)[i], 1, 1, note="the port is a bit number of the entry's channel byte")

# ---- 0x16c4c: the routing tables of the hub or router
POOL = 0xC000_0000_1FC7_6FA8
ID_REG = 0x9000_0000_1400_0000
TABLES = 0x9200_0000_0168_0000


TABLE_ARGS = {POOL + 4384: 2, POOL + 12352: 2, POOL + 12384: 2, POOL + 12448: 2, POOL + 12424: 5, 0xC000_0000_1FC6_F3EC: 1}


def table_view(m, a):
    """The text pointer and the arguments its conversions take."""
    return a[:TABLE_ARGS.get(a[0], 1)]


def reg_value(reg):
    x = (reg * 0x9E3779B97F4A7C15 + 0x1234567) & M64
    x ^= x >> 29
    return (x * 0xBF58476D1CE4E5B9) & M64


def tables_case(tag, vector, route=0x9100_0000_AAAA_0008, ident=None, head=0x3012 << 12, fail_read=None, note=""):
    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n == fail_read:
            return (-5 - n) & M64
        v = head if a[2] == 0x600000 else reg_value(a[2])
        m.model.write(a[3], dword(v))
        return 0

    dev = {TABLES + 0x1000 + 8 * j: reg_value(0x1000 + 8 * j) for j in range(128)}
    dev.update({TABLES + 0x2000: reg_value(0x2000)})
    dev[ID_REG] = ident if ident is not None else [0x1000]
    add(Scenario(name="router.print_routing_tables.%s" % tag, function=0x16C4C, args=(0x1234, vector), ram=RAM, ret_bits=0, dev=dev, budget=3_000_000,
                 real=(0x20E6C,),
                 stubs={0x3D28C: Stub(ret=route, args=0), 0x5875C: Stub(ret=read, args=4, view=lambda m, a: a[:3]), 0x27B70: Stub(ret=POOL + 0x300, args=1),
                        0x680CC: Stub(ret=0, args=5, view=table_view)},
                 note=note or "the local table of 128 values and the meta table, four to a line, from the registers directly or through the vector accesses"))


tables_case("direct", 0)
tables_case("direct.arg", 0, route=0)
for k, ident in enumerate(([0x4000, 0x4000], [0x4000, 0x8000, 0x8000], [0x4000, 0x1000, 0x1000], [0x4000, 0x4000, 0x8000], [0x4000, 0x8000, 0x4000],
                           [0x3000], [0x0], [0xFFFF_FFFF_FFFF_4000, 0x4000], [0xF000], [0x4000 | 0xFFFF0000, 0x8000, 0x8000])):
    tables_case("platform.%d" % k, 1, ident=ident, note="the identification register's reads: a first of 0x4000 names the platform not implemented; any other goes on")
tables_case("hub", 1, ident=[0x1000])
tables_case("hub.high_route", 1, ident=[0x2000], route=M64)
tables_case("router", 1, ident=[0x1000], head=0x3017 << 12)
tables_case("router.low_part", 1, ident=[0x1000], head=(0x3012 << 12) | 0xFFF)
tables_case("router.high", 1, ident=[0x1000], head=((0x3012 << 12) ^ (1 << 40)) | 3)
tables_case("part_wide", 1, ident=[0x1000], head=(0x13012 << 12), note="only 16 bits of the part field count")
for k in (0, 1, 2, 64, 129, 130):
    tables_case("hub.fail.%d" % k, 1, ident=[0x1000], fail_read=k, note="the %d-th vector read failing prints its error text and ends" % k)
for k in (0, 1, 2, 9, 1024, 1025, 1026, 1100, 1152, 1153):
    tables_case("router.fail.%d" % k, 1, ident=[0x1000], head=0x3017 << 12, fail_read=k, note="the %d-th vector read failing on a router" % k)
