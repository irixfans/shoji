"""Package ip35-memory-r7 of the IP35 PROM rebuild: the memory test's pattern passes, the go command, the I/O space and cached memory
descriptions in ip35/prom/src/memory.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Every callee is a stub except the string compare of the go command, which runs as SGI's code on both sides.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word
from scenarios_ip35_memory1 import view

POOL = 0xC000_0000_1FC7_6FA8
ENV_POOL = POOL - 0x8000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def on_stack(x):
    return STACK_TOP - STACK_SIZE <= x < STACK_TOP


def text_at(m, p, n=64):
    """The NUL-ended text at `p`, for a pointer into the stack or the image."""
    return bytes(m.model.read(p, n)).split(b"\0")[0]


# ---- 0x3288c: the pattern passes over a range
PASSES = {0x10DF8: 0, 0x10C50: 0, 0x10784: 0, 0x105F8: 0, 0x1029C: 0}


def pass_sequence(mode):
    """The pass routines in the order SGI's code calls them: a plain mode leaves out the first pass, the 0xC3/0x3C pair and the address series."""
    full = mode != 0
    seq = [0x10DF8] if full else []
    seq += [0x10C50, 0x10784, 0x10C50, 0x10784]
    seq += [0x10C50, 0x10784, 0x10C50, 0x10784] if full else []
    seq += [0x105F8, 0x1029C]
    seq += [0x105F8, 0x1029C] if full else []
    return seq


def pass_stubs(mode, fail, bad, good):
    """Stubs for the pass routines, the call at position `fail` of the sequence (None for none) returning `bad`, the rest `good`."""
    seq = pass_sequence(mode)
    out = {}
    for fn in PASSES:
        rets = [bad if i == fail else good for i, f in enumerate(seq) if f == fn]
        if rets:
            out[fn] = Stub(ret=rets, args=7, view=view)
    return out


r = random.Random(3288)
STARTS = [0, 0x1_2345_6000, 0x7F << 33, (0x7F << 33) + 0x1000, 0x3_8000_0000, (5 << 33) | 0x8000, M64, 1 << 63]
NS = [0, 4, M64, 0xFFFF_FFFF_8000_0000, 0x1_0000_0001]
i = 0
for mode in (0, 1, 2, 3, 0x1_0000_0002, M64):
    seq = pass_sequence(mode)
    fails = [None] + (list(range(len(seq))) if mode != 2 and mode in (0, 1) else [0, len(seq) - 1] if mode != 2 else [])
    for fail in fails:
        start = STARTS[i % len(STARTS)]
        n = NS[i % len(NS)]
        bad = [-1, 1 << 63, M64 - 5][i % 3]
        good = [0, 7, 1 << 62][i % 3]
        stubs = {0x55B34: Stub(ret=0, args=2, view=view), 0x67D4C: Stub(ret=0, args=1)}
        stubs.update(pass_stubs(mode, fail, bad, good) if mode != 2 else {})
        add(Scenario(name="memory.test_memory_range.%d" % i, function=0x3288C, args=(start, start + 0x2000, mode, BUF + 0x40, n), ram=RAM, stubs=stubs,
                     note="the node words read, each pass announced and run, the first failing pass stopping the run with -1; mode 2 runs none; the node words read again"))
        i += 1

# ---- 0x354c0: the go command
ARGS = BUF + 0x100
FLAGREC = BUF + 0x300


def pop_text(text):
    def f(m, a):
        m.model.write(a[1], text + b"\0")
        return 0
    return f


def go_print_view(m, a):
    if a[0] == POOL + 5640:
        return (a[0], text_at(m, a[1]))
    return (a[0],)


r = random.Random(354)
TEXTS = [b"dex", b"unc", b"cac", b"hell", b"", b"x", b"dexx", b"de", b"UNC", b"cacx", b"hello", b"unc cac"]
FLAGS = [0, 1, 0xFFFF_FFFF, 1 << 32, (1 << 32) | 5]
i = 0
for text in TEXTS:
    for flag in FLAGS[:3] if text not in (b"dex", b"unc", b"cac") else FLAGS:
        f0 = [r.getrandbits(64) for _ in range(6)]
        add(Scenario(name="memory.go_command.%d" % i, function=0x354C0, args=(ARGS,), ram=RAM, real=(0x667F0, 0x41FB8), ret_bits=0,
                     init=[(ARGS + 8, dword(FLAGREC)), (FLAGREC, word(flag) + word(r.getrandbits(32)))],
                     stubs={0x3C7A4: Stub(ret=pop_text(text), args=2, view=lambda m, a: (a[0],)),
                            0x5608: Stub(ret=0, args=3, view=lambda m, a: (a[0], a[1], a[2])),
                            0x680CC: Stub(ret=0, args=2, view=go_print_view),
                            0x68964: Stub(ret=0, args=0), 0x642B8: Stub(ret=0, args=0),
                            0x3A20: Stub(ret=f0, args=0),
                            0x353E8: Stub(ret=0, args=1), 0x65204: Stub(ret=0, args=1), 0x35240: Stub(ret=0, args=1)},
                     note="dex reports the request; a non-zero low word of the record refuses to go on; unc and cac initialize memory with the mode bits of $f0 and report; hell runs 0x642b8; the rest is unknown"))
        i += 1
# a mode word with only one of the two $f0 bits set picks each bit of the mode
for j, (a, b) in enumerate([(1 << 49, 0), (0, 1 << 48), (1 << 49, 1 << 48), (M64 ^ (1 << 49), M64 ^ (1 << 48)), (0, 0)]):
    f0 = [a, b] * 3
    add(Scenario(name="memory.go_command.mode.%d" % j, function=0x354C0, args=(ARGS,), ram=RAM, real=(0x667F0, 0x41FB8), ret_bits=0,
                 init=[(ARGS + 8, dword(FLAGREC)), (FLAGREC, word(0))],
                 stubs={0x3C7A4: Stub(ret=pop_text(b"cac"), args=2, view=lambda m, a: (a[0],)),
                        0x5608: Stub(ret=0, args=3, view=lambda m, a: (a[0], a[1], a[2])), 0x680CC: Stub(ret=0, args=2, view=go_print_view),
                        0x68964: Stub(ret=0, args=0), 0x642B8: Stub(ret=0, args=0), 0x3A20: Stub(ret=f0, args=0),
                        0x353E8: Stub(ret=0, args=1), 0x65204: Stub(ret=0, args=1), 0x35240: Stub(ret=0, args=1)},
                 note="bit 49 of the first $f0 read and bit 48 of the second make bits 0 and 1 of the mode handed to the three initializers"))

# ---- 0x3abf8: the I/O space description
TABLE = BUF + 0x2000
PRINT_PTR = 0xC000_0000_1FC6_80CC
GP_SLOTS = [(GP - 31392, dword(PRINT_PTR)), (GP - 31400, dword(POOL)), (GP - 30688, dword(0xC000_0000_1FC4_F89C)),
            (GP - 30672, dword(0xC000_0000_1FC3_A71C)), (GP - 30680, dword(0xC000_0000_1FC6_D1C8))]


def io_print_view(m, a):
    if a[0] in (POOL + 2952, POOL + 3136):
        return (a[0], a[1])
    return (a[0],)


def find_board(result):
    def f(m, a):
        m.model.write(a[1], dword(0x1111))
        m.model.write(a[2], dword(TABLE))
        return result
    return f


def io_scenario(name, node, addr_low, flags, half, wordv, byte, found=0, note=""):
    """The entry of widget `addr_low >> 24` in a table at TABLE: its flags, half word and word; the byte read at the address they form."""
    addr = (node << 33) | addr_low
    idx = (addr >> 24) & 0xFF
    init = [(TABLE + 8 * idx - 8, (half & 0xFFFF).to_bytes(2, "big") + bytes([flags]) + b"\0" + word(wordv & 0xFFFFFFFF))]
    at = ((((wordv & 0xFFFFFFFF) - ((wordv & 0x80000000) << 1)) + ((half & 0xFFFF) - ((half & 0x8000) << 1) << 33)) & 0xFF_FFFF_FFFF) | 0x9600_0000_0000_0000
    return add(Scenario(name=name, function=0x3ABF8, args=(addr,), ram=RAM, regs={"gp": GP}, ret_bits=0, init=GP_SLOTS + init,
                        dev_default=lambda m, a, w: byte if a == at + 5 else 0xEE,
                        stubs={0x680CC: Stub(ret=0, args=2, view=io_print_view), 0x4F89C: Stub(ret=find_board(found), args=3, view=lambda m, a: (a[0],)),
                               0x3A71C: Stub(ret=0, args=1)}, note=note))


NODES = [0, 1, 0x7F, 0x45]
LOWS = [0x0100_0000, 0x0200_1234, 0x0F00_0000, 0x1000_0000, 0x1500_0000, 0x1F00_00FF]
n = 0
for low in LOWS:
    for flags, found in [(0x4, 0), (0x5, 0), (0x3, 0), (0x6, 0), (0x0, 0), (0x1, 0), (0x7, 0), (0x4, -1), (0x5, 5)]:
        io_scenario("memory.describe_io_address.flags.%d" % n, NODES[n % 4], low, flags, 0x12, 0x3000, 33, found,
                    "the heading and widget; a failed lookup, an unusable port (bit 2 clear), a hub (bit 1) or a board (bit 0) as the entry's flags say")
        n += 1
for k, low in enumerate([0x2000_0000, 0x4000_0000, 0x8000_0000, 0xE000_0000, 0x6123_4567, 0xA000_0000]):
    io_scenario("memory.describe_io_address.big.%d" % k, NODES[k % 4], low, 0x5, 0, 0, 33, 0, "bits 31:29 not zero: big window text and nothing else")
BYTES = list(range(30, 46)) + [79, 80, 81, 95, 96, 104, 105, 106, 111, 112, 113, 129, 130, 131, 132, 133, 0, 255, 0xF0, 0x5A]
HALVES = [0, 0x12, 0x7FFF, 0x8000, 0xFFFF, 0x40]
WORDS = [0, 0x3000, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0x1234_5678]
for k, b in enumerate(BYTES):
    io_scenario("memory.describe_io_address.board.%d" % k, NODES[k % 4], LOWS[k % len(LOWS)], 0x5, HALVES[k % 6], WORDS[(k // 2) % 6], b, 0,
                "the byte at offset 5 of the address from the entry's half word (bits 40:33) and word picks the board text; the first three add the address space")

# ---- 0x3b130: the cached memory description
GP3 = [(GP - 31400, dword(POOL)), (GP - 31376, dword(ENV_POOL)), (GP - 31392, dword(0xC000_0000_1FC6_80CC)), (GP - 30648, dword(0xC000_0000_1FC3_AB28)),
       (GP - 30640, dword(0xC000_0000_1FC6_97EC)), (GP - 30632, dword(0xC000_0000_1FC6_7518))]


def dimm_stub(m, a):
    m.model.write(a[0], b"DIMM%d\0" % (a[1] & 7))
    return 0


def module_stub(text):
    def f(m, a):
        m.model.write(a[2], text + b"\0")
        return 0
    return f


def cached_print_view(m, a):
    return (a[0], a[1], a[2], a[3], a[4], text_at(m, a[5]))


def cached_view3(m, a):
    return (a[0] if not on_stack(a[0]) else "stack", a[1], a[2])


r = random.Random(3130)
n = 0
for addr in [0, 0x2_0000_0123, (0x45 << 33) | 0x1234, (0x7F << 33) | 0x1_FFFF_FFF8, M64, 1 << 63, (3 << 33) | 0x8000_0000, 0x1_2345_6789]:
    for cached, bit in [(0, 0), (1, 5), (2, M64), (M64, 63), (1 << 32, 1 << 63), (0, 0x7FFF_FFFF)]:
        text = [b"0", b"12", b"7", b"-3", b"x9"][r.randrange(5)]
        add(Scenario(name="memory.describe_cached_memory.%d" % n, function=0x3B130, args=(addr, cached, bit), ram=RAM, regs={"gp": GP}, ret_bits=0, init=GP3,
                     stubs={0x3AB28: Stub(ret=dimm_stub, args=3, view=cached_view3),
                            0x697EC: Stub(ret=module_stub(text), args=5, view=lambda m, a: (a[0], a[1], a[3], a[4])),
                            0x67518: Stub(ret=lambda m, a: len(text_at(m, a[0])) * 11 + 1, args=1, view=lambda m, a: (text_at(m, a[0]),)),
                            0x680CC: Stub(ret=0, args=6, view=cached_print_view)},
                     note="the DIMM name of the bit, the LastModule variable of the node, then the report with UN added when the flag is zero"))
        n += 1
