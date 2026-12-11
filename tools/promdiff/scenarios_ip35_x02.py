"""Package x02 of the IP35 PROM rebuild: 20 small routines near the start of the flash code (docs/research/specs/spec-ip35prom-x02.md).

The cache routines run against scripted CP0 reads; the rebuilds of 0x3424 (15 instructions, SGI's 16) and of the bit routines (loops of a different length)
do not keep SGI's instruction count (nothing in stock slices 1 to 4 runs them).
"""
import itertools

from scenarios_ip35 import BUF, M64, RAM, WORDS, Scenario, add

OUT = BUF + 0x100
INDEXES = (0, 0x80, 0x1_0000, 0x7FFF_FFF0, 0x1234_5678_9ABC_DEF8, M64)

# 0x3404: the argument's bits 35:32 go to CP0 29 and the cache operation addresses the line through the cached window.
for i, (idx, tag) in enumerate(itertools.product(INDEXES, (0, 0xF_0000_0000, 0x5_0000_0001, 0x123456789ABCDEF0, M64))):
    add(Scenario(name="x02.l2_store_tag.%d" % i, function=0x3404, args=(idx, tag), ret_bits=0, note="CP0 29 from bits 35:32, then Index Store Tag at the window address"))

# 0x3424: the tag word is CP0 28 (all 32 bits) under bit 31 and bits 3:0 of CP0 29, stored at +16 and returned.
HIS = (0, 0xF, 0x8000000F, 0xFFFFFFFF, 0x7FFFFFF0, 0x12345678)
LOS = (0, 0xFFFFFFFF, 0x80000000, 0x12345678)
for i, (hi, lo) in enumerate(itertools.product(HIS, LOS)):
    add(Scenario(name="x02.l2_load_tag.%d" % i, function=0x3424, args=(INDEXES[i % len(INDEXES)], OUT), cp0={(29, 0): hi, (28, 0): lo},
                 out=[(OUT, 0x20)], note="Index Load Tag, then CP0 29 and 28 combined into the doubleword at +16")).same_count = False

# 0x3630: CP0 29 and 26 get the low word, CP0 28 the high word, then Index Store Data.
for i, (idx, data) in enumerate(itertools.product(INDEXES[:4], WORDS)):
    add(Scenario(name="x02.l2_store_data.%d" % i, function=0x3630, args=(idx, data), ret_bits=0, note="three CP0 writes in order, then Index Store Data"))

# 0x3654: two Index Load Data of the line and of its other doubleword (address bit 3 flipped), three stores at +24, +32 and +40.
for i, (a, b, ecc) in enumerate(itertools.product(WORDS[:6], WORDS[3:8], (0, 0x3FF, 0x80000000))):
    lo1, hi1, lo2, hi2 = a >> 32 & 0xFFFFFFFF, a & 0xFFFFFFFF, b >> 32 & 0xFFFFFFFF, b & 0xFFFFFFFF
    add(Scenario(name="x02.l2_load_data.%d" % i, function=0x3654, args=(INDEXES[i % len(INDEXES)], OUT),
                 cp0={(28, 0): [lo1, lo2], (29, 0): [hi1, hi2], (26, 0): [ecc]}, out=[(OUT, 0x30)],
                 note="two Index Load Data reads combined into +24 and +40, the ECC register into +32"))

# 0x3894: three nops of padding; SGI's bytes fall through into 0x38a0, which only changes v0, so the return value is left out.
pad = add(Scenario(name="x02.pad.0", function=0x3894, ret_bits=0, real=(0x38A0,), note="padding: nothing observable"))
pad.same_count = False

BITS = [0, 1, 2, 3, 0xFF, 0x8000000000000000, M64, 0x5555555555555555, 0x12345678ABCDEF01, 1 << 32, (1 << 63) | 1, 0xFFFF0000]
for i, v in enumerate(BITS):
    add(Scenario(name="x02.count_bits.%d" % i, function=0x38D8, args=(v,), note="Kernighan loop: one trip per set bit")).same_count = False
for i, v in enumerate(BITS + [1 << k for k in (4, 31, 33, 62)]):
    add(Scenario(name="x02.lowest_set_bit.%d" % i, function=0x38FC, args=(v,), real=(0x38D8,), note="index of the lowest set bit, 64 for zero")).same_count = False

# Floating-point register accessors, as package u's: a setter's register is compared afterwards, a getter returns what the register held.
SETTERS = {0x3B50: 16, 0x3B5C: 17, 0x3B68: 18, 0x3B74: 19, 0x3B80: 20, 0x3B8C: 21, 0x3B98: 22, 0x3BA4: 23, 0x3BB0: 24}
GETTERS = {0x3BBC: 14, 0x3BC8: 15, 0x3BD4: 16, 0x3BE0: 17}
for fn, n in SETTERS.items():
    for i, v in enumerate(WORDS[:6]):
        add(Scenario(name="x02.set_f%d.%d" % (n, i), function=fn, args=(v,), ret_bits=0, fout=(n,), note="$f%d written from the argument" % n))
for fn, n in GETTERS.items():
    for i, v in enumerate(WORDS[:6]):
        add(Scenario(name="x02.get_f%d.%d" % (n, i), function=fn, regs={"f%d" % n: v}, note="$f%d returned" % n))
