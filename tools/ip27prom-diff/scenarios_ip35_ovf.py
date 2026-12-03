"""IP35 overflow function: 0x37c0c, rebuilt in Rust 4 bytes over SGI's 80, so it runs from a hole through a jump at SGI's address.

The jump and its delay slot retire two instructions SGI's function does not, so these scenarios do not require the same count.
Callees are stubs; the global pointer table's slots hold flash-window addresses.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword

WINDOW = 0xC000_0000_1FC0_0000
POP, PRINT = 0x3D28C, 0x37D8C
SLOTS = [(GP - 31280, dword(WINDOW + POP)), (GP - 31168, dword(WINDOW + PRINT))]
DEV = BUF + 0x3000

# 0x37c0c: the line index sign-extended from 32 bits, then the line printed for each way with its data
for i, popped in enumerate((0x1000, 0x80000000, 0xFFFFFFFF, 0x123456789ABCDEF1, M64, 0, 0x7FFFFFFF)):
    s = Scenario(name="cache.print_scache_both_ways.%d" % i, function=0x37C0C, args=(DEV,), ram=RAM, regs={"gp": GP}, init=SLOTS,
                 stubs={POP: Stub(ret=popped, args=1, view=lambda m, a: (a[0],)),
                        PRINT: Stub(ret=[0x5000 + i, 0x6000 + i], args=3, view=lambda m, a: a[:3])},
                 note="the popped index sign-extended from 32 bits, printed with way 0 then way 1 and the data flag; the second print's answer returned")
    s.same_count = False
    ALL.append(s)
