"""Package ip35-small-r7 of the IP35 PROM rebuild: eighteen small routines of no common family, in unknown.rs: an error
node walk with a five-level print record, eleven string-pool address returns, a local node register clear, a pool span
pass after a setup call, two table readers, a hardware dump with no flags, and an absolute value.

Callees are stubs. The pool address returns are constants, so each gets two calls; a stack record is read back by content.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x11e0c: the error walk with the print record (routine, zero word, five)
for i, ret in enumerate((0, 0x55, M64)):
    add(Scenario(name="unknown.walk_error_nodes_with_print_record.%d" % i, function=0x11E0C, ret_bits=64,
                 stubs={0x11C08: Stub(ret=ret, args=1, view=lambda m, a: struct.unpack(">QII", bytes(m.model.read(a[0], 16))))},
                 note="0x11c08 gets the record of the print routine 0x680cc, a zero word and a five; its return value passes through"))

# ---- 0x1265c..0x1271c, 0x1b538..0x1b598: string-pool addresses (constants)
POOL_FNS = (0x1265C, 0x1267C, 0x1269C, 0x126BC, 0x126DC, 0x126FC, 0x1271C, 0x1B538, 0x1B558, 0x1B578, 0x1B598)
for off in POOL_FNS:
    for i, args in enumerate(((), (M64, 3, 7, 0x1234))):
        add(Scenario(name="unknown.pool_address.%x.%d" % (off, i), function=off, args=args, note="the address is a constant: the registers in are ignored"))

# ---- 0x18250: clears the register at 0x20d0000 of the local node (node from 0x6b5d0)
for node in (0, 1, 2, 3):
    addr = (node << 33) | 0x9600_0000_020D_0000
    add(Scenario(name="unknown.clear_local_node_register.%d" % node, function=0x18250, ret_bits=0, dev={addr: 0xFFFF_FFFF},
                 stubs={0x6B5D0: Stub(ret=node, args=0)}, note="the local node's number shifted to its address, then a word cleared there"))

# ---- 0x1844c: 0x46298, then 0x46268 on the pool span
for i, ret in enumerate((0, 1, M64)):
    add(Scenario(name="unknown.call_then_pass_pool_span.%d" % i, function=0x1844C,
                 stubs={0x46298: Stub(ret=0, args=0), 0x46268: Stub(ret=ret, args=2)},
                 note="0x46298 with no arguments, then 0x46268 gets the 48-byte span at pool offset 11888 and its return passes through"))

# ---- 0x18b20, 0x18b58: table entries by index (low 32 bits, eight bytes each)
for off in (0x18B20, 0x18B58):
    for i, idx in enumerate((0, 1, 7, 0x100, 0x1_0000_0003)):
        add(Scenario(name="unknown.read_table_entry.%x.%d" % (off, i), function=off, args=(idx,),
                     note="the doubleword at the index in the table of the image; the high 32 bits of the index are dropped"))

# ---- 0x1a664: the hardware dump with zero options
for i, a0 in enumerate((0, BUF, M64, 0x1234_5678_9ABC)):
    add(Scenario(name="unknown.disassemble_instruction_default.%d" % i, function=0x1A664, args=(a0,), ret_bits=64,
                 stubs={0x18D5C: Stub(ret=0x42 + i, args=3)},
                 note="0x18d5c with a0 and two zero arguments; its return value passes through"))

# ---- 0x1b4bc: absolute value of the fourth argument (negative ones negated as 32 bits)
for i, a3 in enumerate((5, 0, M64, 0xFFFF_FFFF_8000_0000, 0x8000_0000_0000_0005)):
    add(Scenario(name="unknown.absolute_value.%d" % i, function=0x1B4BC, args=(1, 2, 3, a3), ret_bits=64,
                 note="the fourth argument as is when not negative, else 0 minus its low 32 bits, sign-extended"))
