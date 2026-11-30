"""Package x01 of the IP35 PROM rebuild: 20 routines from the vector slots to the cache index routines (docs/research/specs/spec-ip35prom-x01.md).

Loops and routines rebuilt in Rust retire fewer instructions than SGI's, so their scenarios do not require the same count.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, word

CPU_NUM = 0x9200000001000020
SCRATCH1 = 0x9200000001608008
SLOT0 = 0x90000000100000C0
SIZE = 0x2AF0


def add(scn, same=True):
    scn.same_count = same
    ALL.append(scn)
    return scn


# ---- padding and exception-vector slots: the run goes on into (or jumps to) the next routine, which is a stub.
add(Scenario(name="x01.pad_000b0", function=0xB0, ret_bits=0, note="twenty zero words that run on into the entry stub at 0x100"))
add(Scenario(name="x01.pad_02ae4", function=0x2AE4, ret_bits=0, note="three zero words that run on into 0x2af0"))
for slot, target in ((0x38, 0x14CC), (0x40, 0x14D4), (0x48, 0x14DC), (0x50, 0x1538)):
    add(Scenario(name="x01.slot_%05x" % slot, function=slot, ret_bits=0, reach=(("CALL",),), note="a jump to the routine at 0x%x" % target))

# ---- 0x1228: poll scratch register 1 until one of bits 26 to 19 is set
for i, reads in enumerate(([0x00080000], [0x07F80000], [0, 0x00080000], [0xF807FFFF, 0xFFFFFFFFF807FFFF, 0, 0x04000000], [0, 0, 0, 0x02000000], [0, 0x00000010, 0x00100000, 0x00080000])):
    add(Scenario(name="x01.wait_scratch1.%d" % i, function=0x1228, ret_bits=0, dev={SCRATCH1: reads},
                 note="the register is read until some bit of the mask 0x07f80000 is set"), same=False)

# ---- 0x1374: zero $f0 to $f4, return through $s0
for i, v in enumerate((0, 0x1234567890ABCDEF, M64)):
    add(Scenario(name="x01.clear_fpregs.%d" % i, function=0x1374, ret_bits=0, fout=(0, 1, 2, 3, 4, 5),
                 regs={"f0": v, "f1": v ^ 1, "f2": v ^ 2, "f3": v ^ 3, "f4": v ^ 4, "f5": v ^ 5, 16: 0x55},
                 note="five registers cleared, $f5 left alone, $s0 returned holding the return address"))

# ---- 0x1940: progress codes 10, 11, 12 around the three test routines
for cpu in (0, 1, 3, 0x20):
    add(Scenario(name="x01.progress_tests.%d" % cpu, function=0x1940, ret_bits=0, dev={CPU_NUM: cpu}, reach=(("CALL",),),
                 note="a doubleword code written at 0x90000000100000c0 + 8 * cpu before each of three calls"))

# ---- 0x3084: invalidate the secondary cache by index
for size in (0, 0x80, 0x100, 0x1FF, 0x400, 0x4000, 0x80000, 0x400000):
    add(Scenario(name="x01.invalidate_scache.%x" % size, function=0x3084, ret_bits=0, stubs={SIZE: Stub(ret=size, args=0)}, budget=400000,
                 reach=(("C",),), note="size / 256 + 1 passes of two Index Writeback Invalidate ops, after TagLo, TagHi and ECC are cleared"))

# ---- 0x30c8: read and drop doublewords
DEV = 0x9000000020000000
for n in (0, 1, 2, 5, 16):
    add(Scenario(name="x01.touch.%d" % n, function=0x30C8, args=(DEV, n * 8), ret_bits=0, dev={DEV + 8 * k: 0x1111 * (k + 1) for k in range(n)},
                 note="n doublewords read in order"), same=False)

# ---- 0x3260: primary data cache read
LOS = [0x00000001, 0x80000002, 0x7FFFFFFF, 0xFFFFFFFF, 0, 0x12345678, 0x9ABCDEF0, 0x55AA55AA, 0xF0F0F0F0]
for i, (hi, buf) in enumerate(((0, 0), (0x80000000, 0), (0x7, BUF), (0xF, BUF), (0xFFFFFFFF, BUF + 0x40))):
    add(Scenario(name="x01.dcache_read.%d" % i, function=0x3260, args=(0xA800000000000000 + 0x40 * i, buf), ram=RAM, out=[(BUF, 0x100)],
                 cp0={(28, 0): LOS[i:] + LOS[:i] if buf else [LOS[i + 1]], (29, 0): hi}, reach=(("C",),),
                 note="eight Index Load Data ops with TagLo stored per word, then Index Load Tag; TagHi over a sign-extended TagLo"), same=False)

# ---- 0x32ac: secondary cache read (tag, line position, 17 data pairs)
LO17 = [(0x80000000 + 7 * k) & 0xFFFFFFFF for k in range(18)]
HI17 = [(0x80000001 * k + 3) & 0xFFFFFFFF for k in range(18)]
for i, (tag, pos, data, size) in enumerate((
        (0, 0, 0, 0), (BUF + 0x100, 0, 0, 0), (0, 1, 0, 0x400000), (0, 5, 0, 0x200000), (0, 1, 0, 0x100000), (0, 1, 0, 2), (0, 1, 0, 0), (0, 1, 0, 0x80000001),
        (0, 0, BUF + 0x200, 0), (BUF + 0x100, 1, 0, 0x400000), (BUF + 0x100, 1, BUF + 0x200, 0x400000), (0, 1, BUF + 0x200, 0x200000), (BUF + 0x100, 0, BUF + 0x200, 0))):
    for index in (0xA800000000000000, 0xA800000000000081, 0xA80000000001F4B1):
        add(Scenario(name="x01.scache_read.%d.%x" % (i, index & 0xFFFFF), function=0x32AC, args=(index, tag, pos, data), ram=RAM,
                     out=[(BUF + 0x100, 8), (BUF + 0x200, 0x90)], stubs={SIZE: Stub(ret=size, args=0)},
                     cp0={(28, 0): LO17, (29, 0): HI17}, note="the flags pick the tag read, the line position and the 17 data pairs"), same=False)

# ---- 0x334c: 14 parity bits over the PROM's mask table
r = random.Random(0x334C)
for i, v in enumerate([0, 1, 0xFFFFFFFF, 0xFFFFFFFF00000000, M64, 0x80000000] + [1 << k for k in range(32)] + [r.getrandbits(64) for _ in range(12)]):
    add(Scenario(name="x01.check_bits.%d" % i, function=0x334C, args=(v,), note="the parity of the value under each of the 14 table words"), same=False)

# ---- 0x33cc and 0x33e0: secondary cache stores
for i, (lo, hi) in enumerate(((0, 0), (0x80000001, 0x7FFFFFFF), (0xFFFFFFFF, 0xFFFFFFFF), (0x123456789, 0x1)) ):
    add(Scenario(name="x01.scache_store_data.%d" % i, function=0x33CC, args=(0xA800000000000100 + i, lo, hi), ret_bits=0, reach=(("C",),),
                 note="TagLo and TagHi written, Index Store Data, TagLo written again"))
    for way in (0, 1, 2, M64):
        add(Scenario(name="x01.scache_store_tag.%d.%d" % (i, way & 3), function=0x33E0, args=(0xA800000000000100 + i, lo, hi, way), ret_bits=0, reach=(("C",),),
                     note="TagHi written, Index Store Tag on way 0 or, for a non-zero way, way 1 with TagLo written after it"))
