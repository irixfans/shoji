"""Seeded random scenarios for package an: the partition fences."""
import struct

from fuzz import FZ, fuzz, rand_bytes

BLK = FZ + 0x4000
FENCE = 0x9000000010000090


def table(r, a):
    out = [(BLK, rand_bytes(r, 32 + 512 * 6)), (BLK + 8, struct.pack(">I", r.choice((0, 1, 2, 3, 4, 5, 6))))]
    for i in range(7):
        e = BLK + 512 * i
        out += [(e + 32, bytes([r.choice((1, 2, 2, 2, 0, 5))])), (e + 34, struct.pack(">h", r.choice((0, 1, 2, 3, -1)))),
                (e + 38, struct.pack(">H", r.choice((0, 0, 1, 4, 5, 2)))), (e + 51, bytes([r.choice((0, 2, 3))]))]
        out += [(e + 67 + 16 * k, bytes([r.choice((0, 2, 1, 3))])) for k in range(6)]
    return out


# 0x4afd0: hubs with a fenced flag, routers with their port masks, a route found or not, each fence call failing or not.
fuzz("an.fn_4afd0.erect_fences", 0x4AFD0, 60, lambda r: (BLK,),
     {0x569CC: "printf", 0x57844: "printf", 0x46B84: (4, "g"), 0x3C9B4: (5, "b")},
     init=table, dev=lambda r, a: {FENCE: r.choice((0, 0, 1, 0x1234))}, ret_bits=0, noise=False,
     note="the fence word zero or not, hubs with and without the flag, routers with each port mask, no route, either call failing")


def blk_table(r, a):
    """A table of 512-byte entries for the packages after this one: random bytes with a kind, node, flags, group key and neighbour in each."""
    out = [(BLK, rand_bytes(r, 32 + 512 * 6)), (BLK + 8, struct.pack(">I", r.choice((0, 1, 2, 3, 4, 5, 6))))]
    for i in range(7):
        e = BLK + 512 * i
        out += [(e + 32, bytes([r.choice((1, 1, 2, 2, 0, 5))])), (e + 34, struct.pack(">h", r.choice((0, 1, 2, 3, -1)))),
                (e + 36, struct.pack(">I", r.choice((0, 0x10000, 0x10000000, 0x80000000, 0x10010000, 0x90010000)))), (e + 40, bytes([r.choice((1, 1, 2))])),
                (e + 48, struct.pack(">h", r.choice((-1, 0, 1, 2, 3, 4, 5, 6))))]
    return out
