"""Seeded random scenarios for package z: the leaf routines of slice 5."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from scenarios_y import known_printf, out_stub

BLK = FZ + 0xB000
LIST = FZ + 0x2000

# 0x1ff64: the cursor sits in the flash window the model reads, so a request past 2 MB takes the message path.
fuzz("z.fn_1ff64.bump_alloc", 0x1FF64, 20, lambda r: (r.choice((0x10, 0x1000, 0x1FFFF0, 0x200000, 0x210000, 0x300000)),),
     {0x57844: ("view", 8, known_printf)}, ret_bits=64, noise=False, note="a request that fits, one that does not")


def table(r, a):
    out = [(BLK, rand_bytes(r, 3072)), (BLK + 8, struct.pack(">I", r.choice((0, 1, 2, 3, 4)))), (BLK + 41, bytes([r.choice((0, 3, 7))]))]
    for i in range(1, 5):
        e = BLK + 512 * (i - 1)
        out += [(e + 544, bytes([r.choice((1, 1, 2, 0))])), (e + 553, bytes([r.choice((0, 3, 7))])),
                (e + 548, struct.pack(">I", r.choice((0, 0x10000, 0x10000000, 0x10010000)))),
                (e + 576, struct.pack(">Q", r.choice((0, 5, 1 << 40))))]
    return out


# 0x4efcc: the neighbours' port bytes, for entries with or without bit 16 of the flag word.
fuzz("z.fn_4efcc.read_neighbour_ports", 0x4EFCC, 60, lambda r: (BLK, r.choice((0, 1))),
     {0x46B84: (4, "g"), 0x53954: ("callrng", 4, out_stub)}, init=table, ret_bits=0, out=[(BLK, 3072)], noise=False,
     note="each way a table entry is skipped, a failed lookup, a failed read and a good one")

# 0x4fd54: the entries whose second byte differs from the table's.
fuzz("z.fn_4fd54.list_neighbour_mismatches", 0x4FD54, 60, lambda r: (BLK, r.choice((0, 1))),
     {0x57844: ("view", 8, known_printf)}, init=table, ret_bits=64, noise=False,
     note="both message forms, an entry that matches, one without a node word, a table of fewer than two")

# 0x54d88: the listed digits.
fuzz("z.fn_54d88.mark_listed", 0x54D88, 30, lambda r: (BLK, LIST),
     {0x46790: (1, "a"), 0x5566C: (2, "b"), 0x46728: (2, "z")}, ret_bits=64, noise=False, note="each digit listed or not")
