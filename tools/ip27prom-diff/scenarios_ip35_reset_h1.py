"""Package reset-h1 of the IP35 PROM rebuild: the restart and exception entries that run with no stack (ip35/prom/src/reset.rs).

They are `naked_asm` in our words, so every scenario requires SGI's instruction count.
"""
from harness import KSEG1, Scenario, Stub
from scenarios_ip35 import ALL
from scenarios_ip35_reset1 import CPU_NUM, TIMER_WAIT, stop_on_wait

CAUSE, EPC, BADV, CONFIG = (13, 0), (14, 0), (8, 0), (27, 0)
STATUS = (12, 0)
HANDLER = 0x1F64        # the common exception handler, inside 0x1a24
HANDOFF = 0x7000        # where a handler parked in $f2 is run, a stub here
PARKED = KSEG1 + HANDOFF


def add(scn):
    scn.same_count = True
    ALL.append(scn)
    return scn


COMMON = {0x5390: Stub(args=0, name="park_registers"), 0x5C54: Stub(args=0, name="map_flash"),
          0x6B8F4: Stub(stop=True, args=2, name="restore_context"), HANDLER: Stub(stop=True, args=2, name="common_handler"),
          HANDOFF: Stub(stop=True, args=0, name="parked_handler")}
DEV = {0x9200000001608008: 0x1234}
CP0 = {STATUS: 0x30, CAUSE: 0x400, EPC: 0x9FC01234, BADV: 0xDEAD0000, CONFIG: 0}


def entry_cases(name, function, entry, stubs=None, cp0=None):
    """One entry taken three ways: a handler parked in $f2, one in $f1, and neither (the common handler)."""
    for tag, f1, f2 in (("f2", 0, PARKED), ("f1", 0x77, 0), ("none", 0, 0)):
        add(Scenario(name="reset_h1.%s.%s" % (name, tag), function=function, entry=entry, ret_bits=0, dev=dict(DEV),
                     regs={"f1": f1, "f2": f2, "ra": 0x1234560}, fout=(1, 2, 31), cp0=dict(cp0 or CP0),
                     stubs={**COMMON, **(stubs or {})}, reach=(("CALL",),) if tag == "none" else (),
                     note="parked handler in $f2 (jump), in $f1 (context restore with Status bit 1 cleared), or the common handler with the flash mapped"))


# ---- 0x1540: set up, progress tests, then the report and the disable
for i, (a0, ra) in enumerate(((0, 0), (0x55, 0x1234560))):
    add(Scenario(name="reset_h1.software_pod_entry_slot_3.%d" % i, function=0x1540, args=(a0,), regs={"ra": ra}, ret_bits=0,
                 stubs={0x1580: Stub(args=0), 0x1940: Stub(args=0), 0x5608: Stub(args=3), 0x50C34: Stub(stop=True, args=0, name="disable")},
                 reach=(("CALL",),), note="the report with 0, 253 and the message address, then the disable"))

# ---- 0x1fec: the LED flash loop, the code after it, and the four exception entries
for cpu in (0, 1, 3, 0x20):
    for waits in (2, 5):
        add(Scenario(name="reset_h1.led_flash.%d.%d" % (cpu, waits), function=0x1FEC, ret_bits=0, dev={CPU_NUM: cpu},
                     stubs={TIMER_WAIT: Stub(ret=stop_on_wait(waits), args=1)}, reach=(("CALL",),),
                     note="0x8f then 0 stored to the slot 0x90000000100000c0 + 8 * cpu with 500000 microseconds between"))
add(Scenario(name="reset_h1.led_flash.after_loop", function=0x1FEC, entry=0x1FEC + 0xAC, ret_bits=0,
             stubs={0x1580: Stub(args=0), 0x5608: Stub(args=3), 0x50C34: Stub(stop=True, args=0, name="disable")}, reach=(("CALL",),),
             note="the code after the loop: set-up, the report with 0, 253 and the message address, then the disable"))
for name, entry in (("general", 228), ("ecc", 472), ("tlb_refill", 716), ("xtlb_refill", 960)):
    entry_cases("exception_" + name, 0x1FEC, 0x1FEC + entry)

# ---- 0x24a0: the unimplemented exception entry
entry_cases("unimplemented_exception_entry", 0x24A0, 0x24A0)

# ---- 0x2594: the bevRePod entry, and at +256 the cache error and system interface error entry
stub_report = {0x5608: Stub(args=3), 0x50C34: Stub(stop=True, args=0, name="disable")}
for tag, f1, f2 in (("f2", 0, PARKED), ("f1", 0x77, 0), ("none", 0, 0)):
    add(Scenario(name="reset_h1.bev_repod_entry.%s" % tag, function=0x2594, ret_bits=0, dev=dict(DEV),
                 regs={"f1": f1, "f2": f2}, fout=(1, 2, 31), cp0=dict(CP0), stubs={**COMMON, **stub_report},
                 reach=(("CALL",),) if tag == "none" else (), note="the head, then the report with 0, 253 and the message address and the disable"))
for config in (0, 1 << 30, 1 << 31, 3 << 30, (3 << 30) | 0x1234):
    entry_cases("error_entry.config_%x" % (config & 0xFFFFFFFF), 0x2594, 0x2594 + 256, cp0={**CP0, CONFIG: config & 0xFFFFFFFF})

# ---- 0x518c: map the flash, point $sp into the window, the two calls, and clear two bits of $f0
for i, (cpu, local, f0, reg) in enumerate((
        (0, 0, 0, 0), (1, 3, 0xFFFFFFFFFFFFFFFF, 0xFF00000000), (3, 0x7F, 0x40002, 0x1100000000),
        (0x1F, 0x100, 0x5, 0xAB_CDEF_0123_4567), (0x20, 0x1_0000_0001, 0x4_0000, 0xFF00_0000_00))):
    add(Scenario(name="reset_h1.set_boot_stack_and_clear_pod_flags.%d" % i, function=0x518C, ret_bits=0, dev={CPU_NUM: cpu, 0x9200000001600000: reg},
                 regs={"f0": f0}, fout=(0,),
                 stubs={0x5CE0: Stub(args=0), 0x6B5D0: Stub(ret=local, args=0), 0x3AC8: Stub(args=1), 0x68F48: Stub(args=2)},
                 reach=(("CALL",),), note="sp from the slot number, the node and slot calls, and bits 1 and 18 of $f0 cleared"))
