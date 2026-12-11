"""Seeded scenarios for eleven monitor routines of the CPU PROM: the HSPEC address description (0x30f04), the address command (0x3127c), the floating-point
register commands (0x31420, 0x31458, 0x314d0), the node address command (0x3242c), the console character write (0x32d00), the register name parser (0x33240), the
token list append (0x335d4), the scanner reset (0x36d98) and the console line read (0x37f90). Every callee is a stub."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios_nw05 import seq
from scenarios_nw06 import scripted, writer

P = "printf"
BUF = FZ + 0x100


def be64(v):
    return struct.pack(">Q", v & M64)


# 0x30f04: every range boundary for node 0 and for another node, then the table path with both formatters and the entry's size field
LOW = (0, 0xFFFFFFF, 0x10000000, 0x1FFFFFFF, 0x20000000, 0x2FFFFFFF, 0x30000000, 0x3FFFFFFF, 0x40000000, 0x4007FFFF, 0x40080000, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF)
for node in (0, 3):
    for low in LOW:
        fuzz("ip27_monitor_r5.fn_30f04.describe_hspec_address.n%d_%x" % (node, low), 0x30F04, 1, lambda r, n=node, l=low: ((n << 32) | l | (r.getrandbits(8) << 40), r.getrandbits(64)),
             {0x57844: P, 0xFD70: writer(4, 0, 0, (0,), (b"ab", b"")), 0xFC40: writer(4, 0, 0, (0,), (b"cd", b""))}, ret_bits=0,
             dev=lambda r, a: {0x9200000001A00000 + (((a[0] >> 32) & 0xFF) << 32) + 24: r.getrandbits(64)},
             note="the range's one text, or for 0x40080000 to 0x7fffffff the node's entry picks the formatter and the text")
for bit in (0, 1):
    fuzz("ip27_monitor_r5.fn_30f04.describe_hspec_address.entry_bit28_%d" % bit, 0x30F04, 3, lambda r: ((r.randrange(0, 8) << 32) | 0x50000000, r.getrandbits(64)),
         {0x57844: P, 0xFD70: writer(4, 0, 0, (0,), (b"ab",)), 0xFC40: writer(4, 0, 0, (0,), (b"cd",))}, ret_bits=0,
         dev=lambda r, a, b=bit: {0x9200000001A00000 + (((a[0] >> 32) & 0xFF) << 32) + 24: (r.getrandbits(64) & ~(1 << 28)) | (b << 28)},
         note="bit 28 of the entry picks 0xfd70 when set and 0xfc40 when clear, and the third text")

# 0x3127c: each address class, the flash alias edges, the base I/O threshold and a count that pops the extra word
STUBS = {0x57844: P, 0x31164: (2, "a"), 0x31084: (3, "a"), 0x30F04: (2, "a"), 0x30C10: (1, "a"), 0x30BF0: (0, "a")}
ADDRS = (0xA800000012345678, 0xA8000000000000FF, 0x9000000112345678, 0x9200000200001234, 0x9400000300005678, 0x9600000400009ABC, 0x9100000000000000, 0xA900000000000000,
         0xFFFFFFFFBFBFFFFF, 0xFFFFFFFFBFC00000, 0xFFFFFFFFBFFFFFFF, 0xFFFFFFFFC0000000, 0xC00000001FC00000, 0xC0000FFF80000000, 0xC0000FFF80000001, 0xC000000000000000,
         0xBFFFFFFFFFFFFFFF, 0x1234, 0x9200010000000000, 0x9200FF0000000000, 0xFFFFFFFF80001000, 0xC000100000000000)
for i, a in enumerate(ADDRS):
    for n in (0, 1, 2, 5):
        if n in (1, 5) and i % 3:
            continue
        fuzz("ip27_monitor_r5.fn_3127c.describe_address_command.%d_n%d" % (i, n), 0x3127C, 1, lambda r, n=n: (FZ, n),
             {**STUBS, 0x32CBC: ("callrng", 1, lambda r, a=a, n=n: seq(([r.getrandbits(64)] if n >= 2 else []) + [a]))}, ret_bits=0,
             note="an extra word is popped first when n is 2 or more; the address's top bits choose the describer or the text")

# 0x31420, 0x31458, 0x314d0
fuzz("ip27_monitor_r5.fn_31420.push_fp_register_command", 0x31420, 4, lambda r: (FZ,), {0x32CBC: ("callrng", 1, lambda r: seq([r.randrange(0, 40)])), 0x436C: (1, "a"), 0x324C0: (2, "a")},
     ret_bits=64, note="the popped number reads a register and the value is pushed")
for reg in (-1, 0, 5, 31, 32, 100, M64 - 1):
    fuzz("ip27_monitor_r5.fn_31458.set_fp_register_command.%x" % (reg & M64), 0x31458, 2, lambda r, g=reg: (FZ, g & M64),
         {0x32CBC: ("callrng", 1, lambda r, g=reg: seq([r.getrandbits(64), r.choice((0, 7, 31, 32, 99)) if g == -1 else 0])), 0x4494: (2, "a"), 0x57844: P}, ret_bits=64,
         note="a value, and the number too when it is -1, set a register or print a line for one past 31")
for reg in (0, 17, 31, 32, 1 << 40):
    fuzz("ip27_monitor_r5.fn_314d0.print_fp_registers_command.one_%x" % reg, 0x314D0, 2, lambda r: (FZ, 1 + r.randrange(0, 3)),
         {0x32CBC: ("callrng", 1, lambda r, g=reg: seq([g])), 0x436C: (1, "a"), 0x57844: P}, ret_bits=64, note="one register or the line for a number past 31")
fuzz("ip27_monitor_r5.fn_314d0.print_fp_registers_command.all", 0x314D0, 3, lambda r: (FZ, 0), {0x436C: (1, "a"), 0x57844: P}, ret_bits=64,
     note="sixteen lines of two registers each")

# 0x3242c: the local processor-interface range with this node's number and another, and addresses outside it
PI = 0x9200000001000000
for name, lo, hi, here in (("same_node", PI | 0x400, 5, 5), ("other_node", PI | 0x400, 5, 6), ("high_bit_node", PI, 0x80000001, 1), ("other_range", 0x9200000001100000 | 0x20, 3, 4),
                           ("not_pi", 0x1234, 2, 3), ("pi_other_range", 0x9200000002000000, 7, 8), ("high_lo", (1 << 63) | PI, 1, 2)):
    fuzz("ip27_monitor_r5.fn_3242c.push_node_address_command." + name, 0x3242C, 1, lambda r: (FZ,),
         {0x32CBC: ("callrng", 1, lambda r, l=lo, h=hi: seq([l, h])), 0x32418: ("callrng", 0, lambda r, v=here: seq([v])), 0x324C0: (2, "a")}, ret_bits=64,
         note="bit 23 is set only for a local processor-interface address when the node differs from this one")

# 0x32d00: the output entry is called with the character
fuzz("ip27_monitor_r5.fn_32d00.write_console_char", 0x32D00, 4, lambda r: (r.getrandbits(64),), {0x3F98: (0, "p", (FZ + 0x2000,)), 0x32740: (1, "s")}, ret_bits=64,
     init=lambda r, a: [(FZ + 0x2000 + 32, be64(0xC000000000000000 + 0x1FC00000 + 0x32740))], note="the entry at +32 of the descriptor is called with the same character")

# 0x33240: both prefixes in either case, the third character, other first characters, a failed lookup and the entry's 21-bit field
NAMES = (b"NI_STATUS\0", b"ni_status\0", b"Ni_x\0", b"nI_x\0", b"RR_ROUTE\0", b"rr_route\0", b"Rr_x\0", b"rR_x\0", b"NI-x\0", b"RR-x\0", b"NR_x\0", b"RN_x\0", b"N\0", b"R\0",
         b"NIx\0", b"X\0", b"\0", b"[I_x\0", b"{I_x\0", b"`R_x\0", b"@I_x\0", b"nI_\0")
for i, name in enumerate(NAMES):
    for found in (0, 1):
        if found == 0 and i % 4:
            continue
        fuzz("ip27_monitor_r5.fn_33240.register_offset_by_name.%d_found%d" % (i, found), 0x33240, 1, lambda r: (FZ + 0x400, BUF),
             {0x333A4: scripted(4, lambda r, f=found: (FZ + 0x300 if f else 0, [])), 0x57844: P}, ret_bits=64,
             init=lambda r, a, nm=name: [(BUF, nm), (FZ + 0x308, be64(r.getrandbits(64)))],
             note="only NI_ and RR_ reach the lookup; the result is the entry's low 21 bits at +8, or -1 with a line")

# 0x335d4: the count below, at and above the limit, and a negative one
for count in (0, 1, 62, 63, 64, 65, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF):
    fuzz("ip27_monitor_r5.fn_335d4.append_token.%x" % count, 0x335D4, 1, lambda r: (FZ, r.getrandbits(64), r.getrandbits(64)), {}, ret_bits=64,
         init=lambda r, a, c=count: [(FZ, bytes(r.getrandbits(8) for _ in range(0x500))), (FZ + 0x420, struct.pack(">I", c))], out=[(FZ, 0x500)],
         note="a pair is stored and the count raised only below 64")

# 0x36d98, 0x37f90
fuzz("ip27_monitor_r5.fn_36d98.init_scanner", 0x36D98, 3, lambda r: (FZ + 0x100, r.getrandbits(64)), {}, ret_bits=64,
     init=lambda r, a: [(FZ + 0x100, bytes(r.getrandbits(8) for _ in range(48)))], out=[(FZ + 0x100, 48)], note="three cursors, a count and a flag byte")
fuzz("ip27_monitor_r5.fn_37f90.read_console_line", 0x37F90, 3, lambda r: (BUF, r.getrandbits(8)), {0x57558: (4, "a")}, ret_bits=64,
     note="the line reader gets the buffer and size with no timeout and no default")

# 0x333a4: the register name lookup. Its callees (0x32f2c with the string and compare routines under it) run for real, so the table's records decide the path
DESC, RECS, POOL, OUT = FZ + 0x1000, FZ + 0x1100, FZ + 0x1400, FZ + 0x200


def table_init(names, query):
    def init(r, a):
        w, pos = [(DESC, be64(RECS)), (DESC + 16, be64(POOL)), (BUF, query + b"\0"), (OUT, bytes(r.getrandbits(8) for _ in range(48)))], 1
        for k, n in enumerate(names):
            w += [(RECS + 24 * k, struct.pack(">I", pos)), (POOL + pos, n + b"\0")]
            pos += len(n) + 1
        return w + [(RECS + 24 * len(names), bytes(4))]
    return init


NAMES333 = [b"NI_STATUS", b"NI_STATUS_REV", b"NI_PORT", b"NI_PORT_PARMS", b"NI_RESET", b"RR_ROUTE"]
for tag, names, query, answers in (("exact", NAMES333, b"ni_port", (1,)), ("unique_prefix", NAMES333, b"rr", (1,)), ("exact_among_longer", NAMES333, b"NI_STATUS", (1,)),
                                   ("ambiguous", NAMES333, b"ni_p", (1, 1, 1)), ("ambiguous_stopped_first", NAMES333, b"ni_", (0,)),
                                   ("ambiguous_stopped_second", NAMES333, b"ni_", (1, 0)), ("ambiguous_all", NAMES333, b"n", (1, 1, 1, 1, 1, 1)),
                                   ("none", NAMES333, b"zz", (1,)), ("empty_table", [], b"ni_", (1,)), ("empty_name", NAMES333, b"", (1,))):
    for lst in (0, 1):
        fuzz("ip27_monitor_r5.fn_333a4.lookup_register_name.%s_list%d" % (tag, lst), 0x333A4, 1, lambda r, l=lst: (OUT, DESC, BUF, l),
             {0x32D30: ("callrng", 2, lambda r, v=answers: seq(list(v))), 0x57844: P}, ret_bits=64, real=(0x32F2C, 0x32EA4, 0x54E20, 0x3726C, 0x4791C),
             init=table_init(names, query), out=[(OUT, 48)],
             note="a found record is stored with its table; with none, list asks the pager before each candidate line and the heading comes once")
