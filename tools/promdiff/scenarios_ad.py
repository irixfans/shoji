"""Seeded random scenarios for package ad: the partition variables and the NUMAlink port settings."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import cstr
from scenarios_aa import sprintf_stub, value_view
from scenarios_ac import bzero_stub, lookup_stub
from scenarios_y import DISC0, DISC1, known_printf, out_stub

MACHINE = 0x9000000010000090
NI = 0x9200000001600000
WIN = [(FZ, FZ + 0x10000), (DISC0, DISC0 + 0x4000), (DISC1, DISC1 + 0x4000)]


def text_stub(m, args):
    """0x58b60 for 0x4c61c: a short text in the buffer, when there is one, and a failure on some calls."""
    k = m.state["t"] = m.state.get("t", 0) + 1
    if args[2]:
        m.model.write(args[2], b"7\0")
    return (-1 & M64) if k % 3 == 0 else 0


# 0x4c61c: the partition variables, on both kinds of machine.
fuzz("ad.fn_4c61c.set_partition_ids", 0x4C61C, 40, lambda r: (r.choice((0, 2)),),
     {0x58B60: ("call", 5, text_stub),
      0x55104: ("view", 4, value_view), 0x58438: (2, "z"), 0x3D37C: (1, "g"), 0x3D334: (1, "g"), 0x3D2EC: (1, "g"), 0x581B4: ("call", 3, sprintf_stub)},
     dev=lambda r, a: {MACHINE: r.choice((0, 1))}, ret_bits=0, noise=False,
     note="an Origin 200 with each variable set or not, and the other machines with each id negative or not")


def strlen_stub(m, args):
    return cstr(m, args[0])


# 0x4c980: the banks whose size character is '0' leave the list.
fuzz("ad.fn_4c980.drop_empty_banks", 0x4C980, 60, lambda r: (r.choice((0, 2)),),
     {0x58B60: ("callrng", 5, lookup_stub), 0x4667C: ("call", 2, bzero_stub), 0x54E20: ("call", 1, strlen_stub),
      0x55220: ("view", 6, lambda m, a: (a[0], a[1], m.model.read(a[2], 9).split(b"\0")[0]) + tuple(a[3:6]))},
     ret_bits=64, noise=False, note="a list that keeps every bank, one that loses some, one that loses all, an unset variable")


# 0x4d320: three writes of the port register.
fuzz("ad.fn_4d320.set_port_field", 0x4D320, 10, lambda r: (r.choice((0, 1, 7, 0x1FF, 0x3FF)),),
     {0x45D4: (0, "z"), 0x45BC: (1, "z")}, dev=lambda r, a: {NI: r.getrandbits(64)}, ret_bits=0, noise=False,
     note="the old value twice and then the new one, with a barrier and a wait each")


def tables(r, a=None):
    out = []
    for base in (DISC0, DISC1):
        out.append((base, rand_bytes(r, 2048 + 64)))
        out.append((base + 8, struct.pack(">I", r.choice((0, 1, 2, 3, 4)))))
        out.append((base + 34, struct.pack(">h", r.choice((-1, 0, 3, 0x7FF)))))
        for i in range(4):
            e = base + 32 + 512 * i
            f = sum(b for b in (0x10000, 0x10000000, 0x40000000) if r.choice((0, 1, 0)))
            out += [(e, bytes([r.choice((1, 1, 1, 2, 0))])), (e + 2, struct.pack(">h", r.choice((-1, 0, 1, 0x1F, 0x7FF)))),
                    (e + 4, struct.pack(">I", f)), (e + 32, struct.pack(">Q", r.choice((0, 5, 1 << 40, r.getrandbits(64)))))]
    return out


def ctl_stub(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["c"] = m.state.get("c", 0) + 1
        return (((seed >> k) & 1) << 53) | (((seed >> (k + 7)) & 1) << 24) | (seed & 0xFF)
    return stub


def count_stub(m, args):
    return 0


# 0x4d3bc: the neighbours' port registers.
fuzz("ad.fn_4d3bc.set_neighbour_ports", 0x4D3BC, 100, lambda r: (),
     {0x3F80: ("callrng", 0, ctl_stub), 0x5AC1C: (0, "p", (0, 2)), 0x58B60: ("callrng", 5, lookup_stub), 0x57AFC: (3, "b"),
      0x569CC: ("view", 8, known_printf), 0x57844: ("view", 8, known_printf), 0x5A7A0: ("callrng", 4, out_stub), 0x5A854: (4, "g")},
     ram=WIN, init=lambda r, a: tables(r), dev=lambda r, a: {NI + 0: r.getrandbits(64)}, ret_bits=64, noise=False,
     note="each control word bit, a count from the variable, both walks of the table, a failed read, a failed write")

# 0x4d6a4: the neighbours' identifiers.
fuzz("ad.fn_4d6a4.set_neighbour_ids", 0x4D6A4, 100, lambda r: (),
     {0x5AC1C: (0, "p", (0, 2)), 0x569CC: ("view", 8, known_printf), 0x5A7A0: ("callrng", 4, out_stub), 0x5A854: (4, "g")},
     ram=WIN, init=lambda r, a: tables(r), dev=lambda r, a: {NI + 0x108: r.getrandbits(64)}, ret_bits=64, noise=False,
     note="entries with and without bit 16, a failed read and a failed write of each register")
