"""Seeded scenarios for the node settings prompt (0x1c8d0) and the six monitor routines split out of 0x31b9c: the general register print (0x31b9c), the
base print (0x31c38), the register set and push commands (0x31cc8, 0x31d84), the expression operator (0x31e2c), the directory address push (0x3222c)
and the packed word push (0x3237c). Every callee is a stub; the texts come from SGI's data through the gp slots."""
import struct

from fuzz import ENTRY_SP, FZ, fuzz
from harness import M64
from scenarios_nw05 import seq
from scenarios_nw06 import run_index

P = "printf"
REGS = FZ + 0x200
STR = FZ + 0x800


def be64(v):
    return struct.pack(">Q", v & M64)


def regs_init(r, a):
    return [(FZ, be64(REGS)), (REGS, bytes(r.getrandbits(8) for _ in range(0x200)))]


# 0x31b9c: the numbers either side of the 32 and 33 limits, and -1 popping them
for n, pop in ((0, 0), (1, 0), (17, 0), (31, 0), (32, 0), (33, 0), (200, 0), (M64, 0), (M64, 9), (M64, 32), (M64, 33)):
    fuzz("ip27_monitor_h5.fn_31b9c.print_gp_register.%x_%d" % (n, pop), 0x31B9C, 1, lambda r, n=n: (FZ, n),
         {0x57844: P, 0x32CBC: ("callrng", 1, lambda r, p=pop: seq([p]))}, ret_bits=64, init=regs_init,
         note="a number up to 32 prints its name and value (32 shows 31); a larger one prints a refusal; -1 pops the number first")

# 0x31c38: each base, and others that take the format from a stack word nobody wrote
for base in (16, 10, 8, 2):
    fuzz("ip27_monitor_h5.fn_31c38.print_word_in_base.%d" % base, 0x31C38, 2, lambda r, b=base: (FZ, b),
         {0x57844: P, 0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64)]))}, ret_bits=64, note="the base picks the format of the popped word")
for base in (0, 3, 9, 17, M64):
    fuzz("ip27_monitor_h5.fn_31c38.print_word_in_base.other%x" % (base & 0xFF), 0x31C38, 1, lambda r, b=base: (FZ, b),
         {0x57844: P, 0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64)]))}, ret_bits=64, noise=False,
         init=lambda r, a: [(ENTRY_SP - 32, be64(STR)), (STR, b"odd %d\0")], note="any other base prints through the word left on the stack")

# 0x31cc8 and 0x31d84: the five saved registers and the live ones
for reg in (12, 13, 14, 8, 30, 0, 5, 9, 15, 29, 31):
    fuzz("ip27_monitor_h5.fn_31cc8.set_cp0_register_command.%d" % reg, 0x31CC8, 1, lambda r, g=reg: (FZ, g),
         {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64)])), 0x4244: (2, "a"), 0x57844: P}, ret_bits=0, init=regs_init, out=((REGS, 0x200),),
         note="the five saved registers store the value and print a note; any other register is written live")
    fuzz("ip27_monitor_h5.fn_31d84.push_cp0_register_command.%d" % reg, 0x31D84, 1, lambda r, g=reg: (FZ, g),
         {0x411C: (1, "a"), 0x324C0: (2, "a")}, ret_bits=64, init=regs_init, note="the five saved registers are pushed from the record; any other register is read live")

# 0x3222c: the four modes with random addresses, and others
for mode in (0, 1, 2, 3, 4, 7, M64):
    fuzz("ip27_monitor_h5.fn_3222c.push_directory_address_command.%x" % (mode & 0xFF), 0x3222C, 2, lambda r, m=mode: (FZ, m),
         {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64), r.getrandbits(64)])), 0x324C0: (2, "a")}, ret_bits=64,
         note="the popped address is rebuilt for the mode's window; mode 2 pops a second word, an unknown mode pushes the address as it was")

# 0x3237c
fuzz("ip27_monitor_h5.fn_3237c.push_packed_words_command", 0x3237C, 4, lambda r: (FZ,),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64), r.getrandbits(64)])), 0x324C0: (2, "a")}, ret_bits=64, note="the first popped word or'd with the second shifted left 29")

# 0x31e2c: every operator, with the left operand a readable address for the loads
OPS = (33, 37, 38, 42, 43, 45, 47, 60, 62, 94, 105, 110, 124, 126, 264, 265, 266, 267, 400, 401, 402, 403, 406, 407, 408, 409)
BAD = (0, 1, 34, 41, 44, 46, 61, 63, 100, 106, 123, 125, 127, 268, 399, 404, 405, 410, 0xFFFF, 0x1007F)
LOADS = (105, 264, 265, 266, 267)


def operands(r, op):
    if op in LOADS:
        return [r.getrandbits(64), FZ + 0x300 + 8 * r.randrange(0, 4)]
    if op in (37, 47):     # a zero divisor traps, which ends both runs and so is left out
        return [r.choice((1, 3, 7, r.getrandbits(64) | 1)), r.choice((0, 1, 5, r.getrandbits(64), M64, 1 << 63))]
    return [r.choice((0, 1, 2, 3, 63, 64, r.getrandbits(64), r.getrandbits(8))), r.choice((0, 1, 5, r.getrandbits(64), M64, 1 << 63))]


for op in OPS + BAD:
    for flags in (0, 0x10000, 0x20000):
        if flags and op not in (47, 45, 126, 267, 401, 0, 100):
            continue
        fuzz("ip27_monitor_h5.fn_31e2c.apply_operator_command.%x_%x" % (op, flags), 0x31E2C, 2, lambda r, o=op | flags: (FZ, o),
             {0x32CBC: ("callrng", 1, lambda r, o=op, f=flags: seq(operands(r, o)[(f == 0x10000):])),
              0x324C0: (2, "a"), 0x57844: P}, ret_bits=0,
             init=lambda r, a: [(FZ + 0x300, bytes(r.getrandbits(8) for _ in range(40)))],
             note="the operator code picks the result; bit 16 skips the right operand's pop and bit 17 the push; an unknown code prints it and pushes a stack word")


# 0x1c8d0: the prompts for a node's settings
def record(r, cpu=250, hub=100, mode=None, kind=0):
    """The 80-byte node record the copy fills: the mode word at +4, the CPU and Hub clocks at +16 and +24, the RTC clock at +32 and the machine type at +48."""
    b = bytearray(r.getrandbits(8) for _ in range(0x50))
    b[4:8] = struct.pack(">I", r.getrandbits(32) if mode is None else mode)
    b[16:40] = struct.pack(">QQQ", cpu * 1000000, hub * 1000000, r.getrandbits(40) * 1000)
    b[48:52] = struct.pack(">I", kind)
    return bytes(b)


def lines(items):
    """A line reader: call k stores the k-th text in the buffer and gives its result (the last item repeats)."""
    def fac(r):
        st = [None, 0]

        def f(m, a):
            res, text = items[min(run_index(m, st), len(items) - 1)]
            m.model.write(a[0], text + b"\0")
            return res
        return f
    return ("callrng", 2, fac)


def strlen(m, a):
    n = 0
    while bytes(m.model.read(a[0] + n, 1)) != b"\0":
        n += 1
    return n


E = (0, b"")                # nothing typed
T = (1, b"7")               # something typed
REC = FZ + 0x400


def edit(name, raw, items, dec=(0,), hexv=(0,), cache=0x1000000, kind=0, cpu=250, note=""):
    fuzz("ip27_monitor_h5.fn_1c8d0.edit_node_settings." + name, 0x1C8D0, 1, lambda r: (3, REC, raw),
         {0x57844: P, 0x549DC: ("callrng", 3, lambda r: copier(record(r, cpu=cpu, kind=kind))),
          0x459EC: (3, "g"), 0x1C838: (2, "a"), 0x37F90: lines(items), 0x54E20: ("call", 1, strlen),
          0x1C294: ("callrng", 1, lambda r: seq([r.choice((100, 250, 400)) * 1000000])), 0x55590: ("callrng", 1, lambda r: seq(list(dec))),
          0x57AFC: ("callrng", 3, lambda r: seq(list(hexv))), 0x1C12C: ("callrng", 1, lambda r: seq([cache])), 0x1C7C4: (2, "a")},
         ret_bits=64, out=((REC, 0x50),), note=note)


def copier(data):
    """The record copy: writes `data` at its destination."""
    return lambda m, a: (m.model.write(a[0], data), 0)[1]


edit("nothing_typed", 0, [E] * 10 + [(1, b"y")], note="empty answers keep every value; a y at the end gives 0")
edit("nothing_typed_n", 0, [E] * 10 + [(1, b"n")], note="any other answer gives -1")
edit("no_final_line", 0, [E] * 11 + [(0, b"")], note="no line at the end gives -1")
edit("typed_plain", 0, [T, T, T, E, E, T, T, T, T, T, (1, b"Y")], dec=(0, 5, 3, 2, 1), hexv=(0x1F, 0x2), note="a typed settings line replaces each value; an upper case Y proceeds")
edit("r14k_ddr_clamp", 0, [E, E, E, T, T, T, T, T, T, T, (1, b"y")], dec=(1, 1, 0, 3, 1), hexv=(0x6000000, 2), cache=0x1800000,
     note="CPU type 1 asks the DDR question and prints the Scache lines for DDR; a clock divisor of 1, 2 or 4 shows as 3")
for clk in (1, 2, 4, 6, 0, 7):
    edit("r14k_clock_%d" % clk, 0, [E, E, E, T, T, T, T, T, T, T, (1, b"y")], dec=(1, 1, 0, 3, clk), hexv=(0x2000000, 1), cache=0x1800000 | (clk << 19),
         note="the divisor in the saved word follows the typed one; 6 prints as 11")
edit("r14k_sdr", 0, [E, E, E, T, T, T, T, T, T, T, (1, b"y")], dec=(1, 0, 1, 3, 3), hexv=(0x2000000, 1), cache=0x1000000,
     note="an answer other than 1 to the DDR question clears the bit and prints SDR")
edit("r14k_ddr_unanswered", 0, [E, E, E, T, T, E, E, E, E, E, (1, b"y")], dec=(1,), hexv=(0,), cache=0x1800000, note="no answer to the DDR question clears the bit")
edit("tandem_off", 0, [E, E, E, E, E, T, E, E, E, E, (1, b"y")], dec=(0, 0), cache=0x1004000, note="a typed 0 clears the tandem bit")
edit("tandem_on", 0, [E, E, E, E, E, T, E, E, E, E, (1, b"y")], dec=(0, 7), cache=0x1000000, note="a typed non-zero sets the tandem bit")
edit("machine_type_one", 0, [E, E, T, E, E, E, E, E, E, E, (1, b"y")], dec=(1,), kind=1,
     note="machine type 1 picks the other text")
for sel in range(16):
    edit("raw_sel_%d" % sel, 1, [E, E, T, E, E, (1, b"abc"), (1, b"y")], hexv=((sel << 25) | 0x5A5A,), note="the raw word's bits 28:25 pick the Scache tap line, from the table or INVAL")
edit("raw_unanswered", 1, [E] * 6 + [(1, b"y")], note="no raw word keeps the cleared word")
edit("tap_bad_high", 0, [E, E, E, E, E, E, E, E, T, T, (1, b"y")], dec=(0, 0, 1, 1), hexv=(0x23, 0x7), note="a typed tap past 15 prints INVAL and its low bits go in the word")
edit("tap_negative", 0, [E, E, E, E, E, E, E, E, T, E, (1, b"y")], dec=(0, 0, 1, 1), hexv=(0x80000001,), note="a tap read as a negative 32-bit value is past 15 too")
edit("tap_hex_unanswered", 0, [E, E, E, E, E, E, E, E, E, T, (1, b"y")], dec=(0,), hexv=(0x3,), note="the outstanding-request answer is masked to two bits")
for cpu in (1, 12, 195, 400, 1000):
    edit("cpu_%d" % cpu, 0, [E] * 10 + [(1, b"y")], cpu=cpu, note="the tap increment is a million over the CPU clock, over 12")
