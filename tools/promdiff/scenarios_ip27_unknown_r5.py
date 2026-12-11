"""Seeded scenarios for 0x2ce60, 0x2ced0, 0x2d0dc, 0x2d490, 0x2e6ec, 0x2e7a4, 0x2e820, 0x2e864, 0x2e8e0, 0x2ec14, 0x2ec84, 0x2f380, 0x2f3f4, 0x2f6a4, 0x2f77c, 0x2f8f4 and 0x39f94.

The scan engine's access routine is a stub at 0x2cce0 reached through a function pointer; its view shows the doubleword its buffer holds. Each failing step of the scan routines is a scenario of its own."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios import in_frame
from scenarios_nw05 import seq
from scenarios_nw06 import scripted, writer
from scenarios_w import text_view

WIN = 0xC000_0000_1FC0_0000
ACC = 0x2CCE0
SCAN = WIN + ACC
NEG = (M64 - 4) & M64


def acc_view(m, a):
    return (a[0], int.from_bytes(bytes(m.model.read(a[1], 8)), "big"), a[2])


def scan_stubs(vals, extra=None):
    """The wait (0x2cb8c) and the access routine share one list of answers, so a scenario fails at a chosen call."""
    f = seq(vals)
    d = {0x2CB8C: ("callrng", 2, lambda r: f), ACC: ("callrngview", 3, lambda r: f, acc_view)}
    d.update(extra or {})
    return d


# ---- the scan engine start, with the failing call at each position ----
for k in range(4):
    fuzz("ip27unk5.fn_2ce60.start_scan.fail%d" % k, 0x2CE60, 1, lambda r: (SCAN, r.getrandbits(8)),
         scan_stubs([0] * k + [NEG]), note="the wait, the command and the second wait each give a negative answer; fail3 never fails")

# ---- loading a chain: word counts, a partial first word, and a failure at every step ----
WORDS = FZ + 0x100
REV = lambda m, a: (a[0] ^ 0x5A5A_1234_8765_A5A5) & M64
CHAIN = {0x2CBE8: ("call", 1, REV)}


def chain_case(tag, bits, vals, chain=2):
    fuzz("ip27unk5.fn_2ced0.load_scan_chain." + tag, 0x2CED0, 1, lambda r: (SCAN, r.getrandbits(8), chain, WORDS, bits),
         scan_stubs(vals, CHAIN), init=lambda r, a: [(WORDS + 8 * i, r.getrandbits(64).to_bytes(8, "big")) for i in range(5)],
         note="the doublewords go last first, each reversed with its control word; a partial first word carries its bit count")


OK = [0] * 40
for bits in (0, M64 - 100, 1, 64, 65, 110, 191, 195, 130):
    chain_case("bits%d" % (bits & 0xFFFF_FFFF), bits, OK)
for k in range(6):
    chain_case("fail%d" % k, 130, [0] * k + [NEG])
chain_case("fail_second_word", 130, [0] * 8 + [NEG], 3)
chain_case("fail_last", 130, [0] * 17 + [NEG], 1)

# ---- the two sets of self test chains ----
for off, nm in ((0x2D0DC, "prepare_abist_chains"), (0x2D490, "prepare_abist_chains_wide")):
    for k, vals in enumerate(([0], [NEG], [0, NEG], [0, 0, NEG], [0, 0, 1], [M64 - 1000])):
        fuzz("ip27unk5.fn_%05x.%s.case%d" % (off, nm, k), off, 1, lambda r: (r.getrandbits(8),),
             {0x2CED0: ("callrng", 5, lambda r, v=vals: seq(v)), 0x2CE60: ("callrng", 2, lambda r, v=vals: seq(v[2:] or [0]))},
             note="each of the two chain loads and the start gives a negative answer, or all give zero")

# ---- the node register command ----
for k, node in enumerate((0, 1, 0x7FFF, 0x8000, 0xFFFF, 0x1_2345_0003, M64, 0x40)):
    fuzz("ip27unk5.fn_2f8f4.print_node_register_command.case%d" % k, 0x2F8F4, 1, lambda r: (FZ, FZ + 0x100),
         {0x32CBC: ("callrng", 1, lambda r, n=node: seq([n])), 0x2FCC8: (5, "a")},
         init=lambda r, a: [(FZ + 0x108, struct.pack(">Q", 0x9000_0000_1000_0000))], dev=lambda r, a: {},
         note="the popped node's low 16 bits, signed, go to bits 63:32 of the address; the word read there is printed")

fuzz("ip27unk5.fn_39f94.cpu_identity_known", 0x39F94, 2, lambda r: (r.getrandbits(64),), {}, note="always zero")

# ---- the cache line readers ----
def tag_view(m, a):
    return in_frame(m, (a[0], a[2], a[3]))


TAG = lambda: writer(4, 1, 8, (0,), view=tag_view)
ADDR = lambda r: r.choice((0, 0x1234, 0x80, 0xFFFF_FFFF_8000_1000, r.getrandbits(64), r.getrandbits(32)))

fuzz("ip27unk5.fn_2e6ec.read_print_secondary_line_at", 0x2E6EC, 8, lambda r: (ADDR(r), r.choice((0, 1)), r.choice((0, 1))),
     {0x3CD4: TAG(), 0x2E924: (3, "z")}, ret_bits=0, note="the tag is printed with the address as given; the words only when asked")
fuzz("ip27unk5.fn_2ec14.read_print_secondary_line", 0x2EC14, 8,
     lambda r: (r.choice((0, 1, 0x1FF, 0x1F_FFFF, 0x100_0000, 0x1_0000_0005, M64, r.getrandbits(32))), r.choice((0, 1)), r.choice((0, 1))),
     {0x3CD4: TAG(), 0x2E924: (3, "z")}, ret_bits=0, note="the index goes up seven bits as a 32-bit value, then the way and the window are added")
for off, rd, pr, nm in ((0x2E7A4, 0x3C40, 0x2EAAC, "read_print_icache_line_at"), (0x2E864, 0x3C88, 0x2EAAC, "read_print_dcache_line_at")):
    fuzz("ip27unk5.fn_%05x.%s" % (off, nm), off, 8, lambda r: (ADDR(r), r.choice((0, 1)), r.choice((0, 1))),
         {rd: (2, "a"), pr: (4, "z")}, note="the line start is read at way plus the address and printed with the tag")
for off, inner, nm in ((0x2E820, 0x2E7A4, "print_both_icache_ways"), (0x2E8E0, 0x2E864, "print_both_dcache_ways")):
    fuzz("ip27unk5.fn_%05x.%s" % (off, nm), off, 4, lambda r: (FZ,),
         {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64)])), inner: (3, "a")},
         note="the popped word is cut to 32 bits, sign-extended, and used for way 0 and way 1; the second call's answer is returned")
for k, size in enumerate((0, 0x80, 0x100, 0x300, 0x1000, M64 - 0x100, 0xFFFF_FFFF_8000_0000, 0x2000)):
    fuzz("ip27unk5.fn_2ec84.dump_all_secondary_cache.case%d" % k, 0x2EC84, 1, lambda r: (r.choice((0, 1)),),
         {0x3070: ("callrng", 0, lambda r, s=size: seq([s])), 0x2EC14: (3, "z")}, ret_bits=0,
         note="half the lines of the cache as a 32-bit count; none for a size under 256 or negative")

# ---- the number routines ----
OUT = FZ + 0x200
fuzz("ip27unk5.fn_2f380.utoa_fixed_width", 0x2F380, 24,
     lambda r: (OUT, r.choice((2, 8, 10, 16, 36, 7, 100, 1)), r.choice((0, 1, 9, 10, 35, 0xABCDEF, r.getrandbits(32), r.getrandbits(64), M64)),
                r.choice((0, 1, 2, 5, 8, 20, 24, 33))),
     {}, init=lambda r, a: [(OUT - 8 + i, bytes([0xA5])) for i in range(80)], out=[(OUT - 8, 80)],
     note="the low width digits, zero padded; digits past 9 are letters, and a base past 10 + 26 wraps the byte")


def number_text(r):
    sign = r.choice(("", "", "-", "+"))
    kind = r.choice(("dec", "dec", "oct", "hex", "hex", "bin", "zero", "junk", "lead"))
    if kind == "dec":
        body = "".join(r.choice("0123456789") for _ in range(r.randrange(1, 12))).lstrip("0") or "7"
    elif kind == "oct":
        body = "0" + "".join(r.choice("01234567") for _ in range(r.randrange(0, 8))) + r.choice(("", "", "8", "9", "a"))
    elif kind == "hex":
        body = "0" + r.choice("xX") + "".join(r.choice("0123456789abcdefABCDEFgzGZ[`@:/") for _ in range(r.randrange(0, 9)))
    elif kind == "bin":
        body = "0" + r.choice("bB") + "".join(r.choice("01") for _ in range(r.randrange(0, 12))) + r.choice(("", "", "2", "x"))
    elif kind == "zero":
        body = r.choice(("0", "00", "0k", "0m", "0 ", "0-"))
    elif kind == "lead":
        body = r.choice(("k", "g", "m", "", " 5", "-", "x1"))
    else:
        body = r.choice(("9z", "12 ", "1e3", "0x", "0b", "0xk"))
    return sign + body + r.choice(("", "", "", "k", "m", "g", "kk", "q", " 3"))


TEXT = FZ + 0x100
fuzz("ip27unk5.fn_2f3f4.parse_number", 0x2F3F4, 60, lambda r: (TEXT, r.choice((0, FZ + 0x80))), {},
     init=lambda r, a: [(TEXT, number_text(r).encode() + b"\0"), (FZ + 0x80, b"\xEE" * 8)], out=[(FZ + 0x80, 8)],
     note="each base with its prefix, the k, m and g scales, signs, a first digit that does not fit, and the end pointer stored or not")


fuzz("ip27unk5.fn_2f3f4.parse_number.hex_first", 0x2F3F4, 24, lambda r: (TEXT, 0),
     {}, init=lambda r, a: [(TEXT, r.choice((b"0x:", b"0x/", b"0x@", b"0X`", b"0x{", b"0x[")) + b"\0")],
     note="a first hex character that is no digit, below '0', between '9' and 'A', or past 'z', gives zero")


def range_text(r):
    return r.choice(("<12:3>", "<0:0>", "007:008", "5", "<", "", "0", "00:00", "zz:1", "<31:", "<:4", "4:", "<0000000000000012:3", "12:0x10", "<9", "<1:2:3"))


def end_view(m, a):
    return text_view(m, a)


fuzz("ip27unk5.fn_2f6a4.parse_bit_range", 0x2F6A4, 24, lambda r: (TEXT, FZ + 0x40, FZ + 0x41),
     {0x2F3F4: scripted(2, lambda r: (r.choice((0, 5, 0x1F, 0x1234, M64)), []), end_view)}, ret_bits=0, real=(0x3DA24, 0x5566C),
     init=lambda r, a: [(TEXT, range_text(r).encode() + b"\0"), (FZ + 0x40, b"\xEE\xEE")], out=[(FZ + 0x40, 2)],
     note="an optional '<', leading zeros skipped, then the number; a colon starts the second; none copies the first")

fuzz("ip27unk5.fn_2f77c.format_number", 0x2F77C, 40,
     lambda r: (OUT, r.choice((2, 8, 8, 10, 16, 10, 16, 3, 0)), r.choice((0, 1, 7, 0x1234, 0xFFFF_FFFF, r.getrandbits(64), M64)),
                r.choice((0, 1, 3, 8, 13, 32, 33, 64)), r.choice((0, 1))),
     {}, real=(0x2F380,), ret_bits=0, init=lambda r, a: [(OUT - 8 + i, bytes([0xA5])) for i in range(96)], out=[(OUT - 8, 96)],
     note="a prefix for base 2, 8 and 16 when asked, digit counts from the width, decimal with its leading zeros dropped, other bases empty")
