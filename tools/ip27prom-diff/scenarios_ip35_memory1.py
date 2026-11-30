"""Package memory-1 of the IP35 PROM rebuild: the memory test's fills and checks, the DIMM and syndrome text and the small helpers in ip35/prom/src/memory.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Every callee is a stub: the guard that catches a bus error returns 0 (or 1 with a fault address), the rest log their arguments.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def view(m, a):
    """The arguments with any stack address shown as `stack`: the two frames differ by design."""
    return tuple("stack" if STACK_TOP - STACK_SIZE <= x < STACK_TOP else x for x in a)


def r64(r, n=64):
    return r.getrandbits(n)


DATA = BUF + 0x1000
REC = BUF + 0x400
OUT = BUF + 0x600
DIMM_SWAP = 0x9200000001780008

# ---- 0x58dc: halfwords stored in groups of four
for i, (n, value) in enumerate([(0, 0x1234), (8, 0x1234), (16, 0xFFFFABCD), (12, 0x5), (13, M64), (24, 0), (1, 0x7FFF), (-8, 0x1111), (64, 0x123456789ABCDEF0)]):
    add(Scenario(name="memory.fill_halfwords.%d" % i, function=0x58DC, args=(DATA, DATA + n, value), ram=RAM, init=[(DATA, bytes(range(1, 97)))], out=[(DATA, 96)], ret_bits=0,
                 note="groups of four halfwords stored while the group starts below the end: a length that is not a multiple of 8 stores the last group whole, none when end is not above start"))

# ---- 0x3abd4: the printf routine of the pointer table gets the string at a fixed offset from the pool base
for i, (printf, base, ret) in enumerate([(0xC00000001FC680CC, 0xC00000001FC76FA8, 7), (0xC00000001FC680CC, 0xC00000001FC70000, 0), (0xC00000001FC680CC, 0x12345, M64)]):
    add(Scenario(name="memory.describe_mspec_address.%d" % i, function=0x3ABD4, ram=RAM, regs={"gp": GP},
                 init=[(GP - 31392, dword(printf)), (GP - 31400, dword(base))], stubs={0x680CC: Stub(ret=ret, args=1, view=view)},
                 note="the routine of the table's first slot called with the second slot's pointer plus 3736, its result returned"))

# ---- 0x2d13c: the one-hot byte at +31
for i, b in enumerate([0x80, 0x40, 0x20, 0x10, 0x01, 0x00, 0x30, 0xFF, 0x81, 0x02, 0x08, 0x11, 0x04, 0xC0, 0x21]):
    add(Scenario(name="memory.decode_record_flag_byte.%d" % i, function=0x2D13C, args=(REC,), ram=RAM, init=[(REC + 31, bytes([b]))], ret_bits=32,
                 note="0x80 gives 4, 0x40 3, 0x20 2, 0x10 1, 0x01 5, anything else 0"))

# ---- 0x116c0: the directory range clear
r = random.Random(116)
RANGES = [(0, 0), (0, 0x40), (0x38, 0x78), (0x1234567F8, 0x1234569F8), (0x7F << 33, (0x7F << 33) + 0x100), (M64, M64), (1 << 63, 1 << 62), (0x12345678, 0x7FFFFFFF)]
RANGES += [(r64(r, 40), r64(r, 40)) for _ in range(8)]
for i, (first, last) in enumerate(RANGES):
    add(Scenario(name="memory.clear_directory_range.%d" % i, function=0x116C0, args=(r64(r), first, last), ret_bits=0, stubs={0x58DC: Stub(ret=0, args=3)},
                 note="the two directory-space addresses formed from the range and the zero fill called on them (end plus 8)"))

# ---- 0x1013c, 0x101b0: the DIMM names
SWAPS = [0, 0x1_0000_0000, 0x2_0000_0000, 0x3_0000_0000, 0xFFFF_FFFF_FFFF_FFFF, 0x1234_5678_9ABC_DEF0]
ADDRS = [0, 0x1_C000_0000, 0x1_FFFF_FFFF, 0x2_0000_0000, 0x4000_0000, 0x8000_0000, 0xC000_0000, 0x1_2345_6789, M64, 0x9000_0001_8000_0000]
for i, (swap, addr) in enumerate((s, a) for s in SWAPS for a in ADDRS):
    add(Scenario(name="memory.format_dimm_name.%d" % i, function=0x1013C, args=(OUT, addr), dev={DIMM_SWAP: swap}, stubs={0x675F4: Stub(ret=0x55 + i, args=3, view=view)},
                 note="the slot number from bits 32:30 of the address with the register's swap bits folded in, handed to the formatter"))
for i, (swap, addr, flags) in enumerate((s, a, f) for s in SWAPS[:4] for a in ADDRS[:8] for f in (0, 0x10, 0x1F, M64, 1 << 63, (1 << 63) | 0x10, 0x7FFF_FFFF_FFFF_FFFF)):
    pair = bool(flags >> 63)
    add(Scenario(name="memory.format_dimm_pair_name.%d" % i, function=0x101B0, args=(OUT, addr, flags), dev={DIMM_SWAP: swap},
                 stubs={0x675F4: Stub(ret=0x66 + i, args=4 if pair else 3, view=view)},
                 note="the pair's two slot numbers with bit 63 of the flags set, else one slot number with bit 4 of the flags added"))

# ---- 0xfe70: the syndrome text
SYN_BASE = 0xC00000001FD3A958


def printf_stub(m, a):
    m.model.write(a[0], b"0x%02x (\0" % (a[2] & 0xFF))
    return 1


codes = sorted(set([0, 1, 2, 3, 5, 0x7F, 0x80, 0xFF, 0x100, 0x47 | (1 << 32)] + list(range(4, 256, 3))))
for kind in (1, 2, 0):
    for c in (codes if kind else codes[::6]):
        add(Scenario(name="memory.format_syndrome_text.%d.%d" % (kind, c & 0xFFFF), function=0xFE70, args=(OUT, kind, c), ram=RAM, out=[(OUT, 32)],
                     stubs={0x675F4: Stub(ret=printf_stub, args=3, view=view), 0x675C8: Stub(ret=0, args=2, view=view), 0x674D8: Stub(ret=0, args=2, view=view)},
                     note="the text after the opening, then good, forced_multi, multi, check_N or the bit's name, and the closing"))

# ---- the pattern fills and checks: bus-error catcher, error and deadline stubs
SAVED = 0xA5A5000000000001


def guard(fault=None):
    def f(m, a):
        m.model.write(a[1], dword(SAVED))
        if fault is None:
            return 0
        m.model.write(a[0] + 112, dword(fault))
        return 1
    return f


def stubs(fault=None, deadline=0):
    return {0x6B934: Stub(ret=guard(fault), args=2, view=view), 0x6B99C: Stub(ret=0, args=1), 0x5C3C4: Stub(ret=deadline, args=1, view=view),
            0x55B34: Stub(ret=0, args=2, view=view), 0x30F0C: Stub(ret=0, args=3), 0x10268: Stub(ret=0, args=0)}


BIG = [(BUF, BUF + 0x30000)]
FAULTS = [BUF + 0x2000, 0x9200000001A00000, 0x9200_0003_0000_1000, 0xC000000000000000, 0x7F << 33, 0x1_FFFF_FFFF_FFFF]
LENS = [8, 16, 24, 32, 40, 48, 0x100, 0x10008, 0x10010, 0x1FFF8]

# 0x105f8: the series fill
r = random.Random(105)
for i, (n, pat, step, bits, deadline) in enumerate(
        [(n, r64(r), r64(r), r64(r), 0) for n in LENS] + [(0, 5, 1, 0, 0), (-16, 5, 1, 0, 0), (0x20, 0, 1, 1 << 63, 0), (0x30, M64, M64, 0xF0F0, 0),
                                                     (0x40, 1, 2, 3, 9), (0x20008, 7, 1, 0, [0, 0, 3]), (0x10000, 7, 1, 0, 0), (0x10001, 7, 1, 0, 0)]):
    add(Scenario(name="memory.fill_series.%d" % i, function=0x105F8, args=(DATA, DATA + n, pat, step, bits, REC), ram=BIG, out=[(DATA, min(max(n, 0) + 64, 0x20100)), (REC, 0x60)],
                 stubs=stubs(deadline=deadline),
                 note="the series OR bits stored two doublewords at a time, whole pairs past an odd end, a block at a time with the deadline polled after each"))
for i, f in enumerate(FAULTS):
    add(Scenario(name="memory.fill_series.fault.%d" % i, function=0x105F8, args=(DATA, DATA + 0x40, 1, 1, 0, REC), ram=BIG, out=[(REC, 0x60)], stubs=stubs(fault=f),
                 note="a bus error: the mark register written, the record filled from the fault address, the node words and the report requested, -1 returned"))

# 0x10c50: the alternating fill
r = random.Random(1050)
for i, (n, even, odd, bits, deadline) in enumerate(
        [(n, r64(r), r64(r), r64(r), 0) for n in LENS + [0x20, 0x28, 0x1F]] + [(0, 5, 1, 0, 0), (-32, 5, 1, 0, 0), (0x40, 1, 2, 1 << 63, 4), (0x20020, 7, 1, 0, [0, 5]), (0x10000, 7, 1, 0, 0)]):
    add(Scenario(name="memory.fill_alternating.%d" % i, function=0x10C50, args=(DATA, DATA + n, even, odd, bits, REC), ram=BIG, out=[(DATA, min(max(n, 0) + 64, 0x20100)), (REC, 0x60)],
                 stubs=stubs(deadline=deadline),
                 note="the even and odd values OR bits stored in four doublewords per 32 bytes, a whole group past an uneven end"))
for i, f in enumerate(FAULTS):
    add(Scenario(name="memory.fill_alternating.fault.%d" % i, function=0x10C50, args=(DATA, DATA + 0x40, 1, 2, 0, REC), ram=BIG, out=[(REC, 0x60)], stubs=stubs(fault=f),
                 note="a bus error: reported through the record and -1 returned"))


# 0x1029c: the series check
def series_image(pat, step, n, flips=()):
    words = []
    for k in range(n):
        w = (pat + k * step) & M64
        for idx, x in flips:
            if idx == k:
                w ^= x
        words.append(w)
    return b"".join(dword(w) for w in words)


r = random.Random(1029)
CASES = [  # (words, flips, mask, max, deadline)
    (4, (), M64, 9, 0), (5, (), M64, 9, 0), (1, (), M64, 9, 0), (0, (), M64, 9, 0), (8, ((0, 1),), M64, 9, 0), (8, ((1, 1 << 63),), M64, 9, 0),
    (8, ((2, 0xF0), (5, 0x1)), M64, 9, 0), (8, ((2, 0xF0), (5, 0x1)), M64, 2, 0), (8, ((2, 0xF0), (5, 0x1)), M64, 1, 0), (8, ((2, 0xF0),), 0xF, 9, 0),
    (8, ((2, 0xF0),), 0xF0, 9, 0), (8, ((3, 7),), M64, 9, 4), (8, ((3, 7),), M64, 0, 0), (8, ((3, 7),), M64, -1, 0), (6, ((0, 1), (1, 1), (2, 1)), M64, 3, 0),
    (8, (), M64, 9, 3), (8, (), M64, 9, [0, 1]), (3, ((2, 5),), M64, 9, 0), (3, ((3, 5),), M64, 9, 0), (8192, (), M64, 9, 0), (8200, (), M64, 9, [0, 0, 6]),
    (8200, ((8192, 3), (8199, 9)), M64, 9, 0), (8200, ((0, 3), (8199, 9)), M64, 9, [0, 7]), (16400, ((1, 4),), M64, 9, 0),
]
for i, (n, flips, mask, mx, deadline) in enumerate(CASES):
    pat, step = r64(r), [1, 3, 0, r64(r)][i % 4]
    add(Scenario(name="memory.verify_series.%d" % i, function=0x1029C, args=(DATA, DATA + 8 * n, pat, step, mask, REC, mx), ram=BIG, budget=600000,
                 init=[(DATA, series_image(pat, step, n + 8, flips))], out=[(REC, 0x60)], stubs=stubs(deadline=deadline),
                 note="each bad doubleword reported (the record, the read again, the mark register, the node words), a count against the limit, the deadline polled after each report and each block"))
for i, f in enumerate(FAULTS):
    add(Scenario(name="memory.verify_series.fault.%d" % i, function=0x1029C, args=(DATA, DATA + 0x40, 1, 1, M64, REC, 5), ram=BIG, out=[(REC, 0x60)], stubs=stubs(fault=f),
                 note="a bus error: reported through the record and -1 returned"))
