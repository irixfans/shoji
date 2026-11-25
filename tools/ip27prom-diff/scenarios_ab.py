"""Seeded random scenarios for package ab: the widget 0 probe, the neighbour probe, the global barrier and the master election."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import in_frame
from scenarios_aa import value_view
from scenarios_w import catcher
from scenarios_y import DISC0, DISC1, known_printf

SCRATCH = 0x9200000001400150
MACHINE = 0x9000000010000090
NI = 0x9200000001600108
WIN = [(FZ, FZ + 0x10000), (DISC0, DISC0 + 0x4000), (DISC1, DISC1 + 0x4000)]


def sprintf_one(m, args):
    m.model.write(args[0], b"1\0")
    return 1


# 0x46f64: the part number of widget 0's identification register.
fuzz("ab.fn_46f64.probe_widget0", 0x46F64, 40, lambda r: (r.choice((0, 2)),),
     {0x5AEE4: ("callrng", 2, catcher), 0x57844: "printf", 0x18EB4: (2, "z"), 0x5AF4C: (1, "z"), 0x44C94: (1, "p", (9, 0, 9, 3)),
      0x18E78: (2, "b"), 0x437E0: (2, "a")},
     dev=lambda r, a: {0x9200000000000004 + (a[0] << 32): (r.choice((0, 0xD000, 0xD100, 0xC002, 0x1234)) << 12) | r.choice((0, 0x2A, 0xFFF))},
     ret_bits=64, noise=False, note="a fault, each part number that goes on and one that does not, a refused base, 0x44c94 giving 9 or not")


def five_stub(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["i"] = m.state.get("i", 0) + 1
        return (0x50, 0x5A, 0x00, 0x21, 0x51, 0xF3)[(seed >> k) % 6] | ((seed >> (k + 3)) & 0xF)
    return stub


def read_stub(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["r"] = m.state.get("r", 0) + 1
        v = (seed >> k) & 7
        m.model.write(args[3], ((seed * k) & 0xFFFFFFFFFFFFFFF0 | (0, 0, 1, 5, 0xF, 3, 0, 2)[v]).to_bytes(8, "big"))
        return (-1 & M64) if v == 7 else 0
    return stub


# 0x470a0: the neighbour read chosen by the slot identity.
fuzz("ab.fn_470a0.probe_neighbour", 0x470A0, 60, lambda r: (r.choice((0, 2)),),
     {0x46F64: (1, "b"), 0x5485C: ("callrng", 1, five_stub), 0x53954: ("callrng", 4, read_stub), 0x46F2C: (2, "s")},
     ret_bits=64, noise=False, note="the fault-checked probe failing, a Router's identity, each failure of the two reads, a clear nibble")


def tables(r, a=None):
    out = []
    for base in (DISC0, DISC1):
        out.append((base, rand_bytes(r, 2048 + 64)))
        out.append((base + 8, struct.pack(">I", r.choice((0, 1, 2, 3, 4)))))
        for i in range(4):
            e = base + 32 + 512 * i
            f = sum(b for b in (0x10000, 0x10000000, 0x40000000, 0x100000, 0x200000) if r.choice((0, 1, 0)))
            out += [(e, bytes([r.choice((1, 1, 1, 2, 0))])), (e + 4, struct.pack(">I", f)), (e + 8, bytes([r.choice((0, 1, 2, 0x90))])),
                    (e + 11, bytes([r.choice((0, 1, 1, 2))])), (e + 12, bytes([r.randrange(256)])),
                    (e + 32, struct.pack(">Q", r.choice((0, 5, 1 << 40, r.getrandbits(64)))))]
    return out


def regs(r, a):
    return {SCRATCH: (r.getrandbits(1) << 35) | (r.getrandbits(1) << 20), MACHINE: r.choice((0, 1)), NI: r.getrandbits(64)}


# 0x4f118: ports of the table's entries, both register forms; the first group's callee never fails.
for name, kind, count, note in (("global_barrier", "b", 80, "no master, the register with bit 35 and the table walks, the record of the node alone"),
                                ("global_barrier_failing", "g", 40, "each failure of the callee, in each walk")):
    fuzz("ab.fn_4f118." + name, 0x4F118, count, lambda r: (r.choice((0, 1, 3)),),
         {0x585A8: (0, "b"), 0x5AC1C: (0, "p", (0, 2)), 0x39124: (4, kind), 0x569CC: ("view", 8, known_printf), 0x57844: ("view", 8, known_printf)},
         ram=WIN, init=lambda r, a: tables(r), dev=regs, ret_bits=64, noise=False, note=note)

# 0x4f414: the election, both modes.
fuzz("ab.fn_4f414.elect_master", 0x4F414, 160, lambda r: (r.choice((1, 2, 1, 2, 3)),),
     {0x5AC1C: (0, "p", (0, 2)), 0x569CC: ("view", 8, known_printf), 0x57844: ("view", 8, known_printf), 0x581B4: ("call", 3, sprintf_one),
      0x55104: ("view", 4, value_view)},
     ram=WIN, init=lambda r, a: tables(r), dev=regs, ret_bits=0, noise=False,
     note="fewer than two entries, the single flagged entry, none or several, each tie-break, both modes and the bits they set")


# The paths the stock boot takes (their instruction counts matter to the timed waits that follow).
def one_entry(r, a=None):
    return [(base + 8, struct.pack(">I", 1)) for base in (DISC0, DISC1)]


fuzz("ab.fn_46f64.stock_path", 0x46F64, 1, lambda r: (0,),
     {0x5AEE4: ("call", 2, lambda m, a: m.model.write(a[1], bytes(8)) or 0), 0x5AF4C: (1, "z")},
     dev=lambda r, a: {0x9200000000000004: 0x1234 << 12}, ret_bits=64, noise=False, note="the stock run: a part number that is not Bridge-like")
fuzz("ab.fn_470a0.stock_path", 0x470A0, 1, lambda r: (0,), {0x46F64: (1, "z")}, ret_bits=64, noise=False, note="the stock run: the probe fails")
fuzz("ab.fn_4f118.stock_path", 0x4F118, 1, lambda r: (1,),
     {0x585A8: (0, "n"), 0x5AC1C: (0, "z"), 0x569CC: ("view", 8, known_printf), 0x57844: ("view", 8, known_printf)},
     ram=WIN, init=lambda r, a: one_entry(r), dev=lambda r, a: {SCRATCH: 1 << 35, NI: 0}, ret_bits=64, noise=False,
     note="the stock run: the master, bit 35 set, a table of one entry")
fuzz("ab.fn_4f414.stock_path", 0x4F414, 1, lambda r: (1,), {0x5AC1C: (0, "z"), 0x57844: ("view", 8, known_printf)},
     ram=WIN, init=lambda r, a: one_entry(r), dev=lambda r, a: {SCRATCH: 0}, ret_bits=0, noise=False,
     note="the stock run: mode 1 and a table of one entry")
