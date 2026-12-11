"""Seeded random scenarios for package ai: the network interface's table set-up (0x4d8a8)."""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64
from scenarios import in_frame, printf_view
from scenarios_y import DISC0, DISC1, POOL

WIN = [(FZ, FZ + 0x10000), (DISC0, DISC0 + 0x4000), (DISC1, DISC1 + 0x4000)]
# Formats at pool offsets 576, 608, 656 and 712 and the arguments each call passes.
PASSED = {576: 0, 608: 3, 656: 4, 712: 1}


def printf(m, args):
    return in_frame(m, (printf_view(m, args)[0],) + tuple(args[1:1 + PASSED.get(args[0] - POOL, 0)]))


def fails(rng, ok=(0,)):
    """A stub that answers one of `ok` and fails on one call chosen by the seed, or on none."""
    at = rng.choice((0, 0, 1, 2, 3, 5, 17, 18, 49, 50, 51, 60, 90, 120, 130, 140, 200, 300))
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        return (-1 & M64) if at and k == at else ok[mix(seed, k, 4) % len(ok)]
    return stub


def reader(rng):
    """0x5a7a0: a random doubleword through the pointer; fails like `fails`."""
    f = fails(rng)

    def stub(m, args):
        n = m.state["r"] = m.state.get("r", 0) + 1
        m.model.write(args[3], mix(args[2], n, 8).to_bytes(8, "big"))
        return f(m, args)
    return stub


def route(rng):
    return fails(rng, (3, 4, 9))


def table(r, a=None):
    out = []
    for base in (DISC0, DISC1):
        out.append((base, rand_bytes(r, 32 + 512 * 6)))
        out.append((base + 8, struct.pack(">I", r.choice((0, 1, 2, 3, 4, 5, 6)))))
        out.append((base + 16, struct.pack(">I", r.choice((0, 64, 65, 200)))))
        for i in range(7):
            e = base + 32 + 512 * i
            out += [(e, bytes([r.choice((1, 1, 2, 2, 2, 0, 5))])), (e + 2, struct.pack(">h", r.choice((-1, -16, 0, 7, 0x30, 0x7FF, 0x7FF0)))),
                    (e + 4, bytes([r.getrandbits(8)]))]
    return out


# 0x4d8a8: the two tables, then each hub and router.
fuzz("ai.fn_4d8a8.distribute_tables", 0x4D8A8, 150, lambda r: (),
     {0x5AC1C: (0, "p", (0, 2)), 0x569CC: ("view", 8, printf), 0x57844: ("view", 8, printf), 0x5A7A0: ("callrng", 4, reader),
      0x5A854: ("callrng", 4, fails), 0x46B84: ("callrng", 4, route), 0x3C5CC: ("callrng", 3, lambda r: fails(r, (0, 1, 5))),
      0x3C5A8: ("callrng", 1, lambda r: fails(r, (0, 2)))},
     ram=WIN, init=table, ret_bits=64, noise=False,
     note="no entries, hubs, routers with each limit and a negative halfword, every call failing in turn, the quirk of a failure after a router's answer")
