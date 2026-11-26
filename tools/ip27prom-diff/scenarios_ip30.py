"""Scenarios for the IP30 PROM rebuild (`run.py --machine ip30`), one group per work package.

Inputs are synthetic, from the specs (docs/research/specs/spec-ip30prom-*.md) and the rebuild's source; nothing of
SGI's is stored here. A scenario's `reach` events prove the stock run took the path it claims.
"""
import random

from harness import Scenario, Stub

ALL = []


def add(scn):
    ALL.append(scn)
    return scn


# ---- package a: the reset vector, its Status test, and the three cache-size readers

STATUS_SR, STATUS_NMI = 1 << 20, 1 << 19         # the soft-reset and NMI bits the reset code tests (Status 20:19)

for i, st in enumerate([0, STATUS_SR, STATUS_NMI, STATUS_SR | STATUS_NMI, 0x34410080, 0x34000000 | STATUS_SR | STATUS_NMI,
                        0xFFFFFFFF, 0xFFE7FFFF]):
    add(Scenario(
        name="a.reset_kind.%d" % i, function=0x3C0, ret_bits=0, cp0={(12, 0): st},
        stubs={0x3E0: Stub(stop=True, args=0), 0x634 + 0xDC: Stub(stop=True, args=0)},
        reach=(("MF", 12, 0),),
        note="Status bits 20:19 both set go to the NMI entry, anything else to the cold-reset code"))
add(Scenario(name="a.reset_vector.0", function=0x0, ret_bits=0, stubs={0x3C0: Stub(stop=True, args=0)},
             note="the reset vector jumps to the Status test"))

for name, fn, shift in (("secondary", 0x16EC0, 16), ("icache", 0x16EE0, 29), ("dcache", 0x16F04, 26)):
    rng = random.Random(shift)
    for field in range(8):
        for k in range(2):
            cfg = (field << shift) | (rng.getrandbits(32) & ~(7 << shift) & 0xFFFFFFFF)
            add(Scenario(name="a.%s_size.%d.%d" % (name, field, k), function=fn, cp0={(16, 0): cfg}, reach=(("MF", 16, 0),),
                         note="Config field %d at bit %d gives the size in bytes, the other bits ignored" % (field, shift)))
