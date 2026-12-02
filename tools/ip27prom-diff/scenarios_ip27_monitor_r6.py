"""Seeded scenarios for seven monitor routines of the CPU PROM: the register field printer (0x315a0), the CP0 register printer (0x31948), the saved register
dump (0x31ae4), the name table lookup (0x334f0), the command list runner (0x3402c), the debug table hook (0x36fa4) and the console string write (0x37fb0).
Callees are stubs except the runner's own recursion."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios_nw05 import seq
from scenarios_nw06 import scripted, writer

P = "printf"
WIN = 0xC00000001FC00000


def be64(v):
    return struct.pack(">Q", v & M64)


def be32(v):
    return struct.pack(">I", v & 0xFFFFFFFF)


# 0x37fb0: the entry at +40 of the descriptor gets the text pointer
fuzz("ip27_monitor_r6.fn_37fb0.write_console_string", 0x37FB0, 4, lambda r: (r.getrandbits(64),), {0x3F98: (0, "p", (FZ + 0x2000,)), 0x32740: (1, "s")}, ret_bits=64,
     init=lambda r, a: [(FZ + 0x2000 + 40, be64(WIN + 0x32740))], note="the entry at +40 of the descriptor is called with the same text pointer")

# 0x36fa4: the table lookup fails (-1, a line) or gives the address of a pointer to the table, and the hook lands at +72
for res in (-1 & M64, 0, 7):
    fuzz("ip27_monitor_r6.fn_36fa4.find_debug_table.res%x" % (res & 0xFF), 0x36FA4, 2, lambda r: (r.getrandbits(64),),
         {0x36E8C: ("call", 1, lambda m, a, v=res: (m.model.write(a[0] + 8, be64(FZ + 0x300)), v)[1]), 0x57844: P}, ret_bits=64,
         init=lambda r, a: [(FZ + 0x300, be64(FZ + 0x400))], out=[(FZ + 0x400, 0x80)], note="a found table gets the hook at +72; -1 prints a line and stores nothing")

# 0x334f0: names against a table in RAM, both cases, prefixes, the empty name and counts that are zero or negative
TBL = FZ + 0x1000
NAMES = (b"alpha", b"Beta", b"GAMMA", b"delta", b"", b"x", b"Alpha1", b"zz{[`@")
LOOK = (b"alpha", b"ALPHA", b"beta", b"BETA", b"gamma", b"Gamma", b"DELTA", b"", b"x", b"X", b"alph", b"alpha12", b"Alpha1", b"zz{[`@", b"ZZ{[`@", b"nope", b"y", b"Z")
for i, nm in enumerate(LOOK):
    for count in (8,) if i else (8, 0, 0x80000000, 3):
        def mk(r, a, c=count):
            w = [(FZ + 0x150, be64(TBL)), (TBL + 21640, be32(c)), (FZ + 0x400, nm + b"\0")]
            for k, s in enumerate(NAMES):
                w += [(TBL + 21384 + 8 * k, be64(FZ + 0x7000 + 16 * k + (k % 3))), (FZ + 0x7000 + 16 * k + (k % 3), s + b"\0")]
            return w
        fuzz("ip27_monitor_r6.fn_334f0.find_name_index.%d_c%x" % (i, count), 0x334F0, 1, lambda r: (FZ + 0x400,), {}, ret_bits=64, regs={"gp": FZ + 0x8000}, init=mk,
             note="a case-folded compare of the name with each table string, the index of the first match or -1")

def fmt_args(m, a):
    """The call's arguments the format text takes, so a register the callee never reads is not compared."""
    return tuple(a[:1 + bytes(m.model.read(a[0], 40)).split(b"\0")[0].count(b"%")])


# 0x3402c: random operator streams. The poll fails after a random number of calls, which ends the loops; the pops are random words
HANDLER = {0x30BF0: (2, "a")}


def stream(r):
    ops = [r.choice((1, 1, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 8, 9, 0, 7, 8)) for _ in range(r.randrange(3, 14))]
    return b"".join(be64(o) + be64(r.getrandbits(64)) for o in ops) + bytes(16 * 40)


for skip in (0, 1, 3):
    for n in range(7):
        fuzz("ip27_monitor_r6.fn_3402c.run_command_list.skip%d_%d" % (skip, n), 0x3402C, 1, lambda r, s=skip: (FZ, s),
             {0x57844: ("view", 3, fmt_args), 0x4D61C: ("callrng", 1, lambda r: seq([0] * r.randrange(4, 60) + [1])),
              0x32CBC: ("callrng", 1, lambda r: seq([r.choice((0, 1, 2, 3, 5, r.getrandbits(64))) for _ in range(60)])),
              0x5AD4C: ("callrng", 0, lambda r: seq(sum(([100 + 50 * k, 100 + 50 * k + r.choice((5, 999, 1000, 5000, 999999, 1000000, 5000000, 1 << 40))] for k in range(40)), []))),
              0x5B30: ("call", 1, lambda m, a: WIN + 0x30BF0), **HANDLER}, ret_bits=64,
             init=lambda r, a: [(FZ + 0x428, be64(FZ + 0x1000)), (FZ + 0x1000, stream(r))], out=[(FZ + 0x428, 8)],
             note="each operator with a popped word, a failed poll and the skip flag set or clear; the elapsed time prints in three units")

# 0x31ae4: sixteen lines of two registers
fuzz("ip27_monitor_r6.fn_31ae4.print_saved_registers", 0x31AE4, 3, lambda r: (FZ,), {0x57844: P}, ret_bits=0,
     init=lambda r, a: [(FZ, be64(FZ + 0x400)), (FZ + 0x400, bytes(r.getrandbits(8) for _ in range(256)))], note="two names and values per line, sixteen lines")

# 0x31948: a number past 30, a popped value, each saved register and a live read
for spec in (31, 0xFF, 0x1FF, 0x105, 0x10C, 12, 13, 14, 8, 30, 0, 5, 20):
    fuzz("ip27_monitor_r6.fn_31948.print_cp0_register.%x" % spec, 0x31948, 1 if spec in (31, 0xFF) else 2, lambda r, s=spec: (FZ, s),
         {0x57844: P, 0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64)])), 0x411C: (1, "a"), 0x315A0: (7, "a")}, ret_bits=0,
         init=lambda r, a: [(FZ, be64(FZ + 0x400)), (FZ + 0x400, bytes(r.getrandbits(8) for _ in range(0x200)))],
         note="the value comes from a pop, the saved slot of 8, 12, 13, 14 or 30, or a live read; the fields printer gets the register's record")

# 0x315a0: both formatters, both orders, one bit and a range, the 63 mask edge, the angle bracket shift and the placeholder for an absent field
TB = FZ + 0x100
DESC = FZ + 0x200
NAMEB = FZ + 0x2000
REC = FZ + 0x300


def fields(r, a):
    w = [(TB + 8, be64(DESC)), (TB + 16, be64(NAMEB)), (REC + 16, struct.pack(">H", r.choice((0, 1, 2)))), (REC + 18, bytes([r.choice((0, 1, 3, 6))]))]
    for k in range(10):
        hi = r.choice((0, 3, 7, 12, 31, 63))
        lo = r.choice((0, 0, 1, 4, hi)) if hi else 0
        lo = min(lo, hi)
        w.append((DESC + 16 * k, be32(32 * k) + bytes([hi, lo, r.randrange(0, 4), r.choice((0, 1, 1))]) + be64(r.choice((0, 1, r.getrandbits(64))))))
        w.append((NAMEB + 32 * k, r.choice((b"FIELD", b"EN<2>", b"X<7>", b"A<>")) + b"\0"))
    return w


for lst in (0, 1):
    for ev in (0, 1):
        fuzz("ip27_monitor_r6.fn_315a0.print_register_fields.list%d_entry%d" % (lst, ev), 0x315A0, 3,
             lambda r, l=lst, e=ev: (TB, REC, l, e, r.choice((10, 16)), r.getrandbits(64), WIN + 0x57844),
             {0x57844: P, 0x2F77C: writer(5, 0, 0, (0,), (b"12", b"ff", b"0")), 0x4CF50: writer(2, 0, 0, (0,), (b"-",)),
              0x5566C: scripted(2, lambda r: (r.choice((0, FZ + 0x2000, FZ + 0x2008)), [])), 0x2F6A4: scripted(3, lambda r: (0, [(2, bytes([r.choice((0, 1, 3, 7))]))]))},
             ret_bits=0, init=fields, note="the list form or the lines, the value from the argument or the field's word, the shifted second value for a name with a bit range")
