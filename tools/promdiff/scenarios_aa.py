"""Seeded random scenarios for package aa: the memory-disable list and the routing lookup cache."""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64
from scenarios import in_frame, printf_view

LIST = FZ + 0x2000
CELL = 0xC00000001FCC4CC8 + 28728
TABLE = [0x9600000001C00000, 0x9600000201C00000]


def lists(r):
    return r.choice((b"", b"0", b"7", b"37", b"01234567", b"246", b"5"))


def lookup_stub(rng):
    """0x58b60: leaves up to eight digits and a NUL in the buffer."""
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["l"] = m.state.get("l", 0) + 1
        h = mix(seed, k, 8)
        m.model.write(args[2], bytes(48 + ((h >> (4 + 3 * i)) & 7) for i in range(h % 9)) + b"\0")
        return (-1 & M64) if h >> 61 == 0 else 0
    return stub


def codes_stub(rng):
    """0x55fd8: eight size codes, many of them zero or 6."""
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["c"] = m.state.get("c", 0) + 1
        h = mix(seed, k, 8)
        m.model.write(args[1], bytes((0, 0, 6, 6, 1, 2, 3, 4, 5, 7, 8)[(h >> (4 * i)) % 11] for i in range(8)))
        return 0
    return stub


def sprintf_stub(m, args):
    m.model.write(args[0], str(args[2]).encode() + b"\0")
    return 1


def value_view(m, args):
    """0x55104: the variable's name and the string the buffer holds (what follows its NUL is never read)."""
    return (args[0], args[1], m.model.read(args[2], 9).split(b"\0")[0], args[3])


def dev46790(r, a):
    mhz = r.choice((150, 180, 195, 200, 180, 195)) * 1000000 + r.randrange(0, 1000000)
    return {0x9200000001A00018 + (a[0] << 32): (r.getrandbits(30) << 34) | (r.randrange(4) << 32) | r.getrandbits(32),
            0x9000000030000070 + (a[0] << 32): mhz}


fuzz("aa.fn_46790.memory_disable_list", 0x46790, 120, lambda r: (r.choice((0, 2)), LIST),
     {0x58B60: ("callrng", 5, lookup_stub), 0x55FD8: ("callrng", 2, codes_stub), 0x5566C: (2, "b"), 0x54E20: (1, "b"), 0x4669C: (2, "b"),
      0x58AC4: (1, "s"), 0x55220: (6, "g"), 0x55104: ("view", 4, value_view), 0x55030: (3, "z"), 0x581B4: ("call", 3, sprintf_stub)},
     init=lambda r, a: [(LIST, lists(r) + b"\0")], dev=dev46790, ret_bits=64, noise=False,
     note="each bank listed or not, named in the mask or not, every size code, the 180 and 195 MHz case, the swap field, an empty list")


def table_init(r, a):
    out = []
    for t in TABLE:
        out.append((t, b"".join(struct.pack(">Q", r.choice((M64, M64, 0, 3, 1 << 40))) for _ in range(1024))))
    out.append((CELL, struct.pack(">Q", r.choice((0, 0, TABLE[0], TABLE[1])))))
    return out


def route_view(m, args):
    return printf_view(m, args)[:3]


fuzz("aa.fn_46b84.route_lookup_cached", 0x46B84, 80,
     lambda r: (FZ + 0x4000, r.choice((0, 0, 0, 1, 2)), r.choice((0, 1, 5, 1023, 1024, 2000)), r.choice((0, 0, 0, 1))),
     {0x5AC1C: (0, "p", (0, 2)), 0x1DAD4: (4, "g"), 0x569CC: ("view", 3, route_view)},
     ram=[(FZ, FZ + 0x10000), (TABLE[0], TABLE[0] + 0x2000), (TABLE[1], TABLE[1] + 0x2000), (CELL & ~0xFFF, (CELL & ~0xFFF) + 0x1000)],
     init=table_init, ret_bits=64, noise=False, out=[(TABLE[0], 0x2000), (TABLE[1], 0x2000), (CELL, 8)],
     note="a first call that makes the table, a cached answer, a miss that fills it, an index past the table, a nonzero source or flag")


def zero_lookup(m, args):
    m.model.write(args[2], b"00000000\0")
    return 0


# The paths the stock boot takes: an empty list, and the first call of the table (a zero index).
fuzz("aa.fn_46790.stock_path", 0x46790, 1, lambda r: (0, LIST),
     {0x58B60: ("call", 5, zero_lookup), 0x55FD8: ("call", 2, lambda m, a: m.model.write(a[1], bytes(8)) or 0), 0x5566C: (2, "z"), 0x54E20: (1, "z"),
      0x55030: (3, "z")},
     init=lambda r, a: [(LIST, b"\0")], dev=lambda r, a: {0x9200000001A00018: 0, 0x9000000030000070: 200000000}, ret_bits=64, noise=False,
     note="the stock run: no listed bank, one Hub field below 2")
fuzz("aa.fn_46b84.stock_path", 0x46B84, 1, lambda r: (FZ + 0x4000, 0, 0, 0),
     {0x5AC1C: (0, "z"), 0x1DAD4: (4, "z")},
     ram=[(FZ, FZ + 0x10000), (TABLE[0], TABLE[0] + 0x2000), (CELL & ~0xFFF, (CELL & ~0xFFF) + 0x1000)],
     init=lambda r, a: [(CELL, bytes(8))], ret_bits=64, noise=False, out=[(TABLE[0], 0x2000), (CELL, 8)],
     note="the stock run: the first call builds the table and answers -1 for index 0")
