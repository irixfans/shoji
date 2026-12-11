"""Scenarios for package ax: the floating-point register setters beside the context routines (0x4444 to 0x4554), which slice 6 does not run."""

from harness import Scenario
from scenarios import add

VALUES = (0, 1, 0x80000000, 0xFFFFFFFF, 0x123456789ABCDEF0, 0xFFFFFFFF80000000, 0xFFFFFFFFFFFFFFFF)
# Every FP register starts distinct, so a store to the wrong one, or a second one, shows in the 32 compared after the run.
FPRS = {"f%d" % n: 0x0101010101010101 * (n + 1) for n in range(32)}
ALL32 = tuple(range(32))
TABLE = tuple(range(0x44C4, 0x45B5, 8))      # the dispatcher's entries from register 1 on: the first 19 are ours, the other 12 SGI's in both builds


def regs(**kw):
    return dict(FPRS, **kw)


# 0x4444 to 0x448c: `dmfc1` of $f22 to $f31 into v0, over register values that differ in each half.
for k, off in enumerate(range(0x4444, 0x4494, 8)):
    for i, v in enumerate(VALUES):
        add(Scenario(name="ax.fn_%x.get_f%d.%d" % (off, 22 + k, i), function=off, regs=regs(**{"f%d" % (22 + k): v}), fout=ALL32,
                     note="all 64 bits of one register in v0, none of the 32 changed"))

# 0x44c4 to 0x4554: `dmtc1` of a1 into $f1 to $f19; a0 is not read.
for k, off in enumerate(range(0x44C4, 0x455C, 8)):
    for i, v in enumerate(VALUES):
        add(Scenario(name="ax.fn_%x.set_f%d_from_a1.%d" % (off, 1 + k, i), function=off, args=(0xDEAD0000 + i, v), regs=regs(), ret_bits=0, fout=ALL32,
                     note="all 64 bits of a1 into one register, a0 unused"))

# 0x4494: every index of the table, 0 (the pair inside the function) to 31 (the last, SGI's in both builds), by running the entries.
for idx in range(32):
    for i, v in enumerate(VALUES[:5]):
        add(Scenario(name="ax.fn_4494.set_fp_by_index.%d.%d" % (idx, i), function=0x4494, args=(idx, v), regs=regs(), real=TABLE, ret_bits=0, fout=ALL32,
                     note="the entry found from the address bal leaves, run for real; only that register changes"))
