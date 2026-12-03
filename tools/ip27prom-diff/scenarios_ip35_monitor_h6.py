"""Package ip35-monitor-h6 of the IP35 PROM rebuild: eight monitor routines in ip35/prom/src/monitor.rs (0x3dc94, 0x3dde0,
0x3e94c, 0x3ed60, 0x41c18, 0x41d8c, 0x41e58, 0x4382c). Callees are stubs; routines that reach tables through the global
pointer table get its slots set. None runs before a timed wait, so none must retire SGI's count (0x3dc94 and 0x4382c run from
overflow holes, the jump adds two instructions).
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, mix, word

CODE = 0xC000_0000_1FC0_0000
POOL = CODE + 0x6EFA8
CTX = BUF + 0x1000
LOCAL = 0x9600_0000_0000_2000          # a node's block is at +(node << 33), its record pointer at +208
NODES = {1: BUF + 0x2000, 2: BUF + 0x2200, 3: BUF + 0x2400, 4: BUF + 0x2600}


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def gp(slots):
    return [(GP + slot, dword(value)) for slot, value in slots.items()]


def pool(m, a):
    return (a[0] - POOL,) + tuple(a[1:])


# The argument registers each format reads (the printer takes more; the rest hold what the caller left behind).
FORMATS = {24792: 0, 24840: 1, 24936: 1, 24960: 2, 24992: 2}


def real_args(m, a):
    return (a[0] - POOL,) + tuple(a[1:1 + FORMATS.get(a[0] - POOL, 2)])


PRINT = Stub(ret=5, args=3, view=real_args)

# ---- 0x3dc94: the record in the table, else (with the flag) the candidates that start with the name
TABLE, RECS, NAMES, NAME = BUF + 0x200, BUF + 0x300, BUF + 0x800, BUF + 0x600
CASES = (
    ("found", 0x1234, 1, [0], [1]),
    ("none_quiet", 0, 0, [0], [1]),
    ("none_empty_list", 0, 1, [0], [1]),
    ("one_match", 0, 1, [1, 0], [1]),
    ("two_matches", 0, 1, [0, 1, 0, 1], [1]),
    ("pager_stops", 0, 1, [0, 0], [1, 0]),
    ("pager_stops_later", 0, 5, [0, 0, 0], [1, 1, 0]),
)
for i, (what, found, flag, cmp_, page) in enumerate(CASES):
    empty = what == "none_empty_list"
    add(Scenario(name="monitor_h6.lookup_register_name.%d.%s" % (i, what), function=0x3DC94, args=(CTX, TABLE, NAME, flag), ram=RAM,
                 regs={"gp": GP}, init=gp({-30376: POOL}) + [(TABLE, dword(RECS)), (TABLE + 16, dword(NAMES)), (NAME, b"abc\0"),
                 (RECS, b"".join(word(0 if empty else 8 + 8 * j) + b"\0" * 20 for j in range(4)) + b"\0" * 24)],
                 out=[(CTX + 16, 16)], ret_bits=64,
                 stubs={0x675A0: Stub(ret=3, args=1), 0x3D504: Stub(ret=found, args=3, view=lambda m, a: (a[0] - BUF, a[1] - BUF, a[2])),
                        0x3D47C: Stub(ret=0, args=2, view=lambda m, a: (a[1] - BUF,)),
                        0x41FB8: Stub(ret=cmp_, args=3, view=lambda m, a: (a[1] - BUF, a[2])),
                        0x3D304: Stub(ret=page, args=2, view=lambda m, a: (a[1],)), 0x680CC: PRINT},
                 note="a found record is filed in the context; else the flagged listing prints the header once, pages, and gives 0"))

# ---- 0x3dde0: index of the name in the name table, ignoring case
BASE = BUF + 0x4000
STRS = BUF + 0x5000
LIST = ["Alpha", "bEta", "gam", "gamma", "d[l", "e`g", "{x", "A", "", "zZ"]


def name_table(count, names):
    ptrs = b"".join(dword(STRS + 0x40 * j) for j in range(32))
    text = b"".join(n.encode() + b"\0" + b"\0" * (0x40 - len(n) - 1) for n in names)
    return [(BASE + 0x1530, ptrs), (BASE + 0x1630, word(count)), (STRS, text)]


for i, (want, count) in enumerate((("alpha", 10), ("ALPHA", 10), ("BETA", 10), ("gammA", 10), ("gam", 10), ("gamm", 10), ("D[L", 10),
                                   ("d{l", 10), ("E`G", 10), ("e@g", 10), ("{X", 10), ("[x", 10), ("", 10), ("a", 10), ("zz", 10),
                                   ("zz", 5), ("alpha", 0), ("alpha", -1), ("alpha", 0x8000_0000), ("nomatch", 10), ("alphaa", 10))):
    add(Scenario(name="monitor_h6.find_name_ignoring_case.%d" % i, function=0x3DDE0, args=(NAME,), ram=RAM, regs={"gp": GP}, ret_bits=64,
                 init=gp({-30336: BASE}) + name_table(count & 0xFFFFFFFF, LIST) + [(NAME, want.encode() + b"\0")],
                 note="letters fold to one case, other characters (including those next to the letter ranges) must be equal; the count is signed"))

# ---- 0x3e94c: the script runner
SCRIPT = BUF + 0x3000
ROUTINE = 0x41B60
ROUT = CODE + ROUTINE
KEY = lambda *v: Stub(ret=list(v), args=1, view=lambda m, a: (a[0] - CTX,))
POP = lambda *v: Stub(ret=list(v), args=1, view=lambda m, a: (a[0] - CTX,))
CALL = Stub(ret=0, args=2)
TIME = lambda *v: Stub(ret=list(v), args=0)


def script(entries):
    return b"".join(dword(tag) + dword(operand) for tag, operand in entries)


def run(name, entries, pops=(), key=(0,), skip=0, times=(10, 10), note=""):
    add(Scenario(name="monitor_h6.run_script.%s" % name, function=0x3E94C, args=(CTX, skip), ram=RAM, regs={"gp": GP}, ret_bits=64,
                 init=gp({-30376: POOL}) + [(CTX + 1064, dword(SCRIPT)), (SCRIPT, script(entries))],
                 out=[(CTX + 1064, 8)],
                 stubs={0x5C3C4: KEY(*key), 0x3D28C: POP(*pops or (0,)), 0x6B73C: TIME(*times), 0x5E70: Stub(ret=lambda m, a: a[0], args=1),
                        ROUTINE: CALL, 0x680CC: PRINT},
                 note=note or "a script of 16-byte entries"))


R = (ROUT, 0x77)
END = (0, 0)
run("empty", [END])
run("key_first", [R, END], key=(1,))
run("call", [R, R, END])
run("call_skipped", [R, R, END], skip=1)
for k in range(8):
    run("repeat_fail%d" % k, [(1, 0), R, END, (1, 0), R, END, END], pops=(3, 0), key=[0] * k + [1], note="the key fails at call %d" % k)
run("repeat_n", [(1, 0), R, END, END], pops=(3,))
run("repeat_zero", [(1, 0), R, END, END], pops=(0,))
run("repeat_one", [(1, 0), R, END, END], pops=(1,))
run("repeat_skipped", [(1, 0), R, END, END], pops=(5,), skip=1)
run("forever_ends_on_key", [(2, 0), R, END, END], key=(0, 0, 0, 1))
run("forever_skipped", [(2, 0), R, END, END], skip=1)
for k in range(10):
    run("while_fail%d" % k, [(3, 0), R, END, R, END, END], pops=(1, 1, 0), key=[0] * k + [1], note="the key fails at call %d" % k)
run("while_none", [(3, 0), R, END, R, END, END], pops=(0,))
run("while_skipped", [(3, 0), R, END, R, END, END], pops=(0,), skip=1)
for k in range(14):
    run("for_fail%d" % k, [(4, 0), R, END, R, END, R, END, END], pops=(1, 1, 0), key=[0] * k + [1], note="the key fails at call %d" % k)
run("for_none", [(4, 0), R, END, R, END, R, END, END], pops=(0,))
run("for_skipped", [(4, 0), R, END, R, END, R, END, END], pops=(0,), skip=1)
for k in range(4):
    run("if_true_fail%d" % k, [(5, 0), R, END, R, END, END], pops=(1,), key=[0] * k + [1])
run("if_false", [(5, 0), R, END, R, END, END], pops=(0,))
run("if_skipped", [(5, 0), R, END, R, END, END], pops=(1,), skip=1)
for took, label in ((0, "zero"), (999, "below_ms"), (1000, "ms"), (123456, "ms_fraction"), (999_999, "below_s"), (1_000_000, "s"), (7_654_321, "s_fraction")):
    run("time_%s" % label, [(6, 0), R, END, END], times=(1000, 1000 + took))
run("time_wraps", [(6, 0), R, END, END], times=(5, 3))
run("time_fail", [(6, 0), R, END, END], key=(0, 1))
run("time_skipped", [(6, 0), R, END, R, END], skip=1)
run("time_skipped_fail", [(6, 0), R, END, END], skip=1, key=(0, 1))
run("mixed", [R, (5, 0), R, END, R, END, (1, 0), R, END, R, END], pops=(1, 2))

# ---- 0x3ed60: report a bad token
TOKEN = BUF + 0x200
PUT = Stub(ret=0, args=1)
for i, (found, indent, start, end, flag) in enumerate(((0x500, 0, 4, 4, 0), (0, 0, 4, 4, 0), (0, 3, 4, 4, 0), (0, 0, 4, 9, 0), (0, 2, 4, 7, 1),
                                                       (0, 0, 9, 4, 1), (0, -2, 4, 6, 0), (0, 1, 0, 3, 5))):
    add(Scenario(name="monitor_h6.report_command_error.%d" % i, function=0x3ED60, args=(POOL + 0x100, TOKEN, CTX), ram=RAM,
                 regs={"gp": GP}, ret_bits=64, init=gp({-30376: POOL}) + [(TOKEN + 8, dword(start) + dword(end)), (TOKEN + 28, bytes([flag])),
                 (CTX + 1204, word(indent)), (BUF + 0x700, dword(0) + dword(0xBEEF))],
                 stubs={0x3D780: Stub(ret=(BUF + 0x700) if found else 0, args=1, view=lambda m, a: (a[0],)), 0x3D2D4: PUT, 0x680CC: Stub(ret=9, args=2, view=lambda m, a: (a[0] - POOL, a[1] - POOL if a[1] >= POOL else a[1]))},
                 note="a command name prints its help; else indent and marker spaces, then the flagged or given text"))

# ---- 0x41c18, 0x41d8c, 0x41e58: debug mode and its register sets
STATUS = lambda v: Stub(ret=v, args=0)
LOCALN = lambda *v: Stub(ret=list(v), args=0)
NODE_BLOCKS = {n: LOCAL + (n << 33) + 208 for n in NODES}
TBL, STR = BUF + 0x3800, BUF + 0x3900
GPS = {-29048: POOL, -29040: BUF + 0x3A00, -29032: POOL, -29024: BUF + 0x3B00, -32688: BUF + 0x3C00}


def records(n_ptr, magic=0x58464552, p48=BUF + 0x10, p56=BUF + 0x20, p44=5, zero=()):
    """The record each node's block points to: fields at +0, +44, +48 and +56."""
    dev = {}
    init = []
    for n, rec in NODES.items():
        dev[NODE_BLOCKS[n]] = 0 if n in zero else rec
        init.append((rec, word(magic) + b"\0" * 40 + word(p44) + dword(p48) + dword(p56)))
    return dev, init


FOUND = Stub(ret=[-1, 7], args=4, view=lambda m, a: tuple(a))
for i, (status, nodes, zero, hits, p48, note) in enumerate((
        (0x2000, [1, 1, 2, 3, 4], (), [7], BUF + 0x10, "chain complete: the local lookup answers"),
        (0x2000, [1, 1, 2, 3, 4], (), [-1], BUF + 0x10, "local lookup fails: the built-in table"),
        (0, [1, 1, 2, 3, 4], (), [7], BUF + 0x10, "debug mode off: the built-in table"),
        (0x2000, [1, 1, 2, 3, 4], (1,), [7], BUF + 0x10, "no record for the first node: the built-in table"),
        (0x2000, [1, 1, 2, 3, 4], (), [7], 0, "no table pointer in the record: the built-in table"),
        (0x2001, [2, 2, 3, 4, 1], (), [3], BUF + 0x10, "other nodes for each field"),
        (0x2000, [2, 3, 3, 3, 3], (4,), [-1, 7], BUF + 0x10, "the fields' nodes may differ"))):
    dev, init = records(0, p48=p48, zero=zero)
    add(Scenario(name="monitor_h6.find_debug_symbol.%d" % i, function=0x41C18, args=(BUF + 0x40,), ram=RAM, regs={"gp": GP}, ret_bits=64,
                 init=gp(GPS) + init + [(GPS[-29040] + 24888, word(9))], dev=dev, dev_default=lambda m, a, w: mix(6, a, w),
                 stubs={0x3A20: STATUS(status), 0x6B5D0: LOCALN(*nodes), 0x3D69C: Stub(ret=hits, args=4)}, note=note))

for i, which in enumerate((0, 1, 2, 3, 0x1FE, 0x1FF, 0x200, 0x201, M64, 0x8000_0000_0000_0000, 1 << 32)):
    add(Scenario(name="monitor_h6.select_register_set.%d" % i, function=0x41D8C, args=(which, BUF + 0x40), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=gp(GPS) + [(GPS[-32688], dword(3 if i % 2 else 0x21))], out=[(BUF + 0x40, 64)],
                 stubs={0x680CC: Stub(ret=0, args=2, view=pool), 0x3A20: STATUS(0x2000 + i), 0x3A14: Stub(ret=0, args=1), 0x6B5D0: LOCALN(2)},
                 note="below 512 the argument names node and set; else the local node and the word at the global slot"))

for i, (status, node, zero, magic, p48, note) in enumerate((
        (0, 1, (), 0x58464552, BUF + 0x10, "chain complete: debug mode on"),
        (0x2000, 1, (), 0x58464552, BUF + 0x10, "already on: the refusal"),
        (0, 1, (1,), 0x58464552, BUF + 0x10, "no record: the refusal"),
        (0, 1, (), 0x58464553, BUF + 0x10, "wrong magic: the refusal"),
        (0, 1, (), 0x58464552, 0, "no pointer at +48: the refusal"),
        (0x4000, 2, (), 0x58464552, BUF + 0x10, "other bits of the status word are kept"))):
    dev, init = records(0, magic=magic, p48=p48, zero=zero)
    add(Scenario(name="monitor_h6.enable_debug_mode.%d" % i, function=0x41E58, args=(0,), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=gp(GPS) + init + [(GPS[-29024] + 23720, dword(POOL + 0x10)), (GPS[-29024] + 23728, dword(POOL + 0x20))], dev=dev,
                 dev_default=lambda m, a, w: mix(7, a, w),
                 stubs={0x3A20: STATUS(status), 0x3A14: Stub(ret=0, args=1), 0x6B5D0: LOCALN(node), 0x680CC: Stub(ret=0, args=1, view=pool)}, note=note))

# ---- 0x4382c: parse a line and run it
for i, (parsed, count, line, length) in enumerate(((3, 0, BUF + 0x700, 5), (0, 64, BUF + 0x700, 6), (0, 0, BUF + 0x700, 7), (0, 63, 0, 0),
                                                    (M64, 64, BUF + 0x710, 9))):
    add(Scenario(name="monitor_h6.run_command_line.%d" % i, function=0x4382C, args=(CTX, line, length), ram=RAM, regs={"gp": GP}, ret_bits=64,
                 init=gp({-29056: POOL}) + [(CTX + 1056, word(count)), (CTX + 16, dword(M64) + dword(M64)), (CTX + 1200, word(0xFFFF))],
                 out=[(CTX, 0x4C0)],
                 stubs={0x41B60: Stub(ret=0, args=2, view=lambda m, a: (a[1],)), 0x3EE40: Stub(ret=parsed, args=3, view=lambda m, a: (a[1], a[2])),
                        0x3ED60: Stub(ret=11, args=3, view=lambda m, a: (a[0] - POOL, a[2])), 0x3E94C: Stub(ret=[0, -1][i % 2], args=2)},
                 note="a failed parse answers its status; a full script goes to the report; else the script runs"))
