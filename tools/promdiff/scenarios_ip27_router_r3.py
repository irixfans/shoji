"""Seeded random scenarios for package ip27-router-r3: the route trace, the next-hop table builder, the dependency check, the route distribution and the walk reset (0x1e7c0, 0x1eabc, 0x1f884, 0x1f978, 0x20178)."""
import struct

from fuzz import fuzz, rand_bytes
from scenarios_bd import BUF, FLASH, MAT, PRINTF, Q, STATE, TOPO, tinit, topo
from scenarios_ip27_router_1 import DEBUG

REAL_NEXT = (0x1EA9C,)


def debug_word(r, a=None):
    """The debug word alone: 0 or 1."""
    return [(STATE - FLASH, struct.pack(">I", r.choice((0, 1, 1))))]


def next_table(r, n):
    """A next-hop table: rows of 512 words, entries that lead to the destination, to a later record or nowhere, so a walk ends."""
    out = []
    for cur in range(n):
        row = bytearray(2048)
        for dst in range(n):
            v = dst if r.random() < .55 else r.choice((-1, *range(cur + 1, n)))
            struct.pack_into(">i", row, 4 * dst, v)
        out.append((MAT + 2048 * cur, bytes(row)))
    return out


def route_init(r, a):
    """A topology where the links often lead to the record the table names, so the route is found, and the identity bytes often agree."""
    w, n = topo(r, n=r.choice((3, 4, 5, 6)))
    b = bytearray(w[0][1])
    ident = r.choice((0, 1, 7))
    for i in range(n):
        if r.random() < .8:
            b[512 * i + 161] = ident
        for k in range(6):
            if r.random() < .6:
                struct.pack_into(">h", b, 512 * i + 64 + 16 * k, r.choice(range(n)))
            b[512 * i + 66 + 16 * k] = r.choice((0, 1, 2, 3))
        if r.random() < .5:
            struct.pack_into(">h", b, 512 * i + 34, r.choice((0, 0x10, 0x11, 0x20)))
    return [(TOPO, bytes(b))] + next_table(r, n)


# 0x1e7c0: the route from one record to another, through the table.
fuzz("ip27_router_r3.fn_1e7c0.trace_route", 0x1E7C0, 120,
     lambda r: (TOPO, r.randrange(0, 4), r.choice((0, 1, 2, 2)), r.choice((0, 1, 2, 3, 5, 6, 7, 0x80000000 - 1)), MAT),
     {0x569CC: PRINTF, 0x1FF40: (1, "z"), 0x1EA64: (2, "z")}, init=route_init, patch=debug_word, ret_bits=64, noise=False, budget=3000000,
     note="the same record, a walk through routers, a record -1, a refused record, links in the choice and none")


def grp_init(r, a):
    """The group words (a few distinct values, some -1) and a topology of routers with linked records."""
    w, n = topo(r, n=r.choice((3, 4, 5, 6)), flag=r.choice((0, 1)))
    b = bytearray(w[0][1])
    for i in range(n):
        b[512 * i + 36] = r.choice((0, 0, 0, 1))
        for k in range(6):
            struct.pack_into(">h", b, 512 * i + 64 + 16 * k, r.choice((-1, *range(n), *range(n))))
            b[512 * i + 66 + 16 * k] = r.choice((1, 2, 3, 7))
    grp = b"".join(struct.pack(">i", r.choice((-1, 0, 0, 1, 1, 2))) for _ in range(n))
    return [(TOPO, bytes(b)), (BUF, grp + bytes(32)), (MAT, rand_bytes(r, 6 * 2048))]


# 0x1eabc: the next-hop table of the router network.
fuzz("ip27_router_r3.fn_1eabc.build_next_hop_table", 0x1EABC, 80, lambda r: (TOPO, BUF, MAT), {}, real=REAL_NEXT, init=grp_init, ret_bits=0, noise=False,
     out=[(MAT, 6 * 2048)], budget=3000000, note="groups of records, routers with each flag, links to and from each, the second spread over the routers with bit 0 clear")

# 0x1f884: the dependency graph check.
def cycle(vals):
    """A stub that answers `vals` in turn."""
    def stub(m, args):
        k = m.state["w"] = m.state.get("w", 0) + 1
        return vals[(k - 1) % len(vals)]
    return stub


def walk_stub(rng):
    return cycle([rng.choice((0, 0, 0, 0, 1, 5)) for _ in range(8)])


fuzz("ip27_router_r3.fn_1f884.verify_dependency_graph", 0x1F884, 40, lambda r: (TOPO,),
     {0x1E224: (1, "z"), 0x569CC: PRINTF, 0x1DFFC: ("callrng", 4, walk_stub)}, init=lambda r, a: tinit(r) + [(TOPO + 8, struct.pack(">i", r.choice((0, 1, 3, 3, 6, -1))))],
     patch=debug_word, ret_bits=64, noise=False, note="no router, a router with a link, a failing walk, the first link only")


# 0x1f978: the route distribution to each hub.
def route_stub(rng):
    return cycle([rng.choice((0, 0x12, 0x345, 240, 240)) for _ in range(16)])


def hubs_init(r, a):
    """Mostly hub records (type 1) linked to router records (type 2)."""
    w, n = topo(r, n=r.choice((2, 3, 4, 5, 6)))
    b = bytearray(w[0][1])
    for i in range(n):
        b[512 * i + 32] = r.choice((1, 1, 2))
        struct.pack_into(">h", b, 512 * i + 48, r.choice((-1, *range(n), *range(n))))
        struct.pack_into(">h", b, 512 * i + 34, r.getrandbits(10))
    return [(TOPO, bytes(b))]


fuzz("ip27_router_r3.fn_1f978.distribute_route_info", 0x1F978, 80, lambda r: (TOPO, MAT),
     {0x1E7C0: ("callrng", 5, route_stub), 0x1E3EC: (6, "z"), 0x569CC: PRINTF, 0x1EA64: (2, "z")}, init=hubs_init, patch=debug_word, ret_bits=64, noise=False,
     note="a hub without a router, a failed route, the trace line, every hub pair")


# 0x20178: the walk marks and the queue.
fuzz("ip27_router_r3.fn_20178.reset_walk_marks_and_queue", 0x20178, 20, lambda r: (TOPO, Q, r.randrange(0, 4)), {}, real=(0x20150, 0x20070),
     init=lambda r, a: tinit(r) + [(Q, struct.pack(">hh", r.choice((0, 3, 0x3FF)), r.choice((0, 3))) + rand_bytes(r, 4096))], ret_bits=64,
     out=[(TOPO, 3072), (Q, 64), (Q + 4080, 32)], noise=False, note="routers and other records, the queue cleared and given the record")
