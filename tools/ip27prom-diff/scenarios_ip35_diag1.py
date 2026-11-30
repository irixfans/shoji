"""Package diag-1 of the IP35 PROM rebuild: the diagnostics routines in ip35/prom/src/diag.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not
require the same count. Callees are stubs.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word

POOL = 0xC000_0000_1FC7_6FA8


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x6280c: the group in bits 31:16 (sign-extended from 32 bits), or the detail
for i, (group, detail) in enumerate([(0, 0), (1, 0x97), (0x7FFF, 5), (0x8000, 5), (0xFFFF, 0), (M64, 0), (0x1_0001, 0x200), (1 << 40, M64),
                                     (0x1234_8000, 0xABC), (0, M64), (0x7FFF_FFFF, 1 << 33)]):
    add(Scenario(name="diag1.make_diag_code.%d" % i, function=0x6280C, args=(group, detail),
                 note="the group shifted left 16 as a 32-bit value (sign-extended) or the detail"))

# ---- 0x343bc: bits 1:0 of the node register
for i, v in enumerate((0, 1, 2, 3, 4, 0xFFFFFFFFFFFFFFFC, M64, 0x8000000000000002)):
    add(Scenario(name="diag1.link_state_bits.%d" % i, function=0x343BC, dev={0x9200000001680000: v},
                 note="the node register read once, its low two bits returned"))

# ---- 0x305a4: the test pattern, over every selector bit and junk above them
r = random.Random(3054)
for i, sel in enumerate(list(range(64)) + [r.getrandbits(64) for _ in range(12)] + [M64, 0x40, 0xFFC0, 1 << 63]):
    add(Scenario(name="diag1.make_test_pattern.%d" % i, function=0x305A4, args=(sel,),
                 note="the low nibble doubled with bit 4 inverting the second copy, that byte doubled with bit 5 inverting the second copy, the halfword four times"))

# ---- 0x30d60: "Memory BIST passed." or "failed."
REC = BUF + 0x1000
INNER = BUF + 0x2000


def print_view(m, a):
    return a[:2]


for i, (res, word16) in enumerate([(0, 0), (1, 5), (M64, 0x12345678), (1 << 63, 0xFFFFFFFF), (0x7FFFFFFFFFFFFFFF, 0x80000000), (0xFFFFFFFF, 7),
                                   (0x80000000, 0), (M64 - 1, 1)]):
    add(Scenario(name="diag1.print_pass_fail.%d" % i, function=0x30D60, args=(REC,), ram=RAM, ret_bits=0,
                 init=[(REC + 8, dword(INNER)), (INNER + 16, word(word16))],
                 stubs={0x3D28C: Stub(ret=0x5000 + i, args=1), 0x30CD4: Stub(ret=res, args=3), 0x680CC: Stub(ret=0, args=2, view=print_view)},
                 note="0x30cd4 on 0x3d28c's answer, 1 and the sign-extended word at +16; a negative answer prints failed, else passed"))

# ---- 0x30e80: an error report when 0x439b8 flags the node
for i, (addr, value, flag) in enumerate([(0, 0, 0), (1 << 33, 5, 1), (0x9000_0000_1234_5678, M64, 1), (0x9000_0000_1234_5678, M64, 0), (127 << 33, 7, 5),
                                         (M64, 1, 1), (M64, 1, 0), ((128 << 33) | 0x10, 0x55, 2), (0x7E << 33, 1 << 63, M64), (0x41 << 33, 0, 1 << 40)]):
    node = (addr >> 33) & 0x7F
    add(Scenario(name="diag1.report_node_store_error.%d" % i, function=0x30E80, args=(addr, value), ram=RAM,
                 stubs={0x439B8: Stub(ret=flag, args=2), 0x680CC: Stub(ret=0, args=3), 0x313DC: Stub(ret=0, args=2), 0x55B34: Stub(ret=0, args=2)},
                 note="node %#x from bits 39:33; a flagged node gets the message, the two reports and -1, else 0" % node))

# ---- 0x305f4: the memory test failure report
RECS = BUF + 0x1000
TEXTS = {POOL + 18664: 3, POOL + 19272: 2, POOL + 18736: 7, POOL + 18984: 7, POOL + 18936: 3, POOL + 18960: 3, POOL + 19176: 6, POOL + 19224: 6}


def text_view(m, a):
    """A print stream call and the arguments its text reads; SGI's calls leave stale values in the other registers."""
    return a[:TEXTS.get(a[1], 7)]


def pattern(m, a):
    x = (a[0] * 0x9E3779B97F4A7C15 + 0x1234567) & M64
    return x ^ (x >> 29)


def record(rng, kind):
    """A 56-byte record: flag word (bit 49 directory, bit 48 memory), data words and the pattern word at +48."""
    flags = rng.getrandbits(64) & ~(3 << 48) | {"dir": 1 << 49, "mem": 1 << 48, "both": 3 << 48, "none": 0}[kind]
    return dword(flags) + b"".join(dword(rng.getrandbits(64)) for _ in range(5)) + word(rng.getrandbits(32))


def report_scenario(name, kinds, seed, fail_at=None, node=1, bit=0, a1=0x1234, a2=0x55, n=None):
    rng = random.Random(seed)
    recs = b"".join(record(rng, k) for k in kinds)
    n = len(kinds) if n is None else n
    results = [0] * fail_at + [M64] if fail_at is not None else 0
    reg = 0x9200000001E10000 - 32760 + (node << 33)
    add(Scenario(name=name, function=0x305F4, args=(node, a1, a2, 0xDEAD, RECS, n, 0x7700 + seed), ram=RAM,
                 init=[(RECS, recs)], dev={reg: rng.getrandbits(64), 0x9200000001FC0000 + (node << 33): bit | (rng.getrandbits(63) << 1)},
                 stubs={0x55940: Stub(ret=results, args=7, view=text_view), 0x680CC: Stub(ret=0, args=1, view=lambda m, a: a[:1]),
                        0x305A4: Stub(ret=pattern, args=1), 0x5573C: Stub(ret=0, args=5), 0x55180: Stub(ret=0, args=6)},
                 note="a banner per record, a directory report for bit 49 then a memory report for bit 48; the first negative print ends the report with its result"))


for i, (kinds, node, bit) in enumerate([(["none"], 0, 0), (["dir"], 1, 0), (["dir"], 2, 1), (["mem"], 3, 0), (["both"], 4, 1), (["both", "none", "mem"], 5, 0),
                                        (["dir", "mem", "both", "dir"], 127, 1), ([], 6, 0)]):
    report_scenario("diag1.report_data_mismatch.%d" % i, kinds, 100 + i, node=node, bit=bit, a1=[0x1234, M64, 0x7FFFFFFF, 0x80000000, 5, 0, 1 << 33, 9][i],
                    a2=(i * 0x1111) | (i << 40))
report_scenario("diag1.report_data_mismatch.count_zero", ["both"], 7, n=0)
report_scenario("diag1.report_data_mismatch.count_negative", ["both"], 8, n=M64)
for k in range(15):
    report_scenario("diag1.report_data_mismatch.fail%d" % k, ["both", "dir", "mem"], 200 + k, fail_at=k, node=k % 4, bit=k & 1)
