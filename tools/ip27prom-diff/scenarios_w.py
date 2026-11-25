"""Seeded random scenarios for package w: the KLCONFIG component builders and the IOC3 serial DMA diagnostic.

Records and nodes sit in FZ (fuzz.py); the stock boot builds one node's records and takes the main path of each routine,
and these drive the failing allocations, the absent processors, the odd board kinds and the timeouts.
"""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import Stub
from scenarios import NODE_RAM

REC = FZ + 0x1000
NODE = FZ + 0x2000
BUF = FZ + 0x3000
OUT = FZ + 0x4000
NAME = FZ + 0x5000
BRIDGE0 = 0x9200000008000000


def node_init(rng, nasid, extra=()):
    """A node record: the halfword at +32 is the node number, the doubleword at +24 a random value."""
    return [(NODE, rand_bytes(rng, 256)), (NODE + 32, nasid.to_bytes(2, "big")), (REC, bytes(256))] + list(extra)


NODES = (0, 1, 2)

# 0x456c4: the CPU fields from the mode word. The stack words around the frame are random, so the stale bit shows.
fuzz("w.fn_456c4.cpu_clock_fields", 0x456C4, 40, lambda r: (r.choice(NODES), REC),
     {0x5AC1C: (0, "p"), 0x03F58: (0, "w")}, ret_bits=0, out=[(REC, 128)], ptrs=(0, 1, 2),
     note="the word at +100 of the boot-flash header decoded into the record; the mhz and cache fields")

# 0x459ec: whether the board is an IP31, from its identity text.
fuzz("w.fn_459ec.board_is_ip31", 0x459EC, 24, lambda r: (r.choice(NODES), r.choice((0, OUT)), r.choice((0, NAME))),
     {0x4CF50: (2, "z"), 0x39F6C: (2, "z"), 0x41E5C: (2, "b")},
     init=lambda r, a: [(OUT, bytes(8)), (NAME, b"IP31\0")],
     dev=lambda r, a: {0x9200000001A20048 + (a[0] << 32): r.choice((0xF0, 0x30, 0x00, 0x50, 0xFF))},
     out=[(OUT, 8)], note="the Hub register's nibble 15 and the missing text each give -1; the nibble is stored when out is set")

# 0x45ad8: the memory-bank component.
fuzz("w.fn_45ad8.memory_component", 0x45AD8, 40, lambda r: (BRIDGE0 + (r.choice(NODES) << 32), NODE, r.randrange(4)),
     {0x41D20: (1, "q"), 0x58B60: (5, "g"), 0x46A90: (1, "a"), 0x57AFC: (3, "a"), 0x41B8C: (3, "o"), 0x57844: "printf"},
     init=lambda r, a: node_init(r, (a[0] >> 32) & 0xFF), ret_bits=0, ptrs=(REC,), out=[(REC, 128)],
     note="eight bank sizes from the configuration register, the Premium and DisableMemMask variables, and each failing allocation")

# 0x45d04: the hub component.
fuzz("w.fn_45d04.hub_component", 0x45D04, 40, lambda r: (BRIDGE0 + (r.choice(NODES) << 32), NODE),
     {0x41D20: (1, "q", (REC,)), 0x39F6C: (2, "z"), 0x54E20: (1, "s"), 0x40510: (2, "q", (0x1000, 0x2000)), 0x4CF50: (2, "z"),
      0x41B8C: (3, "o"), 0x57844: "printf"},
     init=lambda r, a: node_init(r, r.choice(NODES)), ret_bits=0, out=[(REC, 128)],
     note="the hub record, its board text copy, and both block allocations")

# 0x45f18: the CPU component of either processor of a node.
def cpu_dev(r, a):
    nid = (a[0] >> 32) & 0xFF
    sel = 0x50 if a[2] == 0 else 0x58
    ident = 0x108 if a[2] == 0 else 0x110
    return {0x9200000001800000 + (nid << 32) + sel: r.choice((0, 1)),
            0x9200000001800000 + (nid << 32) + ident: r.choice((180, 3, 0x1B4, 0))}


fuzz("w.fn_45f18.cpu_component", 0x45F18, 80, lambda r: (BRIDGE0 + (r.choice(NODES) << 32), NODE, r.choice((0, 1)), r.choice((0, 1))),
     {0x41D20: (1, "q"), 0x58B60: (5, "g"), 0x5566C: (2, "q"), 0x55590: (1, "w"), 0x39F9C: (1, "a"), 0x58AC4: (1, "s"),
      0x581B4: (5, "z"), 0x39F94: (1, "b"), 0x55220: (6, "z"), 0x456C4: (2, "z"), 0x41B8C: (3, "o"), 0x57844: "printf"},
     init=lambda r, a: node_init(r, (a[0] >> 32) & 0xFF), dev=cpu_dev, ret_bits=0, ptrs=(REC, BUF), out=[(REC, 128), (BUF, 64)],
     note="a processor present or absent, named by a Disable variable or by its revision, with and without the clock fields")

# 0x40594: the Bridge component.
fuzz("w.fn_40594.bridge_component", 0x40594, 24, lambda r: (BRIDGE0 + (r.choice(NODES) << 32) + (r.choice((0, 8, 12)) << 24), NODE, r.randrange(16)),
     {0x41D20: (1, "q"), 0x41B8C: (3, "o"), 0x57844: "printf"},
     init=lambda r, a: node_init(r, r.choice(NODES)), ptrs=(REC,), out=[(REC, 128)],
     note="the widget's part and revision from its ID word, and the failing allocations")

# 0x40e84: describing a widget and its board text.
def widget_dev(r, a):
    idw = r.choice(((0xD112 << 12) | (36 << 1) | 1, (0xD102 << 12) | (36 << 1) | 1, (0xC002 << 12) | (54 << 1) | 1, (0xD112 << 12) | (54 << 1)))
    return {a[1] + 4: idw, a[1] + 12: r.choice((0, 0x20, 0x21))}


fuzz("w.fn_40e84.describe_widget", 0x40E84, 60,
     lambda r: (r.choice((NODE, 0)), r.choice((BRIDGE0 + (1 << 32), BRIDGE0, 0)), r.randrange(4), r.choice((NAME, 0)), NAME + 0x100, OUT),
     {0x41E5C: (2, "q", (NAME + 3,)), 0x4CF50: (2, "z"), 0x57AFC: (3, "a"), 0x40594: (3, "q", (REC,)), 0x54E20: (1, "s"),
      0x40510: (2, "q", (0x1000, 0x2000)), 0x57844: "printf"},
     init=lambda r, a: node_init(r, r.choice(NODES), [(NAME, b"Laser:0x1234 IP31\0"), (OUT, bytes(8))]),
     dev=widget_dev, out=[(NODE, 256), (OUT, 8)],
     note="the Laser number parsed into the node, the allocation, the status bit, and a missing bridge or node")

def fills_out(rec):
    """A stand-in for 0x40e84: stores `rec` at the out pointer (its sixth argument) and says it worked or not at random."""
    def stub(m, args):
        m.model.write(args[5], rec.to_bytes(8, "big"))
        return m.state.setdefault("n", [1, 0, 1])[0] if False else (args[2] & 1)
    return stub


# 0x43274: the Bridge-family widget.
def bridge_dev(r, a):
    idw = r.choice(((0xD112 << 12) | (36 << 1) | 1, (0xD102 << 12) | (36 << 1) | 1, (0xC002 << 12) | (54 << 1) | 1, (0xD102 << 12) | (54 << 1)))
    return {a[0] + 4: idw}


fuzz("w.fn_43274.bridge_widget", 0x43274, 80, lambda r: (BRIDGE0 + (r.choice(NODES) << 32), r.randrange(2)),
     {0x41990: (2, "z"), 0x41538: (3, "p", (0x21, 0x22, 0x23, 0x74, 5)), 0x41410: (1, "q", (REC,)), 0x412E8: (1, "q", (REC,)),
      0x411C0: (1, "q", (REC,)), 0x41094: (2, "q", (REC,)), 0x40E84: ("call", 6, fills_out(REC)), 0x406BC: (4, "z"), 0x57844: "printf"},
     dev=bridge_dev, ret_bits=64, out=[(REC, 64)],
     note="each board kind, the wide Bridge halves, and the failing describing steps")

# 0x3f900: the IOC3 serial DMA diagnostic. The DMA buffer is in the PROM's RAM copy, which the harness serves from flash:
# the 0xff fill reads as "done", and a patch of zeros makes either channel time out (50,000 polls each).
IOC3 = 0x9200000008600000


def dma_patch(r, a):
    return [(0xE5000 + 2024, bytes(8))] * r.choice((0, 1)) + [(0xE5000 + 4072, bytes(8))] * r.choice((0, 0, 1))


def catcher(rng):
    """A stand-in for the fault catcher 0x5aee4: stores the previous catcher through its second argument and returns 0
    (armed) or, for a few scenarios, non-zero as the second return after a fault."""
    ret = rng.choice((0, 0, 0, 1))
    saved = rng.getrandbits(64)

    def stub(m, args):
        m.model.write(args[1], saved.to_bytes(8, "big"))
        return ret
    return stub


fuzz("w.fn_3f900.serial_dma_diag", 0x3F900, 60,
     lambda r: (r.choice((0, 1, 0x10, 0x20, 0x40, 0x30, 3, 4, 2, 0x13, 0x14, 0x41, 0x11)), BRIDGE0 + (r.choice(NODES) << 32), r.randrange(4)),
     {0x5AEE4: ("callrng", 2, catcher), 0x3E9AC: (5, "p", (0, 0, 0, 5)), 0x3E918: (2, "p", (IOC3, IOC3, 0)), 0x5AD88: (1, "z"),
      0x3E8F4: (2, "z"), 0x3E87C: (2, "z"), 0x3E824: (1, "z"), 0x3E7CC: (1, "z"), 0x3E78C: (1, "z"), 0x3E758: (1, "z"),
      0x3E6C8: (2, "z"), 0x3E4D8: (5, "p", (0, 0, 3)), 0x5AF4C: (1, "z"), 0x58A40: (3, "z"), 0x548B0: (2, "z"),
      0x3EC74: (2, "z"), 0x3ECB8: (0, "z"), 0x3ECFC: (0, "z"), 0x57844: "printf"},
     patch=dma_patch, budget=3000000,
     note="each mode, a missing IOC3 base, the exception path, a timeout on either channel and the pattern-check codes")


# 0x406bc: the PCI device probe under a Bridge. A stand-in for 0x40368 finds a device of a random known kind in most
# slots, so every ID branch, the two-function devices and the IOC3 path run; the table and the record halfword are compared.
TBL = FZ + 0x6000
REC2 = FZ + 0x7000
IDS = (0x510A9, 0x210A9, 0x310A9, 0x10E3, 0x10201077, 0x93D3D, 0x11609004, 0x12345678, 0xFFFFFFFF, 0x310A9, 0x310A9)


def device_scan(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["n"] = m.state.get("n", 0) + 1
        h = mix(seed, k, 8)
        if h % 8 == 0:
            return 0
        m.model.write(args[4], IDS[(h >> 8) % len(IDS)].to_bytes(4, "big"))
        return 1
    return stub


def widget_init(rng, a):
    kind = rng.choice((0x21, 0x70, 0x75, 0x10, 0x73))
    return [(REC, rand_bytes(rng, 256)), (REC + 5, bytes([kind])), (REC + 9, bytes([rng.choice((0, 0x80, 0xFF))])), (REC2, bytes(64)),
            (TBL, bytes(64))]


def scan_patch(r, a):
    return [(0xD4CC8 + 19096, (1).to_bytes(4, "big"))] * r.choice((0, 1))


fuzz("w.fn_406bc.probe_bridge_devices", 0x406BC, 100,
     lambda r: (BRIDGE0 + (r.choice(NODES) << 32), REC, r.choice((0, 1, 4)), TBL),
     {0x40368: ("callrng", 6, device_scan), 0x402E8: (4, "a"), 0x40264: (3, "p", (0, 1, 2, 3)), 0x41EFC: (5, "q", (REC2,)),
      0x3EEBC: (6, "z"), 0x3ED94: (5, "q", (REC2,)), 0x3F410: (1, "b"), 0x3F6B8: (4, "z"), 0x3F4E4: (2, "z"),
      0x3F1A8: (3, "q", (REC2,)), 0x3FF10: (5, "b"), 0x3F900: (3, "p", (0, 0, 75)), 0x3F7CC: (1, "z"),
      0x443D0: ("call", 3, lambda m, args: (m.model.write(args[1], b"\x00\x07") or m.model.write(args[2], b"\x00\x00\x01\x00")) or 0),
      0x57844: "printf"},
     init=widget_init, ret_bits=0, out=[(TBL, 64), (REC2, 64)], patch=scan_patch, budget=600000,
     note="every device ID the probe knows, a slot with nothing in it, two-function devices and the IOC3 resource checks")


# 0x50ad4: the local widget discovery step.
PARTS = (0xC002, 0xD002, 0xC003, 0xC013, 0xC102, 0, 0xD000, 0xD100, 0xC101, 0x1234, 0xC001, 0xD001)


def local_dev(r, a):
    nasid = r.choice(NODES)
    return {0x9200000000000004 + (nasid << 32): (r.choice(PARTS) << 12) | (36 << 1) | 1, 0x9200000008000004 + (nasid << 32): r.getrandbits(32)}


def local_args(r):
    return (NODE, r.choice((0, 1, 0x100, 0x101)))


def local_init(r, a):
    return [(NODE, rand_bytes(r, 64)), (NODE + 32, (0).to_bytes(2, "big")), (REC, bytes(256)), (REC2, bytes(64))]


fuzz("w.fn_50ad4.discover_local_widget", 0x50AD4, 80, local_args,
     {0x5AEE4: ("callrng", 2, catcher), 0x549B8: (0, "a"), 0x54924: (2, "z"), 0x5AF4C: (1, "z"), 0x43274: (2, "q", (REC,)),
      0x4291C: (3, "q", (REC,)), 0x42B64: (3, "q", (REC,)), 0x42D2C: (4, "q", (REC,)), 0x57844: "printf"},
     init=local_init, dev=local_dev, ret_bits=64, out=[(REC, 160), (NODE, 64)],
     note="each part number the discovery step builds a component for, an unknown part, the heading, and a fault reading the ID")


def strstr_stub(m, args):
    """A stand-in for 0x41e5c: the first place `needle` occurs in `hay`, or 0."""
    def cstr(a):
        out = b""
        while len(out) < 512:
            c = m.model.read(a + len(out), 1)
            if c == b"\0":
                break
            out += c
        return out
    hay, needle = cstr(args[0]), cstr(args[1])
    i = hay.find(needle)
    return args[0] + i if i >= 0 else 0


def text_view(m, args):
    """The string at the first argument, in place of its address (the buffer is in the caller's frame)."""
    out = b""
    while len(out) < 32:
        c = m.model.read(args[0] + len(out), 1)
        if c == b"\0":
            break
        out += c
    return (out.decode("latin-1"),) + tuple(args[1:])


TREC = FZ + 0x8000
BOARD_TEXTS = (b"MODULEID=1 Serial:ABC1234;MPLN:x Laser:0x1f", b"MODULEID Serial:012345678;MPLN", b"MODULEID Serial:;Laser:3",
               b"MODULEID Serial:XYZ;MPLN Laser:0x20", b"nothing here", b"MODULEID only")


def midplane_init(rng, a):
    nasid = (a[0] >> 32) & 0xFF
    off = rng.choice((0, 0x1000))
    window = NODE_RAM + (nasid << 32)
    return [(NODE, rand_bytes(rng, 64)), (NODE + 32, nasid.to_bytes(2, "big")), (REC, bytes(256)), (REC2, bytes(128)),
            (TREC, bytes(80) + struct.pack(">I", off) + bytes(16)), (window + 0x1000, rng.choice(BOARD_TEXTS) + b"\0")]


def midplane_dev(r, a):
    return {0x9000000010000090: r.choice((0, 1)), 0x90000000100000A8: r.choice((0, 1))}


fuzz("w.fn_50d6c.midplane_board", 0x50D6C, 80, lambda r: (0x9200000000000000 + (r.choice((0, 2)) << 32), NODE),
     {0x4629C: (1, "q", (REC,)), 0x50FC0: (1, "b"), 0x42024: (2, "z"), 0x41EFC: (5, "q", (REC2,)), 0x474A8: (3, "q", (TREC, 0)),
      0x41E5C: ("call", 2, strstr_stub), 0x41DF4: ("callview", 2), 0x57AFC: (3, "a"), 0x458EC: (2, "q", (REC,)), 0x57844: "printf"},
     init=midplane_init, dev=midplane_dev, ret_bits=64, out=[(REC, 160), (REC2, 128)],
     note="the module and serial text of the board, the missing text, and the node with its own board identity register")

# 0x50ff8: the node board record.


def board_dev(r, a):
    base = a[0]
    return {base + 32: r.choice((0, 1, 2)), base + 64: r.choice((0, 5)), base + 72: r.choice((0, 7)),
            0x90000000100000A8: r.choice((0, 1)), base + 0x600000: r.getrandbits(8) << 4, base + 0x220048: r.getrandbits(8)}


def board_init(rng, a):
    return [(REC, bytes([rng.randrange(256) for _ in range(16)]) + bytes(240)), (TREC, bytes(80) + struct.pack(">I", rng.choice((0, 0x1000))) + bytes(16))]


def board_patch(r, a):
    return [(0xD1CF8, (r.choice((0, 1))).to_bytes(4, "big"))]


fuzz("w.fn_50ff8.node_board", 0x50FF8, 60, lambda r: (0x9200000000000000 + (r.choice((0, 2)) << 32),),
     {0x4629C: (1, "q", (REC,)), 0x461FC: (1, "w"), 0x45F18: (4, "z"), 0x45D04: (2, "z"), 0x45AD8: (3, "z"),
      0x474A8: (3, "q", (TREC, 0)), 0x459EC: (3, "g"), 0x4CF50: (2, "z"), 0x458EC: (2, "q", (REC,)), 0x57844: "printf"},
     init=board_init, dev=board_dev, patch=board_patch, ret_bits=64, out=[(REC, 160)],
     note="the node's two processors present or not, a board text from the node or the default, and the failing allocation")
