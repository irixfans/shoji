"""Package ip27-reset-1: the exception call slots (0x39c), the restart entries (0x1a58), the exception reporter (0x2788), the POD-entry report (0x2934), the
fatal-reset entry (0x5340) and the exception trace printer (0x28624).

The first five are SGI's instructions in assembly (they run with no stack, and the vector table jumps into 0x1a58), so their scenarios show the paths the bytes
reach. The trace printer is Rust: a chain of frames in RAM, each a `daddiu sp,sp,-n` word and an `sd ra,off(sp)` word, walked back from a saved PC."""
import random
import struct

from fuzz import FZ, fuzz
from harness import Scenario, Stub
from scenarios import GP, add

MACHINE_TYPE = 0x9000000010000090
CPU_NUM = 0x9200000001000020
TIMER_WAIT = 0x5AD88
K1_WINDOW, MAPPED_WINDOW, ODD_WINDOW = 0xFFFFFFFFBFC01234, 0xC00000001FC12345, 0xC000000011C00010
OUTSIDE = (0x9000000000100000, 0xFFFFFFFF80001000, 0xC000000012000000)


def stop_on_wait(n):
    """The timer wait returns until its n-th call, which ends the run (the indicator loop never ends)."""
    def f(m, args):
        if m.model.calls[TIMER_WAIT] >= n:
            m.stopped = m.done = True
            m.mu.emu_stop()
        return 0
    return f


def ra_view(m, args):
    return (m.r(31),)


def stop(name, args=0):
    return Stub(stop=True, args=args, name=name, view=ra_view)


STEPS = {0x1CD8: Stub(args=0, name="clear_registers"), 0x5914: Stub(args=0, name="map_flash"), 0x2174: Stub(args=0, name="progress_marks")}

# 0x39c: the slot a processor enters at calls 0x2d3c; the return address says which one.
for entry in (0x39C, 0x3A0, 0x3B8, 0x3F8):
    add(Scenario("ip27_reset_1.fn_0039c.slot_%03x" % entry, 0x39C, entry=entry, ret_bits=0, stubs={0x2D3C: stop("entry_common")}, reach=(("CALL", "entry_common"),),
                 note="a jal into the common exception entry from this slot"))

# 0x1a58: the zeroing routine, then each restart entry.
add(Scenario("ip27_reset_1.fn_01a58.zero_fp", 0x1A58, regs={"f0": 1, "f1": 2, "f2": 3, "f3": 4, "f4": 5, "f5": 6}, fout=(0, 1, 2, 3, 4, 5), ret_bits=0,
             note="$f0 to $f4 zeroed and the return through the saved ra; $f5 left"))
for cpu in (0, 1, 3):
    for mt in (0, 1):
        add(Scenario("ip27_reset_1.fn_01a58.restart_load_io6.%d.%d" % (cpu, mt), 0x1A58, entry=0x1A78, ret_bits=0, dev={CPU_NUM: cpu, MACHINE_TYPE: mt},
                     stubs={**STEPS, 0x4CB0: Stub(args=0, name="reset_step_a"), 0x47C9C: Stub(args=2, name="load_baseio"), TIMER_WAIT: Stub(ret=stop_on_wait(3), args=1)},
                     reach=(("CALL", "load_baseio"),), note="reset steps, the IO6 PROM load, then 0x82 and 0 to this processor's indicator 500000 microseconds apart"))
add(Scenario("ip27_reset_1.fn_01a58.cannot_load", 0x1A58, entry=0x1BDC, ret_bits=0, stubs={0x5340: Stub(args=3, name="fatal"), 0x38FE0: stop("disable")}, reach=(("CALL", "disable"),),
             note="error 253 \"RestartMaster can't load IO6prom\" and the CPU disabled"))
add(Scenario("ip27_reset_1.fn_01a58.entry_1c0c", 0x1A58, entry=0x1C0C, ret_bits=0, stubs={**STEPS, 0x4884: stop("launch_wait")}, reach=(("CALL", "launch_wait"),),
             note="clear and map, then a jump to the launch wait"))
for entry, target in ((0x1C24, 0x4BD0), (0x1C2C, 0x4C34), (0x1C34, 0x4C78)):
    add(Scenario("ip27_reset_1.fn_01a58.entry_%04x" % entry, 0x1A58, entry=entry, ret_bits=0, stubs={target: stop("jump_%x" % target)}, reach=(("CALL", "jump_%x" % target),),
                 note="a plain jump into the launch wait's body at 0x%x" % target))
for f0 in (0, 0x1234, 0xFFFFFFFFFFFFFFFF):
    add(Scenario("ip27_reset_1.fn_01a58.software_entry_io6.%x" % (f0 & 0xFFFF), 0x1A58, entry=0x1C3C, ret_bits=0, regs={"f0": f0}, fout=(0,),
                 stubs={**STEPS, 0x5340: Stub(args=3, name="fatal"), 0x38FE0: Stub(args=0, name="disable"), 0x57844: stop("print")}, reach=(("CALL", "print"),),
                 note="$f0 gets bits 0x108, error 253 \"Software entry into POD mode from IO6 POD mode\", the disable returning, then a jump to the print routine"))
add(Scenario("ip27_reset_1.fn_01a58.software_entry", 0x1A58, entry=0x1C98, ret_bits=0,
             stubs={0x1CD8: Stub(args=0, name="clear_registers"), 0x2174: Stub(args=0, name="progress_marks"), 0x5340: Stub(args=3, name="fatal"), 0x38FE0: stop("disable")},
             reach=(("CALL", "disable"),), note="error 253 \"Software entry into POD mode\" and the CPU disabled"))
add(Scenario("ip27_reset_1.fn_01a58.entry_1c90", 0x1A58, entry=0x1C90, ret_bits=0, stubs={0x57844: stop("print")}, reach=(("CALL", "print"),), note="the jump to the print routine"))

# 0x2788: the exception PC in each boot flash window decides whether the kind-1 report comes first.
for i, epc in enumerate((K1_WINDOW, MAPPED_WINDOW, ODD_WINDOW) + OUTSIDE):
    for cpu, mt in ((0, 0), (2, 1)):
        add(Scenario("ip27_reset_1.fn_02788.epc_%d.%d" % (i, cpu), 0x2788, args=(77 + i, 0x1234 + i), ret_bits=0, cp0={(14, 0): epc}, dev={CPU_NUM: cpu, MACHINE_TYPE: mt},
                     stubs={0x5340: Stub(args=3, name="fatal"), 0x38FE0: Stub(args=0, name="disable"), TIMER_WAIT: Stub(ret=stop_on_wait(4), args=1)},
                     reach=(("CALL", "fatal"),), note="the PC inside or outside the three windows: one or two reports, the disable returning, then 0x8f and 0 on the indicator"))
add(Scenario("ip27_reset_1.fn_02788.disable_stops", 0x2788, args=(5, 6), ret_bits=0, cp0={(14, 0): OUTSIDE[0]},
             stubs={0x5340: Stub(args=3, name="fatal"), 0x38FE0: stop("disable")}, reach=(("CALL", "disable"),), note="the disable that does not return ends the run after the first report"))

# 0x2934: the POD-entry report.
add(Scenario("ip27_reset_1.fn_02934.report", 0x2934, ret_bits=0, stubs={0x1CD8: Stub(args=0, name="clear_registers"), 0x5340: Stub(args=3, name="fatal"), 0x38FE0: stop("disable")},
             reach=(("CALL", "disable"),), note="clear, then error 253 \"Entering POD mode after flashing LEDs\" and the CPU disabled"))

# 0x5340: kinds 0, 1 and 2 pick a reset step; any other kind is negated (32-bit) before the report.
STEP_STUBS = {0x5AC50: Stub(args=0, name="counter_init"), 0x4CB0: Stub(args=0, name="step_a"), 0x4ED0: Stub(args=0, name="step_b"), 0x4FA4: Stub(args=0, name="step_c"),
              0x3866C: stop("report", 4)}
for kind in (0, 1, 2, 3, 0xFFFFFFFFFFFFFFFF, 0x7FFFFFFF):
    for cpu, mt in ((0, 0), (1, 1)):
        add(Scenario("ip27_reset_1.fn_05340.kind_%x.%d" % (kind & 0xFFFFFFFF, cpu), 0x5340, args=(kind, 253, 0xC000000000001234), ret_bits=0, cp0={(12, 0): 0x1234},
                     dev={CPU_NUM: cpu, MACHINE_TYPE: mt}, stubs=STEP_STUBS, reach=(("CALL", "report"),),
                     note="Status set, 0x23 on the indicator, the counter started, the step for the kind and the report with the caller's return address"))

# 0x28624: a chain of frames in RAM, walked back from a saved PC. Function f's code sits at F(f), its pc (a call site) at F(f) + 0x70.
BUF = FZ + 0x100
STACK = FZ + 0x2000


def code_at(f):
    return FZ + 0xF000 - f * 0x80


def trace_state(r, a, n=None):
    """Frames for the chain: n frames, each with a `daddiu sp,sp,-size` and an `sd ra` word; flags make a frame skip one, put the store out of reach or hide it."""
    n = n if n is not None else r.choice((0, 1, 2, 3, 5, 33))
    sp = STACK
    writes = []
    pcs = [code_at(f) + 0x70 for f in range(n + 1)]
    sps = [sp]
    for f in range(n):
        size = r.choice((0x30, 0x40) if n > 32 else (0x30, 0x40, 0x100, 0x7F0))
        off = r.choice((8, 0x10, 0x28)) % size
        slot = r.choice((1, 2, 5, 32)) if f != 1 or r.random() < 0.5 else 33
        hdr = struct.pack(">I", 0x67BD0000 | ((0x10000 - size) & 0xFFFF))
        writes.append((code_at(f), hdr))
        if r.random() < 0.3:                       # a decoy that is not a frame start: a zero immediate, and a different register
            writes.append((code_at(f) + 0x30, struct.pack(">I", 0x67BD8000)))
            writes.append((code_at(f) + 0x34, struct.pack(">I", 0x67BE0000 | ((0x10000 - size) & 0xFFFF))))
        writes.append((code_at(f) + 4 * slot, struct.pack(">I", 0xFFBF0000 | off)))
        writes.append((sps[-1] + off, struct.pack(">Q", pcs[f + 1] + 8)))
        sps.append(sps[-1] + size)
    ctx = FZ + 0x200
    writes += [(BUF, struct.pack(">Q", ctx)), (ctx + 232, struct.pack(">Q", sps[0])), (ctx + 272, struct.pack(">Q", pcs[0]))]
    return writes, sps[0], pcs[0]


def printf_args(m, args):
    """The format, and the two numbers only the per-frame line takes (SGI's other lines leave $a1 and $a2 unset)."""
    pool = struct.unpack(">Q", m.model.read(GP - 32552, 8))[0]
    return tuple(args[:3]) if args[0] == pool + 12040 else tuple(args[:1])


def make_trace(i):
    writes, sp, pc = trace_state(random.Random("ip27_reset_1.trace.%d" % i), (), 40 if i == 21 else None)
    parse = i % 3 == 2
    fault = i % 7 == 3
    add(Scenario("ip27_reset_1.fn_28624.trace.%d" % i, 0x28624, args=(BUF, 1 if parse else 0), regs={"gp": GP}, ram=[(FZ, FZ + 0x10000)], init=writes, ret_bits=0, budget=400000,
                 stubs={0x32CBC: Stub(ret=[sp, pc], args=1, name="parse_number"),
                        0x5AEE4: Stub(ret=1 if fault else 0, args=0, name="catch"), 0x5AF4C: Stub(args=1, name="release"),
                        0x57844: Stub(args=3, name="printf", view=printf_args)},
                 note="the walk with %s: sp and pc %s, %s" % ("parsed numbers" if parse else "saved registers", "from the parser" if parse else "from the context",
                                                             "the fault catcher reporting a fault" if fault else "frames until the chain ends or 32 are printed")))


for i in range(22):
    make_trace(i)
