"""Package ip35-leaf-r9 of the IP35 PROM rebuild: the leaf routines in ip35/prom/src/leaf.rs that call other routines or
return table addresses.

The routines that call others run with those callees stubbed, so only the routine's own arguments and result are compared.
Rust retires a different instruction count than SGI for some of these, so the scenarios do not require the same count.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def args_for(seed, n):
    r = random.Random(seed)
    return tuple(r.getrandbits(64) for _ in range(n))


TABLE_ADDRESSES = [
    (0x331F0, "l"), (0x33210, "m"), (0x3324C, "n"), (0x3326C, "o"), (0x3328C, "p"), (0x332AC, "q"),
    (0x332CC, "r"), (0x332EC, "s"), (0x3330C, "t"), (0x3332C, "u"), (0x3334C, "v"),
]
for off, letter in TABLE_ADDRESSES:
    for i in range(3):
        add(Scenario(name="leaf.pool_table_address_%s.%d" % (letter, i), function=off,
                     args=args_for(off + i, 4), ret_bits=64,
                     note="the table's address; the argument registers do not matter"))

# Only the low word of $v0 on entry reaches the address; SGI shifts it to the high half.
for i, v0 in enumerate([0xFFFFFFFFC0000000, 0x12345678, 0x0000000000000000, 0xFFFFFFFF_FFFFFFFF]):
    add(Scenario(name="leaf.pool_table_address_w.%d" % i, function=0x33230, regs={2: v0}, ret_bits=64,
                 note="entered with $v0 set; the low word moves to the high half and the table's offset is added"))

for i in range(3):
    add(Scenario(name="leaf.report_node_words.%d" % i, function=0x2CFA8, args=args_for(0x2CFA8 + i, 4), ret_bits=64,
                 stubs={0x6B5D0: Stub(ret=0x30 + i, args=1), 0x55B34: Stub(ret=0, args=2),
                        0x680CC: Stub(ret=0x40 + i, args=4)},
                 note="the local byte's node words gathered, then the header printed; the print's result returned"))

for i, byte in enumerate([0x00, 0x5A, 0x1FF]):
    add(Scenario(name="leaf.copy_row_text_for_byte.%d" % i, function=0x2DBB8, args=(0x1000 + 0x100 * i, byte),
                 ret_bits=64, stubs={0x69728: Stub(ret=0x2000 + i, args=1), 0x675C8: Stub(ret=0x3000 + i, args=2)},
                 note="the byte's low eight bits pick the row; the copy's result returned"))

for i in range(3):
    add(Scenario(name="leaf.install_console_writer.%d" % i, function=0x303F4, args=args_for(0x303F4 + i, 2), ret_bits=64,
                 stubs={0x29548: Stub(ret=0x55 + i, args=4)},
                 note="the console writer's address and a zero argument to the routine; returns zero"))
