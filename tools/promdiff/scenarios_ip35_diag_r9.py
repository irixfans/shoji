"""Package ip35-diag-r9 of the IP35 PROM rebuild: six diagnostics routines in ip35/prom/src/diag.rs (0x32264, 0x454f4,
0x455d4, 0x456a0, 0x62750, 0x6967c).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count (none
of them runs before a timed wait). Callees are stubs, except the string copy and compare; a stack address is shown as
the text it holds or as "stk", because the two frames differ by design.
"""
from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

POOL = 0xC000_0000_1FC7_6FA8
POOL_LOW = 0xC000_0000_1FC6_EFA8
DIR = 0x9000_0001_C000_0000
MARK_REG = 0x9200_0000_0100_0020
SAVED = 0xA5A5_0000_0000_0001


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def stk(x):
    return "stk" if STACK_TOP - STACK_SIZE <= x <= STACK_TOP else x


def cstr(m, a, n=64):
    raw = bytes(m.model.read(a, n))
    return raw.split(b"\0")[0]


def gp_table(slots):
    return [(GP + k, dword(v)) for k, v in slots.items()]


# ---- 0x454f4: the serial DMA setup
CHIP = BUF + 0x40
for i, (ring, nib, fill) in enumerate([(0, 0, 0), (M64, 0xF, 0xFF), (0x1234_5678_9ABC_DEF0, 0x5, 0xA5), (1 << 31, 0xFFFF_FFFF_FFFF_FF03, 0x11),
                                       (0x0000_7FFF_FFFF_F000, 0x1_0000_0009, 0x77)]):
    regs, rec = BUF + 0x1000, BUF + 0x3000
    add(Scenario(name="diag_r9.init_serial_dma_rings.%d" % i, function=0x454F4, args=(regs, rec, ring), ram=RAM, ret_bits=0, regs={"gp": GP},
                 init=[(regs, bytes([fill]) * 0x400), (rec, bytes([fill ^ 0xFF]) * 0x100), (CHIP, dword(nib))] + gp_table({-32064: CHIP}),
                 out=[(regs, 0x400), (rec, 0x100)],
                 note="the two ring words from the base and the base plus 4096 with bit 31, the port words, the interrupt words and the record word from bits 47:31 and the low nibble"))

# ---- 0x455d4: the four port resets around a 2 microsecond wait
for i, fill in enumerate((0, 0xFF, 0xA5, 0x3C)):
    regs = BUF + 0x2000
    add(Scenario(name="diag_r9.pulse_serial_port_resets.%d" % i, function=0x455D4, args=(regs + 0x10 * i,), ram=RAM, ret_bits=0,
                 init=[(regs, bytes([fill]) * 0x400)], out=[(regs + 0x10 * i + 0x300, 0x80)],
                 stubs={0x6B79C: Stub(ret=0, args=1)},
                 note="0x80000000 in the four control words, the wait for 2, then 1 in each; the other words kept"))

# ---- 0x456a0: a bump allocation from the local node's heap
HEAP = BUF + 0x100
G_HEAP = {-29000: HEAP, -32056: 0, -32520: 0, -29016: POOL_LOW + 0x1000}


def alloc_case(name, size, nxt, low, high, node):
    g = dict(G_HEAP)
    g[-32056], g[-32520] = low, high
    add(Scenario(name="diag_r9.alloc_local_heap." + name, function=0x456A0, args=(size,), ram=RAM, regs={"gp": GP},
                 init=[(HEAP + 128, dword(nxt))] + gp_table(g), out=[(HEAP, 256)],
                 stubs={0x6B5D0: Stub(ret=node, args=0), 0x680CC: Stub(ret=0, args=2)},
                 note="the address from the offset, the node and the 0xa8 window, the offset moved on; 0 when the offset is below the start or the end would pass the limit"))


alloc_case("ok", 0x40, 0x1000, 0x1000, 0x100000, 3)
alloc_case("below_start", 0x40, 0xFFF, 0x1000, 0x100000, 3)
alloc_case("past_end", 0x40, 0x1000, 0x1000, 0x103F, 3)
alloc_case("exact_end", 0x40, 0x1000, 0x1000, 0x1040, 0)
alloc_case("high_offset_bits", 8, 0x1234_5678_9ABC_DEF0, 0, M64, 0x7F)
alloc_case("size_wraps", M64 - 7, 0x10, 0x10, 0x100, 1)
alloc_case("empty_start", 0, 0, 1, 0x100, 2)

# ---- 0x62750 and 0x6967c: the failure reports, with the string copy and compare run for real
NAMES = BUF + 0x2000
TEXTS = BUF + 0x2200


def fmt_view(m, a):
    f = a[0] - POOL
    if f == 32344:
        return (f, cstr(m, a[1]), a[2], a[3])
    if f == 32264:
        return (f, cstr(m, a[1]), cstr(m, a[2]))
    return (f, cstr(m, a[1]), a[2], cstr(m, a[3]))


for i, (name, ident, slice_) in enumerate([(b"hub", 0x1234, 7), (b"hubtest", 0xFFFF_8123, 0x8000_0001), (b"hubxxxxxxxxxxxxxxxxxxxx", 0x7FFF, M64),
                                           (b"hu", 5, 5), (b"HUB", 5, 5), (b"memtest", 0, 0), (b"", 1, 2), (b"hub\0hub", 0x10000, 0xFFFF_FFFF_0000_0004)]):
    add(Scenario(name="diag_r9.report_hub_test_failure.%d" % i, function=0x62750, args=(NAMES, ident, slice_), ram=RAM, ret_bits=0,
                 init=[(NAMES, name + b"\0" + b"\xEE" * 16)], real=(0x45208, 0x41FB8),
                 stubs={0x680CC: Stub(ret=0, args=4, view=fmt_view)},
                 note="the name copied to 14 characters; the report only when its first three are hub, with the id as a halfword and the slice as a word"))

for i, (name, code, text) in enumerate([(b"dirtest", 44, b"stuck at 1"), (b"memtest12345678901234", M64, b"caught fatal exception"),
                                        (b"", 0, b""), (b"exactly14chars!", 43, b"x" * 26), (b"n", 0x1_0000_0000, b"y" * 40)]):
    add(Scenario(name="diag_r9.report_test_failure.%d" % i, function=0x6967C, args=(NAMES, code, TEXTS), ram=RAM, ret_bits=0,
                 init=[(NAMES, name + b"\0" + b"\xEE" * 40), (TEXTS, text + b"\0" + b"\xEE" * 40)], real=(0x45208,),
                 stubs={0x680CC: Stub(ret=0, args=4, view=fmt_view)},
                 note="the name and text as given, then the name cut to 14 characters, the code and the text cut to 26"))


# ---- 0x32264: the directory and memory data tests
ARGN = {19432: 1, 19472: 1, 19512: 1, 19544: 2, 19608: 3, 19656: 3, 19728: 2, 19800: 1, 19824: 3, 19880: 3}


def print_view(m, a):
    n = ARGN[a[0] - POOL]
    return tuple([a[0] - POOL] + [cstr(m, x) if n == 3 and k == 2 and a[0] - POOL == 19608 else x for k, x in enumerate(a[1:n], 1)])


def words_view(m, a):
    return (a[0],) + tuple(int.from_bytes(m.model.read(a[1] + 8 * k, 8), "big") for k in range(9))


def gather(m, a):
    if a[1]:
        m.model.write(a[1], b"".join(dword(0xAB00 + a[0] * 16 + k) for k in range(9)))
    return 0


def gather_view(m, a):
    return (a[0], stk(a[1]))


def report_view(m, a):
    rec = a[0]
    return tuple(int.from_bytes(m.model.read(rec + 8 * k, 8), "big") for k in (0, 1, 5, 6)) + (a[1], a[2])


def cause_view(m, a):
    m.model.write(a[1], b"CAUSE" + bytes([48 + a[0] % 10]) + b"\0")
    return 0


def guard(fails):
    def f(m, a):
        n = m.state.get("guard", 0) + 1
        m.state["guard"] = n
        m.model.write(a[1], dword(SAVED + n))
        return fails[min(n, len(fails)) - 1]
    return f


def test_case(name, wide, verbose, addr, flag439=0, fails=(0, 0), dir_reads=(0, 0), mem_reads=(0, 0), r30e80=(0,), r30df8=(0,)):
    node = (addr >> 33) & 0x7F
    x = addr >> 3
    node_bits = addr & (0x7F << 33)
    first = DIR | node_bits | (x & 0x3FFF_FFF0)
    dev = {first: list(dir_reads), addr: list(mem_reads)}
    add(Scenario(name="diag_r9.test_directory_and_memory_bits." + name, function=0x32264, args=(wide, addr, verbose), dev=dev,
                 stubs={0x55B34: Stub(ret=gather, args=2, view=gather_view), 0x439B8: Stub(ret=flag439, args=2, view=words_view),
                        0x313DC: Stub(ret=0, args=2, view=words_view), 0x680CC: Stub(ret=0, args=3, view=print_view),
                        0x6B934: Stub(ret=guard(list(fails)), args=2, view=lambda m, a: (a[1] - a[0],)), 0x6B99C: Stub(ret=0, args=1),
                        0x3C40: Stub(ret=0x1234_5678_0000_0400, args=1), 0x31264: Stub(ret=cause_view, args=2, view=gather_view),
                        0x6967C: Stub(ret=0, args=3), 0x30F0C: Stub(ret=0, args=3, view=report_view),
                        0x30E80: Stub(ret=list(r30e80), args=2), 0x30DF8: Stub(ret=list(r30df8), args=1)},
                 note="the directory words at the address's node, then the memory word: what each stuck bit and fault reports"))


A0 = 0x9200_0000_0000_1000
A1 = (0x45 << 33) | 0x9200_0000_0002_3458
test_case("clean_narrow", 0, 0, A0)
test_case("clean_wide_verbose", 1, 1, A1)
test_case("clean_verbose_narrow", 0, 1, A1 | (0x7F << 33))
test_case("node_errors", 1, 0, A0, flag439=2)
test_case("node_errors_verbose", 0, 1, A1, flag439=1)
test_case("dir_exception", 0, 1, A0, fails=(1, 0))
test_case("dir_exception_node_errors", 1, 0, A1, flag439=3, fails=(M64, 0))
test_case("dir_stuck_at_1_narrow", 0, 0, A0, dir_reads=(0x10, 0xFFFF_FFFF))
test_case("dir_stuck_at_1_wide", 1, 0, A1, dir_reads=(1 << 63, M64))
test_case("dir_high_bits_ignored_narrow", 0, 0, A1, dir_reads=(0xFFFF_FFFF_0000_0000, 0xABCD_EF12_FFFF_FFFF))
test_case("dir_stuck_at_0_narrow", 0, 1, A0, dir_reads=(0, 0xFFFF_FFFE))
test_case("dir_stuck_at_0_wide", 1, 0, A1, dir_reads=(0, 0xFFFF_FFFF))
test_case("dir_both_stuck", 1, 1, A0, dir_reads=(5, 6))
test_case("second_exception", 0, 0, A0, fails=(0, 1))
test_case("second_exception_wide", 1, 1, A1, fails=(0, M64))
test_case("mem_stuck_at_1", 0, 0, A0, mem_reads=(0x55, M64))
test_case("mem_stuck_at_0", 1, 1, A1, mem_reads=(0, 0x1_0000_0000))
test_case("mem_both_stuck", 0, 0, A1, mem_reads=(3, 7))
test_case("mem_errors_or", 1, 0, A0, r30e80=(M64, 0), r30df8=(0, M64))
test_case("mem_errors_values", 0, 0, A0, r30e80=(0, 0x10), r30df8=(0x20, 0))
test_case("everything", 1, 1, A1, flag439=4, dir_reads=(9, 8), mem_reads=(1, 2), r30e80=(0, M64), r30df8=(M64, 0))
