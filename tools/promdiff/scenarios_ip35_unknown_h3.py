"""Package ip35-unknown-h3 of the IP35 PROM rebuild: twelve leftover routines in ip35/prom/src/unknown.rs: the five cache dump
commands (0x37d3c, 0x37e08, 0x37fac, 0x380dc, 0x38414), the secondary cache invalidate command (0x38a54), the interrupt level
lowering (0x3d254), the console text and key routines (0x43988, 0x50c9c), the two error walks with the mode two print record
(0x46268, 0x46298) and the node reset of the `hell` command (0x642b8).

Callees are stubs; the routines that call through the global pointer table get its slots set to flash-window addresses.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword

WINDOW = 0xC000_0000_1FC0_0000
R = random.Random(0x35483)


def add(scn):
    scn.same_count = True
    ALL.append(scn)
    return scn


def gp_slots(table):
    return [(GP + slot, dword(WINDOW + off)) for slot, off in table.items()]


# ---- the cache dump commands: the popped value sign-extended from 32 bits, then two calls with 0 and 1 and a data flag
POP = 0x3D28C
DEV = BUF + 0x3000
POPPED = (0x1000, 0x8000_0000, 0xFFFF_FFFF, 0x1234_5678_9ABC_DEF1, M64, 0, 0x7FFF_FFFF)
for name, fn, slot, target, data in (("print_dcache_both_ways_with_data", 0x37D3C, -31136, 0x37F30, 1),
                                     ("print_scache_both_ways_tags", 0x37E08, -31168, 0x37D8C, 0),
                                     ("print_dcache_both_ways_tags", 0x37FAC, -31136, 0x37F30, 0),
                                     ("print_scache_set_both_ways", 0x380DC, -31096, 0x38464, 1),
                                     ("print_dcache_index_both_bases", 0x38414, -31080, 0x3868C, 1)):
    for i, popped in enumerate(POPPED):
        add(Scenario(name="unknown_h3.%s.%d" % (name, i), function=fn, args=(DEV,), ram=RAM, regs={"gp": GP},
                     init=gp_slots({-31280: POP, slot: target}),
                     stubs={POP: Stub(ret=popped, args=1, view=lambda m, a: (a[0],)),
                            target: Stub(ret=[0x5000 + i, 0x6000 + i], args=3, view=lambda m, a: a[:3])},
                     note="the popped value sign-extended from 32 bits goes to the printer for 0 then 1 with the data flag %d; the second answer returns" % data))

# ---- 0x38a54: refused in mode 0 gives the refusal, else the secondary cache is invalidated
REFUSE, INVAL = 0x38BA8, 0x3084
for i, (refused, inval_ret) in enumerate(((0, 0x1234), (1, 0x77), (M64, 5), (2, 0), (0, M64), (0x1_0000_0000, 9))):
    s = add(Scenario(name="unknown_h3.invalidate_scache_command.%d" % i, function=0x38A54, args=(DEV + i,), ram=RAM, regs={"gp": GP},
                 init=gp_slots({-31016: REFUSE, -31008: INVAL}),
                 stubs={REFUSE: Stub(ret=refused, args=2, view=lambda m, a: a[:2]), INVAL: Stub(ret=inval_ret, args=0)},
                 note="the refusal check gets the monitor and 0; any nonzero answer returns, zero runs the invalidate and returns its answer"))
    s.same_count = False  # the branch slot is a nop here (SGI's holds the return's reload): one more retired when refused, one fewer otherwise

# ---- 0x3d254: two level stores through the pointer at gp-32144, 12 and 14 plus the slice's low bit
PEND = 0x9200_0000_0100_0090
for i, cpu in enumerate((0, 1, 2, 3, 0x1_0000_0001, M64, 0x8000_0000_0000_0000)):
    add(Scenario(name="unknown_h3.lower_slice_interrupt_levels.%d" % i, function=0x3D254, ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=gp_slots({-31424: 0x6B530}) + [(GP - 32144, dword(PEND))], dev={PEND: 0},
                 stubs={0x6B530: Stub(ret=cpu, args=0)},
                 note="the slice number's low bit added to 12, then to 14, stored in that order at the pending-modify register"))

# ---- 0x43988, 0x50c9c: a function at +40 and +16 of the object 0x3a38 gives
OBJ = BUF + 0x400
for i, text in enumerate((0x1234, M64, 0, BUF + 0x800)):
    add(Scenario(name="unknown_h3.console_write_text.%d" % i, function=0x43988, args=(text,), ret_bits=0, ram=RAM,
                 init=[(OBJ + 40, dword(WINDOW + 0x3A14))],
                 stubs={0x3A38: Stub(ret=OBJ, args=0), 0x3A14: Stub(args=1)}, note="the text goes to the function at +40 of the object 0x3a38 gives"))
for i, key in enumerate((0x71, 0, M64, 3, 4)):
    add(Scenario(name="unknown_h3.console_read_key.%d" % i, function=0x50C9C, ram=RAM,
                 init=[(OBJ + 16, dword(WINDOW + 0x3A14))],
                 stubs={0x3A38: Stub(ret=OBJ, args=0), 0x3A14: Stub(ret=key, args=0)}, note="the function at +16 of the object 0x3a38 gives is called and its answer returned"))

# ---- 0x46268, 0x46298: the error walks with the record (the print pointer at gp-28984, a zero word, a two)
PRINT = 0x680CC
rec = lambda m, a: struct.unpack(">QII", bytes(m.model.read(a[-1], 16)))
for i, (heading, trailer, ret) in enumerate(((0, 0, 0), (BUF + 0x100, BUF + 0x200, 1), (M64, 0x1234_5678_9ABC, M64), (1, 2, 0x55))):
    add(Scenario(name="unknown_h3.walk_error_nodes_printing_mode_two.%d" % i, function=0x46268, args=(heading, trailer), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=gp_slots({-28984: PRINT}),
                 stubs={0x119CC: Stub(ret=ret, args=3, view=lambda m, a: (a[0], a[1], struct.unpack(">QII", bytes(m.model.read(a[2], 16)))))},
                 note="0x119cc gets the two arguments and the record of the print pointer, a zero word and a two"))
    add(Scenario(name="unknown_h3.walk_error_nodes_quiet_mode_two.%d" % i, function=0x46298, args=(heading, trailer), ret_bits=64, ram=RAM, regs={"gp": GP},
                 init=gp_slots({-28984: PRINT}),
                 stubs={0x11C08: Stub(ret=ret, args=1, view=lambda m, a: struct.unpack(">QII", bytes(m.model.read(a[0], 16))))},
                 note="0x11c08 gets the record of the print pointer, a zero word and a two; its answer returns"))

# ---- 0x642b8: a count down of 0x40000, then 1 at +0x10 and 6 at +0x8 of the network interface registers
NI = 0x9200_0000_0168_0000
for i, (a, b) in enumerate(((0, 0), (M64, M64), (5, 0x1234))):
    add(Scenario(name="unknown_h3.reset_node_for_hell.%d" % i, function=0x642B8, ret_bits=0, dev={NI + 8: a, NI + 0x10: b},
                 stubs={0x40E0: Stub(ret=0, args=1)},
                 note="the wait, then the two register stores in SGI's order"))
