"""Seeded random scenarios for the hard leftovers of package ip27-klconfig-h2: the text finder (0x41e5c), the widget link credits
(0x435bc), the port link reset (0x43758), the disable field clear (0x46728), the linked record collector (0x46e08) and the byte
setter that calls it (0x4ecb0). Callees are stubbed at their real argument counts, except the string routines and the field
swap, which run as SGI's code."""
from fuzz import FZ, fuzz
from harness import M64
from scenarios_nw06 import run_index, scripted

HAY = FZ + 0x100
NEEDLE = FZ + 0x200
BLOCK = FZ + 0x400
REC = FZ + 0x300
LIST = FZ + 0x8000
HUB_WORD = 0x9000_0000_1000_0090


# ---- 0x41e5c: the first place `needle` occurs in `hay`, or 0 ----
def text_init(r, a):
    hay = "".join(r.choice("ab") for _ in range(r.choice((0, 1, 3, 6, 10, 12))))
    needle = "".join(r.choice("ab") for _ in range(r.choice((0, 1, 2, 2, 3, 5, 14))))
    return [(HAY, hay.encode() + b"\0" * 4), (NEEDLE, needle.encode() + b"\0" * 4)]


fuzz("ip27_klconfig_h2.fn_41e5c.find_text", 0x41E5C, 24, lambda r: (HAY, NEEDLE), {}, real=(0x54E20, 0x3726C), init=text_init, noise=False,
     note="a needle at the start, in the middle, at the end, absent, empty or longer than the text")


# ---- 0x435bc: the credit field of the widget behind a crossbow port ----
def credit_init(r, a):
    part = r.choice((0, 0xD000, 0xD100, 0xC002, 0xD102, 0x1234))
    word = (r.getrandbits(4) << 28) | (part << 12) | r.getrandbits(12)
    entry = (REC, r.getrandbits(32).to_bytes(4, "big") + b"\0\0\0\2" + r.choice((0xF000, 0x3C0, 0x30, M64 >> 32)).to_bytes(4, "big")
             + r.choice((12, 0, 5, 31, 37)).to_bytes(4, "big"))
    return [(BLOCK + 4, word.to_bytes(4, "big")), entry]


def table_stub(r):
    found = r.choice((0, REC, REC))
    return lambda m, a: found


fuzz("ip27_klconfig_h2.fn_435bc.set_widget_link_credits", 0x435BC, 40,
     lambda r: (BLOCK, r.randrange(8), r.choice((0xC101, 0xD102, 0xD102, 0xC002, 0, 0x1234))),
     {0x43530: (3, "z"), 0x434D8: ("callrng", 1, table_stub), 0x45350: (1, "z"), 0x44D38: (2, "z"), 0x57844: "printf"},
     init=credit_init, ret_bits=0, noise=False,
     note="every revision, both bridge parts and the plain widget, the Hub kind 0xc101, 0xd102's second write, a code table entry or none")


# ---- 0x43758: the port's link reset and the wait for its link bit ----
def link_wait_for(r, word):
    after = r.choice((0, 1, 3, 40, 1000))
    st = [None, 0]

    def f(m, a):
        if run_index(m, st) >= after:
            m.model.write(word, b"\x80\0\0\0")
        return 0
    return f


for port in (0, 3, 7, 9):
    fuzz("ip27_klconfig_h2.fn_43758.reset_port_link.port%d" % port, 0x43758, 6, lambda r, p=port: (BLOCK, p),
         {0x45350: ("callrng", 1, lambda r, w=BLOCK + (port & 7) * 64 + 276: link_wait_for(r, w))}, init=lambda r, a: [(BLOCK + 8 * k, b"\xa5" * 8) for k in range(80)],
         out=[(BLOCK, 640)], ret_bits=0, noise=False,
         note="the link bit already set, set after a few waits, or never within the hundred tries; ports 0 to 7 and a port above 7")


# ---- 0x46728: one 3-bit field of the node's memory register, cleared through the size field swap ----
fuzz("ip27_klconfig_h2.fn_46728.clear_disable_field", 0x46728, 16, lambda r: (r.randrange(4), r.choice((0, 1, 3, 7, 7, r.randrange(24)))),
     {}, real=(0x46A90,), dev=lambda r, a: {0x9200_0000_01A0_0018 + (a[0] << 32): r.choice((r.getrandbits(64), r.getrandbits(32), M64))},
     ret_bits=0, noise=False, note="the register with bits 33:32 clear (no swap) and set, every field, a field index past 7")


# ---- 0x46e08: record `i` and the records its link leads to ----
def record_init(r, a):
    w = []
    for k in range(6):
        link = r.choice((-1, 1, 2, 3, 4, 5))
        w += [(FZ + k * 0x200 + 0x30, (link & 0xFFFF).to_bytes(2, "big")), (FZ + k * 0x200 + 0x20, bytes([r.choice((1, 1, 2, 0))])),
              (FZ + k * 0x200 + 0x90, (r.choice((-1, 2, 4, 0)) & 0xFFFF).to_bytes(2, "big"))]
    return w + [(LIST + 4 * k, b"\xee" * 4) for k in range(14)]


fuzz("ip27_klconfig_h2.fn_46e08.collect_linked_records", 0x46E08, 40, lambda r: (FZ, r.randrange(6), LIST),
     {0x3D434: scripted(4, lambda r: (r.choice((-1, 0, 1, 2, 3)), []), lambda m, a: (a[1], a[2], a[3] - LIST)),
      0x3D3C4: scripted(2, lambda r: (r.choice((0, 1)), []), lambda m, a: (a[1] - FZ,))},
     init=record_init, out=[(LIST, 56)], ret_bits=0, noise=False, dev=lambda r, a: {HUB_WORD: r.choice((0, 0, 0, 1, 0x5000))},
     note="a machine flag that skips the walk, no link, a link to a type 1 record, a failed list, a marked port, a second link or none")


# ---- 0x4ecb0: the byte at +0x2c of every record the collector lists ----
def lister(r):
    k = r.choice((0, 1, 2, 4, 6))
    return (0, [(2, b"".join((r.randrange(6)).to_bytes(4, "big") for _ in range(k)))])


fuzz("ip27_klconfig_h2.fn_4ecb0.set_linked_records_byte", 0x4ECB0, 12, lambda r: (FZ, r.randrange(6), r.getrandbits(8)),
     {0x46E08: scripted(3, lister)}, init=lambda r, a: [(FZ + k * 0x200 + 0x2C, b"\x11") for k in range(6)], out=[(FZ, 0xC00)], ret_bits=0,
     noise=False, note="none to six records listed, the rest of the list still -1")
