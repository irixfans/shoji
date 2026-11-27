"""Seeded random scenarios for package ak: small routines of slice 6 (0x2a9a0, 0x2aa0c, 0x393cc, 0x3bb24, 0x3bb8c, 0x3d124, 0x3d138, 0x3d2a8)."""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64
from scenarios import NODE_RAM, in_frame, printf_view

REC = FZ + 0x1000
OUT = FZ + 0x2000
NREC = (NODE_RAM + 0x2000, NODE_RAM + 0x200002000)
MACHINE = 0x9000000010000090
HUB = 0x9200000001A00000 + 24


def printf(m, args):
    return in_frame(m, printf_view(m, args)[:1])


# 0x2a9a0: a name that starts with the PROM's seven characters and a record whose doubleword at +72 is below 2.
fuzz("ak.fn_2a9a0.check_name", 0x2A9A0, 12, lambda r: (REC, FZ + 0x200),
     {0x3726C: (3, "b"), 0x57844: ("view", 8, printf), 0x5AC1C: (0, "p", (0, 2)), 0x2A544: (1, "z")},
     init=lambda r, a: [(REC + 72, struct.pack(">Q", r.choice((0, 1, 2, 5, 1 << 40))))], ret_bits=64, noise=False,
     note="a name that matches or not, each side of the limit")


# 0x2aa0c: the index of the first entry 0x4791c accepts.
def find_stub(rng):
    at = rng.randrange(0, 7)
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        return 0 if k == at + 1 else 1
    return stub


fuzz("ak.fn_2aa0c.find_entry", 0x2AA0C, 30, lambda r: (REC, r.getrandbits(32)), {0x4791C: ("callrng", 2, find_stub)},
     init=lambda r, a: [(REC + 120, struct.pack(">Q", r.choice((0, 1, 2, 3, 5))))], ret_bits=64, noise=False,
     note="no entries, a match at each place or none")

# 0x393cc: the three pairs of fields.
fuzz("ak.fn_393cc.swap_fields", 0x393CC, 20, lambda r: (r.choice((0, 2)), REC),
     {0x474A8: ("call", 3, lambda m, a: r_ptr(m))}, ram=None,
     init=lambda r, a: [(REC + 0x100, rand_bytes(r, 80))], dev=lambda r, a: {HUB + (a[0] << 32): r.getrandbits(64) & ~(3 << 32) | (r.choice((0, 1, 2, 3)) << 32)},
     ret_bits=0, out=[(REC + 0x100, 80)], noise=False, note="bits 33:32 clear and set, a record found or not")


def r_ptr(m):
    n = m.state["p"] = m.state.get("p", 0) + 1
    return 0 if n % 3 == 0 else REC + 0x100


def number_stub(m, args):
    m.model.write(args[2], bytes([48 + mix(args[0], 7, 4) % 10]) + b"\0")
    return 0


# 0x3bb24: the unit number of a node.
fuzz("ak.fn_3bb24.set_unit_number", 0x3BB24, 8, lambda r: (r.choice(NREC),),
     {0x58B60: ("call", 5, number_stub), 0x55590: (1, "s")}, dev=lambda r, a: {MACHINE: r.choice((0, 1))}, ret_bits=64, out=[(NREC[0], 32), (NREC[1], 32)],
     noise=False, note="each machine word, each node")


def units(r, a):
    out = []
    for rec in NREC:
        node = (rec >> 32) & 0xFF
        out += [(rec + 23, bytes([r.choice((0, 1, 2, 4))])), (rec, rand_bytes(r, 22))]
        for i in range(4):
            w = 0x4000 + 0x100 * i
            out += [(rec + 36 + 4 * i, struct.pack(">I", w)), (NODE_RAM + (node << 32) + w, bytes([r.choice((2, 2, 0, 1))])), (NODE_RAM + (node << 32) + w + 16, rand_bytes(r, 8))]
    return out


# 0x3bb8c: stores a value for each unit that is of kind 2.
fuzz("ak.fn_3bb8c.set_units", 0x3BB8C, 12, lambda r: (r.choice(NREC), r.getrandbits(64)), {}, init=units, ret_bits=0, noise=False,
     out=[(NREC[0], 0x20), (NREC[1], 0x20)] + [(NODE_RAM + 0x4000 + 0x100 * i, 24) for i in range(4)] + [(NODE_RAM + 0x200004000 + 0x100 * i, 24) for i in range(4)],
     note="no units, units of kind 2 and others, on both nodes")

# 0x3d124: clears a word of slot i.
fuzz("ak.fn_3d124.clear_slot", 0x3D124, 8, lambda r: (REC, r.choice((0, 1, 7, 8, 9, 15, 0x103))), {}, init=lambda r, a: [(REC, rand_bytes(r, 600))], ret_bits=0, out=[(REC, 600)],
     noise=False, note="each slot")


def stack_view(m, a):
    """The eight argument registers and the low words of the three stack arguments (SGI stores words, the rebuild doublewords)."""
    sp = m.r(29)
    return in_frame(m, tuple(a) + tuple(int.from_bytes(m.model.read(sp + 8 * i + 4, 4), "big") for i in range(3)))


def i2c_stub(rng):
    seed = rng.getrandbits(32)
    at = rng.choice((0, 0, 0, 1, 2, 3, 5))

    def stub(m, args):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        m.model.write(args[5], bytes([mix(seed, k, 1)]))
        return (-1 & M64) if at and k == at else 0
    return stub


PATCH_55 = (0xE4E08, bytes([55]))


def dev_init(r, a):
    return [(REC, struct.pack(">h", r.choice((0, 1, 5)))), (OUT, rand_bytes(r, 40)), (OUT + 3, bytes([r.choice((0, 1)) * 0])), (OUT + 20, bytes(20))]


# 0x3d138: bytes from the device at an address, one request each, or from the PROM's table.
fuzz("ak.fn_3d138.read_device_bytes", 0x3D138, 40, lambda r: (REC, r.choice((0, 5, 255, 256, 1791, 1792, 1800, 1807, 1808, 0x12345)), OUT, r.choice((1, 2, 3, 6, 7, -1, -4, -40)) & M64),
     {0x546B0: (2, "z"), 0x556D8: (1, "z"), 0x5435C: ("callrngview", 8, i2c_stub, stack_view)}, init=dev_init, ret_bits=64, out=[(OUT, 48)], noise=False,
     patch=lambda r, a: [PATCH_55] * r.choice((0, 1, 1)), note="a count, a negative count, a failing request, the table at 1792 to 1807")


def id_stub(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        h = mix(seed, k, 4)
        m.model.write(args[2], bytes([0x37 if h & 1 else h >> 8 & 0xFF]))
        return (-1 & M64) if h % 5 == 0 else 0
    return stub


# 0x3d2a8: the identity byte.
fuzz("ak.fn_3d2a8.check_id", 0x3D2A8, 10, lambda r: (REC,), {0x3D138: ("callrng", 4, id_stub)}, ret_bits=64, noise=False,
     note="the right byte, another, a failed read")
