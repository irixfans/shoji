"""Seeded random scenarios for package am: the board lookup and the link walk of slice 6."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from scenarios import NODE_RAM, in_frame, printf_view

REC = FZ + 0x1000
OUT = FZ + 0x2000
BLK = FZ + 0x4000


def board_init(r, a):
    out = []
    for n in (0, 2):
        base = NODE_RAM + (n << 32)
        out += [(base | 0x2000, rand_bytes(r, 96)), (base + 0x2000 + 72, struct.pack(">Q", r.choice((0, 0x3000)))),
                (base + 0x3000 + 20, struct.pack(">i", r.choice((0, 0x5000, 0x5000)))), (base + 0x3000, rand_bytes(r, 16)), (base + 0x2000 + 20, struct.pack(">i", r.choice((0, 0x5000))))]
    return out


# 0x3a2d0: the board of a node and its record.
fuzz("am.fn_3a2d0.find_board", 0x3A2D0, 24, lambda r: (r.choice((0, 2)), r.choice((0, OUT)), r.choice((0, OUT + 16))),
     {0x45884: (2, "q", (0, 0x9600000000005000)), 0x474A8: (3, "q", (0, REC))}, init=board_init, ret_bits=64, out=[(OUT, 32)], noise=False,
     note="no list, no board, no record, each pointer null or not")


def table(r, a):
    n = r.choice((0, 1, 2, 3, 4, 5, 6))
    out = [(BLK, rand_bytes(r, 32 + 512 * 6 + 200)), (BLK + 8, struct.pack(">I", n))]
    for i in range(7):
        e = BLK + 512 * i
        out += [(e + 32, bytes([r.choice((1, 1, 2, 2, 2, 0, 5))])), (e + 36, struct.pack(">I", r.choice((0, 0, 0x80000000, 0x10000)))),
                (e + 40, bytes([r.choice((1, 1, 2))])), (e + 48, struct.pack(">h", r.choice((-1, 0, 1, 2, 3, 4, 5, 6)))), (e + 51, bytes([r.choice((0, 0, 0, 2, 3))])),
                (e + 161, bytes([r.choice((1, 1, 2))]))]
        for k in range(6):
            q = e + 16 * k
            out += [(q + 64, struct.pack(">h", r.choice((-1, 0, 1, 2, 3, 4, 5, 6)))), (q + 67, bytes([r.choice((0, 2, 0, 1))]))]
    return out


def printf(m, args):
    return in_frame(m, printf_view(m, args)[:1])


# 0x3b844: hubs and routers matching the key, and the links of their ports.
fuzz("am.fn_3b844.walk_links", 0x3B844, 60, lambda r: (BLK, r.choice((1, 1, 2))),
     {0x3B6D0: (2, "z"), 0x3B094: (4, "z"), 0x3B564: (4, "z"), 0x57844: ("view", 8, printf)}, init=table, ret_bits=64, noise=False,
     note="each kind, matching and other keys, ports that are skipped, a neighbour of each kind")
