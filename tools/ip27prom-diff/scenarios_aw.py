"""Scenarios for package aw: the CP0 and FP register accessors of the tables at 0x4144, 0x426c and 0x4394."""
from harness import M64, Scenario
from scenarios import add

# One value with every byte distinct and bit 63 set, to show sign and width handling; one with the sign bit clear.
VALUES = (0x8123456789ABCDEF, 0x0000000012345678)

# The table's entries are functions, which the harness stubs unless told to run them.
ENTRIES = tuple(0x439C + 8 * i for i in range(21))

# 0x432c-0x4364: dmtc0 of a1 into CP0 registers 24 to 31.
for reg in range(24, 32):
    for k, v in enumerate(VALUES):
        add(Scenario("aw.fn_%05x.write_cp0_%d_v%d" % (0x432C + (reg - 24) * 8, reg, k), 0x432C + (reg - 24) * 8, args=(reg, v), ret_bits=0,
                     reach=(("MT", reg, 0),), note="the doubleword written whole to its CP0 register"))

# 0x4394 (inside 0x436c) and 0x439c-0x443c: dmfc1 into v0, directly and through the dispatcher.
for n in range(0, 22):
    for k, v in enumerate(VALUES):
        regs = {"f%d" % n: v}
        if n:
            add(Scenario("aw.fn_%05x.read_fpr_%d_v%d" % (0x439C + (n - 1) * 8, n, k), 0x439C + (n - 1) * 8, regs=regs, ret_bits=64,
                         note="the whole doubleword of the FP register in v0"))
        add(Scenario("aw.fn_0436c.read_fpr_%d_v%d" % (n, k), 0x436C, args=(n,), regs=regs, ret_bits=64, real=ENTRIES,
                     note="the dispatcher's computed jump lands on that register's entry"))
