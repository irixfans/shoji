"""Package reset-r5 of the IP35 PROM rebuild: two reset-subsystem routines in ip35/prom/src/reset.rs, and the tail jump
that 0x1538 is.

Rebuilt routines retire fewer instructions than SGI's, so these scenarios do not require the same count.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword

WINDOW = 75 << 57        # 0x9600000000000000: node n's table window is at +(n << 33)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x43f0: base plus index times entry size, from the node's window, or-ed with the window address
for i, (node, index, base, size) in enumerate([
        (0, 0, 0x1000, 0x40), (0, 3, 0x1000, 0x40), (5, 7, 0x2_0000, 0x100), (0x7F, 1, 0x30, 0x10),
        (1, 2, 0x8000_0000, 0x7FFF_FFFF), (2, 0x1_0000_0003, 0x400, 0x20), (3, 4, 0x400, 0xFFFF_FFF0),
        (4, M64, 0x400, 0x20), (6, 0x8000_0000, 0x1_0000_0000, 0x2), (7, 5, M64, 0x8)]):
    win = WINDOW | (node << 33)
    add(Scenario(name="reset_r5.node_table_entry.%d" % i, function=0x43F0, args=(node, index),
                 dev={win | 0x2008: base, win | 0x2028: size},
                 note="the entry size is a 32-bit product with the index; the sum with the table base is or-ed with the window"))

# ---- 0x50be4: clear a doubleword at +80 of the window's pair, then mark the processor's slot with 134
LOW, HIGH = 0x9200000001C00000, 0x9200000000000000
for i, (nasid, cpu) in enumerate([(0, 0), (0, 1), (0, 2), (0, 3), (5, 0), (5, 1), (5, 2), (5, 3), (0x7F, 6), (1, 0xFFFF_FFFF_FFFF_FFFF),
                                  (2, 0x10), (3, 0x11)]):
    window = HIGH if cpu & 2 else LOW
    add(Scenario(name="reset_r5.clear_cpu_register_and_mark_slot.%d" % i, function=0x50BE4, args=(nasid, cpu), ram=RAM,
                 regs={"gp": GP}, ret_bits=0,
                 init=[(GP - 32680, dword(LOW)), (GP - 32536, dword(HIGH))],
                 dev={(window + (nasid << 33) + ((cpu & 1) << 3) + 80) & M64: 0x1234},
                 stubs={0x6B594: Stub(ret=0, args=3)},
                 note="the window comes from gp slot -32536 when bit 1 of cpu is set, else -32680; the store is a zero doubleword"))

# ---- 0x1538: a tail jump to 0x680cc, with every argument register passed on
for i, args in enumerate([(BUF, 1, 2, 3, 4, 5, 6, 7), (0, M64, 0x55, 0x66, 7, 8, 9, 10)]):
    add(Scenario(name="reset_r5.print_trampoline.%d" % i, function=0x1538, args=args, ret_bits=0,
                 stubs={0x680CC: Stub(ret=0x77, args=8)},
                 note="0x680cc is reached with the caller's eight argument registers and its answer is the caller's"))
