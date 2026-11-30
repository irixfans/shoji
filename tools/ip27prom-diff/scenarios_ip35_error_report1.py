"""Package error_report-1 of the IP35 PROM rebuild: the error register reports in ip35/prom/src/error_report.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Every callee is a stub. The printer's argument registers past a text's conversions hold stale values in SGI's code, so
the views log only the arguments a text takes, and a buffer the code builds on its stack is logged as its text.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word

TEXTS = 0xC000_0000_1FC7_EFA8
PRINT = 0xAC34
# How many arguments of the printer each text takes, counting the level and the text (offsets from TEXTS).
TAKES = {11856: 2, 11976: 5, 11808: 3, 19640: 2, 19680: 3, 19720: 3, 19744: 4, 19784: 2, 19824: 3, 19872: 3,
         15256: 3, 15416: 3, 15440: 3, 15464: 3, 15488: 4, 15520: 2, 15544: 3, 15584: 3, 15616: 2}
# The arguments that point at the routine's own stack buffer, logged as the text in it.
BUFFERS = {11976: (4,), 11872: (6,)}


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def text_at(m, p):
    raw = m.model.read(p, 16)
    return raw.split(b"\0")[0]


def print_view(m, a):
    off = a[1] - TEXTS
    if off == 11872:
        sp = m.r(29)
        a = a + struct.unpack(">QQ", m.model.read(sp, 16))
    else:
        a = a[:TAKES[off]]
    return tuple(text_at(m, x) if i in BUFFERS.get(off, ()) else x for i, x in enumerate(a))


def print_stub(args=8):
    return Stub(ret=0, args=args, view=print_view)


def u32be(v):
    return struct.pack(">I", v & 0xFFFFFFFF)


# ---- 0x10268
add(Scenario(name="error_report.print_fixed_text", function=0x10268, ret_bits=0, stubs={0x680CC: Stub(ret=0, args=1)},
             note="the one text of the pool handed to the formatted printer"))

# ---- 0x7754: one CRB entry word
CRB_WORDS = [0, M64, 1 << 30, 1 << 22, (1 << 22) | 3 << 13, 1 << 12, (1 << 12) | (1 << 30), 0x7FFFFFFF, 0x80000000, 1 << 31,
             0x1_0000_0000 | (1 << 22), (0x3FF << 13) | (0xFF << 23) | 0x1FF, (1 << 22) | (0x1B << 13) | (1 << 35),
             (1 << 22) | (3 << 13) | (3 << 27) | (5 << 9) | (6 << 6) | (7 << 3), 0x5A5A5A5A5A5A5A5A, 0xA5A5A5A5A5A5A5A5]


def text_writer(prefix):
    def f(m, a):
        m.model.write(a[0], (prefix + b"%d" % (a[1] & 0xFF)) + b"\0")
        return 0
    return f


for i, w in enumerate(CRB_WORDS):
    add(Scenario(name="error_report.report_crb_entry.%d" % i, function=0x7754, args=(w, 0x1234 + i), ram=RAM, ret_bits=0,
                 stubs={PRINT: print_stub(), 0x1BA24: Stub(ret=text_writer(b"F"), args=2, view=lambda m, a: (a[1],)),
                        0x675F4: Stub(ret=text_writer(b"S"), args=3, view=lambda m, a: (a[1], a[2])),
                        0x1B9DC: Stub(ret=0x7000 + i, args=1)},
                 note="the flag letters, the command name and fields, a two-bit field text when bit 22 is set, then the closing line"))

# ---- 0x71d8: the hub II error register pair
REC = BUF + 0x1000
HUB_PAIRS = [(0, 0), (1 << 44, 0), (1 << 44, 1 << 40), (1 << 44 | 1 << 40, 1 << 40), (1 << 44 | 2 << 32, 0x3FFFFFFFFFF),
             (1 << 44 | 3 << 32 | 0x7F | 0x7FF << 8 | 0x7FF << 20, M64), (1 << 44 | 4 << 32, 1 << 40 | 0x1234),
             (1 << 44 | 5 << 32 | 1 << 40, 1 << 39), (1 << 44 | 6 << 32, 1 << 40), (1 << 44 | 15 << 32, 0), (1 << 44 | 1 << 32, 0),
             (1 << 44 | 0 << 32 | 0xFF, 1 << 26), (M64 & ~(1 << 44), M64), (M64, M64), (1 << 43, 1 << 40)]
for i, (a, b) in enumerate(HUB_PAIRS):
    add(Scenario(name="error_report.report_hub_ii_error.%d" % i, function=0x71D8, args=(REC,), ram=RAM, ret_bits=0,
                 init=[(REC + 184, dword(a)), (REC + 192, dword(b))], stubs={PRINT: print_stub()},
                 note="nothing unless bit 44 is set; the type name by the field at bit 32 and a text for bit 40 of each register"))

# ---- 0x6ee0: the crossbar port error causes, printed through the callback
SAY = 0xC000_0000_1FC0_0000 + 0xAC34
SAY_TAKES = {19920: 3, 19968: 3, 20008: 3, 20048: 3, 20088: 3, 20152: 3, 20192: 3, 20240: 4, 20288: 4, 20336: 4, 20368: 4, 20408: 4}


def say_view(m, a):
    return a[:SAY_TAKES[a[1] - TEXTS]]


ERRS = [0, M64, 1 << 38, 1 << 37, 1 << 36, 1 << 35, 1 << 34, 1 << 33, 1 << 32, 0x7F_0000_0000, 0xF000_0000, 0x0F00_0000, 0xFF_0000,
        0xFF00, 0xFF, 0x1_2345_6789, 0x80_0000_0000, 0xFFFF_FFFF, 0x7F_FFFF_FFFF, 0xA0A0_A0A0, 0x5050_5050, 0x1_0000_0001]
for i, e in enumerate(ERRS):
    add(Scenario(name="error_report.report_xbow_port_errors.%d" % i, function=0x6EE0, args=(e, 0x40 + i, 0x80 + i, SAY), ret_bits=0,
                 stubs={PRINT: Stub(ret=0, args=4, view=say_view)},
                 note="a text for each of bits 38 to 32, then the fields at 28, 24, 16 and 8 and the low byte, each when not zero"))

# ---- 0x6a04: the crossbar register block
XBOW = BUF + 0x1000
CFG = BUF + 0x3000
# (status, link words +4 and +8, flags +12, error words +16, link status words +48)
rnd = random.Random(0x6A04)
BLOCKS = [
    (0, 0, 0, 0, [0] * 8, [0] * 8),
    (0x3F, 5, 6, 0, [0] * 8, [0] * 8),
    (0x40, 5, 6, 0x200, [0] * 8, [0] * 8),
    (0x7FFFC0, 5, 6, 0, [0] * 8, [0x20] * 8),
    (0x7FFFC0, 5, 6, 0x200, [1 << 17] * 8, [0x20] * 8),
    (0x1, 7, 8, 0, [0x20000, 0xF8, 0x8, 0x1, 0, 0x40000, 0x20, M64 & 0xFFFFFFFF], [0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20]),
    (0x80000000, 9, 10, 0, [0xF0, 0x100, 0x7FFFF, 0x80000, 0xF8 | 0x20000, 0, 0xFFFFFFFF, 0x7], [0x20, 0, 0x20, 0x21, 0x1F, 0x20, 0x20, 0x20]),
    (0x7F800000, 1, 2, 0x201, [0x20000] * 8, [0x20] * 8),
    (0x3C0, 3, 4, 0x1, [0xF8, 0x8, 0x10, 0x20, 0x40, 0x80, 0xF0, 0], [0x20] * 8),
    (0x2, 3, 4, 0x0, [0xF8, 0x8, 0x10, 0x20, 0x40, 0x80, 0xF0, 0x20000], [0x20, 0, 0, 0x20, 0x20, 0x20, 0x20, 0x20]),
]
for k in range(8):
    BLOCKS.append((rnd.getrandbits(32), rnd.getrandbits(32), rnd.getrandbits(32), rnd.getrandbits(32) & (0x201 if k % 2 else 0x1),
                   [rnd.getrandbits(32) & rnd.choice((0xFFFFFFFF, 0x2F8, 0xF8, 0x7FFFF, 0)) for _ in range(8)],
                   [rnd.choice((0x20, 0x20, 0, rnd.getrandbits(32))) for _ in range(8)]))
for i, (status, l4, l8, flags, errs, stats) in enumerate(BLOCKS):
    for second in (0, 1):
        base = XBOW + (88 if second else 8)
        block = u32be(status) + u32be(l4) + u32be(l8) + u32be(flags) + b"".join(u32be(e) for e in errs)
        init = [(base, block), (base + 48, b"".join(u32be(s) for s in stats)), (CFG + 12, u32be(second | (i << 8)))]
        add(Scenario(name="error_report.report_xbow_registers.%d.%d" % (i, second), function=0x6A04, args=(XBOW, CFG), ram=RAM,
                     ret_bits=0, init=init, stubs={PRINT: print_stub()},
                     note="the block at +8 or, with bit 0 of the config word, at +88: status bits, the ports with an error word and the closing lines"))
