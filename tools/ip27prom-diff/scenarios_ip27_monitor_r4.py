"""Seeded scenarios for ten monitor routines of the CPU PROM: the sized store (0x3025c), the examine and deposit command (0x302b0), the low-address and I/O-address
descriptions (0x306e0, 0x30bf0, 0x30c10), the widget slot label (0x30a88), the widget address and delay commands (0x323c4, 0x32668, 0x326ac) and the widget
diagnostic command (0x6884). Every callee is a stub."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios_nw05 import seq
from scenarios_nw06 import scripted

P = "printf"

# 0x3025c: each size, a size that stores nothing, and a wide value for the narrow ones
for size in (1, 2, 4, 8, 0, 3, 16):
    fuzz("ip27_monitor_r4.fn_3025c.store_sized.size%d" % size, 0x3025C, 2, lambda r, n=size: (FZ + 0x100 + 16 * r.randrange(0, 4), n, r.getrandbits(64)), {},
         ret_bits=0, init=lambda r, a: [(FZ + 0x100, bytes(r.getrandbits(8) for _ in range(80)))], out=[(FZ + 0x100, 80)],
         note="one store of the unit's width at the address, none for any other size")


def lines(vals):
    """A stub for the line reader at 0x37f90: the k-th call writes the k-th line to the buffer it is given and answers the k-th result, the last one for later calls."""
    key = object()

    def run(m, a):
        k = m.state[key] = m.state.get(key, 0) + 1
        res, line = vals[min(k, len(vals)) - 1]
        m.model.write(a[0], line)
        return res
    return run


LINES = (b"\0", b"1a\0", b"F\0", b"g\0", b"/\0", b":\0", b"@\0", b"A\0", b"a\0", b"f\0", b"G\0", b"`\0", b"9\0", b"0\0", b"x1\0", b"1\0")
CHARS = {c: [b for b in LINES if b[:1] == c] for c in set(l[:1] for l in LINES)}


def reader(r):
    n = r.randrange(2, 8)
    return lines([(1, r.choice(LINES)) for _ in range(n)] + [(r.choice((0, 0, 1)), r.choice(LINES))] + [(0, b"\0")])


for form in (0, 1):
    for size in (1, 2, 4, 8):
        fuzz("ip27_monitor_r4.fn_302b0.examine_deposit_command.form%d_size%d" % (form, size), 0x302B0, 1, lambda r, f=form, n=size: (FZ, f | (n << 8) | (r.getrandbits(8) << 16)),
             {0x32CBC: ("callrng", 1, lambda r: seq([FZ + 0x200 + r.randrange(0, 8) * 8])), 0x30498: (2, "a"), 0x3043C: (2, "a"), 0x57844: P,
              0x37F90: ("callrng", 2, reader), 0x57AFC: (3, "a"), 0x3025C: (3, "z")}, ret_bits=0,
             note="the value at the address is shown, then lines are read: a hex line stores and moves on, an empty one only moves on, any other ends it")
for form, count in ((2, 1), (3, 0), (3, 1), (3, 5), (4, 2)):
    fuzz("ip27_monitor_r4.fn_302b0.examine_deposit_command.fill_form%d_count%d" % (form, count), 0x302B0, 2, lambda r, f=form: (FZ, f | (r.choice((1, 2, 4, 8)) << 8)),
         {0x32CBC: ("callrng", 1, lambda r, f=form, c=count: seq(([c] if f >= 3 else []) + [r.getrandbits(64), FZ + 0x200 + r.randrange(0, 8) * 8])),
          0x30498: (2, "a"), 0x3043C: (2, "a"), 0x57844: P, 0x37F90: (2, "z"), 0x57AFC: (3, "a"), 0x3025C: (3, "z")}, ret_bits=0,
         note="the popped value is stored once for form 2 and the popped count of times for 3 and up, the address moving on by the unit size")

# 0x306e0: both sides of every range boundary
LOW = (0, 0xFFFF, 0x10000, 0x1FFFF, 0x20000, 0x20FFF, 0x21000, 0x22000, 0x23000, 0x24000, 0x25000, 0x26000, 0x27000, 0x27FFF, 0x28000, 0x28FFF, 0x29000,
       0x2FFFF, 0x30000, 0x30007, 0x30008, 0x7FFFF, 0x80000, 0xFFFFF, 0x100000, 0x1FFFFF, 0x200000, 0x3FFFFF, 0x400000, 0x5FFFFF, 0x600000, 0x6FFFFF,
       0x700000, 0x7FFFFF, 0x800000, 0x8FFFFF, 0x900000, 0x9FFFFF, 0xA00000, 0xAFFFFF, 0xB00000, 0xBFFFFF, 0xC00000, 0xFFFFFF, 0x1000000, 1 << 40, M64)
for a in LOW:
    fuzz("ip27_monitor_r4.fn_306e0.describe_low_address.%x" % a, 0x306E0, 1, lambda r, a=a: (a,), {0x57844: P}, ret_bits=64,
         note="the one text for the range the address is in")

fuzz("ip27_monitor_r4.fn_30a88.format_widget_slot_label", 0x30A88, 3, lambda r: (r.getrandbits(64), r.getrandbits(64), FZ + 0x100),
     {0x306C4: (2, "a"), 0x54924: (2, "a")}, ret_bits=64, note="the lookup's result and the buffer go to the label formatter, whose result comes back")
fuzz("ip27_monitor_r4.fn_30bf0.describe_mspec_address", 0x30BF0, 1, lambda r: (), {0x57844: P}, ret_bits=0, note="one line")

# 0x30c10: the node and widget bits, a failed board lookup, each flag combination and each identity byte
WIN = 0x9600_0000_0000_0000
LIST = FZ + 0x400


def io_case(name, bits, flags, ident, lookup=0, hi=0, lo=0x1000):
    widget = bits & 0xFF
    entry = LIST + widget * 8
    window = ((((hi if hi < 0x8000 else hi - 0x10000) << 32) + (lo if lo < 0x80000000 else lo - (1 << 32))) & 0xFF_FFFF_FFFF) | WIN
    fuzz("ip27_monitor_r4.fn_30c10.describe_io_address." + name, 0x30C10, 1, lambda r: (0x9200_0000_0000_0000 | (r.randrange(0, 256) << 32) | (bits << 24) | r.getrandbits(24),),
         {0x41B68: (1, "a"), 0x30A88: (3, "a"), 0x3A2D0: scripted(3, lambda r: (lookup, [(1, struct.pack(">Q", FZ + 0x800)), (2, struct.pack(">Q", LIST))])),
          0x306E0: (1, "a"), 0x57844: "printf"}, ret_bits=0,
         init=lambda r, a: [(entry - 8, struct.pack(">H", hi)), (entry - 6, bytes([flags])), (entry - 4, struct.pack(">I", lo)), (window + 5, bytes([ident]))],
         dev=lambda r, a: {window + 5: ident}, note="the node, crossbow and widget lines, the slot label, then the board's entry for the widget and the identity byte it reads")


io_case("high_bits", 0xA5, 5, 32)
io_case("no_board", 0x0A, 5, 32, lookup=1)
io_case("flags0", 0x0B, 0, 32)
io_case("absent", 0x0B, 2, 32)
io_case("locked", 0x0C, 6, 32)
io_case("idle", 0x0D, 4, 32)
io_case("hi_negative", 0x0E, 5, 33, hi=0x8001, lo=0x90000000)
for ident in (32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 0x50, 0x5F, 0x60, 105, 129, 130, 131, 132, 133, 0, 255):
    io_case("id%d" % ident, 0x08 + ident % 8, 5, ident)

# 0x323c4, 0x32668, 0x326ac
fuzz("ip27_monitor_r4.fn_323c4.push_widget_address_command", 0x323C4, 4, lambda r: (FZ,),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64), r.choice((8, 9, 15, r.getrandbits(64)))])), 0x324C0: (2, "a")}, ret_bits=64,
     note="the offset is popped first and the widget second, and the address goes on the stack")
for secs in (0, 1, 3, 4294, 1 << 44, M64):
    fuzz("ip27_monitor_r4.fn_32668.delay_seconds_command.%x" % secs, 0x32668, 1, lambda r: (FZ,),
         {0x32CBC: ("callrng", 1, lambda r, s=secs: seq([s])), 0x5AD88: (1, "z")}, ret_bits=0, note="the wait is the popped count times a million microseconds")
for us in (0, 1, 250, 1 << 40, M64):
    fuzz("ip27_monitor_r4.fn_326ac.delay_usec_command.%x" % us, 0x326AC, 1, lambda r: (FZ,),
         {0x32CBC: ("callrng", 1, lambda r, s=us: seq([s])), 0x5AD88: (1, "z")}, ret_bits=0, note="the wait is the popped count")


# 0x6884: every class in bits 7:4, the Dex word, a failed parse, and the slot request's fields kept or overwritten
def slot_writes(r):
    w = [(2, struct.pack(">I", r.choice((0, 3, 4, 5, 6, 0x80000004, r.getrandbits(32))))), (3, struct.pack(">H", r.choice((0, 3, 0x8001, r.getrandbits(16))))),
         (4, bytes([r.choice((0, 1, 2, 7))])), (5, struct.pack(">I", r.choice((0, 2, 0xFFFFFFFE, r.getrandbits(32)))))]
    return (r.choice((0, 1, 1, 1)), [x for x in w if r.random() < 0.7])


STUBS_6884 = {0x5AC1C: (0, "w"), 0x992C: scripted(6, slot_writes), 0x6790: (1, "a"), 0x276C4: (3, "a"), 0x3F900: (3, "a"), 0x2716C: (3, "a"), 0x37594: (2, "a"),
              0x444B0: (2, "a"), 0x57844: P}
for cls in range(16):
    for dex in (0, 1):
        if dex and cls != 7:
            continue
        fuzz("ip27_monitor_r4.fn_06884.widget_diag_command.class%d_dex%d" % (cls, dex), 0x6884, 3, lambda r, c=cls: (FZ, (c << 4) | r.randrange(0, 16)), STUBS_6884, ret_bits=0,
             init=lambda r, a, d=dex: [(FZ + 8, struct.pack(">Q", FZ + 0x100)), (FZ + 0x100, struct.pack(">I", d))],
             note="class 4 to 8 run their diagnostic on the port's widget, the others stop after the parse; class 7 needs the Dex word nonzero")
