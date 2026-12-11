"""Package ip35-error_report-r5 of the IP35 PROM rebuild: five more error report routines in ip35/prom/src/error_report.rs
(0x79dc, 0x7d14, 0x9f9c, 0xa52c, 0xb878).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Every
callee is a stub. The printer's argument registers past a text's conversions hold stale values in SGI's code, so the view
logs only the arguments a text takes.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, COUNTER, M64, RAM, dword, word

TEXTS = 0xC000_0000_1FC7_EFA8
PRINT = 0xAC34
PRINTF = 0x680CC
XBOW_REGS = 0x6A04
# How many arguments of the printer each text takes, counting the level and the text (offsets from TEXTS).
TAKES = {18208: 3, 18248: 3, 18280: 3, 18312: 4, 18344: 2, 18376: 4, 11808: 3,
         17744: 3, 17784: 3, 17832: 3, 17864: 4, 17904: 4, 17936: 3, 17960: 2, 17976: 2, 18000: 3, 18048: 4, 18096: 3,
         18136: 3, 18184: 3,
         11552: 3, 11576: 3, 11608: 3, 11648: 3, 11688: 3, 11728: 3,
         19608: 4}
PRINTF_TAKES = {18416: 2, 18456: 1}


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def print_view(m, a):
    return a[:TAKES[a[1] - TEXTS]]


def printf_view(m, a):
    return a[:PRINTF_TAKES[a[0] - TEXTS]]


def print_stub():
    return Stub(ret=0, args=8, view=print_view)


REC = BUF + 0x1000
CFG = BUF + 0x3000
rnd = random.Random(0x79DC)


def r64():
    return rnd.getrandbits(64)


# ---- 0x79dc: the error register at +8 and its cause bits at +16
for i in range(16 * 5):
    src = i % 16
    w = (r64() & ~0xF00) | (src << 8) | (1 << 12)
    causes = [0, M64, r64(), 0x5555_5555_5555_5555, 1 << (i % 16)][i // 16 % 5]
    if i % 16 == 3:
        w &= ~(1 << 12)
    add(Scenario(name="error_report.report_xbow_error_register.%d" % i, function=0x79DC, args=(REC,), ram=RAM, ret_bits=0,
                 init=[(REC + 8, dword(w)), (REC + 16, dword(causes))],
                 stubs={PRINT: print_stub(), PRINTF: Stub(ret=0, args=2, view=printf_view)},
                 note="nothing unless bit 12 is set; the type, fields and source name, then the cause names the source selects"))

# ---- 0x7d14: the supplemental words at +8 to +40
SUPPLEMENTS = []
for i in range(40):
    status = [0, M64, 0x7FF, 0x800, 1, r64(), r64() & 0x7FF][i % 7]
    mid = [0, 1 << 12, 1 << 44, M64, r64(), r64() | (1 << 44), r64() & ~(1 << 44), 1 << 40 | 1 << 44][i % 8]
    tail = [0, 1 << 63, (1 << 63) | 4, (1 << 63) | 7, 4, r64(), r64() | (1 << 63) | 4, (1 << 63) | 3][i % 8]
    SUPPLEMENTS.append((status, mid, r64(), r64(), tail))
for i, (status, mid, w24, w32, tail) in enumerate(SUPPLEMENTS):
    add(Scenario(name="error_report.report_error_supplemental.%d" % i, function=0x7D14, args=(REC,), ram=RAM, ret_bits=0,
                 init=[(REC + 8, dword(status)), (REC + 16, dword(mid)), (REC + 24, dword(w24)), (REC + 32, dword(w32)),
                       (REC + 40, dword(tail))],
                 stubs={PRINT: print_stub()},
                 note="the status word's names, the second word's fields when bit 44 is set, and the third word's field name"))

# ---- 0x9f9c: one word, found by bit 0 of the config word at +12
for i in range(48):
    top = [0, 0x4000_0000, 0x8000_0000, 0xC000_0000][i % 4]
    w = (r64() & 0x3FFF_FFFF) | top
    if i % 12 == 4:
        w |= 0x3FFF_FFFF
    if i % 12 == 8:
        w &= 0xC000_0000
    second = i // 4 % 2
    add(Scenario(name="error_report.dump_word.%d" % i, function=0x9F9C, args=(REC, 0x1234 + i, CFG), ram=RAM, ret_bits=0,
                 init=[(REC + (32 if second else 8), word(w)), (CFG + 12, word(second | (r64() & 0xFE)))],
                 stubs={PRINT: print_stub()},
                 note="the word at +32 or +8, then by its top two bits a field and the names of ten or seven bits"))

# ---- 0xa52c: the entries a record lists
E_BASE = 0x9600_00FE_0000_0000
E_RAM = RAM + [(E_BASE, E_BASE + 0x10000)]


def entries(rec, count, kinds, spare=()):
    """A record at `rec` whose count byte is `count` and whose offsets point at entries of the given first bytes."""
    init = [(rec + 14, b"\xff\xfe"), (rec + 23, bytes([count]))]
    for k, kind in enumerate(kinds):
        off = 0x1000 + 0x100 * k
        init += [(rec + 36 + 4 * k, word(off)), (E_BASE + off, bytes([kind])), (E_BASE + off + 48, word(0x2000 + 8 * k))]
    for k, off in spare:
        init.append((rec + 36 + 4 * k, word(off)))
    return init


ENTRY_SETS = [(0, []), (1, [4]), (1, [3]), (2, [4, 4]), (3, [4, 1, 4]), (4, [0, 0, 0, 0]), (4, [4, 4, 4, 4]), (5, [1, 2, 3, 5, 4]),
              (2, [9, 4]), (1, [0xFF])]
for i, (count, kinds) in enumerate(ENTRY_SETS):
    add(Scenario(name="error_report.dump_entries.%d" % i, function=0xA52C, args=(REC, CFG + i), ram=E_RAM, ret_bits=0,
                 init=entries(REC, count, kinds),
                 stubs={PRINT: print_stub(), XBOW_REGS: Stub(ret=0, args=2, view=lambda m, a: a)},
                 note="the id line, then the crossbar report for each listed entry whose first byte is 4"))

# The offsets add the record's node bits (bits 33 to 39 of its address) before the window is formed.
REC_N = 0x9000_0004_0010_0000
N_BASE = 0x9600_0004_0000_0000
for count, kinds in [(2, [4, 4]), (3, [4, 0, 4])]:
    init = [(REC_N + 14, b"\x12\x34"), (REC_N + 23, bytes([count]))]
    for k, kind in enumerate(kinds):
        off = 0x1000 + 0x100 * k
        init += [(REC_N + 36 + 4 * k, word(off)), (N_BASE + off, bytes([kind])), (N_BASE + off + 48, word(0x3000 + 8 * k))]
    add(Scenario(name="error_report.dump_entries.node%d" % count, function=0xA52C, args=(REC_N, CFG), ret_bits=0,
                 ram=[(REC_N, REC_N + 0x1000), (N_BASE, N_BASE + 0x10000)], init=init,
                 stubs={PRINT: print_stub(), XBOW_REGS: Stub(ret=0, args=2, view=lambda m, a: a)},
                 note="a record whose address has node bits: the entries are found through them"))

# ---- 0xb878: a sample refreshed when the counter is close to its stamp
LIMIT = 90_000_000
SAMPLE_CASES = [(0, 0, 0), (1, 1000, 1000 + LIMIT - 1), (1, 1000, 1000 + LIMIT), (1, 1000, 1000 + LIMIT + 1), (1, 1000, 1000),
                (2, 5, 5 + 100), (0xFF, 7, 7), (1, LIMIT, 0), (1, 0, 5), (1, M64 - 3, 10), (1, 1 << 63, (1 << 63) + 50), (3, M64, M64),
                (1, 50, 10)]
for i, (flag, stamp, now) in enumerate(SAMPLE_CASES):
    add(Scenario(name="error_report.refresh_sample.%d" % i, function=0xB878, args=(REC,), ram=RAM, ret_bits=0, dev={COUNTER: now},
                 init=[(REC, dword(stamp)), (REC + 8, dword(0x1111_2222_3333_4444)), (REC + 16, dword(0x5555_6666_7777_8888)),
                       (REC + 24, dword(0x99AA_BBCC_DDEE_FF00)), (REC + 32, dword(0xAAAA_AAAA_AAAA_AAAA)),
                       (REC + 40, dword(0xBBBB_BBBB_BBBB_BBBB)), (REC + 48, dword(0xCCCC_CCCC_CCCC_CCCC)),
                       (REC + 57, bytes([flag]))],
                 out=[(REC + 32, 32)],
                 note="nothing without the flag byte; within 90,000,000 ticks the three words are copied and the byte set to 1, else it is cleared"))
