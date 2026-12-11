"""Package ip35-leaf-r8 of the IP35 PROM rebuild: the leaf routines in ip35/prom/src/leaf.rs.

The table and string address routines return constants or read one pointer from the global pointer table; they take
no branches, so each runs with several argument registers and the global pointer table's own values. The table entry
reader has two branches (bit 12 of its argument) and runs with entries that take each. Rust retires fewer
instructions than SGI for some of these, so the scenarios do not require the same count.
"""
import random

from harness import Scenario
from scenarios_ip35 import ALL

POOL_TABLE_ADDRESSES = [
    (0x1B5B8, "a"), (0x1B5D8, "b"), (0x1B5F8, "c"), (0x1B618, "d"), (0x1B638, "e"), (0x1B658, "f"),
    (0x1B678, "g"), (0x1B698, "h"), (0x1B6B8, "i"), (0x1B6F4, "k"),
]
STRING_ADDRESSES = [0x27BA8, 0x27BB4, 0x27BC0, 0x27BCC, 0x27BD8, 0x27BE4, 0x27BF0, 0x27BFC, 0x27C08, 0x27C14]


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def args_for(seed, n):
    r = random.Random(seed)
    return tuple(r.getrandbits(64) for _ in range(n))


for off, letter in POOL_TABLE_ADDRESSES:
    for i in range(3):
        add(Scenario(name="leaf.pool_table_address_%s.%d" % (letter, i), function=off,
                     args=args_for(off + i, 4), ret_bits=64,
                     note="the table's address; the argument registers do not matter"))

# Only the low 32 bits of $v0 on entry reach the address; SGI shifts them to the high half.
for i, v0 in enumerate([0xFFFFFFFFC0000000, 0x12345678, 0x0000000000000000, 0xFFFFFFFF_FFFFFFFF]):
    add(Scenario(name="leaf.pool_table_address_j.%d" % i, function=0x1B6D8, regs={2: v0}, ret_bits=64,
                 note="entered with $v0 holding the high half of the address; SGI shifts it up 32 bits"))

for i in range(3):
    add(Scenario(name="leaf.do_nothing.%d" % i, function=0x1B9D4, args=args_for(900 + i, 4), ret_bits=0,
                 note="returns with the arguments untouched"))

ENTRIES = [0, 3, 7, 8, 0x1000, 0x1005, 0x1008, 0xFFFF_FFFF_FFFF_FFF8, 0xFFFF_FFFF_FFFF_EFF8, 0x0000_0000_0000_0FFF]
for i, e in enumerate(ENTRIES):
    add(Scenario(name="leaf.read_table_entry.%d" % i, function=0x1B9DC, args=(e,), ret_bits=64,
                 note="the entry's word from the table picked by bit 12, index from the low three bits"))

for off in STRING_ADDRESSES:
    for i in range(2):
        add(Scenario(name="leaf.string_address.%x.%d" % (off, i), function=off, args=args_for(off + i, 4),
                     ret_bits=64,
                     note="the string's address: the global pointer table's base slot plus a constant"))
