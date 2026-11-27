"""Seeded random scenarios for package aj: the NASID calculation (0x4def0)."""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64
from scenarios import in_frame, printf_view
from scenarios_ae import sprintf_view
from scenarios_y import POOL

BLK = FZ + 0x4000
VERBOSE = 0xC00000001FCC4CC8 + 28736
WIN = [(FZ, FZ + 0x10000), (VERBOSE & ~0xFFF, (VERBOSE & ~0xFFF) + 0x1000)]
# Formats at pool offsets and the arguments each call passes.
PASSED = {29856: 0, 29880: 1, 29904: 1, 29944: 2, 29984: 2, 30040: 1, 30128: 0, 30168: 3, 30192: 3, 1020: 0, 30216: 1, 30248: 1, 30280: 0, 30344: 0}


def printf(m, args):
    return in_frame(m, (printf_view(m, args)[0],) + tuple(args[1:1 + PASSED.get(args[0] - POOL, 0)]))


def table(r, a):
    """A table whose entry `hub` is a hub joined to another entry, most often a router with its port records."""
    n = r.choice((1, 2, 3, 3, 4, 5, 6))
    hub = a[1]
    out = [(BLK, rand_bytes(r, 32 + 512 * 6 + 200)), (BLK + 8, struct.pack(">I", n)), (BLK + 20, struct.pack(">I", r.choice((0, 1, 4)))),
           (VERBOSE, struct.pack(">I", r.choice((0, 1, 1))))]
    for i in range(7):
        e = BLK + 512 * i
        kind = r.choice((1, 2, 2, 2, 1, 0, 3))
        link = r.choice((-1, 0, 1, 2, 3, 4, 5, 6))
        if i == hub:
            kind = 1 if r.randrange(10) else r.choice((0, 2))
            link = r.choice((-1, 0, 1, 2, 3, 4, 2, 2, 2, 3))
        out += [(e + 32, bytes([kind])), (e + 34, struct.pack(">h", r.choice((-1, -1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0, 1, 2, 3, 40)))),
                (e + 38, struct.pack(">H", r.choice((0, 1, 0, 0x10, 0x11)))), (e + 48, struct.pack(">h", link)), (e + 50, bytes([r.randrange(8)])),
                (e + 144, struct.pack(">h", r.choice((-1, 0, 5)))), (e + 147, bytes([r.choice((0, 0x10, 0x20, 0x30, 0x12, 0x21))]))]
        for k in range(6):
            q = e + 144 - 16 * k
            out += [(q, struct.pack(">h", r.choice((-1, 0, 5, 9)))), (q + 3, bytes([r.choice((0, 0x10, 0x20, 0x30, 0x12, 0x21, 0xFF))]))]
    return out


def ports_stub(rng):
    """0x21140: six port codes through the pointer and a word through the other, failing now and then."""
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        h = mix(seed, k, 8)
        codes = (0x41, 0x42, 0x62, 0x52, 0x40, 0x22, 0x12, 0x43, 0x01, 0x02, 0x03, 0x45, 0x82, 0x4F)
        m.model.write(args[2] + 1, bytes(codes[(h >> (4 * i)) % len(codes)] for i in range(6)))
        m.model.write(args[3], ((h >> 40) & 3).to_bytes(4, "big"))
        return (-1 & M64) if h % 23 == 0 else ((h >> 30) % 3 == 0)
    return stub


def text_stub(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        m.model.write(args[2], b"0\0")
        return 0
    return stub


def rarely(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        return 1 if mix(seed, k, 4) % 5 == 0 else 0
    return stub


def fails(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        return (-1 & M64) if mix(seed, k, 4) % 9 == 0 else 0
    return stub


# 0x4def0: a hub joined to a hub or a router, the table's other routers, the express links and the ports' dimensions.
fuzz("aj.fn_4def0.calculate_nasids", 0x4DEF0, 400, lambda r: (BLK, r.choice((0, 1, 2, 3))),
     {0x569CC: ("view", 8, printf), 0x57844: ("view", 8, printf), 0x581B4: ("view", 8, sprintf_view), 0x58B60: ("callrng", 5, text_stub),
      0x57AFC: (3, "b"), 0x5AC1C: (0, "p", (0, 2)), 0x3F80: (0, "a"), 0x21140: ("callrng", 4, ports_stub), 0x20D08: ("callrng", 2, rarely),
      0x20B84: (2, "z"), 0x20CA4: (4, "z"), 0x204D4: ("callrng", 5, fails)},
     ram=WIN, init=table, ret_bits=64, out=[(BLK, 0x1C00)], noise=False,
     note="a hub with no neighbour or with a hub, an unexpected kind, ports of each type, a mismatch, express links on and off, the failing calls")
