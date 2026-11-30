"""Seeded random scenarios for package nw05: the directory dump, router table and memory compare commands (0x13e58 to 0x15770).

Every callee is stubbed, so each scenario runs one routine and compares its device reads, stores, calls and return with SGI's."""
import struct

from fuzz import FZ, fuzz

M = 0xFFFFFFFFFFFFFFFF


def dw(a, second=False):
    """The directory word's address for the memory line at `a`."""
    return (0x90000000C0000200 | (8 if second else 0)) | ((a >> 3) & 0x1F0) | ((a >> 2) & 0x3FFFFC00) | (a & (0xFF << 32))


def seq(vals):
    """A stub that gives `vals` in order, then the last again; the position lives in the machine, so both runs of a scenario start at the first."""
    key = object()

    def run(m, args):
        k = m.state[key] = m.state.get(key, 0) + 1
        return vals[min(k, len(vals)) - 1]
    return run


def read_stub(rng, bad=0, nibbles=(0, 1, 2)):
    """0x53954: gives a code and writes a doubleword through the fourth argument: the first read's low nibble from `nibbles`, the rest random; `bad` in 100 calls fail."""
    first = [rng.choice(nibbles) | (rng.getrandbits(60) << 4)]
    plan = [(-1 & M if rng.randrange(100) < bad else 0, rng.getrandbits(64)) for _ in range(80)]
    plan[0] = (plan[0][0], first[0])
    key = object()

    def run(m, args):
        k = m.state[key] = m.state.get(key, 0) + 1
        code, v = plan[min(k, len(plan)) - 1]
        if code == 0:
            m.model.write(args[3], struct.pack(">Q", v))
        return code
    return run


PRINTF = "printf"
PAGER = ("callrng", 2, lambda r: seq([r.choice((0, 1, 1, 1)) for _ in range(8)]))


def dump_args(r):
    return (r.choice((-1, -1, 0, 1, 3, 7, 9, -5)) & M, (r.getrandbits(8) << 32) | (r.getrandbits(18) << 7) | r.choice((0, 0x1000)),
            r.choice((0, 1, 100, 4096, 5000, 9000)))


fuzz("nw05.fn_13e58.dir_std_dump", 0x13E58, 30, dump_args, {0x57844: PRINTF, 0x32D30: PAGER}, ret_bits=64,
     note="every state and all, no length, one page, a few pages, the pager refusing")
fuzz("nw05.fn_14078.dir_premium_dump", 0x14078, 30, dump_args, {0x57844: PRINTF, 0x32D30: PAGER}, ret_bits=64,
     note="every state and all, no length, one page, a few pages, the pager refusing")


def cmd_stubs(r):
    nasid = r.getrandbits(8) << 32
    start = nasid | r.choice((0, 0x1000, 0x2000_0000 + 0x80, 0x4000_0000, 0x6000_0100))
    length = r.choice((0, 0x1000, 0x2000_0000, 0x3000_0000, 0x8000_0000, 0x5000))
    sel = r.choice((-1 & M, 0, 3, 6))
    return seq([sel, length, start]), seq([r.choice((0, 0, 0, 1)) for _ in range(6)]), r.getrandbits(8)


fuzz("nw05.fn_142c8.dir_dump_cmd", 0x142C8, 40, lambda r: (FZ, r.choice((0, 1, 2, 3, 4))),
     {0x5AC1C: (0, "s"), 0x32CBC: ("callrng", 1, lambda r: cmd_stubs(r)[0]), 0x57844: PRINTF, 0x14244: (0, "z"),
      0x13E58: ("callrng", 3, lambda r: cmd_stubs(r)[1]), 0x14078: ("callrng", 3, lambda r: cmd_stubs(r)[1])},
     ret_bits=64, note="every mode; banks populated or not; the first span cut to the length; either directory kind; the dump stopping early")

def cmp_args(r):
    return (FZ, r.choice((0, 1, 2, 3, 4)))


fuzz("nw05.fn_14a8c.mem_cmd", 0x14A8C, 24, cmp_args,
     {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64), r.getrandbits(40), r.getrandbits(40)])), 0x47364: (3, "s"), 0x549DC: (3, "s"),
      0x14A18: (3, "g"), 0x2A840: (2, "a"), 0x57844: PRINTF}, ret_bits=64, note="each mode, the compare giving no difference or one")
fuzz("nw05.fn_14bdc.print_banner", 0x14BDC, 1, lambda r: (), {0x57844: PRINTF}, ret_bits=64, note="one print")

READ = ("callrng", 4, lambda r: read_stub(r, 0, (1,)))
fuzz("nw05.fn_1517c.router_ports", 0x1517C, 24, lambda r: (r.getrandbits(32),),
     {0x53954: ("callrng", 4, lambda r: read_stub(r, r.choice((0, 0, 8)), (0, 1, 1, 1, 2))), 0x5390C: (4, "g"), 0x24008: (1, "s"), 0x57844: PRINTF},
     ret_bits=64, note="not a router, ports one to six, a failed read at each step")
fuzz("nw05.fn_153a0.router_ports_cmd", 0x153A0, 4, lambda r: (FZ,), {0x32CBC: (1, "a"), 0x1517C: (1, "g")}, ret_bits=64, note="pops a handle")
fuzz("nw05.fn_153c4.reg_tables", 0x153C4, 36, lambda r: (FZ, r.choice((0, 1, 1))),
     {0x32CBC: (1, "a"), 0x53954: ("callrng", 4, lambda r: read_stub(r, r.choice((0, 0, 2)), (0, 1))), 0x24008: (1, "s"), 0x57844: PRINTF},
     dev=lambda r, a: {}, ret_bits=64, noise=False, note="the local hub, a remote hub and a router, a failed read part way")


def max_init(r, a):
    return [(FZ + 8, struct.pack(">Q", FZ + 0x400)), (FZ + 0x410, struct.pack(">I", r.getrandbits(32)))]


fuzz("nw05.fn_15770.max_errors", 0x15770, 6, lambda r: (FZ, r.choice((0, 1))),
     {0x32CBC: (1, "a"), 0x57844: PRINTF}, init=max_init, out=[(FZ + 0x410, 4)], ret_bits=64, noise=False, note="set and show")
