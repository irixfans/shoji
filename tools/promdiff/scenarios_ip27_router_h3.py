"""Seeded scenarios for package ip27-router-h3: the router entry and link routines (0x3b6d0, 0x3be60, 0x3cdec, 0x3cf7c, 0x3d3c4, 0x3d434) and the vector register access and poll (0x5a7a0, 0x5a854, 0x5a93c)."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios_bd import PRINTF
from scenarios_ip27_router_r4 import reads
from scenarios_nw06 import scripted, seq

BLK = FZ + 0x4000       # table entries of 512 bytes; entry 0 holds the header
OUT = FZ + 0x2000
BRD = FZ + 0x2400
FOUND = FZ + 0x2800
H, W = ">h", ">I"


def entries(r, n, small=()):
    """`n` random entries whose link halfwords (+64 + 16 * i) are -1 or an index below `n`, with the fields in `small` set from small sets."""
    out = []
    for i in range(n):
        b = BLK + 512 * i
        out.append((b, rand_bytes(r, 512)))
        out.append((b + 32, bytes([r.choice((1, 2, 2, 3))])))
        for j in range(6):
            out.append((b + 64 + 16 * j, struct.pack(H, r.choice((-1, 0, 1, 2, 3)[:2 + n]))))
        out.append((b + 36, struct.pack(W, r.choice((0, 0x10000, 0x1000_0000, 0x1001_0000, 0x8000_0000)))))
        out.append((b + 38, struct.pack(">H", r.choice((0, 1, 4, 5)))))
        out.append((b + 40, bytes([r.choice((0, 1, 2))])))
        out.append((b + 161, bytes([r.choice((0, 1, 2, 0xfe))])))
        out.append((b + 51, bytes([r.getrandbits(8)])))
        out += [(b + 67 + 16 * j, bytes([r.getrandbits(8)])) for j in range(6)]
        out.append((b + 44, bytes([r.choice((0, 1, 2, 3, 0x80))])))
    return out


# 0x3d3c4: a router whose ports 1, 2, 3 or 6 lead to a node entry.
fuzz("ip27_router_h3.fn_3d3c4.links_node", 0x3D3C4, 16, lambda r: (BLK, BLK + 512 * r.randrange(3) + 32), {},
     init=lambda r, a: entries(r, 4), ret_bits=64, noise=False, note="not a router, a node on a marked port, a node only on an unmarked port, no neighbour")

# 0x3d434: the node neighbours of a router behind the ports in a mask, stored and counted.
fuzz("ip27_router_h3.fn_3d434.list_links", 0x3D434, 16, lambda r: (BLK, r.randrange(4), r.choice((0xfe, 0x4e, r.getrandbits(8))), OUT), {},
     init=lambda r, a: entries(r, 4) + [(OUT, b"\xaa" * 32)], ret_bits=64, out=[(OUT, 32)], noise=False, note="a router with some, all or none of its ports in the mask; -1 for another type")


def table3(r, n=4):
    return entries(r, n)


# 0x3cdec: the link marks of a router entry against its neighbours' partitions.
fuzz("ip27_router_h3.fn_3cdec.mark_links", 0x3CDEC, 24, lambda r: (BLK, r.randrange(1, 4)),
     {0x3CD44: (3, "n"), 0x3CD10: (3, "b")}, init=lambda r, a: entries(r, 4), ret_bits=0, out=[(BLK, 2048)], noise=False,
     note="no neighbour, a node in the same or another partition, a router with and without bit 0, the meta check both ways, the router entry's own bit 0 set")

# 0x3cf7c: the first entry that names a partition.
fuzz("ip27_router_h3.fn_3cf7c.find_partition", 0x3CF7C, 24, lambda r: (BLK, r.choice((0, 1, 2))), {0x57844: PRINTF},
     init=lambda r, a: entries(r, 4) + [(BLK + 8, struct.pack(W, r.choice((0, 1, 2, 3, 4))))], ret_bits=64, noise=False,
     note="a node with bit 28 and the partition, a router with bit 2 and the partition, neither, no entries")

# 0x3b6d0: connect a hub's board to an entry.
RECS = FZ + 0x3000


def connect_init(r, a):
    out = [(RECS, rand_bytes(r, 256)), (RECS + 2, struct.pack(H, r.choice((0, 1, 5)))), (RECS + 16, struct.pack(H, r.getrandbits(15))),
           (RECS + 19, bytes([r.getrandbits(8)])), (BRD, rand_bytes(r, 128)),
           (FOUND, rand_bytes(r, 64)), (FOUND + 32, struct.pack(">H", r.getrandbits(16))),
           (RECS + 256, rand_bytes(r, 256)), (RECS + 256 + 4, struct.pack(W, r.choice((0, 0x8000_0000)))), (RECS + 256, bytes([a[1] and r.choice((1, 2, 3)) or 0]))]
    return out


fuzz("ip27_router_h3.fn_3b6d0.connect", 0x3B6D0, 40, lambda r: (RECS, RECS + 256),
     {0x3AF84: scripted(4, lambda r: (r.choice((0, 0, 1)), [(3, BRD.to_bytes(8, "big"))])),
      0x3BA14: scripted(4, lambda r: (r.choice((0, 1)), [(2, r.choice((FOUND, 0)).to_bytes(8, "big"))])),
      0x3AE4C: scripted(6, lambda r: (r.choice((0, 0, 1)), [(2, r.choice((FOUND, 0)).to_bytes(8, "big"))])),
      0x3ACD8: (3, "q", [FOUND]), 0x5AC1C: (0, "s"), 0x57844: PRINTF},
     init=lambda r, a: connect_init(r, a), ret_bits=64, out=[(BRD, 128)], noise=False,
     note="a missing board, a router entry with and without a component, a hub entry with the mark or a board of its own, another type, a match with a flag bit")

# 0x3be60: the module of a meta router.
fuzz("ip27_router_h3.fn_3be60.meta_module", 0x3BE60, 40, lambda r: (BLK, BLK + 512 * r.randrange(1, 4), OUT),
     {0x3BC70: (2, "s"), 0x57844: PRINTF},
     init=lambda r, a: entries(r, 4) + [(OUT, rand_bytes(r, 64))], ret_bits=0, out=[(OUT, 64)], noise=False,
     note="bit 0 of the router's halfword +6 set or clear; first hub, a later hub with another bit, no hub, the fourth and fifth links")


def sec(n):
    return ("callrng", n, lambda r: (lambda m, a: 0))


# 0x5a7a0 and 0x5a854: a register by route.
for off, name, dev in ((0x5A7A0, "read", 0x53954), (0x5A854, "write", 0x5390C)):
    fuzz("ip27_router_h3.fn_%x.%s_register" % (off, name), off, 12, lambda r: (BLK, r.randrange(1, 4), r.choice((0x60_0000, 0x60_0108, r.getrandbits(40))), OUT),
         {0x46B84: (4, "g"), dev: (4, "g"), 0x24008: (1, "s"), 0x57844: PRINTF}, init=lambda r, a: [(OUT, b"\x55" * 16)],
         ret_bits=64, out=[(OUT, 16)], noise=False, note="no route, a failing access, a good one")

# 0x5a93c: write a router register, then poll it.
fuzz("ip27_router_h3.fn_5a93c.write_poll", 0x5A93C, 12, lambda r: (r.randrange(1, 4), r.getrandbits(20), r.getrandbits(20), r.randrange(1, 50)),
     {0x5A908: (0, "a"), 0x5AC1C: (0, "s"), 0x5A854: (4, "g"), 0x5AD88: (1, "z"),
      0x5A7A0: ("callrng", 4, reads((0, 1), (0, 2 | 1)))}, ret_bits=64, noise=False, note="the bit comes up at once or on a later poll")
for k, rows in enumerate((((0, 0), (0, 0), (0, 3)), ((-1, 4),), ((0, 2),), ((0, 0), (-1, 1)), ((0, 0),) * 3 + ((0, 3),))):
    fuzz("ip27_router_h3.fn_5a93c.poll%d" % k, 0x5A93C, 2, lambda r: (r.randrange(1, 4), r.getrandbits(20), r.getrandbits(20), r.randrange(1, 50)),
         {0x5A908: (0, "a"), 0x5AC1C: (0, "s"), 0x5A854: (4, "g"), 0x5AD88: (1, "z"), 0x5A7A0: ("callrng", 4, reads(*rows))},
         ret_bits=64, noise=False, note="a scripted poll sequence")
