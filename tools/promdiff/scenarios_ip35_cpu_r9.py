"""Package ip35-cpu-r9 of the IP35 PROM rebuild: the coprocessor 0 readers and XContext writer at 0x6b860-0x6b8a8 and the context reload at 0x6b8f4.

Each routine is one register move or a run of loads, so a scenario scripts the register or the saved buffer and compares the
returned value, the write event and the callee-saved registers. All of them retire SGI's count.
"""
import random

from harness import SENTINEL, STACK_TOP, Scenario
from scenarios_ip35 import ALL, BUF, M64, RAM, dword

R = random.Random(0x35C9)
VALUES = (0, 1, M64, 1 << 63, 0x1234567890ABCDEF, 0xFFFFFFFF80000000, 0x100000000, R.getrandbits(64))


def add(scn):
    scn.same_count = True
    ALL.append(scn)
    return scn


for name, fn, reg in (("read_epc", 0x6B860, 14), ("read_badvaddr", 0x6B86C, 8), ("read_cause_doubleword", 0x6B878, 13),
                      ("read_lladdr", 0x6B884, 17), ("read_xcontext", 0x6B89C, 20)):
    for i, v in enumerate(VALUES[:6]):
        add(Scenario(name="cpu_r9.%s.%d" % (name, i), function=fn, cp0={(reg, 0): v},
                     note="coprocessor 0 register %d returned as a doubleword" % reg))

for i, v in enumerate(VALUES):
    add(Scenario(name="cpu_r9.write_xcontext.%d" % i, function=0x6B8A8, args=(v,), ret_bits=0,
                 note="coprocessor 0 register 20 written from the first argument as a doubleword"))


def saved(ra, sp):
    """The 88-byte buffer the save routine writes: ra, sp, s8, then s0 to s7."""
    return dword(ra) + dword(sp) + b"".join(dword(R.getrandbits(64)) for _ in range(9))


# A zero value returns 1; any other doubleword (the test is on all 64 bits) is returned as it is.
for i, v in enumerate((0, 1, 2, M64, 1 << 32, 1 << 63, R.getrandbits(64))):
    add(Scenario(name="cpu_r9.restore_context.%d" % i, function=0x6B8F4, args=(BUF, v), ram=RAM,
                 init=[(BUF, saved(SENTINEL, STACK_TOP - 0x1000))],
                 note="ra, sp, s8 and s0 to s7 reloaded from the buffer; the value returned at the saved ra, 1 when it is zero"))
