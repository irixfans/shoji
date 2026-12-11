"""Seeded scenarios for 0x3acd8, 0x3ae4c, 0x3af84, 0x3bc70, 0x3c074, 0x3c174 and 0x3d04c: the board-list lookups and the router table walkers.

Every callee is a stub at its real argument count; the table is eight 512-byte entries whose links and kinds are drawn at random."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64, Scenario
from scenarios import GP, NODE_RAM, NODE_WIN, add, pool
from scenarios_nw06 import scripted

BLK, CUR, REC, REC2, OUT = FZ, FZ + 0x3000, FZ + 0x3400, FZ + 0x3800, FZ + 0x3C00
NODES = (0, 2)


def table(r, count=8, kinds=(1, 1, 2, 2, 0, 3), flags=(0, 0, 0x10000, 0x80000000, 0x80010000), parts=(0, 1, 2, 0x7F, 0x80, 0xFF)):
    """Entries with random kinds, flag words, partition bytes and six links each (a link is an entry number or -1)."""
    w = [(BLK + 8, struct.pack(">I", r.choice((count, count, 0, 1, 3, -1 & 0xFFFFFFFF))))]
    for i in range(count):
        e = BLK + 512 * i
        w += [(e + 32, bytes([r.choice(kinds)])), (e + 34, struct.pack(">h", r.choice((0, 2, 5, 0x123)))),
              (e + 36, struct.pack(">I", r.choice(flags))), (e + 38, struct.pack(">H", r.choice((0, 0, 1, 4, 5)))),
              (e + 40, bytes([r.choice(parts)]))]
        w += [(e + 48 + 16 * k, struct.pack(">h", r.choice((-1, -1, 0, 1, 2, 3, 4, 5, 6, 7)))) for k in range(7)]
    return w


# ---- 0x3d04c: the partition byte of the first usable hub on an entry's ports ----
fuzz("ip27unk1r7.fn_3d04c.router_hub_partition", 0x3D04C, 24, lambda r: (BLK, r.randrange(0, 8)), {}, init=lambda r, a: table(r), noise=False,
     note="no hub, a hub with bit 16 or bit 31 of its flag word, a link that is -1, a hub whose byte has bit 7 set")


# ---- 0x3c174: the next hub behind a port, with a cursor in memory ----
def cursor_init(r, a):
    return table(r) + [(CUR, struct.pack(">i", r.choice((-1, -1, -2, 0, 3, 5, 6, 9, 0x7FFFFFFF))))]


fuzz("ip27unk1r7.fn_3c174.next_hub_behind_port", 0x3C174, 48, lambda r: (BLK, r.randrange(0, 8), r.randrange(0, 7), CUR), {}, init=cursor_init, noise=False,
     out=[(CUR, 4)], note="a missing link, a hub (once, then the -2 mark), a router with bit 0, and the cursor at -1, mid-walk, past the end and below -1")

# ---- 0x3ae4c: the partition walk over the hubs, with 0x3ba14 as a stub that stores the board and entry it finds ----
BOARD = FZ + 0x2000


def board_init(r, a):
    return table(r) + [(BOARD + 9, bytes([r.choice((0, 4, 5, 0xFB, 0xFF))])), (OUT, bytes(16))]


def finder(r):
    return scripted(4, lambda r: (r.choice((0, 0, M64)), [(2, struct.pack(">Q", r.choice((0, BOARD)))), (3, struct.pack(">Q", REC))]))


fuzz("ip27unk1r7.fn_3ae4c.find_partition_router_entry", 0x3AE4C, 48, lambda r: (BLK, r.choice((M64, 0x1234)), OUT, OUT + 8, r.choice((M64, 0, 1, 2, 0x7F, 0x80, 0xFF)), r.choice((0, 0, 1, 7))),
     {0x3BA14: finder(None)}, init=board_init, noise=False, out=[(OUT, 16)],
     note="no hub, partitions that match and not, any partition, a hub whose flag bit 31 is set, a lookup that fails, a board that is null, bit 2 set and clear against the flag")


fuzz("ip27unk1r7.fn_3ae4c.find_partition_router_entry.hubs", 0x3AE4C, 24, lambda r: (BLK, 0x1234, OUT, OUT + 8, r.choice((M64, 1)), r.choice((0, 1))),
     {0x3BA14: finder(None)}, init=lambda r, a: table(r, kinds=(1,), flags=(0, 0), parts=(1,)) + [(BOARD + 9, bytes([r.choice((0, 4))])), (OUT, bytes(16))], noise=False,
     out=[(OUT, 16)], note="every entry a usable hub of partition 1: the board's bit 2 against the flag both ways, so the walk ends on a match or on the last entry")


# ---- 0x3af84 and 0x3acd8: the node's board list, found through the klconfig page of a node window ----
def node_init(r, a):
    w = [(REC + 5, bytes([r.choice((0x11, 0x31, 5))])), (REC2 + 5, bytes([r.choice((0x11, 0x31, 5))])), (OUT, bytes(16))]
    for n in NODES:
        win = NODE_RAM + (n << 32)
        w += [(win + 0x2000 + 72, struct.pack(">Q", r.choice((0x10000, 0xAB_0000_0000_0000 | 0x10000)))), (win + 0x10000 + 20, struct.pack(">i", r.choice((0, 0x30000, 0x30000, -0x100))))]
    return w


STUBS = {0x3AC70: (2, "q", (REC, REC2)), 0x45884: (2, "q", (REC, REC2)), 0x474A8: (3, "q", (REC2, REC))}
fuzz("ip27unk1r7.fn_3af84.find_node_board_entry", 0x3AF84, 40, lambda r: (r.choice(NODES), r.choice((M64, M64, 0, 0x1234)), r.choice((0, OUT)), r.choice((0, OUT + 8))),
     STUBS, init=node_init, noise=False, out=[(OUT, 16)],
     note="no list, the first board of type 17 or the board of an id, no entry, and each output pointer null or not")

LOCAL = {**STUBS, 0x5AC1C: scripted(0, lambda r: (r.choice(NODES), []))}
fuzz("ip27unk1r7.fn_3acd8.find_node_board", 0x3ACD8, 48, lambda r: (r.choice((0, 2, M64, M64)), r.choice((0x11, 0x31, 5, 0x100)), r.choice((M64, M64, 0x1234))),
     LOCAL, init=node_init, noise=False,
     note="a node number or this node (five node-number answers, one at each step), an empty list, the first of a type or an id whose type matches or not")


# ---- 0x3bc70: the meta router module number; the hub count is cached in a word of the PROM's data ----
def cell_dev(value):
    def dev(m, addr, width):
        return value if addr == pool(m, -31192) + 20532 else 0
    return dev


def hubs_init(count, hubs):
    return [(BLK + 8, struct.pack(">I", count))] + [(BLK + 512 * i + 32, bytes([1 if i < hubs else 2])) for i in range(count)]


for tag, cached, count, hubs, ns in (
        ("cached_few", 5, 8, 0, (1, 2)), ("cached_many", 65, 8, 0, (1, 2, 21, 22, 100, 0, M64, 0x8000_0001)), ("cached_edge", 64, 8, 0, (1, 2)),
        ("counted_few", 0, 8, 3, (1, 2)), ("counted_none", 0, 0, 0, (1, 2)), ("counted_many", 0, 80, 70, (5, 41, 0)), ("counted_edge", 0, 80, 64, (3, 4))):
    for n in ns:
        add(Scenario("ip27unk1r7.fn_3bc70.meta_router_module_number.%s.%d" % (tag, n & 0xFFFF), 0x3BC70, args=(BLK, n), ram=[(FZ, FZ + 0x10000)],
                     init=hubs_init(count, hubs), regs={"gp": GP}, dev_default=cell_dev(cached), ret_bits=64,
                     note="the cached count below and above 64 (parity, then the formula), the count made from the hubs, an empty table"))

# ---- 0x3c074: a board record for a router entry ----
ROUTER = FZ + 0x1000


def router_init(r, a):
    return [(ROUTER, rand_bytes(r, 192)), (ROUTER + 6, struct.pack(">H", r.choice((0, 1, 0x100, 0x101)))), (REC, bytes(192))]


fuzz("ip27unk1r7.fn_3c074.new_router_board", 0x3C074, 24, lambda r: (BLK, r.choice((0, 3)), ROUTER, r.choice((0x31, 0x32, 0x33, 7))),
     {0x4629C: (1, "q", (REC,)), 0x3C248: (3, "b"), 0x3BE60: (3, "z"), 0x3BD20: (4, "z"), 0x458EC: (2, "q", (REC, 0x1234))}, init=router_init, noise=False,
     out=[(REC, 192)], note="no record, the record's fields, bit 0 of the router's halfword, the check that agrees or not, kind 50 and others")
