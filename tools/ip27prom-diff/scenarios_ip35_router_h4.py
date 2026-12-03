"""Package ip35-router-h4 of the IP35 PROM rebuild: the router board information read (0x509b8), the router port and hub port
connections (0x515e8, 0x51754) and their walk (0x518c8), the board maker for a node id (0x5260c), the router mask bits change
(0x528dc) and the neighbour claim (0x58400), in ip35/prom/src/router.rs.

Callees are stubs that log their arguments (a stack pointer is never logged: the frames differ). None requires SGI's instruction
count: none runs before a timed wait, and the Rust's frames and the jumps to the overflow holes change it.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


TBL = BUF + 0x1000
ENT, REC, FOUND, BITS, LIST, BASE = BUF + 0x7000, BUF + 0x7400, BUF + 0x7800, BUF + 0x8000, BUF + 0x8100, BUF + 0x8200
POOL = 0xC000_0000_1FC7_0000
POOL2 = 0xC000_0000_1FC7_8000
POOL_LOW = 0xC000_0000_1FC6_EFA8
GPINIT = [(GP - 28944, dword(POOL)), (GP - 28952, dword(POOL2)), (GP - 28936, dword(BITS)), (GP - 32440, dword(0xA800_0000_0200_0000))]


def counter(values):
    """A callee that answers the values in turn, the last one repeating."""
    def f(m, a):
        n = m.state.get("seq%d" % id(values), 0)
        m.state["seq%d" % id(values)] = n + 1
        return values[min(n, len(values) - 1)] & M64
    return f


def pv(base, counts):
    """A print stub's view: the format and the arguments the call site passes."""
    return lambda m, a: a[:1 + counts.get((a[0] - base) & M64, 0)]


def table(n=8):
    return bytearray(1024 * n)


def node(t, i, kind=None, key=None, bit31=False, half34=None, idx_at_48=None, flag51=0, id40=None, id193=None, links=None, w784=None, w776=None, w36=None):
    o = 1024 * i
    if kind is not None:
        t[o + 32] = kind
    if key is not None:
        t[o + 40:o + 48] = dword(key)
    if w36 is not None:
        t[o + 36:o + 40] = word(w36)
    elif bit31:
        t[o + 36:o + 40] = word(0x8000_0000)
    if half34 is not None:
        t[o + 34:o + 36] = half(half34)
    if id40 is not None:
        t[o + 40] = id40
    if id193 is not None:
        t[o + 193] = id193
    if idx_at_48 is not None:
        t[o + 48:o + 50] = half(idx_at_48)
        t[o + 51] = flag51
    if w784 is not None:
        t[o + 784:o + 792] = dword(w784)
    if w776 is not None:
        t[o + 776:o + 784] = dword(w776)
    for j, (idx, flags, port) in enumerate(links or []):
        t[o + 64 + 16 * j:o + 66 + 16 * j] = half(idx)
        t[o + 66 + 16 * j] = port
        t[o + 67 + 16 * j] = flags


# ---- 0x509b8: the router board information of the router a name leads to

def info_case(tag, lookup=0x9100_0000_0000_0042, wait=0, read=0, clear=0):
    add(Scenario(name="router_h4.read_router_board_info.%s" % tag, function=0x509B8, args=(0x6666_0042, BUF + 0x2000), ram=RAM,
                 stubs={0x6B5D0: Stub(ret=5, args=0), 0x5306C: Stub(ret=lookup & M64, args=4), 0x52800: Stub(ret=wait & M64, args=3),
                        0x508A0: Stub(ret=read, args=4), 0x527DC: Stub(ret=clear & M64, args=1),
                        0x680CC: Stub(ret=0, args=2, view=pv(POOL_LOW, {3216: 1, 3272: 1, 3336: 1}))},
                 note="the lookup, the wait, the 512-byte read and the register clear, each with its report"))


info_case("ok")
info_case("lookup_fails", lookup=-1)
info_case("wait_fails", wait=-9)
info_case("read_fails", read=4)
info_case("clear_fails", clear=-3)
info_case("clear_fails.read_fails", read=6, clear=-1)

# ---- 0x515e8 and 0x51754: a router port and a hub port connected to the board slot

HUB, ROUTER = 1, 2


def slot_lookup(fail):
    def f(m, a):
        m.model.write(a[2], dword(0xAABB_CCDD_1122_3344))
        if a[3]:
            m.model.write(a[3], dword(REC))
        return fail
    return f


def rec_lookup(results, rec=REC):
    def f(m, a):
        n = m.state.get("rl", 0)
        m.state["rl"] = n + 1
        r = results[min(n, len(results) - 1)]
        if r is None:
            return 0
        m.model.write(a[2], dword(0x1111_2222_3333_0001))
        if a[3]:
            m.model.write(a[3], dword(rec))
        return r
    return f


def dup_check(results):
    return counter(results)


def port_case(tag, links, nodes, lookups=(0,), dup=(0,), slot=0, port=3):
    """`links`: (index, flags) of the router entry's eight links (REC: table record 0 plus 32); `nodes`: index -> (kind, bit31)."""
    t = table()
    for j in range(8):
        idx, flags = links[j] if j < len(links) else (-1, 0)
        t[64 + 16 * j:66 + 16 * j] = half(idx)
        t[67 + 16 * j] = flags
    t[40:48] = dword(0x77)
    t[193] = 4
    for i, (kind, b31) in nodes.items():
        node(t, i, kind=kind, bit31=b31, half34=0x30 + i)
    ent = bytearray(64)
    ent[2:4] = half(0x55)
    ent[32:40] = dword(0x99)
    add(Scenario(name="router_h4.connect_router_port_to_hub.%s" % tag, function=0x515E8, args=(TBL, TBL + 32, ENT, port), ram=RAM,
                 regs={"gp": GP}, init=GPINIT + [(TBL, bytes(t)), (ENT, bytes(ent)), (REC, bytes(256))], out=[(REC, 256)],
                 stubs={0x51000: Stub(ret=slot_lookup(slot), args=4, view=lambda m, a: (a[0] & 0xFFFF, a[1], a[3])),
                        0x51A98: Stub(ret=rec_lookup(list(lookups)), args=4, view=lambda m, a: (a[0] & 0xFFFF, a[1])),
                        0x50EC8: Stub(ret=dup_check(list(dup)), args=6, view=lambda m, a: (a[0], a[1], a[4], a[5])),
                        0x680CC: Stub(ret=0, args=2, view=pv(POOL, {31536: 1, 31712: 1}))},
                 note="each used link to a hub of the table is looked up; a record already known is reported, else the port is written"))


port_case("no_slot", [(1, 0)], {1: (HUB, False)}, slot=1)
port_case("no_links", [], {})
port_case("one_hub_new", [(1, 0)], {1: (HUB, False)}, lookups=(0,))
port_case("link_flag_skipped", [(1, 2), (2, 0)], {1: (HUB, False), 2: (HUB, False)})
port_case("not_a_hub", [(1, 0), (2, 0)], {1: (ROUTER, False), 2: (HUB, True)})
port_case("known_not_duplicate", [(1, 0), (2, 0)], {1: (HUB, False), 2: (HUB, False)}, lookups=(1, 1), dup=(0,))
port_case("duplicate", [(1, 0)], {1: (HUB, False)}, lookups=(1,), dup=(1,))
port_case("two_ports", [(1, 0), (2, 0), (3, 0)], {1: (HUB, False), 2: (HUB, False), 3: (HUB, False)}, lookups=(0, 1, 0), dup=(0,), port=5)
port_case("later_duplicate", [(1, 0), (2, 0)], {1: (HUB, False), 2: (HUB, False)}, lookups=(0, 1), dup=(1,))


def hub_case(tag, kind, bit31=False, slot=0, lookup=0, dup=0, found=True, flag19=0, rewrite=False, node_rec=True):
    """`far` is a type `kind` entry; the found record is FOUND (its halfword at +32 is copied)."""
    far = bytearray(256)
    far[0] = kind
    far[4:8] = word(0x8000_0000 if bit31 else 0)
    far[2:4] = half(0x44)
    far[8:16] = dword(0x1234)
    far[32:40] = dword(0x5678)
    far[161] = 7
    ent = bytearray(64)
    ent[2:4] = half(0x55)
    ent[16:18] = half(0x66)
    ent[19] = flag19
    ent[32:40] = dword(0x99)

    def look(m, a):
        if found:
            m.model.write(a[2], dword(FOUND))
        return lookup

    def dupe(m, a):
        if rewrite:
            m.model.write(a[2], dword(FOUND + 0x40))
        return dup

    add(Scenario(name="router_h4.connect_hub_port.%s" % tag, function=0x51754, args=(ENT, BASE), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(ENT, bytes(ent)), (BASE, bytes(far)), (REC, bytes(256)), (FOUND, bytes(range(256))), (FOUND + 0x40, bytes(range(1, 255)) * 1)],
                 out=[(REC, 256)],
                 stubs={0x51000: Stub(ret=slot_lookup(slot), args=4, view=lambda m, a: (a[0] & 0xFFFF, a[1])),
                        0x51A98: Stub(ret=look, args=4, view=lambda m, a: (a[0] & 0xFFFF, a[1])),
                        0x6B5D0: Stub(ret=0x13, args=0),
                        0x50EC8: Stub(ret=dupe, args=6, view=lambda m, a: (a[0], a[1], a[3], a[4], a[5])),
                        0x50D54: Stub(ret=(FOUND if node_rec else 0), args=3),
                        0x680CC: Stub(ret=0, args=3, view=pv(POOL, {31536: 1, 31592: 2, 31656: 2}))},
                 note="a router far entry finds its record and a duplicate; a hub far entry finds one in its node; the slot gets the record"))


hub_case("no_slot", 2, slot=1)
hub_case("router_ok", 2, lookup=1)
hub_case("router_ok.flag", 2, lookup=1, flag19=2)
hub_case("router_not_found", 2, lookup=0, found=False)
hub_case("router_duplicate", 2, lookup=1, dup=1)
hub_case("router_dup_rewrites", 2, lookup=1, dup=0, rewrite=True, flag19=2)
hub_case("hub_bit31", 1, bit31=True)
hub_case("hub_ok", 1)
hub_case("hub_ok.flag", 1, flag19=3)
hub_case("hub_no_record", 1, node_rec=False)
hub_case("other_kind", 3)

# ---- 0x518c8: the walk over the table's entries


def walk_case(tag, nodes, want=3, shrink=None):
    """`nodes`: index -> keyword arguments of `node`; kind 2 entries carry links."""
    t = table()
    t[8:12] = word(max(nodes) + 1 if nodes else 0)
    for i, kw in nodes.items():
        node(t, i, **kw)

    def connect(m, a):
        if shrink is not None:
            m.model.write(TBL + 8, word(shrink))
        return 0

    add(Scenario(name="router_h4.walk_links.%s" % tag, function=0x518C8, args=(TBL, want), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(TBL, bytes(t))], out=[(TBL + 8, 4)],
                 stubs={0x51754: Stub(ret=connect, args=2), 0x515E8: Stub(ret=connect, args=4), 0x51110: Stub(ret=connect, args=4),
                        0x680CC: Stub(ret=0, args=1, view=lambda m, a: (a[0] - POOL & M64,))},
                 note="a hub entry with the id connects its hub link; a router entry with the id connects each used link by the far kind"))


walk_case("empty", {})
walk_case("hub_connects", {0: dict(kind=1, id40=3, idx_at_48=1), 1: dict(kind=1, id40=4, bit31=True)})
walk_case("hub_other_id", {0: dict(kind=1, id40=9, idx_at_48=1), 1: dict(kind=1, id40=3, idx_at_48=1)})
walk_case("hub_bit31", {0: dict(kind=1, id40=3, bit31=True, idx_at_48=1)})
walk_case("hub_no_link", {0: dict(kind=1, id40=3, idx_at_48=-1)})
walk_case("hub_link_flag", {0: dict(kind=1, id40=3, idx_at_48=1, flag51=2)})
walk_case("router_links", {0: dict(kind=2, id193=3, links=[(1, 0, 1), (2, 0, 1), (3, 0, 1), (-1, 0, 0), (1, 2, 0), (4, 0, 0)]),
                           1: dict(kind=1, id40=9, bit31=True), 2: dict(kind=2, id40=9), 3: dict(kind=1, id40=9, bit31=True), 4: dict(kind=0)})
walk_case("router_other_id", {0: dict(kind=2, id193=7, links=[(1, 0, 1)]), 1: dict(kind=1, id40=9)})
walk_case("count_shrinks", {0: dict(kind=1, id40=3, idx_at_48=1), 1: dict(kind=1, id40=3, idx_at_48=0), 2: dict(kind=1, id40=3, idx_at_48=0)}, shrink=1)
walk_case("router_count_shrinks", {0: dict(kind=2, id193=3, links=[(1, 0, 1)]), 1: dict(kind=1, id40=9), 2: dict(kind=1, id40=3, idx_at_48=0)}, shrink=1)

# ---- 0x5260c: boards for a first entry and for each wanted entry not yet in the set


def boards_case(tag, nodes, first=5, id=3, makes=(0,), preset=0):
    t = table()
    t[8:12] = word(max(nodes) + 1 if nodes else 0)
    for i, kw in nodes.items():
        node(t, i, **kw)

    def make(m, a):
        n = m.state.get("mk", 0)
        m.state["mk"] = n + 1
        if n == 0 and nodes.get("shrink") is not None:
            pass
        return makes[min(n, len(makes) - 1)] & M64

    def clear(m, a):
        m.model.write(a[0], bytes(24))
        return 0

    add(Scenario(name="router_h4.make_boards_for_node_id.%s" % tag, function=0x5260C, args=(TBL, first, 0xA2, 0xA3, id), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(TBL, bytes(t)), (BITS, bytes([0xFF]) * 32)], out=[(BITS, 32)],
                 stubs={0x51E88: Stub(ret=make, args=4), 0x64198: Stub(ret=clear, args=2)},
                 note="the first entry's board is made and noted; each wanted entry whose halfword is not in the set follows"))


boards_case("first_fails", {}, makes=(7,))
boards_case("no_entries", {})
boards_case("first_high", {}, first=200)
boards_case("one_new", {0: dict(kind=1, id40=3, half34=9)})
boards_case("other_id_or_kind", {0: dict(kind=1, id40=4, half34=9), 1: dict(kind=2, id40=3, half34=10)})
boards_case("already_in_set", {0: dict(kind=1, id40=3, half34=5)})
boards_case("duplicate_halves", {0: dict(kind=1, id40=3, half34=9), 1: dict(kind=1, id40=3, half34=9), 2: dict(kind=1, id40=3, half34=70)})
boards_case("out_of_range", {0: dict(kind=1, id40=3, half34=130), 1: dict(kind=1, id40=3, half34=300), 2: dict(kind=1, id40=3, half34=192)})
boards_case("second_fails", {0: dict(kind=1, id40=3, half34=9), 1: dict(kind=1, id40=3, half34=11)}, makes=(0, 0, 4))
boards_case("last_word", {0: dict(kind=1, id40=3, half34=127), 1: dict(kind=1, id40=3, half34=64)})

# ---- 0x528dc: mask bits changed in a router's register 0x10 and its port registers


def mask_case(tag, op, which, ports=0xFF, wait=0, reads=(0,), writes=(0,), clear=0, bits=0x1F5, value=0xF0F0_0000_FFFF_0F0F):
    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        m.model.write(a[3], dword(value + n))
        return reads[min(n, len(reads) - 1)] & M64

    add(Scenario(name="router_h4.change_router_mask_bits.%s" % tag, function=0x528DC, args=(0x9100_0000_0000_0042, bits, op, which, ports), ram=RAM,
                 regs={"gp": GP}, init=GPINIT,
                 stubs={0x52800: Stub(ret=wait & M64, args=3), 0x5875C: Stub(ret=read, args=4, view=lambda m, a: a[:3]), 0x58714: Stub(ret=counter(list(writes)), args=4),
                        0x527DC: Stub(ret=clear & M64, args=1), 0x680CC: Stub(ret=0, args=2, view=pv(POOL2, {23248: 1, 23304: 1}))},
                 note="register 0x10 and the selected port registers read, changed by the op and written back"))


mask_case("wait_fails", 1, 3, wait=-9)
mask_case("nothing_selected", 1, 0)
mask_case("register_clear", 1, 1)
mask_case("register_set", 0, 1)
mask_case("register_set.op2", 2, 1)
mask_case("register_read_fails", 1, 1, reads=(-3,))
mask_case("register_write_fails", 0, 1, writes=(-5,))
mask_case("ports_clear", 1, 2, ports=0b1010_0110)
mask_case("ports_set", 0, 2, ports=0b0101_1001)
mask_case("both_all_ports", 1, 3, ports=0xFF)
mask_case("ports_none", 0, 2, ports=0)
mask_case("port_read_fails", 1, 2, ports=0xFF, reads=(0, 0, -4))
mask_case("port_write_fails", 0, 3, ports=0xFF, writes=(0, 0, 0, -6))
mask_case("clear_fails", 1, 3, ports=0x81, clear=-3)
mask_case("clear_fails.after_failure", 0, 1, reads=(-2,), clear=-1)

# ---- 0x58400: the neighbours of a router claimed, counted and marked


def claim_case(tag, links, others, index=2, w784=0, w776=0x9100_0000_0000_0007, list0=0):
    """`links`: (index, port) of the record's eight links; `others`: index -> keyword arguments of `node`."""
    t = table(10)
    node(t, index, kind=2, w784=w784, w776=w776)
    for j in range(8):
        idx, port = links[j] if j < len(links) else (-1, 0)
        o = 1024 * index + 64 + 16 * j
        t[o:o + 2] = half(idx)
        t[o + 2] = port
    for i, kw in others.items():
        node(t, i, **kw)

    def hop(m, a):
        return (a[0] | (a[1] << 56)) & M64

    lst = half(list0) + bytes(20)
    add(Scenario(name="router_h4.claim_router_neighbours.%s" % tag, function=0x58400, args=(TBL, index, LIST), ram=RAM,
                 init=[(TBL, bytes(t)), (LIST, lst)], out=[(TBL, len(t)), (LIST, 22)], ret_bits=0,
                 stubs={0x58268: Stub(ret=hop, args=2)},
                 note="new router neighbours get a parent port and a route and are listed; hubs are counted; the parent neighbour gets this port's bit"))


claim_case("no_neighbours", [], {})
claim_case("one_new_router", [(3, 4)], {3: dict(kind=2, w784=0, w776=0)})
claim_case("hubs_counted", [(3, 1), (4, 1), (5, 1)], {3: dict(kind=1, w36=0), 4: dict(kind=1, w36=0x1000_0000), 5: dict(kind=1, w36=0x1_0000)})
claim_case("hub_counted_one", [(3, 1), (4, 2)], {3: dict(kind=1, w36=0x8000_0000), 4: dict(kind=1, w36=0)})
claim_case("claimed_router_is_parent", [(3, 5), (4, 6)], {3: dict(kind=2, w784=0x4000, w776=0x91), 4: dict(kind=2, w784=0, w776=0)}, w784=(1 << 14))
claim_case("first_record_is_parent", [(1, 7), (3, 2)], {1: dict(kind=2, w784=0, w776=0x92), 3: dict(kind=1, w36=0)}, w784=(1 << 14))
claim_case("parent_is_second_link", [(3, 2), (4, 3)], {3: dict(kind=1, w36=0), 4: dict(kind=2, w784=0x8000, w776=0x93)}, w784=(2 << 14) | 0x2A, list0=2)
claim_case("many_routers", [(3, 1), (4, 2), (5, 3), (6, 4), (7, 5), (8, 6), (9, 7), (3, 8)],
           {3: dict(kind=2), 4: dict(kind=2), 5: dict(kind=2), 6: dict(kind=2), 7: dict(kind=1, w36=0), 8: dict(kind=0), 9: dict(kind=2, w784=0x4000)}, list0=1)
claim_case("parent_zero_port", [(3, 0)], {3: dict(kind=2, w784=0x4000, w776=0x95)}, w784=(1 << 14))
