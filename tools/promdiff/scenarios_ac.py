"""Seeded random scenarios for package ac: the partition checks and the memory-bank settings."""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64
from scenarios import in_frame, printf_view
from scenarios_aa import value_view
from scenarios_y import known_printf

BLK = FZ + 0x4000
POOL2 = 0xC00000001FC6DFE8


def entries(r, a=None, count=None):
    n = count if count is not None else r.choice((0, 1, 2, 3, 4, 5))
    out = [(BLK, rand_bytes(r, 64)), (BLK + 8, struct.pack(">I", n))]
    for i in range(6):
        e = BLK + 32 + 512 * i
        out += [(e, bytes([r.choice((1, 1, 2, 2, 2, 0))])), (e + 4, struct.pack(">I", r.choice((0, 0, 0x10000, 0x10010000, 0x1000_0000, 0x1))))]
        out += [(e + 6, struct.pack(">H", r.choice((0, 0, 1, 4, 5)))), (e + 8, struct.pack(">Q", r.choice((0, 3, 0x7F00000000000000, r.getrandbits(64))))),
                (e + 9, bytes([r.choice((0, 3, 5, 6, 7, 0x80, 0xFF))])), (e + 112, struct.pack(">h", r.choice((-1, -1, 0, 1, 2, 3, 5)))),
                (e + 129, bytes([r.choice((0, 1, 2, 2, 3, 0x80))]))]
    return out


# 0x4b438: the router partition checks.
fuzz("ac.fn_4b438.check_partitions", 0x4B438, 120, lambda r: (BLK,), {0x57844: ("view", 8, known_printf), 0x3CF7C: (2, "b")},
     init=entries, ret_bits=64, noise=False,
     note="no entries, a router whose mate has another id, each way an entry is skipped, a refused partition id, a clean table")

# 0x4b5fc: the partition ids of routers.
fuzz("ac.fn_4b5fc.assign_router_partitions", 0x4B5FC, 100, lambda r: (BLK,), {0x3D04C: (2, "g"), 0x57844: ("view", 8, known_printf)},
     init=entries, ret_bits=64, out=[(BLK, 3200)], noise=False,
     note="a router with bit 0, a lookup that answers, one that fails and its mate's, both failing (the warning)")

# 0x4b70c: a hub numbered below six.
fuzz("ac.fn_4b70c.all_hubs_numbered", 0x4B70C, 40, lambda r: (BLK,), {}, init=entries, ret_bits=64, noise=False,
     note="no entries, a hub with a low number, a flagged hub, bytes of 128 and above")


def lookup_stub(rng):
    """0x58b60: a text of eight characters from 0 to 7 (sometimes a failure, sometimes with the digits only 0 to 2)."""
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["l"] = m.state.get("l", 0) + 1
        h = mix(seed, k, 8)
        top = 3 if h >> 62 else 8
        m.model.write(args[2], bytes(48 + (mix(seed, k * 8 + i, 1) % top) for i in range(8)) + b"\0")
        return (-1 & M64) if h >> 59 == 0 else 0
    return stub


def bzero_stub(m, args):
    m.model.write(args[0], bytes(args[1]))
    return args[0]


def mark_stub(m, args):
    """0x3d0f0: one of three texts for the codes 0 to 2, the first for any other."""
    return POOL2 + 12392 + 24 * (args[0] if args[0] in (1, 2) else 0)


def log_view(m, args):
    """0x3d0b4: the leading arguments and the format's own arguments."""
    text, *rest = printf_view(m, args[2:])
    return (args[0], args[1], text) + tuple(rest)


def dev_hub(r, a):
    cfg = sum(r.choice((0, 0, r.randrange(1, 8))) << (3 * i) for i in range(8))
    h = 0x9200000001800000 + (a[0] << 32)
    return {h + 64: r.choice((0, 1)), h + 72: r.choice((0, 1)), h + 80: r.choice((0, 1)), h + 88: r.choice((0, 1)),
            0x9200000001A00018 + (a[0] << 32): cfg}


# 0x4b778: the CPU and memory-bank variables.
fuzz("ac.fn_4b778.settle_bank_variables", 0x4B778, 120, lambda r: (r.choice((0, 2)),),
     {0x58B60: ("callrng", 5, lookup_stub), 0x4667C: ("call", 2, bzero_stub), 0x46A90: ("call", 1, lambda m, a: a[0]), 0x5566C: (2, "b"),
      0x3D0F0: ("call", 1, mark_stub), 0x3D0B4: ("view", 6, log_view), 0x55104: ("view", 4, value_view), 0x57844: ("view", 8, known_printf)},
     dev=dev_hub, ret_bits=0, noise=False,
     note="each processor slot present or not and different from its variable, each bank field, listed in the mask or not, every mismatch")
