"""Seeded random scenarios for package ae: the topology dump and the router sweep."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import in_frame, printf_view
from scenarios_y import DISC0

BLK = FZ + 0x4000
LINK = FZ + 0x2000
BUF = FZ + 0x2100
PRINTER = 0xC00000001FC57844


def table(r, a=None, count=None):
    n = count if count is not None else r.choice((0, 1, 2, 3, 4, 5, 6))
    out = [(BLK, rand_bytes(r, 32 + 512 * 6)), (BLK + 8, struct.pack(">I", n))]
    for i in range(6):
        e = BLK + 32 + 512 * i
        out += [(e, bytes([r.choice((1, 1, 2, 2, 0, 5))])), (e + 4, struct.pack(">I", r.choice((0, 0x10000000, 0x1234, 0x10000000 | 0x1234)))),
                (e + 6, struct.pack(">H", r.choice((0, 1, 4, 5, 6))))]
    return out


def link_init(r, a):
    return table(r) + [(LINK, struct.pack(">h", r.choice((-1, 0, 1, 2, 3, 5))) + bytes([r.randrange(8)]))]


def sprintf_view(m, a):
    return in_frame(m, (a[0] if a[0] < 0xFFFFFFFF80EF0000 else "frame",) + printf_view(m, a[1:]))


# 0x25b38: the name of a link's far end.
fuzz("ae.fn_25b38.link_name", 0x25B38, 40, lambda r: (BLK, LINK, BUF), {0x581B4: ("view", 8, sprintf_view)}, init=link_init, ret_bits=64, noise=False,
     note="a negative index, a hub, a router with its port")


def word_view(m, a):
    return in_frame(m, printf_view(m, a))


def text_stub(m, args):
    m.model.write(args[1], b"v\0" if args[0] & 1 else b"x\0")
    return 0


# 0x25bd0: the topology heading and dump.
fuzz("ae.fn_25bd0.dump_topology", 0x25BD0, 40, lambda r: (r.choice((0, 1, 2)), r.choice((0, 1, 2, 3))),
     {0x32560: ("call", 2, text_stub), 0x5566C: (2, "b"), 0x32CBC: (1, "a"), 0x5AC1C: (0, "p", (0, 2, 0x7FFF)),
      0x57844: ("view", 8, word_view), 0x4E888: (3, "z")},
     ret_bits=0, noise=False, note="each flag bit, a summary request, a node named by the variable or the local one, a node number past 16 bits")


def route_stub(m, args):
    return args[2] * 3


def name_stub(m, args):
    m.model.write(args[2], b"n\0")
    return args[2]


def table_init(r, a):
    out = table(r)
    for i in range(6):
        e = BLK + 32 + 512 * i
        out.append((e + 35, bytes([r.choice((0, 1, 2, 3))])))
        out.append((e + 19, bytes([r.getrandbits(8)])))
    return out


# 0x4e888: the table dump.
fuzz("ae.fn_4e888.dump_table", 0x4E888, 100, lambda r: (BLK, PRINTER, r.choice((0, 1, 2))),
     {0x46B84: ("call", 4, route_stub), 0x25B38: ("call", 3, name_stub), 0x57844: ("view", 8, word_view)},
     init=table_init, ret_bits=0, noise=False,
     note="each kind of entry, both modes, both space names, the port status bits, an entry of another kind")


# 0x4ebb8: the sweep over routers.
fuzz("ae.fn_4ebb8.sweep_routers", 0x4EBB8, 40, lambda r: (BLK,), {0x3C8C8: (2, "z")}, init=table, ret_bits=0, noise=False,
     note="no entries, routers with and without bit 0, other kinds")
