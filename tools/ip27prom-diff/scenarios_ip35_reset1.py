"""Package reset-1 of the IP35 PROM rebuild: the reset-vector slots, the entry stubs and the restart entries (ip35/prom/src/reset.rs).

The slots are tail calls in Rust, so they keep SGI's instruction count; the entry and restart code is SGI's instructions.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL

CPU_NUM = 0x9200000001000020
TIMER_WAIT = 0x6B79C


def add(scn):
    scn.same_count = True
    ALL.append(scn)
    return scn


def ra_stub(name=""):
    """A callee that never returns, logging the return address it was reached with."""
    return Stub(stop=True, args=0, name=name, view=lambda m, a: (m.r(31),))


# ---- the exception-vector and reset slots that jump to a routine
for slot, target in ((0x8, 0x1398), (0x10, 0x14B4), (0x18, 0x1540), (0x20, 0x14E4), (0x28, 0x1FEC), (0x30, 0x2594),
                     (0x38, 0x14CC), (0x40, 0x14D4), (0x48, 0x14DC), (0x50, 0x1538)):
    add(Scenario(name="reset1.slot_%05x" % slot, function=slot, ret_bits=0, reach=(("CALL",),), note="a jump to the routine at 0x%x" % target))

# ---- slot 11 and the stub tables call 0x24a0, which reads its slot from the return address
add(Scenario(name="reset1.slot_00058", function=0x58, ret_bits=0, stubs={0x24A0: ra_stub()}, reach=(("CALL",),),
             note="a call to 0x24a0 with the return address 0x60, the word after the slot"))
for fn, entries, jumps in ((0x100, (0x100, 0x108, 0x1F8, 0x200, 0x208, 0x278, 0x280, 0x288, 0x2F8, 0x300, 0x308, 0x378), (0x21C4, 0x22B8, 0x23AC, 0x2694)),
                           (0x380, (0x380, 0x388, 0x3F8), (0x20D0,))):
    for e in entries:
        add(Scenario(name="reset1.stub_%05x" % e, function=fn, entry=e, ret_bits=0,
                     stubs={0x24A0: ra_stub(), **{j: Stub(stop=True, args=0, name="jump_%x" % j) for j in jumps}}, reach=(("CALL",),),
                     note="the slot at 0x%x either jumps into the handler or calls 0x24a0 with its own return address" % e))

# ---- 0x14cc, 0x14d4, 0x14dc: jumps into the middle of 0x4474
for fn, target in ((0x14CC, 0x4854), (0x14D4, 0x48D8), (0x14DC, 0x491C)):
    add(Scenario(name="reset1.trampoline_%05x" % fn, function=fn, ret_bits=0, stubs={target: Stub(args=0, name="stage_%x" % target)}, reach=(("CALL",),),
                 note="a jump to 0x%x" % target))


def stop_on_wait(n):
    """The timer wait returns until its n-th call, which ends the run (the blink loop never ends)."""
    def f(m, args):
        if m.model.calls[TIMER_WAIT] >= n:
            m.stopped = m.done = True
            m.mu.emu_stop()
        return 0
    return f


# ---- 0x1398: set up, ask for the image io7prom, then blink progress code 0x82 for ever
for cpu in (0, 1, 3, 0x20):
    for waits in (2, 5):
        add(Scenario(name="reset1.restart_load_io7prom.%d.%d" % (cpu, waits), function=0x1398, ret_bits=0, dev={CPU_NUM: cpu},
                     stubs={0x58C34: Stub(args=2), TIMER_WAIT: Stub(ret=stop_on_wait(waits), args=1)}, reach=(("CALL",),),
                     note="the load request, then 0x82 and 0 stored to the slot 0x90000000100000c0 + 8 * cpu with 500000 microseconds between"))

# ---- 0x14b4 and 0x14e4: the other restart entries
add(Scenario(name="reset1.slave_restart_entry", function=0x14B4, ret_bits=0, stubs={0x4474: Stub(stop=True, args=0, name="slave_enter_pod")}, reach=(("CALL",),), note="set-up, flash mapping, then a jump to 0x4474"))
for i, f0 in enumerate((0, 0x1234, 0xFFFFFFFFFFFFFFFF, 0x108)):
    add(Scenario(name="reset1.software_pod_entry.%d" % i, function=0x14E4, ret_bits=0, regs={"f0": f0}, fout=(0,), stubs={0x5608: Stub(args=3), 0x50C34: Stub(stop=True, args=0, name="after_report")}, reach=(("CALL",),),
                 note="bits 0x108 set in $f0 and a report with 0, 253 and the message address"))
