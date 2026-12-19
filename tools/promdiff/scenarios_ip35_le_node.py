"""The local node number the reset path reads from the identity register at `0x9200000001600000` (ip35/prom).

Every scenario here runs in both byte orders (`run.py --only ^le_node.`; a little-endian ELF is checked in `build-all.sh`). The register
holds the node in bits 39:32 and, in the model, 0x2301206c in the low word, so a little-endian load that skips the reversal reads 0x23, node 35.
The processor number is 0 throughout: the routines load that register raw too, which is not what these scenarios pin.
"""
from harness import KSEG1, Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM
from scenarios_ip35_cache_h1 import CPUNUM, ICLR, DCLR, SCLR, MAP, NEXT, SETF5, SETUP, TAGS, TABLE0, logs_sp
from scenarios_ip35_reset_h1 import HANDOFF, PARKED

IDENT = 0x9200000001600000
LOW = 0x2301206C
# The node in bits 39:32 over the model's low word; 0x23 in the byte below the node is the value that reads as 35 when not reversed.
REGS = (LOW, 5 << 32 | LOW, 0x7F << 32 | LOW, 0xFF << 32 | LOW)
PROGRESS = [(TABLE0 & ~0xFFF, (TABLE0 & ~0xFFF) + 0x1000)]


def add(scn):
    ALL.append(scn)
    return scn


for i, reg in enumerate(REGS):
    # The progress codes it stores are doublewords in SGI's order, a separate byte-order defect: the table is opaque here.
    add(Scenario(name="le_node.set_up_cached_stack.%d" % i, function=0x5010, ret_bits=0, ram=RAM + PROGRESS, opaque=tuple(PROGRESS),
                 dev={CPUNUM: 0, IDENT: reg}, regs={"f0": 0, "f5": 0, "f6": 0}, fout=(0, 6),
                 stubs={MAP: Stub(args=0), ICLR: Stub(args=0), DCLR: Stub(args=0), TAGS: logs_sp(3), SETF5: logs_sp(1), SETUP: logs_sp(2)},
                 reach=(("CALL",),), note="the node field of the identity register is the second argument of 0x68f48"))
    add(Scenario(name="le_node.switch_stack_and_continue.%d" % i, function=0x56F0, args=(BUF + 0x8000,), ret_bits=0, ram=RAM, dev={IDENT: reg},
                 regs={"f5": 0}, fout=(5,),
                 stubs={ICLR: Stub(args=0), DCLR: Stub(args=0), SCLR: Stub(args=0), SETF5: logs_sp(1), SETUP: logs_sp(2),
                        NEXT: Stub(args=4, stop=True)},
                 reach=(("CALL",),), note="the node field of the identity register is the second argument of 0x68f48"))
    add(Scenario(name="le_node.set_boot_stack.%d" % i, function=0x518C, ret_bits=0, dev={CPUNUM: 0, IDENT: reg}, regs={"f0": 0}, fout=(0,),
                 stubs={0x5CE0: Stub(args=0), 0x6B5D0: Stub(ret=0, args=0), 0x3AC8: Stub(args=1), 0x68F48: Stub(args=2)},
                 reach=(("CALL",),), note="the node field of the identity register is the second argument of 0x68f48"))
    add(Scenario(name="le_node.restart_with_cleared_caches.%d" % i, function=0x525C, ret_bits=0, dev={CPUNUM: 0, IDENT: reg},
                 regs={"f0": 0, "f6": 0}, fout=(0, 6),
                 stubs={0x5C54: Stub(args=0), 0x2EF0: Stub(args=0), 0x2F80: Stub(args=0), 0x2FFC: Stub(args=0), 0x5DD8: Stub(args=1),
                        0x6B5D0: Stub(ret=0, args=0), 0x3AC8: Stub(args=1), 0x68F48: Stub(args=2)},
                 reach=(("CALL",),), note="the node field of the identity register is the argument of 0x5dd8 and the second of 0x68f48"))

    # The soft reset handler: the node picks the launch block (0x9600000000003000 in the node's own space) it looks for, and the one it clears
    # once a handler is parked in it. The magic that gates the second is a doubleword in SGI's order, read raw: its own defect, so enter past it.
    block = 0x9600000000003000 | (reg >> 32 & 0xFF) << 33
    soft_reset = {0x5C54: Stub(args=0), 0x1374: Stub(args=0), 0x5608: Stub(args=3), 0x50C34: Stub(stop=True, args=0, name="disable"),
                  0x5764: Stub(args=1), 0x5404: Stub(args=0), HANDOFF: Stub(stop=True, args=0, name="launched")}
    add(Scenario(name="le_node.soft_reset_find_block.%d" % i, function=0x1A24, entry=0x1D30, ret_bits=0, dev={CPUNUM: 0, IDENT: reg, block: 0},
                 stubs=soft_reset, reach=(("DR", IDENT),), note="the node picks the launch block the handler reads"))
    add(Scenario(name="le_node.soft_reset_clear_block.%d" % i, function=0x1A24, entry=0x1DD4, ret_bits=0, dev={CPUNUM: 0, IDENT: reg},
                 regs={"k0": block, "k1": PARKED, "f31": 0x1234560}, stubs=soft_reset, reach=(("DR", IDENT),),
                 note="the node picks the window 0x9000 above the launch block that is handed on, the handler parked in the block entered"))
