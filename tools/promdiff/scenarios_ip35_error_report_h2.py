"""Package ip35-error_report-h2 of the IP35 PROM rebuild: the node error report (0x30df8), the main memory error report
(0x5539c), the IOC3 port register print (0xc434), the PS/2 keyboard and mouse diagnostic (0xc540) and the three flash byte
callbacks (0xcc5c, 0xcc7c, 0xcc88).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count, except the flash byte
comparison (0xcc88), which the second processor's timing follows. Callees are
stubs. The printer's views log only the arguments a text takes, because SGI's code leaves stale values in the other argument
registers, and stack words are read through the stub so the two frames' layouts do not matter. The diagnostic reads three words
of its caller's stack that nothing stores; the scenarios put values there.
"""
import random

from harness import STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

TEXT = 0xC000_0000_1FC6_EFA8
FIXED = 0xC000_0000_1FC7_6FA8
NAMES2 = 0xC000_0000_1FC7_EFA8
POOL = 0xC000_0000_1FC8_6FA8
PRINT = 0x680CC
SPRINTF = 0x675F4
ENTRY_SP = STACK_TOP - 0x1000
rnd = random.Random(0x5539C)


def add(scn, same_count=False):
    scn.same_count = same_count
    ALL.append(scn)
    return scn


def zero(m, a, w):
    return 0


def text(m, x, n=96):
    """A pointer into the stack as the C string it holds (the frames differ by design), anything else as itself."""
    if STACK_TOP - 0x100000 <= x < STACK_TOP:
        return bytes(m.model.read(x, n)).split(b"\0")[0].decode("latin1")
    return x


def printer(takes):
    """The printer's view: the text and as many arguments as that text takes (`takes` maps its address)."""
    def view(m, a):
        return (a[0],) + tuple(text(m, x) for x in a[1:1 + takes.get(a[0], 0)])
    return view


# ---- 0x30df8: the node error report
for i, (addr, flagged) in enumerate([(0x1234, 0), (5 << 33 | 0x8000, 1), (0x7F << 33 | 0xABC, 1), (0xFFFF_FFFF_8000_0000 | 3 << 33, 1),
                                     (1 << 40, 0), (0x40 << 33, 1)]):
    add(Scenario(name="error_report.report_errors.%d" % i, function=0x30DF8, args=(addr,), ram=RAM, ret_bits=64,
                 stubs={0x439B8: Stub(ret=flagged, args=2), 0x680CC: Stub(ret=0, args=2), 0x313DC: Stub(ret=0, args=2),
                        0x55B34: Stub(ret=0, args=2)},
                 note="the node is bits 33 to 39 of the address; a flagged node prints the address, reports the memory and gathers its words, and returns -1"))

# ---- 0x5539c: the main memory error report
REC = BUF + 0x1000
OUT = BUF + 0x2000
TABLE = 0x9200_0000_0000_8000
FMT_SPRINTF = TEXT + 20576
FMT_PAGED = TEXT + 20600


def dotted(m, a):
    """The formatter: 16 hex digits of each of the first two values and four of the third, which the diagnostic then dots."""
    s = ("%016x%016x%04x" % (a[2] & M64, a[3] & M64, a[4] & M64)).encode()
    if a[2] == 0xBAD:
        s = b""
    m.model.write(a[0], s + b"\0")
    return len(s)


def paged_view(m, a):
    sp = m.r(29)
    words = tuple(int.from_bytes(m.model.read(sp + o, 8), "big") for o in (0, 8, 16, 32, 40))
    low = tuple(int.from_bytes(m.model.read(sp + o, 4), "big") for o in (28, 52))
    return a[:8] + words + low + (text(m, int.from_bytes(m.model.read(sp + 56, 8), "big")),)


def record(vals):
    node, w4, w8, w16, w24, w32, w40, w48, h56, w64, w72, h80 = vals
    init = [(REC, node.to_bytes(2, "big")), (REC + 4, word(w4)), (REC + 8, word(w8))]
    for off, v in ((16, w16), (24, w24), (32, w32), (40, w40), (48, w48), (64, w64), (72, w72)):
        init.append((REC + off, dword(v)))
    init += [(REC + 56, h56.to_bytes(2, "big")), (REC + 80, h80.to_bytes(2, "big"))]
    return init


def memory_error(label, vals, paged=0, node_word=0x1234_5678_9ABC_DEF0):
    node = vals[0]
    addr = TABLE - 0x7FF8 + ((node << 33) & M64)
    add(Scenario(name="error_report.report_main_memory_error.%s" % label, function=0x5539C, args=(OUT, REC), ram=RAM, regs={"gp": GP},
                 init=record(vals) + [(GP - 28944, dword(TEXT)), (GP - 32016, dword(TABLE))], dev={addr & M64: node_word}, dev_default=zero,
                 stubs={SPRINTF: Stub(ret=dotted, args=5, view=lambda m, a: (a[1],) + a[2:5]),
                        0x55940: Stub(ret=paged & M64, args=8, view=paged_view), 0x55180: Stub(ret=0, args=6)},
                 note="the xor of each word pair, the formatted text with its zeros dotted, the sixteen printed values, and the location report unless the printer failed"))


memory_error("typical", (3, 5, 2, 0x1111, 0x2222, 0x3333, 0x4444, 0x5555, 0x66, 0x7777, 0x8888, 0x99))
memory_error("equal_words", (1, 9, 1, 0x1111, 0x2222, 0xAAAA, 0xBBBB, 0xCCCC, 0xD, 0xAAAA, 0xCCCC, 0xD), node_word=1 << 58)
memory_error("printer_failed", (2, 7, 3, 1, 2, 3, 4, 5, 6, 7, 8, 9), paged=-1, node_word=0xFFFF << 43)
memory_error("big_bank", (0x7F, 0x4000_0000, 0xFFFF_FFFF, 4, 5, 6, 7, 8, 0xFFFF, 9, 10, 0), node_word=0x7FF << 43)
memory_error("negative_node", (0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 1, 2, 3, 0xF000, 0xF0, 0xFFFF, 0, 0, 1))
memory_error("empty_text", (4, 2, 4, 1, 2, 3, 0xBAD, 5, 6, 0, 8, 9))

# ---- 0xc434: the IOC3 port registers
BASE = 0x9000_0000_2000_0000
PLATFORM = 0x9000_0000_1400_0000
ARGS = {POOL + 2584: 1, POOL + 2616: 2, POOL + 2656: 2, POOL + 2696: 2, POOL + 2736: 2, POOL + 2776: 2,
        POOL + 1528: 0, POOL + 1568: 1, POOL + 1608: 1, POOL + 1704: 1, POOL + 1752: 1, POOL + 1784: 1, POOL + 1816: 0,
        POOL + 1864: 0, POOL + 1912: 0, POOL + 1960: 1, POOL + 2016: 1, POOL + 2072: 0, POOL + 2120: 0, POOL + 2192: 0,
        NAMES2 + 25992: 1, TEXT + 1092: 0}
SHOW = printer(ARGS)

for i, vals in enumerate([(0, 0, 0, 0, 0), (0x1234_5678, 0x8000_0000, 0xFFFF_FFFF, 1, 0x7FFF_FFFF), (0xC0_0880, 0x55, 0xAA, 0x100, 0x200)]):
    add(Scenario(name="ioc3.print_port_registers.%d" % i, function=0xC434, args=(BASE,), ram=RAM,
                 dev={BASE + 156 + 4 * k: v for k, v in enumerate(vals)}, dev_default=zero, ret_bits=0,
                 stubs={PRINT: Stub(ret=0, args=3, view=SHOW)},
                 note="the base address, then each of the five registers as a sign-extended value and its address, in order"))

# ---- 0xcc5c, 0xcc7c, 0xcc88: the flash byte callbacks
for i, (value, byte) in enumerate([(0xFF, 0x00), (0x0F, 0x0F), (0x0F, 0xF0), (0x00, 0x01), (0x1_FF, 0xFF), (M64, 0x80), (0xF0, 0x70)]):
    add(Scenario(name="flash.check_byte_within.%d" % i, function=0xCC5C, args=(value, BUF + 0x40), ram=RAM, init=[(BUF + 0x40, bytes([byte]))],
                 note="0 when the byte has no bit outside the value, else -3; the value's bits above the byte are ignored only by the AND"))
for i, (value, byte) in enumerate([(0x5A, 0x5A), (0x5A, 0x5B), (0x1_5A, 0x5A), (M64, 0xFF), (0, 0)]):
    add(Scenario(name="flash.check_byte_equal.%d" % i, function=0xCC88, args=(value, BUF + 0x40), ram=RAM, init=[(BUF + 0x40, bytes([byte]))],
                 note="the byte is compared with the whole value, so a value above 255 never matches: 0 or -4"), same_count=True)
for i, value in enumerate([0x5A, 0x1FF, 0xDEADBEEF, M64]):
    add(Scenario(name="flash.store_byte.%d" % i, function=0xCC7C, args=(value, BUF + 0x41 + i), ram=RAM, out=[(BUF + 0x38, 32)],
                 note="the low byte of the value only, and 0 returned"))
add(Scenario(name="flash.store_byte.device", function=0xCC7C, args=(0x1_80, BASE + 3), dev_default=zero, note="the store is one byte wide"))

# ---- 0xc540: the PS/2 keyboard and mouse diagnostic
JUNK = ENTRY_SP - 152


def diagnostic(label, verbose=0, platform=0x4000, swap=0, base=BASE, control=1, idents=(0, 1), kbd=1, mouse=1, name=0, junk=(0, 0, 0),
               csr=(0x1000, 0xC0_0880), old=(0x1234_5678, 0x1234_5678)):
    reads = platform if isinstance(platform, list) else [platform]
    nm = BUF + 0x100
    init = [(JUNK, word(junk[0])), (JUNK + 4, word(junk[1])), (JUNK + 8, word(junk[2])), (nm, name.to_bytes(1, "big") + b"abc\0" if name else b"\0")]
    stubs = {PRINT: Stub(ret=0, args=3, view=SHOW),
             0x6B934: Stub(ret=lambda m, a: (m.model.write(a[1], dword(0xCAFE)), swap)[1], args=2, view=lambda m, a: ()),
             0x6B99C: Stub(ret=0, args=1), 0x45C2C: Stub(ret=base, args=2), 0x462C8: Stub(ret=0, args=0), 0x46298: Stub(ret=0, args=0),
             0x46268: Stub(ret=0, args=2), 0x6967C: Stub(ret=0, args=3), 0x64258: Stub(ret=0, args=2),
             0xC2B4: Stub(ret=0, args=2), 0xC2D0: Stub(ret=0, args=3), 0xC084: Stub(ret=list(idents), args=2),
             0xBF10: Stub(ret=kbd, args=3), 0xBDD4: Stub(ret=mouse, args=3), 0xC2EC: Stub(ret=control, args=2),
             0xC434: Stub(ret=0, args=1), 0x6B79C: Stub(ret=0, args=1)}
    add(Scenario(name="ioc3.test_ps2_devices.%s" % label, function=0xC540, args=(verbose, 0x11, 0x22, nm if name else 0), ram=RAM,
                 init=init, dev={PLATFORM: reads, BASE + 32: list(old), BASE + 156: list(csr)}, dev_default=zero, stubs=stubs,
                 note="the diagnostic's paths: platform check, exception guard, base lookup, register test, device scan and the report"))


for v in (2, 0x12, 0xF2):
    diagnostic("quiet.%02x" % v, verbose=v)
for k, p in enumerate([[0x1000, 0x4000], [0x1000, 0x1000, 0x8000], [0x1000, 0x2000, 0x3000], [0x4ABC, 0x4000], [0xC000, 0x4000, 0x8000]]):
    diagnostic("platform.%d" % k, platform=p)
diagnostic("exception", swap=1)
diagnostic("no_base.mouse_zero", base=0, junk=(0, 5, 7))
diagnostic("no_base.kbd_zero", base=0, junk=(3, -1, 0))
diagnostic("no_base.both", base=0, junk=(2, 0x7FFF_FFFF, 4))
diagnostic("no_base.both_name_d", base=0, junk=(1, 9, 1), name=ord("d"))
diagnostic("control_fail.mouse_zero", control=0, junk=(0, 5, 7))
diagnostic("control_fail.both", control=0, junk=(2, 0x40, 4))
diagnostic("control_fail.both_name_d", control=0, junk=(2, 0x40, 4), name=ord("d"))
for k, (idents, kbd, mouse, name, verbose) in enumerate([
        ((0, 1), 1, 1, 0, 0), ((1, 0), 1, 1, 0, 1), ((0, 1), 0, 1, 0, 0x10), ((0, 1), 1, 0, 0, 3), ((0, 1), 0, 0, 0, 0),
        ((0, 0), 1, 1, 0, 0), ((1, 1), 1, 1, 0, 0), ((0, 13), 1, 1, 0, 0), ((13, 1), 1, 1, 0, 0), ((13, 13), 1, 1, 0, 0),
        ((13, 13), 1, 1, ord("d"), 0), ((13, 13), 1, 1, ord("x"), 1), ((0, 13), 0, 1, ord("d"), 0), ((0, 0), 1, 1, ord("d"), 0),
        ((1, 0), 1, 0, 0, 0x13)]):
    diagnostic("scan.%d" % k, idents=idents, kbd=kbd, mouse=mouse, name=name, verbose=verbose)
diagnostic("scan.old_register_high", idents=(0, 1), old=(0xFFFF_FFFF, 0x1), csr=(0x7777, 0x8000_0000), verbose=1)
