"""Package ip35-error_report-r7 of the IP35 PROM rebuild: six more error report routines in ip35/prom/src/error_report.rs
(0x8720, 0xaa4c, 0xb548, 0xb8e4, 0xbb60, 0x2dddc).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Every
callee is a stub. The printer's argument registers past a text's conversions hold stale values in SGI's code, so the view
logs only the arguments a text takes; a pointer into the stack is logged as the text it holds.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, COUNTER, M64, RAM, dword, word

TEXTS = 0xC000_0000_1FC7_EFA8
PRINT = 0xAC34
PRINTF = 0x680CC
SPRINTF = 0x675F4
BOARD_NAME = 0xA28C
rnd = random.Random(0x8720)


def r64():
    return rnd.getrandbits(64)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def shown(m, x):
    """A stack address as the C string it points at (the two frames differ by design), anything else as itself."""
    if STACK_TOP - STACK_SIZE <= x < STACK_TOP:
        return bytes(m.model.read(x, 128)).split(b"\0")[0].decode("latin1")
    return x


def taking(table):
    def view(m, a):
        return tuple(shown(m, x) for x in a[:table[a[1] - TEXTS]])
    return view


REC = BUF + 0x1000
CFG = BUF + 0x3000
E_BASE = 0x9600_00FE_0000_0000          # the window of REC's node (bits 33 to 39 of REC are all ones)
E_RAM = RAM + [(E_BASE, E_BASE + 0x10000)]
REC_N = 0x9000_0004_0010_0000
N_BASE = 0x9600_0004_0000_0000
N_RAM = [(REC_N, REC_N + 0x1000), (N_BASE, N_BASE + 0x10000)]

# ---- 0xb8e4 and 0xbb60: a board record's entries of one kind, each with a structure at +48
ENTRY_SETS = [(0, []), (1, [4]), (1, [5]), (2, [4, 4]), (2, [5, 5]), (3, [4, 1, 4]), (3, [5, 1, 5]), (4, [0, 0, 0, 0]),
              (5, [1, 2, 3, 5, 4]), (2, [5, 4]), (2, [4, 5]), (1, [0xFF])]
FLAGS = [0x00, 0x10, 0xFF, 0xEF, 0x5A, 0x1F]


def entries(rec, base, kinds, offs=(0x1000, 0x100)):
    init = [(rec + 23, bytes([len(kinds)]))]
    for k, kind in enumerate(kinds):
        off = offs[0] + offs[1] * k
        init += [(rec + 36 + 4 * k, word(off)), (base + off, bytes([kind])), (base + off + 24, bytes([FLAGS[k % len(FLAGS)]])),
                 (base + off + 48, word(0x2000 + 8 * k))]
    return init


def shrink(rec):
    """A callee that cuts the record's entry count to one while the walk is under way."""
    def f(m, a):
        m.model.write(rec + 23, b"\x01")
        return 0
    return f


for name, fn, kind, callee, nargs in [("save_xbow_entries", 0xB8E4, 4, 0xAEEC, 3), ("visit_type5_entries", 0xBB60, 5, 0x17D1C, 4)]:
    for i, (count, kinds) in enumerate(ENTRY_SETS):
        add(Scenario(name="error_report.%s.%d" % (name, i), function=fn, args=(0x1234_5678_9ABC, REC, CFG), ram=E_RAM, ret_bits=0,
                     init=[(REC + 23, bytes([count]))] + entries(REC, E_BASE, kinds)[1:],
                     stubs={callee: Stub(ret=0, args=nargs, view=lambda m, a: a)},
                     note="the callee on each listed entry of the kind, with the structure at +48 in the record's node window"))
    kinds = [kind, kind, kind]
    add(Scenario(name="error_report.%s.shrinks" % name, function=fn, args=(7, REC, CFG), ram=E_RAM, ret_bits=0,
                 init=entries(REC, E_BASE, kinds),
                 stubs={callee: Stub(ret=shrink(REC), args=nargs, view=lambda m, a: a)},
                 note="the entry count is read again after each call: a callee that cuts it to one ends the walk"))
    add(Scenario(name="error_report.%s.node" % name, function=fn, args=(9, REC_N, CFG), ram=N_RAM, ret_bits=0,
                 init=entries(REC_N, N_BASE, [kind, 0, kind]),
                 stubs={callee: Stub(ret=0, args=nargs, view=lambda m, a: a)},
                 note="a record whose address has node bits: the entries are found through them"))

# ---- 0xaa4c: a node board record's heading and its entries of kinds 1 and 2
BOARD = {11520: 5}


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


def board_stubs(name, extra):
    stubs = {BOARD_NAME: Stub(ret=name_stub(name), args=2, view=lambda m, a: a[:1]), SPRINTF: Stub(ret=sprintf_stub, args=3, view=sprintf_view),
             PRINT: Stub(ret=0, args=8, view=taking(BOARD))}
    stubs.update(extra)
    return stubs


def node_board(rec, base, kinds, words, shorts=b"\x80\x01"):
    """Entries of the given kinds; each kind-1 entry's structure holds `words[k]` at +32."""
    init = [(rec + 10, b"\x07"), (rec + 14, b"\xff\xfe"), (rec + 32, shorts)] + entries(rec, base, kinds)
    for k, kind in enumerate(kinds):
        init.append((base + 0x2000 + 8 * k + 32, word(words[k % len(words)])))
    return init


NODE_SETS = [(0, []), (1, [1]), (1, [2]), (2, [1, 1]), (3, [1, 2, 1]), (3, [2, 2, 2]), (4, [0, 3, 0, 0xFF]), (5, [1, 2, 3, 1, 2]), (2, [5, 1])]
WORDS = [[0], [1], [0x8000_0000, 0], [5, 0, 7], [0xFFFF_FFFF]]
for i, (count, kinds) in enumerate(NODE_SETS):
    add(Scenario(name="error_report.report_node_board_errors.%d" % i, function=0xAA4C, args=(REC, CFG), ram=E_RAM, ret_bits=0,
                 init=node_board(REC, E_BASE, kinds, WORDS[i % len(WORDS)]),
                 stubs=board_stubs(NAMES[i % 3], {0x9F9C: Stub(ret=0, args=3, view=lambda m, a: a), 0x9ED4: Stub(ret=0, args=3, view=lambda m, a: a)}),
                 note="the heading with the board name or without, then 0x9f9c on the entries of kind 1 that have a word at +32, 0x9ed4 on kind 2"))
for name, hit in [("dump", 0x9F9C), ("blocks", 0x9ED4)]:
    kinds = [1, 1, 1] if hit == 0x9F9C else [2, 2, 2]
    stubs = {0x9F9C: Stub(ret=0, args=3, view=lambda m, a: a), 0x9ED4: Stub(ret=0, args=3, view=lambda m, a: a)}
    stubs[hit] = Stub(ret=shrink(REC), args=3, view=lambda m, a: a)
    add(Scenario(name="error_report.report_node_board_errors.shrinks_%s" % name, function=0xAA4C, args=(REC, CFG), ram=E_RAM, ret_bits=0,
                 init=node_board(REC, E_BASE, kinds, [3]), stubs=board_stubs(b"IP35", stubs),
                 note="the entry count is read again after each call: a callee that cuts it to one ends the walk"))
add(Scenario(name="error_report.report_node_board_errors.node", function=0xAA4C, args=(REC_N, CFG), ram=N_RAM, ret_bits=0,
             init=node_board(REC_N, N_BASE, [1, 2, 1], [9]),
             stubs=board_stubs(b"IP35", {0x9F9C: Stub(ret=0, args=3, view=lambda m, a: a), 0x9ED4: Stub(ret=0, args=3, view=lambda m, a: a)}),
             note="a record whose address has node bits: the entries are found through them"))

# ---- 0xb548: eight samples, each taken into its slot when the slot is empty, the value is set and the stamp is recent
NOW = 0x0000_0123_4567_89AB
TABLE = BUF + 0x2000
# slot, value, stamp, second word source, second word destination (None: no second word)
SITES = [(0x3B0, 0x138, 0x130, None), (0x3A0, 0x128, 0x120, None), (0x3C0, 0x148, 0x140, None), (0x3D0, 0x158, 0x150, 0x160),
         (0x2A8, 0x30, 0x20, 0x40), (0x2B0, 0x38, 0x28, 0x48), (0x308, 0x90, 0x80, 0xA0), (0x310, 0x98, 0x88, 0xA8)]
LAGS = [0, 1, 89_999_999, 90_000_000, 90_000_001, 1 << 40, -5, NOW + 1]


def samples(states):
    """A table whose site i is in state states[i]: 0 slot taken, 1 value zero, 2 and up the lag of the stamp from LAGS."""
    init = []
    for (slot, value, stamp, second), st in zip(SITES, states):
        init += [(TABLE + slot, dword(r64() | 1 if st == 0 else 0)), (TABLE + value, dword(0 if st == 1 else r64() | 1)),
                 (TABLE + stamp, dword((NOW - LAGS[st % len(LAGS)]) & M64))]
        if second is not None:
            init.append((TABLE + second, dword(r64())))
    init.append((TABLE + 0x3D8, dword(r64())))
    init.append((TABLE + 0x160, dword(r64())))
    return init


def sample_case(label, states):
    return add(Scenario(name="error_report.refresh_samples.%s" % label, function=0xB548, args=(TABLE,), ram=RAM, ret_bits=0,
                        init=samples(states), dev={COUNTER: NOW}, out=[(TABLE, 0x400)],
                        note="each empty slot takes its value when it is set and the stamp is within 90,000,000 ticks of the counter"))


sample_case("all_recent", [2] * 8)
sample_case("all_taken", [0] * 8)
sample_case("all_zero", [1] * 8)
sample_case("all_old", [5] * 8)
sample_case("boundary", [4, 3, 4, 3, 3, 4, 3, 4])
sample_case("future", [9] * 8)
for i in range(18):
    sample_case("mix%d" % i, [rnd.choice([0, 1, 2, 2, 3, 4, 5, 6, 7, 8]) for _ in range(8)])

# ---- 0x8720: the hub I/O error registers at +0x180 and on, optionally from +632
HUB = REC
BLOCK = 0x4000
PRINT_TAKES = {15632: 2, 15680: 2, 15712: 4, 15744: 2, 15776: 2, 15800: 3, 15832: 3, 15872: 3, 15912: 2, 15960: 2, 16000: 2,
               16056: 3, 16088: 2, 16120: 4, 16152: 3, 16200: 3, 16248: 2, 16272: 3, 16328: 3, 16384: 3, 16432: 3, 16488: 3,
               16544: 4, 16560: 2, 16592: 2, 16624: 2, 16664: 2, 16704: 2}


def hub_case(label, flags, head, words, s200, s208, extra, block, rec=HUB, base=E_BASE, ram=E_RAM):
    regs = rec + (632 if flags & 1 else 0)
    init = [(regs + 0x180, dword(head)), (regs + 0x200, dword(s200)), (regs + 0x208, dword(s208))]
    init += [(regs + 0x188 + 8 * i, dword(w)) for i, w in enumerate(words)]
    init += [(regs + off, dword(r64())) for off in (0x210, 0x218, 0x220, 0x228)]
    if block is None:
        init.append((rec + 1268, word(0xFFFF_FFFF)))
    else:
        init.append((rec + 1268, word(block)))
        init += [(base + block + 8 * i, dword(r64())) for i in range(15)] + [(base + block + 120 + 8 * i, dword(w)) for i, w in enumerate(extra)]
    return add(Scenario(name="error_report.report_io_error_bits.%s" % label, function=0x8720, args=(rec, flags, 5), ram=ram, ret_bits=0, init=init,
                        stubs={PRINT: Stub(ret=0, args=8, view=taking(PRINT_TAKES)), 0x71D8: Stub(ret=0, args=1, view=lambda m, a: a)},
                        note="the error words that are flagged with their fields, the two words with bit 16, the block's words and the hub II report"))


def flagged():
    """Fifteen words, each with bit 55 set or clear and the other fields random."""
    return [r64() | (1 << 55) if rnd.random() < 0.5 else r64() & ~(1 << 55) for _ in range(15)]


hub_case("quiet", 0, 0, [0] * 15, 0, 0, [0] * 9, None)
hub_case("bit32", 0, 1 << 32, [0] * 15, 0, 0, [0] * 9, None)
hub_case("all_flagged", 0, 0, [r64() | (1 << 55) for _ in range(15)], 0, 0, [0] * 9, BLOCK)
hub_case("bits", 1, 0, [(1 << 55) | b for b in [0, 1, 2, 3, 1 << 49, 1 << 50, 1 << 51, 7 << 52, 0x1F << 40, 0xF << 45, M64 >> 8, 4, 8, 1 << 63, 0x7FFF]],
         0, 0, [0] * 9, BLOCK)
hub_case("words", 0, 0, [0] * 15, 0x1_0000 | 0x1234, 0x1_0005, [0] * 9, None)
hub_case("words_low", 0, 0, [0] * 15, 0xFFFF, 0xFFFF_FFFF_FFFE_FFFF, [0] * 9, None)
hub_case("block_bits", 0, 0, [0] * 15, 0, 0, [1 << 48, 1 << 49, 1 << 50, 1 << 51, 1 << 63, M64, 0, 1 << 47, (1 << 63) | (1 << 48)], BLOCK)
for i in range(6):
    hub_case("mix%d" % i, i & 1, rnd.choice([0, 1 << 32, r64()]), flagged(), rnd.choice([0, 1 << 16, r64()]), rnd.choice([0, 1 << 16, r64()]),
             [r64() for _ in range(9)], rnd.choice([None, BLOCK, 0x6000]))
hub_case("node", 1, 1 << 32, flagged(), r64() | (1 << 16), r64() | (1 << 16), [r64() for _ in range(9)], BLOCK, REC_N, N_BASE, N_RAM)

# ---- 0x2dddc: the saved registers, then the address the monitor was called from
CTX = BUF + 0x100
SAVED = BUF + 0x200
for i, (a, b, caller, mark) in enumerate([(0x1111, 0x2222, 0x1234_5678_9ABC_DEF0, 0), (M64, 0, 0, 0xFFFF_FFFF_FFFF_FFFF),
                                          (0xC000_0000_1FC0_1234, 0x5, 0x8000_0000_1000_0000, 1), (3, 4, 5, 0x1_0000_0000)]):
    add(Scenario(name="error_report.report_pod_caller.%d" % i, function=0x2DDDC, args=(CTX,), ram=RAM, ret_bits=0,
                 init=[(CTX, dword(a)), (CTX + 8, dword(SAVED)), (SAVED + 8, dword(mark)), (SAVED + 24, dword(caller))],
                 stubs={0x2DC98: Stub(ret=0, args=2, view=lambda m, a: a), PRINTF: Stub(ret=0, args=2, view=lambda m, a: a)},
                 out=[(SAVED, 0x40)],
                 note="the first two words of the context go to the register report, the word at +24 of the saved state is printed, its word at +8 is set"))
