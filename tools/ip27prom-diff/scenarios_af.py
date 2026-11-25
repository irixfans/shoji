"""Seeded random scenarios for package af: the routing tables' build."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import in_frame, printf_view
from scenarios_ad import ctl_stub
from scenarios_y import DISC0, DISC1, known_printf, out_stub

WIN = [(FZ, FZ + 0x10000), (DISC0, DISC0 + 0x4000), (DISC1, DISC1 + 0x4000), (0xC00000001FCC4CC8 & ~0xFFF, (0xC00000001FCC4CC8 & ~0xFFF) + 0x9000)]
BLK = FZ + 0x4000
CURSOR = 0xC00000001FCC4CC8 + 28744
FLAGW = 0xC00000001FCDDDD0


def table(r, count=None, base=BLK):
    n = count if count is not None else r.choice((0, 1, 2, 3, 4, 5, 6))
    out = [(base, rand_bytes(r, 32 + 512 * 6)), (base + 8, struct.pack(">I", n)), (base + 16, struct.pack(">I", r.choice((10, 64, 65, 100))))]
    for i in range(6):
        e = base + 32 + 512 * i
        out += [(e, bytes([r.choice((1, 2, 2, 1, 0, 3))])), (e + 4, bytes([r.getrandbits(8)])), (e + 2, struct.pack(">h", r.choice((-1, 0, 1, 0x30, 0x7FF)))),
                (e + 16, struct.pack(">h", r.choice((-1, -1, 0, 4)))), (e + 115, bytes([r.choice((0, 0x20, 0x20, 0x3F))])),
                (e + 112, struct.pack(">h", r.choice((-1, -1, 7, 0))))]
    return out


def stage_view(m, a):
    return in_frame(m, a)


# 0x4dd10: the routing tables.
fuzz("af.fn_4dd10.build_routing_tables", 0x4DD10, 80, lambda r: (BLK,),
     {0x1FF64: (1, "n"), 0x569CC: ("view", 8, lambda m, a: printf_view(m, a)[:1]), 0x1FF40: (1, "z"), 0x1FE10: (1, "g"), 0x1FB4C: (2, "g"), 0x1F978: (2, "g"),
      0x1F884: (1, "g"), 0x3F80: (0, "a")},
     ram=WIN, init=lambda r, a: table(r) + [(FLAGW, struct.pack(">I", r.choice((0, 1))))], ret_bits=64, out=[(BLK, 0x1000)], noise=False,
     note="fewer than three entries, more than 512, each stage failing, the control word bit, routers with and without the port flag")
