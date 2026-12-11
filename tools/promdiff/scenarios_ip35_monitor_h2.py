"""Package ip35-monitor-h2 of the IP35 PROM rebuild: eight small monitor routines in ip35/prom/src/monitor.rs (0x3c90c,
0x3d2d4, 0x3d66c, 0x3dea8, 0x41b60, 0x43968, 0x43d1c, 0x43d44). Callees are stubs; the routines that call through the global
pointer table get its slots set to flash-window addresses. Each must retire SGI's instruction count.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

WINDOW = 0xC000_0000_1FC0_0000
POOL = BUF + 0x3000
R = random.Random(0x35482)


def add(scn):
    scn.same_count = True
    ALL.append(scn)
    return scn


def gp_slots(table):
    return [(GP + slot, dword(WINDOW + off)) for slot, off in table.items()]


# ---- 0x3c90c: the function at gp-30528 applied to what the function at gp-31280 gives
for i, cpu in enumerate((0, 1, 3, 0x7FFF_FFFF, 0xFFFF_FFFF_FFFF_FFF0, R.getrandbits(64))):
    add(Scenario(name="monitor_h2.chain_two_calls.%d" % i, function=0x3C90C, args=(cpu,), ram=RAM, regs={"gp": GP},
                 init=gp_slots({-31280: 0x3A20, -30528: 0x3A14}),
                 stubs={0x3A20: Stub(ret=lambda m, a: (a[0] * 5 + 7) & M64, args=1), 0x3A14: Stub(ret=lambda m, a: a[0] ^ 0x55, args=1)},
                 note="the first function's answer goes to the second and the second's answer comes back"))

# ---- 0x3d2d4: a character through the console object's write function
OBJ = BUF + 0x400
for i, c in enumerate((0x41, 0x0A, 0, 0xFF, 0x1_0000_0041, M64)):
    add(Scenario(name="monitor_h2.put_char.%d" % i, function=0x3D2D4, args=(c,), ret_bits=0, ram=RAM, init=[(OBJ + 32, dword(WINDOW + 0x3A14))],
                 stubs={0x3A38: Stub(ret=OBJ, args=0), 0x3A14: Stub(args=1)}, note="the character goes to the function at +32 of the object 0x3a38 gives"))

# ---- 0x3d66c: the length of a table entry, 0 for the last
BLK = BUF + 0x2000
TBL = BUF + 0x800
ENTRIES = [0x1000, 0x1800, 0x1800, 0x2000, 0x10, 0x8000_0000_0000_0000, 0x7FFF_FFFF_FFFF_FFFF, 0]
tbl = b"".join(dword(v) + dword(0xEE) for v in ENTRIES)
for i, (count, index) in enumerate(((5, 0), (5, 1), (5, 2), (5, 3), (5, 4), (8, 4), (8, 5), (8, 6), (1, 0), (0, M64), (0x8000_0000, 0x7FFF_FFFF), (0x1_0000_0003, 2), (2, M64))):
    add(Scenario(name="monitor_h2.table_entry_length.%d" % i, function=0x3D66C, args=(index, TBL), ram=RAM, regs={"gp": GP},
                 init=gp_slots({}) + [(GP - 30368, dword(BLK)), (BLK + 24888, word(count)), (TBL, tbl)],
                 note="the next entry's first doubleword less this one's; the last index, one less than the 32-bit count, gives 0"))

# ---- 0x3dea8: append a pair to a list of 64
REC = BUF + 0x4000
for i, n in enumerate((0, 1, 5, 62, 63, 64, 65, 0x7FFF_FFFF, 0xFFFF_FFFF)):
    kind, value = R.getrandbits(64), R.getrandbits(64)
    add(Scenario(name="monitor_h2.append_token.%d" % i, function=0x3DEA8, args=(REC, kind, value), ram=RAM,
                 init=[(REC, b"\xaa" * 0x440), (REC + 0x420, word(n))], out=[(REC, 0x440)] if n < 0x100 or n >= 0xFFFF_FFFF else [(REC + 0x400, 0x40)],
                 note="below 64 the pair goes in slot n and the count steps; from 64 on nothing changes; the address before the slot comes back"))

# ---- 0x41b60: set three doublewords, a word and a byte
for i, start in enumerate((0, 1, 0x1122334455667788, M64, R.getrandbits(64))):
    add(Scenario(name="monitor_h2.init_record.%d" % i, function=0x41B60, args=(BUF + 0x6000, start), ram=RAM,
                 init=[(BUF + 0x6000, b"\xaa" * 48)], out=[(BUF + 0x6000, 48)], note="start in the three doublewords, zero in the word and byte, 0 returned"))

# ---- 0x43968: a call with two zeros added
for i, (buf, n, ret) in enumerate(((BUF + 0x100, 80, 1), (BUF + 0x100, 8, 0), (0, 0, M64), (M64, M64, 0x1234_5678_9ABC), (BUF + 0x200, 47, 7))):
    add(Scenario(name="monitor_h2.call_with_zeros.%d" % i, function=0x43968, args=(buf, n), ram=RAM,
                 stubs={0x67DC8: Stub(ret=ret, args=4)}, note="0x67dc8 gets the two arguments and two zeros; its answer comes back"))

# ---- 0x43d1c and 0x43d44: the field-replaceable-unit analyzer is not implemented
for i, ret in enumerate((0, 5, M64)):
    add(Scenario(name="monitor_h2.fru_unsupported_a.%d" % i, function=0x43D1C, args=(WINDOW + 0x680CC,), ram=RAM, regs={"gp": GP},
                 init=[(GP - 29016, dword(POOL))], stubs={0x680CC: Stub(ret=ret, args=1, view=lambda m, a: (a[0] - POOL,))},
                 note="the text at +7424 of the pool goes to the print routine the argument names; 1 comes back whatever it returns"))
for i, (node, ret) in enumerate(((0, 0), (3, 9), (0x7F, M64), (M64, 1))):
    add(Scenario(name="monitor_h2.fru_unsupported_b.%d" % i, function=0x43D44, args=(node, WINDOW + 0x680CC), ram=RAM, regs={"gp": GP},
                 init=[(GP - 29016, dword(POOL))], stubs={0x680CC: Stub(ret=ret, args=2, view=lambda m, a: (a[0] - POOL, a[1]))},
                 note="the text at +7464 of the pool and the node go to the print routine; its answer comes back"))
