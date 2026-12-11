"""Seeded random scenarios for package cpu-new-02: the component walkers, the percent lines and the promlog and slot helpers (0x8868 to 0xc278).

Every callee is stubbed, so a scenario compares the calls, their arguments, the stores and the return value of SGI's bytes with the Rust. Printf-style
callees log their format text and the arguments the format consumes."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import NODE_RAM, in_frame, printf_view
from scenarios_ba import CELL, DATA

BUF = FZ + 0x400
SLOTS = CELL + 0xB3A0
MACHINE = 0x9000000010000090
PRINTF = "printf"
W = lambda v: struct.pack(">I", v & 0xFFFFFFFF)


def node(r, nasid, types):
    """A component table at node memory: `types` gives each entry's type; entries carry sub-records with a word at +32."""
    base = NODE_RAM + (nasid << 32)
    hdr = bytearray(rand_bytes(r, 0x80))
    hdr[23] = len(types)
    for k in range(len(types)):
        hdr[36 + 4 * k:40 + 4 * k] = W(0x2000 + 0x100 * k)
    w = [(base + 0x1000, bytes(hdr))]
    for k, t in enumerate(types):
        ent = bytearray(rand_bytes(r, 0x80))
        ent[0] = t
        ent[48:52] = W(0x3000 + 0x100 * k)
        w.append((base + 0x2000 + 0x100 * k, bytes(ent)))
        w.append((base + 0x3000 + 0x100 * k, rand_bytes(r, 32) + W(r.choice((0, 0, 7))) + rand_bytes(r, 0x60)))
    return base + 0x1000, w


def node_init(r, addr):
    """The component table `addr` names, with entries of random types (1, 2, 4, 5 and others) and none to five of them."""
    return node(r, (addr >> 32) & 0xFF, [r.choice((1, 2, 4, 5, 5, 9, 3)) for _ in range(r.choice((0, 1, 2, 3, 5)))])[1]


def view_log(m, a):
    return in_frame(m, (a[0],) + printf_view(m, a[1:]))


NODEARG = lambda r: NODE_RAM + (r.choice((0, 2)) << 32) + 0x1000

# 0x0a588: promlog header read.
fuzz("nw02.fn_0a588.promlog_read_header", 0x0A588, 10, lambda r: (BUF, r.choice((0, 1, 5, 0x7FFF)), r.getrandbits(32)), {0x1BE24: (4, "g"), 0x1C09C: (1, "a"), 0x57844: PRINTF},
     init=lambda r, a: [(BUF + 104, rand_bytes(r, 4))], note="the read failing and not")

# 0x09310: the four Hub block refreshes.
fuzz("nw02.fn_09310.hub_blocks_refresh", 0x09310, 16, lambda r: (r.choice((M64, 0, 1, 5, 0xFF)), BUF, BUF + 0x2000),
     {0x53D30: (2, "z"), 0x53C2C: (2, "z"), 0x53B14: (2, "z"), 0x53A70: (2, "z"), 0x9124: (2, "g"), 0x5399C: (2, "a")},
     init=lambda r, a: [(BUF + 788, rand_bytes(r, 4)), (BUF + 0x200C, rand_bytes(r, 4))], note="local and remote node, both layouts, 0x9124 below and above 3")
fuzz("nw02.fn_09310.hub_blocks_refresh_high", 0x09310, 8, lambda r: (r.choice((M64, 0, 1, 5, 0xFF)), BUF, BUF + 0x2000),
     {0x53D30: (2, "z"), 0x53C2C: (2, "z"), 0x53B14: (2, "z"), 0x53A70: (2, "z"), 0x9124: (2, "n"), 0x5399C: (2, "a")},
     init=lambda r, a: [(BUF + 788, rand_bytes(r, 4)), (BUF + 0x200C, rand_bytes(r, 4))], note="0x9124 at 3 or more, so the record is written")

# the component walkers.
for nm, fn, callees, kinds in (("walk_type4", 0x0947C, {0x8FF0: (3, "z")}, (4, 4, 5, 9, 1)), ("walk_type5", 0x09578, {0x15BE8: (4, "z")}, (5, 5, 4, 9, 1))):
    fuzz("nw02.fn_%05x.%s" % (fn, nm), fn, 16, lambda r: (r.getrandbits(40), NODEARG(r), r.getrandbits(40)), callees,
         init=lambda r, a, kinds=kinds: node(r, (a[1] >> 32) & 0xFF, [r.choice(kinds) for _ in range(r.choice((0, 1, 2, 3, 5)))])[1], ret_bits=0,
         note="components of each type, none and five of them")

def errbits(r):
    """A doubleword of router error status: zero often, else a few of its fields set."""
    return r.choice((0, 0, 1 << 33, 1 << 32, 0xF0000000, 0x0F000000, 0xFF0000, 0xFF00, 0xFF, r.getrandbits(40)))


def router_init(r, a):
    nasid = (a[0] >> 32) & 0xFF
    w = node(r, nasid, [r.choice((9, 9, 9, 5, 4)) for _ in range(r.choice((0, 1, 2, 3, 5)))])[1]
    base = NODE_RAM + (nasid << 32) + 0x3000
    return w + [(base + 0x100 * k + 16 + 8 * j, errbits(r).to_bytes(8, "big")) for k in range(5) for j in range(6)]


BUFLOG = {0x54924: ("view", 2, lambda m, a: ("frame",) + tuple(a[:1])), 0x8C5C: ("view", 5, view_log)}
fuzz("nw02.fn_08868.print_node_walk5", 0x08868, 16, lambda r: (NODEARG(r), r.getrandbits(40)), {**BUFLOG, 0x158DC: (2, "z")},
     init=lambda r, a: node_init(r, a[0]), ret_bits=0, note="the slot line and each type 5 component")
fuzz("nw02.fn_08998.print_node_walk12", 0x08998, 24, lambda r: (NODEARG(r), r.getrandbits(40)), {**BUFLOG, 0x817C: (3, "z"), 0x80E4: (3, "z")},
     init=lambda r, a: node_init(r, a[0]), ret_bits=0, note="type 1 with and without a nonzero word, type 2")

# 0x09680: the hub-block walk, with bit 2 of the context word clear and set.
fuzz("nw02.fn_09680.walk_hub_blocks", 0x09680, 16, lambda r: (r.getrandbits(8), NODEARG(r), BUF + 0x2000), {0x9418: (1, "z"), 0x91A8: (1, "z"), 0x9310: (3, "z")},
     init=lambda r, a: node(r, (a[1] >> 32) & 0xFF, [r.choice((1, 1, 2, 2, 5, 9)) for _ in range(r.choice((0, 1, 2, 3, 5)))])[1] + [(a[2] + 12, W(r.choice((0, 4, 5, 1, 0xFFFFFFFF))))],
     ret_bits=0, note="type 1 and 2 components with the context bit set and clear")


# 0x0857c: the router error report; SGI prints a register nobody set as its fourth heading value, so a5 starts at 0 for both.
fuzz("nw02.fn_0857c.print_router_errors", 0x0857C, 24, lambda r: (NODEARG(r),), {**BUFLOG, 0x8C5C: ("view", 6, view_log)}, init=router_init, ret_bits=0, regs={"a5": 0},
     note="type 9 components with each error field set and clear")


# the percent lines: one scenario per code.
for fn, nm, codes in ((0x0AE1C, "print_bank_percent", (271, 271, 271, M64 & 0xFFFFFFFF, 5)), (0x0B034, "print_slot_percent", (291, 292, 288, M64 & 0xFFFFFFFF, 5)),
                      (0x0B460, "print_cpu_percent", (1, 0, M64 & 0xFFFFFFFF, 5, 291))):
    def pre(r, a, fn=fn, codes=codes):
        i = a[1]
        c = r.choice(codes)
        w = [(BUF + 8 * i + 4, W(r.choice((0, 1)))), (BUF + 8 * i + 8, W(c)), (BUF + 8 * i, W(r.getrandbits(8))),
             (BUF + 8 * i + 12, W(r.choice((0, 1, 3, 4, 9, 0x7FFFFFFF, 0xFFFFFFFE)))), (BUF + 48, bytes([r.getrandbits(8)])),
             (MACHINE, W(r.choice((0, 1))))]
        return w
    fuzz("nw02.fn_%05x.%s" % (fn, nm), fn, 30, lambda r: (BUF, r.choice((0, 1, 3)), r.getrandbits(40), r.getrandbits(40)),
         {0xB53C: (3, "a"), 0x117E8: PRINTF}, init=pre, ret_bits=0, ram=DATA + [(MACHINE & ~0xFFF, (MACHINE & ~0xFFF) + 0x1000)],
         note="each code the line switches on, the machine mode word set and clear")


def slot_stub(r):
    """0xbf00 reports 2 for the one slot index drawn here; the stub keeps no state, so both runs see the same answers."""
    hit, other = r.randrange(0, 7), r.choice((0, 1, 3))
    return lambda m, a: 2 if (a[0] - SLOTS) // 168 == hit else other


def const_stub(*vals):
    return lambda r: (lambda v: lambda m, a: v)(r.choice(vals))


# 0x0b19c: the hub percent line, including the 267 entry that hands on to 0xae1c.
def hub_pre(r, a):
    i = a[1]
    return [(BUF + 8 * i + 8, W(r.choice((266, 267, 267, 268, 269, 270, 293, 295, 296, 297, M64 & 0xFFFFFFFF, 5)))), (BUF + 8 * i, W(r.getrandbits(8))),
            (BUF + 8 * i + 16, W(r.choice((270, 270, M64 & 0xFFFFFFFF, 4)))), (BUF + 48, bytes([r.getrandbits(8)]))]


fuzz("nw02.fn_0b19c.print_hub_percent", 0x0B19C, 40, lambda r: (BUF, r.choice((0, 1, 3)), r.getrandbits(40), r.getrandbits(40)),
     {0xB53C: (3, "a"), 0x117E8: PRINTF, 0xAE1C: (4, "z")}, init=hub_pre, ret_bits=0, ram=DATA, note="each code the line switches on, the 267 entry before 270, -1 and other")


# 0x0bf60 and 0x0c01c: the slot table.
SLOTINIT = lambda r, a: [(SLOTS, rand_bytes(r, 840)), (BUF, rand_bytes(r, 168))]
fuzz("nw02.fn_0bf60.slot_replace", 0x0BF60, 12, lambda r: (BUF,), {0xBF00: ("callrng", 2, slot_stub)}, init=SLOTINIT, ram=DATA, ret_bits=64, out=[(SLOTS, 840)],
     note="no slot, the first, a later slot")
fuzz("nw02.fn_0c01c.slot_highest", 0x0C01C, 12, lambda r: (BUF,), {0xBF60: ("callrng", 1, const_stub(0, 0, 0, 1))}, init=SLOTINIT, ram=DATA, ret_bits=64,
     note="replaced, and the highest byte at +48 of five")

# 0x0c278: the pair check.
fuzz("nw02.fn_0c278.pair_check", 0x0C278, 12, lambda r: (BUF,), {0xC13C: ("callrng", 1, const_stub(0, 1, 5)), 0xC0AC: ("callrng", 1, const_stub(0, 1, 2))},
     init=lambda r, a: [(BUF, W(r.choice((0, 1, 7, 0xFFFFFFFF)))), (BUF + 4, W(r.choice((0, 2, 5, 0xFFFFFFFE))))], ram=DATA, ret_bits=64, note="0xc13c zero and not; 0xc0ac 1 and not")

# 0x0ab68: the promlog start.
def plog(r, a):
    sh = r.choice((12, 13, 16))
    return [(BUF + 104, W(sh)), (BUF + 116, W(r.getrandbits(32)))]


def hdr_stub(r):
    """0xa630 fills the header at its third argument: a magic, 1 and a sequence number, drawn once per index; it fails for one index at most."""
    heads = [(r.choice((0x504C4F47, 0x504C4F47, 0x1234)), r.choice((0, 5, 9, 0x80000001)), r.choice((0, 0, 0, 0, M64))) for _ in range(2)]

    def run(m, args):
        magic, seq, rc = heads[args[1] & 1]
        m.model.write(args[2] + 16, struct.pack(">III", magic, 1, seq))
        return rc
    return run


fuzz("nw02.fn_0ab68.promlog_start", 0x0AB68, 24, lambda r: (BUF, r.choice((0, 1, 1, 1))),
     {0x12C94: (1, "g"), 0xA630: ("callrng", 3, hdr_stub), 0x47364: (3, "z"), 0x1BE78: (3, "g"), 0x1C09C: (1, "a"), 0x57844: PRINTF, 0xA6A4: (1, "z"), 0xA588: (3, "g")},
     init=plog, ram=DATA, ret_bits=64, out=[(BUF + 112, 24)], note="flag zero, each header valid and not, the sequence taken, each failure")
