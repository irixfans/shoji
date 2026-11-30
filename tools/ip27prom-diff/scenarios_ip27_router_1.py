"""Seeded random scenarios for package ip27-router-1: the timed context list, the route search and the routing-index builders (0x1d8c8 to 0x217b0, 0x24040).

Callees that are not pure helpers are stubbed; the recursive search, the route lookup and the nibble helpers run as SGI's or the rebuild's own code."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from scenarios_ai import fails, reader
from scenarios_bd import BUF, PRINTF, STATE, FLASH, TOPO, tinit, topo

def DEBUG(r, a=None):
    """The debug word, and zeros where the dependency tables sit: the flash tail holds the rebuild's overflow code, which the run must not read as table."""
    return [(STATE - FLASH, struct.pack(">I", r.choice((0, 1, 1)))), (STATE - FLASH + 8, bytes(0x40)), (STATE - FLASH + 3592, bytes(0x180)), (STATE - FLASH + 28680, bytes(8))]

NODE = FZ + 0x300
LIST = FZ + 0x500
CNT = FZ + 0x480


def hubs(r, a=None):
    """A topology with some hub records (type 1) and, now and then, no records at all."""
    w = tinit(r)
    for i in range(6):
        if r.random() < .3:
            w.append((TOPO + 512 * i + 32, b"\x01"))
    if r.random() < .15:
        w.append((TOPO + 8, struct.pack(">i", r.choice((0, -1)))))
    return w


def clist(r, a=None):
    return [(LIST, struct.pack(">i", r.choice((0, 1, 2, 3))) + rand_bytes(r, 620))]


# 0x1d8c8: the record appended, the saved context returning 0 or not.
fuzz("ip27_router_1.fn_1d8c8.park_timed_context", 0x1D8C8, 10, lambda r: (LIST, r.choice((0, 1, 500, r.getrandbits(32)))),
     {0x5AD4C: (0, "a"), 0x5AE70: (1, "b"), 0x1BB4C: (1, "g")}, init=clist, ret_bits=64, out=[(LIST, 640)], noise=False,
     note="the count stepping, the deadline stored, the save returning zero and not")

# 0x1d94c: the routine after it.
fuzz("ip27_router_1.fn_1d94c.yield_and_poll_link", 0x1D94C, 4, lambda r: (NODE,), {0x1D8C8: (2, "a"), 0x4D61C: (1, "a")},
     init=lambda r, a: [(NODE + 24, struct.pack(">Q", r.choice((0, LIST))))], ret_bits=64, noise=False, note="the pointer set and clear")

# 0x1d9ac: the search for a record by its links.
def cnt_init(r, a):
    return tinit(r) + [(CNT, struct.pack(">i", r.choice((0, 0, 1, 2, 5, -1))))]


fuzz("ip27_router_1.fn_1d9ac.find_route_path", 0x1D9AC, 40, lambda r: (TOPO, r.randrange(0, 4), r.randrange(0, 5), r.randrange(0, 4), r.choice((0, 0x12, r.getrandbits(32))), CNT),
     {}, real=(0x46F2C, 0x238DC), init=cnt_init, ret_bits=64, out=[(CNT, 4)], noise=False, budget=2000000, note="found at once, found through a router and not found")

def search_stub(rng):
    """0x1d9ac: a path word or -1 on each call, the first answer chosen by the seed."""
    vals = [rng.choice((-1, -1, 0, 0x12, rng.getrandbits(24))) & 0xFFFFFFFFFFFFFFFF for _ in range(16)]

    def stub(m, args):
        k = m.state["s"] = m.state.get("s", 0) + 1
        return vals[(k - 1) % 16]
    return stub


def find_args(r):
    f = r.randrange(0, 4)
    return (TOPO, f, r.choice((f, f, 0, 1, 2, 3, 4, 9)), r.choice((0, 0, 1, 2)))


def hub_to_target(r, a):
    """The topology of `hubs`, now and then with the `from` record a hub whose link leads to `to`."""
    w = hubs(r)
    if r.random() < .4:
        w += [(a[0] + 512 * a[1] + 32, b"\x01"), (a[0] + 512 * a[1] + 48, struct.pack(">h", a[2] if r.random() < .7 else -1))]
    return w


# 0x1dad4: the lookup that retries with a deeper limit.
fuzz("ip27_router_1.fn_1dad4.find_route", 0x1DAD4, 80, lambda r: find_args(r),
     {0x1D9AC: ("callrng", 6, search_stub)}, real=(0x1D984,), init=hub_to_target, ret_bits=64, noise=False, budget=4000000, note="the same record, a hub, a path found, none found")

# 0x1ddc8: a request to this node.
fuzz("ip27_router_1.fn_1ddc8.send_local_request", 0x1DDC8, 4, lambda r: (r.getrandbits(32), r.getrandbits(32), r.getrandbits(8), r.getrandbits(32)),
     {0x5AC1C: (0, "p", (0, 2)), 0x1DBE8: (5, "a")}, ret_bits=64, note="the node number inserted")

# 0x1de10: the dependency bytes of one router's routing words.
DEP = [(STATE + 8, 0x40), (STATE + 3592, 0x180)]


def dep_init(r, a):
    w = [(a[1] + 132, rand_bytes(r, 4 * 48)), (a[1] + 6, struct.pack(">H", r.choice((0, 0x1000, r.getrandbits(16))))), (a[1] + 16 * a[2] + 18, bytes((r.getrandbits(8),)))]
    return w


fuzz("ip27_router_1.fn_1de10.add_router_dependencies", 0x1DE10, 40, lambda r: (r.randrange(0, 6), TOPO + 32, r.randrange(1, 7)), {0x569CC: PRINTF}, real=(0x238A4,), init=dep_init,
     ret_bits=0, patch=DEBUG, out=DEP, noise=False, note="turn counts in and out of range, flags with and without bit 12, the debug lines")

# 0x1e224: each router's dependency vectors.
fuzz("ip27_router_1.fn_1e224.build_dependency_graph", 0x1E224, 20, lambda r: (TOPO,), {0x1DE10: (3, "z"), 0x569CC: PRINTF}, init=hubs, ret_bits=0, patch=DEBUG,
     out=[(STATE + 8, 0x40), (STATE + 28680, 8)], noise=False, note="router and hub records, links with and without a valid far port, the debug lines")


# 0x1e3ec: the turns a route sets in the tables.
def key_of(r):
    hops = r.choice((0, 1, 2, 3, 4))
    k = 0
    for i in range(hops):
        k |= r.randrange(1, 16) << (4 * i)
    return k | (r.getrandbits(40) << 20 if hops < 5 else 0) & ~(0xF << (4 * hops))


fuzz("ip27_router_1.fn_1e3ec.set_path_turns", 0x1E3EC, 50,
     lambda r: (TOPO, r.randrange(0, 4), r.choice((0, 0x10, 0x23, 0x35, 0x41, r.getrandbits(8))), key_of(r), r.choice((0, BUF)), r.choice((0, BUF + 16))),
     {0x569CC: PRINTF}, real=(0x238A4, 0x238DC, 0x23884, 0x46F2C), init=lambda r, a: hubs(r) + [(BUF, rand_bytes(r, 32))], ret_bits=0, patch=DEBUG, out=[(TOPO, 3072), (BUF, 32)], noise=False,
     budget=2000000, note="no turns, one to four hops, local and meta tables, the debug lines")

# 0x20ca4: the module report.
fuzz("ip27_router_1.fn_20ca4.report_module_configuration_error", 0x20CA4, 6, lambda r: (TOPO, r.randrange(0, 4), r.getrandbits(8), r.getrandbits(32)),
     {0x57844: PRINTF, 0x217B0: (3, "g")}, init=tinit, ret_bits=0, noise=False, note="the module and slot read, both lines, the LED call")

# 0x217b0: the LED bits of router register 0.
fuzz("ip27_router_1.fn_217b0.set_router_port_leds", 0x217B0, 16, lambda r: (TOPO, r.randrange(0, 4), r.choice((0, 0x3f, 0x15, r.getrandbits(8)))),
     {0x5A7A0: ("callrng", 4, reader), 0x5A854: ("callrng", 4, fails)}, init=tinit, ret_bits=64, noise=False, note="a failed read, a failed write, the field replaced")

# 0x24040: the address of `No error`.
fuzz("ip27_router_1.fn_24040.vector_text_none", 0x24040, 1, lambda r: (), {}, ret_bits=64, noise=False, note="the address")
