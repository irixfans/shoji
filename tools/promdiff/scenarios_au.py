"""Scenarios for package au: the floating-point register readers (0x40bc to 0x4110) and the CP0 readers 0x414c to 0x4204. Entry through the 0x411c dispatcher is a jump the harness stubs as a call, so the readers are run direct."""
from harness import Scenario
from scenarios import add

FP = {0x40BC: 15, 0x40C8: 16, 0x40D4: 17, 0x40E0: 18, 0x40EC: 19, 0x40F8: 20, 0x4104: 21, 0x4110: 22}
CP0 = {0x414C: 1, 0x4154: 2, 0x415C: 3, 0x4164: 4, 0x416C: 5, 0x4174: 6, 0x417C: 7, 0x4184: 8, 0x418C: 9, 0x4194: 10, 0x419C: 11, 0x41A4: 12,
       0x41B4: 14, 0x41C4: 16, 0x41CC: 17, 0x41D4: 18, 0x41DC: 19, 0x41E4: 20, 0x41EC: 21, 0x41F4: 22, 0x41FC: 23, 0x4204: 24}
# zero, one, a sign bit in each half, all ones, and a value with a different byte in every lane
VALUES = (0, 1, 0x80000000, 0x8000000000000000, 0xFFFFFFFFFFFFFFFF, 0x0123456789ABCDEF)

for off, n in FP.items():
    for i, v in enumerate(VALUES):
        add(Scenario("au.fn_%05x.read_f%d.%d" % (off, n, i), off, regs={"f%d" % n: v},
                     note="v0 is the whole doubleword of $f%d" % n))

for off, n in CP0.items():
    for i, v in enumerate(VALUES):
        add(Scenario("au.fn_%05x.read_cp0_%d.%d" % (off, n, i), off, cp0={(n, 0): v}, reach=(("MF", n, 0),),
                     note="v0 is the whole doubleword of CP0 register %d, one read" % n))
