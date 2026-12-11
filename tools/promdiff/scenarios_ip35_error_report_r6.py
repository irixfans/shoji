"""Package ip35-error_report-r6 of the IP35 PROM rebuild: four more error report routines in ip35/prom/src/error_report.rs
(0x80b8, 0xa64c, 0xa8c0, 0xaeec).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Every
callee but the byte fill is a stub. The printer's argument registers past a text's conversions hold stale values in SGI's
code, so the view logs only the arguments a text takes; a pointer into the stack is logged as the text it holds.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, mix, word

TEXTS = 0xC000_0000_1FC7_EFA8
PRINT = 0xAC34
PRINTF = 0x680CC
SPRINTF = 0x675F4
BOARD_NAME = 0xA28C
rnd = random.Random(0x80B8)


def r64():
    return rnd.getrandbits(64)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def shown(m, x):
    """A stack address as the C string it points at (the two frames differ by design), anything else as itself."""
    if STACK_TOP - STACK_SIZE <= x < STACK_TOP:
        s = bytes(m.model.read(x, 128))
        return s.split(b"\0")[0].decode("latin1")
    return x


def taking(table):
    def view(m, a):
        return tuple(shown(m, x) for x in a[:table[a[1] - TEXTS]])
    return view


# ---- 0x80b8: the network port registers at +8 to +32
NI = {16736: 3, 16776: 3, 16816: 3, 16856: 3, 11808: 3, 16896: 3, 16944: 2, 16960: 3, 16984: 3, 17016: 3, 17048: 3,
      17072: 3, 17104: 3, 17136: 3, 17184: 4, 17224: 4, 17256: 3, 17288: 4, 17336: 3, 17384: 2, 17416: 3, 17448: 2,
      17488: 2, 17520: 2, 17568: 2, 17616: 2, 17640: 3, 17680: 3, 17712: 3}
REC = BUF + 0x1000
CFG = BUF + 0x3000
OUT = BUF + 0x4000


def ni_case(i, e, a, b, s):
    add(Scenario(name="error_report.report_network_port_registers.%d" % i, function=0x80B8, args=(REC,), ram=RAM, ret_bits=0,
                 init=[(REC + 8, dword(e)), (REC + 16, dword(a)), (REC + 24, dword(b)), (REC + 32, dword(s))],
                 stubs={PRINT: Stub(ret=0, args=8, view=taking(NI))},
                 note="each register with its fields when not zero; nothing without the first; the sideband send error ends it"))


E0 = 0x0504_0302
cases = [(0, M64, M64, M64), (E0, 0, 0, 0), (1 << 24, 0, 0, 0), (M64, 0, 0, 0), (0xFF, 0, 0, 0), (0x100, 0, 0, 0), (0x1_0000, 0, 0, 0),
         (E0, 0xFFFF_FFFF_FFFF_FFFF, 0, 0), (E0, 1, 0, 0), (E0, 0x7_0000_0000, 0, 0), (E0, 0, M64, 0), (E0, M64, M64, 0),
         (E0, 0x1234_5678_9ABC_DEF0, 0xFEDC_BA98_7654_3210, 0), (E0, 0, 0, M64), (E0, 0, 0, 1 << 15), (E0, 0, 0, 0x7FFF),
         (E0, 0, 0, 1 << 8), (E0, 0, 0, 1 << 9), (E0, 0, 0, 1 << 10), (E0, 0, 0, 1 << 11), (E0, 0, 0, 1 << 12),
         (E0, 0, 0, (1 << 12) | (1 << 13)), (E0, 0, 0, (1 << 12) | (1 << 14)), (E0, 0, 0, 0xF_0000), (E0, 0, 0, 0xFF)]
for i, c in enumerate(cases):
    ni_case(i, *c)
for i in range(40):
    bits = r64()
    ni_case(len(cases) + i, [r64(), 1 << (24 + i % 29), r64() & 0xFFFF_FFFF][i % 3], r64() & ~((i % 4 == 0) * 0xFFFF_FFFF_FFFF),
            r64() & ~((i % 5 == 0) * M64), (bits & ~(1 << 15)) if i % 2 else bits)

# ---- 0xa64c and 0xa8c0: a board record's heading and the entries its offsets name
E_BASE = 0x9600_00FE_0000_0000
E_RAM = RAM + [(E_BASE, E_BASE + 0x10000)]
BOARD = {18512: 6, 18560: 2, 20648: 5, 20672: 2, 20712: 4, 20752: 4}
PORT_WORD = {}


def name_stub(name):
    def f(m, a):
        m.model.write(a[1], name + b"\0")
        return 0
    return f


def sprintf_stub(m, a):
    m.model.write(a[0], b"line[" + (bytes(m.model.read(a[2], 32)).split(b"\0")[0] if a[1] == TEXTS + 11496 else b"-") + b"]\0")
    return 0


def sprintf_view(m, a):
    return (a[1],) + ((shown(m, a[2]),) if a[1] == TEXTS + 11496 else ())


NAMES = [b"", b"IP35", b"name with spaces"]


def board_scn(kind, fn, label, rec, init, name, count, stubs, note):
    stubs = dict(stubs)
    stubs.update({BOARD_NAME: Stub(ret=name_stub(name), args=2, view=lambda m, a: a[:1]), SPRINTF: Stub(ret=sprintf_stub, args=3, view=sprintf_view),
                  PRINT: Stub(ret=0, args=8, view=taking(BOARD))})
    return add(Scenario(name="error_report.%s.%s" % (label, kind), function=fn, args=(rec, CFG), ram=E_RAM, ret_bits=0,
                        init=[(rec + 10, b"\x07"), (rec + 14, b"\xff\xfe"), (rec + 23, bytes([count]))] + init, stubs=stubs, note=note))


ENTRY_SETS = [(0, []), (1, [5]), (1, [3]), (2, [5, 5]), (3, [5, 1, 5]), (4, [0, 0, 0, 0]), (5, [1, 2, 3, 5, 4]), (2, [9, 5]), (1, [0xFF])]
for i, (count, kinds) in enumerate(ENTRY_SETS):
    init = []
    for k, kind in enumerate(kinds):
        off = 0x1000 + 0x100 * k
        init += [(REC + 36 + 4 * k, word(off)), (E_BASE + off, bytes([kind])), (E_BASE + off + 48, word(0x2000 + 8 * k))]
    board_scn("%d" % i, 0xA8C0, "report_io_board_errors", REC, init, NAMES[i % 3], count,
              {0x1755C: Stub(ret=0, args=2, view=lambda m, a: a)},
              "the heading with the board name or without, then 0x1755c on each listed entry whose first byte is 5")

REC_N = 0x9000_0004_0010_0000
N_BASE = 0x9600_0004_0000_0000
for count, kinds in [(2, [5, 5]), (3, [5, 0, 5])]:
    init = [(REC_N + 10, b"\x07"), (REC_N + 14, b"\xff\xfe"), (REC_N + 23, bytes([count]))]
    for k, kind in enumerate(kinds):
        off = 0x1000 + 0x100 * k
        init += [(REC_N + 36 + 4 * k, word(off)), (N_BASE + off, bytes([kind])), (N_BASE + off + 48, word(0x3000 + 8 * k))]
    add(Scenario(name="error_report.report_io_board_errors.node%d" % count, function=0xA8C0, args=(REC_N, CFG), ret_bits=0,
                 ram=[(REC_N, REC_N + 0x1000), (N_BASE, N_BASE + 0x10000)], init=init,
                 stubs={BOARD_NAME: Stub(ret=name_stub(b"IP35"), args=2, view=lambda m, a: a[:1]), SPRINTF: Stub(ret=sprintf_stub, args=3, view=sprintf_view),
                        PRINT: Stub(ret=0, args=8, view=taking(BOARD)), 0x1755C: Stub(ret=0, args=2, view=lambda m, a: a)},
                 note="a record whose address has node bits: the entries are found through them"))

# 0xa64c: each entry of kind 9 holds a structure of eight 8-byte port blocks, the error word at +16 of each
WORDS = [0, 1, 0x7FFF_FFFF_FFFF_FFFF, 1 << 63, M64, (1 << 63) | 5, 0x1234_5678, 0xFFFF_FFFF_8000_0000, 0x8000_0000, 0xFFFF_FFFF_0000_0001]
for i, (count, kinds) in enumerate([(0, []), (1, [9]), (1, [5]), (2, [9, 9]), (3, [9, 1, 9]), (2, [4, 9]), (1, [0xFF]), (4, [9, 9, 9, 9])]):
    init = []
    for k, kind in enumerate(kinds):
        off = 0x1000 + 0x100 * k
        port = 0x2000 + 0x100 * k
        init += [(REC + 36 + 4 * k, word(off)), (E_BASE + off, bytes([kind])), (E_BASE + off + 48, word(port))]
        for p in range(8):
            init.append((E_BASE + port + 8 * p + 16, dword(WORDS[(i + k + p) % len(WORDS)])))
    board_scn("%d" % i, 0xA64C, "report_router_errors", REC, init, NAMES[i % 3], count,
              {0x27B70: Stub(ret=lambda m, a: TEXTS + 0x100 + (a[0] & 0xFFF), args=1), 0x6EE0: Stub(ret=0, args=5, view=lambda m, a: a)},
              "the heading, then for each kind 9 entry its eight port words: an error text for a negative one, the word and its decoding for a positive one")

# ---- 0xaeec: the crossbar registers of a node saved into a block
XB = 0x9200_0000_0000_0000
SAVED = 0xA5A5000000000001


def guard(fail):
    def f(m, a):
        m.model.write(a[1], dword(SAVED))
        return fail
    return f


def view(m, a):
    return tuple("stack" if STACK_TOP - STACK_SIZE <= x < STACK_TOP else x for x in a)


for i, (node, flag, fail) in enumerate([(0, 0, 0), (1, 1, 0), (5, 0, 0), (0x7F, 1, 0), (3, 0, 1), (2, 1, 1), (0, 3, 0), (9, 2, 0)]):
    x = XB + (node << 33)
    add(Scenario(name="error_report.save_xbow_registers.%d" % i, function=0xAEEC, args=(node, OUT, CFG), ram=RAM + [(x, x + 0x1000)], ret_bits=0,
                 init=[(CFG + 12, word(flag)), (OUT, bytes(range(1, 255)) * 1)], out=[(OUT, 0xB0)], real=(0x58948,),
                 dev_default=lambda m, a, w, s=i: mix(s, a, w),
                 stubs={0x6B934: Stub(ret=guard(fail), args=2, view=view), 0x6B99C: Stub(ret=0, args=1), PRINTF: Stub(ret=0, args=2, view=lambda m, a: a[:2 if a[0] == TEXTS + 11352 else 1])},
                 note="the block cleared and filled from the node's registers at +8 or +88, or two texts when the guard reports an exception"))
