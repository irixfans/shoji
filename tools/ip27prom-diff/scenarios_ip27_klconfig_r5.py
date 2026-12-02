"""Seeded random scenarios for the KLCONFIG routines 0x42d2c, 0x50a28 and 0x54924. Every callee is a stub. The rebuild keeps the widget
component builder, whose SGI bytes are the cold half of 0x42d2c at 0x43078, in its own function, so no scenario runs 0x43078 alone; the
component callees are declared at the argument counts they read (SGI passes one more register to some)."""
from fuzz import FZ, fuzz
from harness import M64
from scenarios_ip27_klconfig_1 import ENT, const
from scenarios_ip27_klconfig_r4 import MACHINE, page_init
from scenarios_nw06 import PF, pick, run_index, scripted

BOARD = FZ + 0x1000
COMP = FZ + 0x4000
KINDS = (0xC002, 0xD002, 0xD102, 0xC003, 0xC013, 0xC102, 0xC105, 0xC202, 0xC101, 0xC104, 0xC014, 0xC100, 0xC103, 0xC201, 0xD001, 0xD101, 0)
IDS = [(k << 12) | j for k in KINDS for j in (0x123, 0xFFF)] + [(0xC202 << 12) | 0x42, (0xC105 << 12) | 7, M64, M64]


def port_walk(rng):
    """0x437f8: the ports of a crossbow in ascending order, then -1, whatever start it is given."""
    vals, st = sorted(rng.sample(range(8, 16), rng.randrange(0, 7))) + [M64], [None, 0]
    return lambda m, a: vals[min(run_index(m, st), len(vals) - 1)]


def stubs(iface, master, local, peer):
    return {0x44C94: ("callrng", 1, const(iface)), 0x43E00: ("callrng", 1, const(master)), 0x5AC1C: ("callrng", 0, const(local)),
            0x42758: pick(2, peer), 0x50D6C: ("callrng", 2, const(BOARD)), 0x425A0: (1, "z"), 0x437F8: ("callrng", 2, port_walk),
            0x437E0: pick(2, (0, 0, 1)), 0x42588: pick(2, (0, 1)), 0x42744: (2, "z"), 0x45334: scripted(2, lambda r: (r.choice(IDS), [])),
            0x44D38: (2, "z"), 0x42810: (4, "z"), 0x45884: ("callrng", 2, const(0, ENT, ENT)), 0x43274: pick(2, (0, COMP, COMP)),
            0x4291C: pick(2, (0, COMP, COMP)), 0x42B64: pick(2, (0, COMP, COMP)), 0x4211C: pick(3, (0, COMP, COMP)),
            0x423D8: pick(2, (0, COMP, COMP)), 0x57844: PF}


def args(nasid):
    return lambda r: ((nasid << 32) | 0x1000, r.choice((0, 1, 2, 3)), r.randrange(0, 16), r.choice((0, 0, 0xD000, 0xD100)))


OUT = [(BOARD, 192), (COMP, 192)]
INIT = lambda r, a: page_init(r, a) + [(BOARD, bytes(192)), (COMP, bytes(192))]


def run(name, count, nasid, iface, master, local, peer=(0,), part=None, note=""):
    a = args(nasid) if part is None else (lambda r: ((nasid << 32) | 0x1000, r.choice((0, 1, 2, 3)), r.randrange(0, 16), r.choice(part)))
    fuzz("klc_r5.fn_42d2c.build_crossbow_components." + name, 0x42D2C, count, a, stubs(iface, master, local, peer), init=INIT, ret_bits=64, real=(0x43078,),
         out=OUT, noise=False, note=note)


# 0x42d2c: the interface is on the master link, so each port is filed with a component by its widget part, and a link with no NUMAlink skipped.
run("master", 24, 2, 9, 9, 0, note="ports and widget parts of every kind, the flag word each way, the interface port among them")
# The node is the local one and not on the master link: only the peer entry is filed and ports with a 0xc003 widget get their control field.
run("local", 12, 2, 9, 12, 2, note="the local node off the master link walks the ports")
# A remote node: the peer's nasid read by the master link names the node whose board list gets the entry, or none.
run("remote", 16, 2, 9, 12, 0, peer=(0, 2, 0xFFFF, M64, 0x10002), note="a peer with and without a board, and a failed read")
# A part that is neither a Hub's nor a crossbow's prints the line and gives 0.
run("part", 6, 2, 9, 9, 0, part=(0xD001, 1, M64, 0xC101), note="an unexpected part number")


def sub_init(r, a):
    return page_init(r, a) + [(ENT, bytes(192))]


# 0x50a28: bits 13:12 of the node's flash header word pick 0x9b or 0 for a halfword of the type 2 entry.
fuzz("klc_r5.fn_50a28.set_hub_entry_halfword", 0x50A28, 16, lambda r: (r.choice((0, 2)),),
     {0x45884: ("callrng", 2, const(0, ENT)), 0x50320: ("callrng", 2, const(ENT))}, init=sub_init, ret_bits=0, out=[(ENT, 192)], noise=False,
     note="each value of the two-bit field, a node with a board list and without")

LABELS = (0, 1, 1, 2, 2, 3, 0x10, 0x11, 0x12, 0x21, 0x50, 0x52, 0xF1, 0xF2)

# 0x54924: an Origin 200's slot code 1 or 2 is the motherboard; any other code is formatted from its class and low nibble.
fuzz("klc_r5.fn_54924.format_board_label", 0x54924, 24, lambda r: (r.choice(LABELS + (r.getrandbits(64),)), FZ + 0x400),
     {0x4CF50: (2, "z"), 0x6D70: (1, "a"), 0x581B4: (4, "a")}, dev=lambda r, a: {MACHINE: r.choice((0, 1, 1, 0x80))}, ret_bits=0, noise=False,
     note="the machine word each way, slot codes 1 and 2 with and without a class, and other codes")
