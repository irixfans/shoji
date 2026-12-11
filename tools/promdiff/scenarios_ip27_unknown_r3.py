"""Seeded random scenarios for 0x33070, 0x1610c, 0x160cc, 0x160b0, 0x6790, 0x15d44, 0x15f0c and 0x51a0.

Every callee is stubbed. The scripted answers are replayed in order in the stock and the rebuilt run."""
from fuzz import FZ, FZ_WIN, fuzz
from harness import M64
from scenarios_nw06 import run_index, scripted, writer


def answers(gen):
    """A callee that answers the list `gen(rng)` in order, then its last value."""
    def fac(r):
        vals, st = gen(r), [None, 0]
        return lambda m, a: vals[min(run_index(m, st), len(vals) - 1)] & M64
    return fac


fuzz("ip27unk3.fn_33070.unsupported_d", 0x33070, 1, lambda r: (), {}, note="returns -1")

MASKS = (0, 1, 0x7F, 0xFF, 0x100, 0x1FF, 0xFFFF_FFFF_FFFF_FF00)
fuzz("ip27unk3.fn_1610c.interrupt_mask_command", 0x1610C, 16, lambda r: (FZ, r.choice((0, 1, 2, 0xFFFF_FFFF))),
     {0x32CBC: scripted(1, lambda r: (r.choice(MASKS + (r.getrandbits(64),)), [])), 0x411C: (1, "a"), 0x4244: (2, "z"), 0x57844: "printf"},
     note="no argument and an argument; a mask of zero, of the byte and wider than it; Status read before and after the write")

fuzz("ip27unk3.fn_160cc.hardware_error_dump_command", 0x160CC, 2, lambda r: (), {0x3ECB8: (0, "z"), 0x3EC74: (2, "s")}, note="the gather and the print, with its two heading lines")
fuzz("ip27unk3.fn_160b0.error_dump_command", 0x160B0, 2, lambda r: (), {0x49634: (0, "s")}, note="the dump's result comes back")

fuzz("ip27unk3.fn_06790.port_widget_code", 0x6790, 48, lambda r: (r.choice((0, 1, 5, 7, 8, 9, 100, M64, M64 - 2, r.getrandbits(3))),),
     {0x549B8: scripted(0, lambda r: (r.choice((0x50, 0x5F, 0x51, 0x40, 0x10, 0xF0, 0x150, r.getrandbits(9))), []))},
     dev=lambda r, a: {0x9000_0000_1000_0090: r.choice((0, 0, 1, 0x1234))},
     note="slot class 0x50, the machine-type word zero and not, an index inside the table and outside it (negative too)")

PARTS = (0xC002, 0xD002, 0, 0xD000, 0x1234, 0xC001, 0xD003, 0xE002)


def bridge_dump_dev(r, a):
    return {0x9200_0000_0000_0004 + (a[0] << 32): (r.choice(PARTS) << 12) | r.getrandbits(12)}


def widgets(r):
    return [r.choice((0, 1, 8, 9, 10, 15)) for _ in range(r.randrange(0, 4))] + [M64 - r.choice((0, 1, 4))]


fuzz("ip27unk3.fn_15d44.dump_bridges_of_node", 0x15D44, 64, lambda r: (r.randrange(0, 8),),
     {0x44C94: scripted(1, lambda r: (r.choice((0, 8, 9, 10, 15)), [])), 0x5AEE4: writer(2, 1, 8, (0, 0, 0, 0, 1)),
      0x437F8: ("callrng", 2, answers(widgets)), 0x45334: scripted(2, lambda r: ((r.choice(PARTS) << 12) | r.getrandbits(12), [])),
      0x15BE8: (4, "z"), 0x158DC: (2, "z"), 0x5AF4C: (1, "z"), 0x57844: "printf"},
     dev=bridge_dump_dev, note="a fault, widget 0 a Bridge or not or absent, and a walk past the node's own widget with Bridges and others")

CFG = 0xA800_0003_01B0_0000


def bridge_cmd_init(r, a):
    n = r.choice((0, 1, 3, 7, 8, 0xFFFF_FFF0))
    magic = 0x50434647 if r.random() < 0.8 else r.getrandbits(32)
    w = [(CFG, magic.to_bytes(4, "big")), (CFG + 8, n.to_bytes(4, "big"))]
    for i in range(8):
        w.append((CFG + 512 * i + 32, bytes([r.choice((1, 1, 0, 2))])))
        w.append((CFG + 512 * i + 34, (r.choice((-1, 0, 1, 2, 5, 0x7FFF, 0x8000)) & 0xFFFF).to_bytes(2, "big")))
    return w


fuzz("ip27unk3.fn_15f0c.bridge_error_dump_command", 0x15F0C, 48, lambda r: (FZ, r.choice((0, 1, 2, 3, 0x80))),
     {0x5AC1C: ("call", 0, lambda m, a: 3), 0x32CBC: scripted(1, lambda r: (r.choice((0, 5, 0xFFFF, 0x1_0007, 0x8000, M64)), [])), 0x15D44: (1, "z"), 0x57844: "printf"},
     ram=FZ_WIN + [(CFG, CFG + 0x1000)], init=bridge_cmd_init,
     note="with and without bit 0; the table's magic right or wrong, its count at 0 and over the entries, and entries of other types and the -1 node")

fuzz("ip27unk3.fn_051a0.resume_after_stop", 0x51A0, 4, lambda r: (), {}, regs=lambda r, a: {"f%d" % n: r.getrandbits(64) for n in range(6, 32)}, noise=False,
     cp0=lambda r, a: {(14, 0): [r.choice((0xC00000001FC12340, r.getrandbits(64)))]}, ret_bits=0, note="the parked registers back, EPC four on, the return from the exception")

KEYS = (13, 0x51, 0, 0x20, 0x70, 0x72)
STOP = {0x37FB0: (1, "z"), 0x32770: (1, "z"), 0x32740: (1, "z"), 0x3812C: ("callrng", 0, answers(lambda r: [r.choice(KEYS)])), 0x2788: (2, "z")}
PC = FZ + 0x40

for fn, off, name in ((0x5210, 0x5210, "report_breakpoint"), (0x52CC, 0x52CC, "report_watchpoint")):
    fuzz("ip27unk3.fn_%05x.%s" % (fn, name), off, 8, lambda r: (r.getrandbits(8), FZ + 0x100 * r.randrange(1, 4)), STOP,
         init=lambda r, a: [(PC, r.getrandbits(32).to_bytes(4, "big"))], cp0=lambda r, a: {(14, 0): [PC]}, ret_bits=0, noise=False, real=(0x51A0,),
         note="keys other than `q`: the run ends at the return from the exception; the `q` path is a jump into 0x2788 that a stub cannot follow")
