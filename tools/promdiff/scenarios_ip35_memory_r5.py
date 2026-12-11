"""Package memory-r5 of the IP35 PROM rebuild: the memory pattern run, the memory configuration report and the memory failure report in ip35/prom/src/memory.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Every callee is a stub except the byte search that the configuration report is checked against end to end.
"""
import itertools
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword
from scenarios_ip35_memory1 import REC, r64, view


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


POOL = 0xC000_0000_1FC7_6FA8
ENV_POOL = POOL - 0x8000
NODE_MODE = 0x9200_0000_01FC_0000
NODE_BANK = 0x9200_0000_01F8_0008

# ---- 0x1113c: the pattern run; the helper stubs fail at the call numbered `fail_at`
HELPERS = (0x10DF8, 0x10C50, 0x10784, 0x105F8, 0x1029C)


def failing(fail_at, code):
    def f(m, a):
        n = m.state.get("calls", 0)
        m.state["calls"] = n + 1
        return code if n == fail_at else 0
    return f


for i, (wide, verbose, fail_at, code, node, mode, mx) in enumerate(
        list(itertools.product((0, 1, 9), (0, 1, 7), (None, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12), (-1,), (0, 5), (0, M64), (9,)))
        + [(1, 1, 3, -5, 0x7F, 1, 0), (0, 0, 2, 1 << 63, 3, 0, -1), (1, 1, 6, 1, 3, 0, 4), (0, 1, 7, 0, 3, 3, 4)]):
    for verb2 in ((verbose,) if verbose != 7 else (2,)):
        start = (node << 33) | 0x1000 | (0x9000 << 48 if i & 1 else 0)
        st = {h: Stub(ret=failing(fail_at, code), args=7, view=view) for h in HELPERS}
        st[0x67D4C] = Stub(ret=0, args=1, view=view)
        st[0x55B34] = Stub(ret=0, args=2, view=view)
        reg = NODE_MODE + (node << 33)
        add(Scenario(name="memory_r5.run_memory_patterns.%d" % i, function=0x1113C, args=(wide, start, start + 0x2000, verb2, REC, mx), ram=RAM, dev={reg: [mode, mode]}, stubs=st,
                     note="the node's registers cleared, bit 1 of its mode register set, then each logged fill and check in order with a 64-bit or 32-bit mask; the first negative result ends the run with -1; 2 only clears"))

# ---- 0x18830: the memory configuration report
r = random.Random(18830)


def env_stub(sizes, reasons, mask):
    def f(m, a):
        text = {ENV_POOL + 11384: sizes, ENV_POOL + 11416: reasons, ENV_POOL + 1704: mask}.get(a[1])
        if text is not None:
            m.model.write(a[2], text.encode() + b"\0")
        return 0
    return f


# How many arguments follow each format string: the stub logs a register the call did not set otherwise.
FMT_ARGS = {11720: 1, 11752: 3, 11800: 1, 11832: 0, 19936: 2, 20024: 0, 20056: 2, 20080: 1, 20104: 1, 20128: 1, 20152: 1, 20176: 1, 20200: 1, 20224: 1}


def fmt_view(m, a):
    return view(m, a[:1 + FMT_ARGS[a[0] - POOL]])


def find_row(m, a):
    return 0x7DC30 + (a[0] & 0xFF)


for i in range(90):
    node = r.choice((0, 1, 5, 0x7F, 0x8000 + 3))
    word = r64(r)
    if i % 5 == 0:
        word &= ~(0xF0F0F0F0 & 0xFFFF_FFFF)
    if i % 7 == 0:
        word = 0x0000_0000_1111_1111 | (r.getrandbits(2) << 32)
    sizes = "".join(r.choice("0123456789") for _ in range(8))
    reasons = "".join(r.choice("0123") for _ in range(8))
    mask = r.choice(("", "0", "7", "135", "01234567", "2", "x"))
    which = r.choice((0, 1))
    reg = NODE_BANK + ((node & 0x7FFF) << 33)
    add(Scenario(name="memory_r5.print_memory_config.%d" % i, function=0x18830, args=(BUF + 0x200, which), ram=RAM,
                 dev={reg: [word, word ^ (r.getrandbits(2) << 32)] + [word ^ (r.getrandbits(2) << 32) for _ in range(7)]}, real=(0x57264,),
                 stubs={0x3D28C: Stub(ret=node, args=1), 0x6B5D0: Stub(ret=node, args=0), 0x697EC: Stub(ret=env_stub(sizes, reasons, mask), args=5, view=view),
                        0x680CC: Stub(ret=0, args=4, view=fmt_view), 0x69728: Stub(ret=find_row, args=1)},
                 note="the node from the argument or this one, the three variables read, then eight banks: size from the register or the variable, disabled when masked or absent with the reason, else enabled"))

# ---- 0x30f0c: the memory failure report
r = random.Random(30)
ONES = [1 << b for b in (0, 5, 63)]


def popcount_stub(m, a):
    return bin(a[0]).count("1")


def lowest(m, a):
    v = a[0]
    return (v & -v).bit_length() - 1 if v else 64


for i in range(120):
    show, caught = r.choice((0, 1)), r.choice((0, 1))
    node = r.choice((0, 3, 0x7F))
    top = r.choice((0x9000_0000_0000_0000, 0xA800_0000_0000_0000, 0x9200_0000_0000_0000))
    addr = top | (node << 33) | r.getrandbits(30)
    mask = r.choice((0, M64, M64, 0xFFFF_FFFF, 0xF0, r64(r)))
    expected = r64(r)
    kind = r.choice(("same", "bit", "bits", "bit", "none"))
    actual = {"same": expected, "bit": expected ^ r.choice(ONES), "bits": expected ^ r64(r), "none": r64(r)}[kind]
    again = r.choice((actual, expected, expected ^ r.choice(ONES), r64(r)))
    swap = r.choice((0, 1, 0xFFFF_FFFF_FFFF_FFFE, 3))
    add(Scenario(name="memory_r5.report_memory_failure.%d" % i, function=0x30F0C, args=(REC, show, caught), ram=RAM,
                 init=[(REC, b"".join(dword(w) for w in (addr, mask, expected, actual, again)))],
                 dev={NODE_MODE + (node << 33): [swap, swap], NODE_BANK + (node << 33): [r64(r), r64(r)]},
                 stubs={0x6B5D0: Stub(ret=r.choice((0, node, 9)), args=0), 0x680CC: Stub(ret=0, args=4, view=fmt_view), 0x439B8: Stub(ret=r.choice((0, 1)), args=2, view=view),
                        0x313DC: Stub(ret=0, args=2, view=view), 0x3C40: Stub(ret=r64(r, 32), args=1), 0x31264: Stub(ret=0, args=2, view=view),
                        0x38D8: Stub(ret=popcount_stub, args=1), 0x38FC: Stub(ret=lowest, args=2), 0x1013C: Stub(ret=0, args=2, view=view),
                        0x101B0: Stub(ret=0, args=3, view=view), 0x3AB28: Stub(ret=0, args=3, view=view)},
                 ret_bits=0, note="the heading, the hub's errors, the Cause register, each word that differs under the mask, a single wrong bit's module name chosen by the address and the swap bit, and the reread"))
