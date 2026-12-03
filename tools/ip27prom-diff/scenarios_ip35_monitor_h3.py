"""Package ip35-monitor-h3 of the IP35 PROM rebuild: eight monitor routines in ip35/prom/src/monitor.rs (0x14b50, 0x3c8c0,
0x3d28c, 0x3d814, 0x3d948, 0x41d34, 0x43770, 0x43ce4). Callees are stubs; routines that call through the global pointer
table get its slots set to flash-window addresses. Only 0x3c8c0, which ends in a timed wait, must retire SGI's count: six
run from overflow holes (the jump adds two instructions) and the in-place 0x41d34 retires one to two off on each path.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

WINDOW = 0xC000_0000_1FC0_0000
STRINGS = WINDOW + 0x6EFA8
POOL = WINDOW + 0x76FA8
DEV = BUF + 0x3000
R = random.Random(0x35483)


def add(scn, same_count=False):
    scn.same_count = same_count
    ALL.append(scn)
    return scn


def slots(table):
    return [(GP + slot, dword(WINDOW + off)) for slot, off in table.items()]


# ---- 0x14b50: the stack top 0x14ac8 gets is what 0x3d28c pops with a flag, else 0
for i, (flag, popped) in enumerate(((0, 0x1234), (1, 0x1234), (M64, M64), (1 << 32, 5), (2, 0), (0, M64))):
    add(Scenario(name="monitor_h3.start_on_stack_command.%d" % i, function=0x14B50, args=(DEV, flag), ret_bits=0, ram=RAM,
                 stubs={0x3D28C: Stub(ret=popped, args=1), 0x14AC8: Stub(args=1)},
                 note="a nonzero flag (all 64 bits tested) pops the stack top from args; zero passes 0 and pops nothing"))

# ---- 0x3c8c0: seconds popped, as microseconds to the wait
for i, popped in enumerate((0, 1, 60, 0x7FFF_FFFF, 0x1_0000_0000, M64, R.getrandbits(64))):
    add(Scenario(name="monitor_h3.sleep_command.%d" % i, function=0x3C8C0, args=(DEV,), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=slots({-31280: 0x3D28C, -30528: 0x6B79C}),
                 stubs={0x3D28C: Stub(ret=popped, args=1), 0x6B79C: Stub(args=1)},
                 note="the popped seconds times 1,000,000 (modulo 2^64) go to the wait; args goes to the pop"), same_count=True)

# ---- 0x3d28c: pop from the stack of 8-byte slots at +1072, the count at +1200
MSG = [(GP - 31392, dword(WINDOW + 0x680CC)), (GP - 31376, dword(STRINGS))]
for i, count in enumerate((1, 2, 5, 15, 16, 0, 0xFFFF_FFFF, 3)):
    fill = b"".join(dword(R.getrandbits(64)) for _ in range(40))
    add(Scenario(name="monitor_h3.pop_word.%d" % i, function=0x3D28C, args=(DEV,), ram=RAM, regs={"gp": GP},
                 init=MSG + [(DEV + 1000, fill), (DEV + 1200, word(count))], out=[(DEV + 1000, 256)],
                 stubs={0x680CC: Stub(ret=7, args=1, view=lambda m, a: (a[0] - STRINGS,))},
                 note="a nonzero count steps down (32-bit wrap) and the slot comes back; zero prints a message and gives 0"))

# ---- 0x3d814: the word at +8 of the record, sign-extended, or 0 for no record
REC = BUF + 0x100
for i, (rec, v) in enumerate(((REC, 0x1234_5678), (REC, 0x8000_0000), (REC, 0xFFFF_FFFF), (REC, 0), (0, 0x55), (REC, 0x7FFF_FFFF))):
    add(Scenario(name="monitor_h3.symbol_value.%d" % i, function=0x3D814, args=(BUF + 0x200,), ram=RAM,
                 init=[(REC + 8, word(v) + word(0xDEAD_BEEF)), (BUF + 0x200, b"name\0")],
                 stubs={0x3D780: Stub(ret=rec, args=1, view=lambda m, a: (a[0] - BUF,))},
                 note="the word at +8 of what the lookup finds, sign-extended from 32 bits; no record gives 0"))

# ---- 0x3d948: push onto that stack, up to 16
for i, count in enumerate((0, 1, 14, 15, 16, 17, 0xFFFF_FFFF, 0xFFFF_FFFB)):
    value = R.getrandbits(64)
    add(Scenario(name="monitor_h3.push_word.%d" % i, function=0x3D948, args=(DEV, value), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 30376, dword(STRINGS)), (DEV + 1000, b"\xaa" * 256), (DEV + 1200, word(count))], out=[(DEV + 1000, 256)],
                 stubs={0x680CC: Stub(ret=0, args=1, view=lambda m, a: (a[0] - STRINGS,))},
                 note="a count below 16 (signed) stores in slot count+1 and steps; 16 or more prints a message and changes nothing"))

# ---- 0x41d34: store the hook at +72 of the table the symbol lookup finds
SYM, TBL = BUF + 0x500, BUF + 0x600


def lookup(ret):
    def f(m, a):
        m.model.write(a[0] + 8, dword(SYM))
        return ret
    return f


for i, (ret, hook) in enumerate(((0, 0x1FC3_03F4), (1, M64), (0xFFFF_FFFF, 0x1122_3344_5566_7788), (M64, 5), (M64, 0), (7, 0))):
    add(Scenario(name="monitor_h3.install_debug_hook.%d" % i, function=0x41D34, args=(hook,), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 29032, dword(POOL)), (SYM, dword(TBL)), (TBL, b"\xaa" * 128)], out=[(TBL, 128)],
                 stubs={0x41C18: Stub(ret=lookup(ret), args=1, view=lambda m, a: (int.from_bytes(m.model.read(a[0], 8), "big") - POOL,)),
                        0x680CC: Stub(ret=0, args=1, view=lambda m, a: (a[0] - POOL,))},
                 note="a lookup answer other than the full 64-bit -1 stores the hook at +72 of the table; -1 prints a message"))

# ---- 0x43770: the node register pair of a port
for i, (node, port, on) in enumerate(((0, 0, 0), (1, 1, 0), (2, 2, 1), (3, 3, 1), (0x7F, 0, 1), (5, 1, 1 << 32), (4, 2, 0), (M64, 3, 1), (6, 0xFFFF_FFFF, 1))):
    add(Scenario(name="monitor_h3.set_port_monitor.%d" % i, function=0x43770, args=(node, port, on), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 32680, dword(0x9200_0000_0180_0000))],
                 note="bit 1 of the port picks the block, bit 0 the register; on writes two commands, off one"))

# ---- 0x43ce4: three calls, the hook from the global pointer table
for i, a in enumerate((0, 1, 0x1234_5678_9ABC_DEF0, M64)):
    add(Scenario(name="monitor_h3.start_debug_session.%d" % i, function=0x43CE4, args=(a,), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 28992, dword(WINDOW + 0x303F4))],
                 stubs={0x41E58: Stub(args=1), 0x41D8C: Stub(args=2), 0x41D34: Stub(args=1, view=lambda m, a: (a[0] - WINDOW,))},
                 note="0x41e58 and 0x41d8c(-1) get the argument, the hook goes to 0x41d34"))
