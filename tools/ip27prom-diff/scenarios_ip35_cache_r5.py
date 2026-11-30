"""Package ip35-cache-r5 of the IP35 PROM rebuild: the cache printers in ip35/prom/src/cache.rs from 0x36474 to 0x3868c.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; each print is logged with as many arguments as its format takes, so unused registers never differ.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

XK = 0xA800000000000000
WINDOW = 0xC000_0000_1FC0_0000
A = WINDOW + 0x76FA8
B = WINDOW + 0x6EFA8
TABLE = WINDOW + 0x8A958
MODULE_REG = 0x9200000001608008
R = random.Random(0x5CAC4E)

# the extra arguments each format takes, by its address
FORMATS = {A + 18492: 0, A + 25120: 2, A + 25168: 2, A + 25200: 3, B + 1092: 0, A + 25248: 1, A + 25280: 3, A + 25328: 3,
           A + 25424: 5, A + 25496: 5, A + 25568: 1, A + 25592: 1, A + 4280: 2, A + 4304: 3, B + 11840: 6, B + 11816: 4,
           B + 11760: 5, B + 11792: 3, B + 11896: 4, B + 11952: 4}


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def slots(table):
    return [(GP + slot, dword(value if value > 0xFFFFFFFF else WINDOW + value)) for slot, value in table.items()]


def printed(m, a):
    return tuple(a[:1 + FORMATS[a[0]]]) if a[0] in FORMATS else tuple(a[:8])


PRINT = 0x680CC
POP, READ_I, CLEAR, LRU, POPCOUNT = 0x3D28C, 0x4318, 0x64198, 0x3812C, 0x37C5C
READ_D, DTAGS, READ_S, STAGS, SSIZE, DSIZE, SSET, CPU = 0x3260, 0x38318, 0x32AC, 0x37FFC, 0x2AF0, 0x2B34, 0x38464, 0x6B530
BASE = slots({-31392: PRINT, -31400: A, -31376: B, -31384: TABLE, -32328: 0xFFFFFC000, -32320: 0xFFFFFFF00, -32488: MODULE_REG})
PRINT_STUB = Stub(ret=0, args=7, view=printed)
OUT = BUF + 0x1000
REC = BUF + 0x2000
DEV = BUF + 0x3000
LINE = BUF + 0x4000


def case(name, function, args, stubs, slot_table=(), init=(), out=(), note="", **kw):
    return add(Scenario(name="cache_r5." + name, function=function, args=args, ram=RAM, regs={"gp": GP}, ret_bits=kw.pop("ret_bits", 0),
                        init=BASE + slots(dict(slot_table)) + list(init), stubs={PRINT: PRINT_STUB, **stubs}, out=list(out), note=note, **kw))


# ---- 0x36474: the tag failure report
SYNDROMES = [0, 1, 1 << 6, 1 << 7, 1 << 8, 1 << 9, 1 << 10, 1 << 11, 1 << 12, 1 << 13, 1 << 14, 1 << 35, 1 << 36, 1 << 63, M64, 0x5555555555555555]
for i in range(20):
    want = R.getrandbits(64)
    got = want ^ (SYNDROMES[i] if i < len(SYNDROMES) else R.getrandbits(64))
    index = R.choice([0x1000, 0x1001, 0x2345678, 0xFFFFFFFF, R.getrandbits(40)])
    case("report_scache_tag_failure.%d" % i, 0x36474, (REC,), {CPU: Stub(ret=R.choice([0, 1, 3, 0x1_0000_0001]), args=0)},
         slot_table={-31424: CPU}, init=[(REC, dword(index) + dword(want) + dword(got) + word(R.randrange(0, 4)) + word(0))],
         note="the heading, module and CPU, subtest, address and way, both tags and their difference, each broken down, then the failing bits: "
              "check bits below 7, tag bits 7-8, 10-11 and 14-35, nothing else",
         **{"dev": {MODULE_REG: R.choice([0, M64, 0x1234 << 43, 0x8000 << 43, R.getrandbits(64)])}})


# ---- 0x37e58 and 0x385d0: the tag of both instruction cache ways
def fill_tag(m, a):
    m.model.write(a[1], dword((a[0] * 0x9E3779B97F4A7C15) & M64))
    return 0


for i, popped in enumerate((0x1000, 0xA800000000001240, M64, 0x123456789ABCDEF1, 0, 1)):
    for name, fn in (("print_icache_tag_and_line", 0x37E58), ("print_icache_tag_pair", 0x385D0)):
        case("%s.%d" % (name, i), fn, (DEV,), {POP: Stub(ret=popped, args=1, view=lambda m, a: (a[0],)),
                                                READ_I: Stub(ret=fill_tag, args=2, view=lambda m, a: (a[0],))},
             slot_table={-31280: POP, -31152: READ_I},
             note="the index popped and the way printed with the tag as read; 0x37e58 masks it to 40 bits and ORs the window, 0x385d0 shifts it up 6")

# ---- 0x38278: both ways, with the record printed by 0x3812c
for i, popped in enumerate((0x1000, 0x12345, M64, 0, 1, 1 << 40)):
    case("print_icache_line.%d" % i, 0x38278, (DEV,),
         {POP: Stub(ret=popped, args=1, view=lambda m, a: (a[0],)), CLEAR: Stub(ret=0, args=2, view=lambda m, a: (a[1],)),
          READ_I: Stub(ret=fill_tag, args=2, view=lambda m, a: (a[0],)),
          LRU: Stub(ret=0, args=1, view=lambda m, a: (int.from_bytes(m.model.read(a[0], 8), "big"),))},
         slot_table={-31280: POP, -31160: CLEAR, -31152: READ_I, -31144: LRU},
         note="the line address from the index and each way, the buffer cleared (152 bytes), read and handed to the record printer")

# ---- 0x37f30 and 0x3868c: primary data cache lines
DATA = bytes((i * 29 + 7) & 0xFF for i in range(32))


def read_d(m, a):
    if a[1]:
        m.model.write(a[1], DATA)
    return (a[0] * 0x9E3779B97F4A7C15) & M64


DREAD = Stub(ret=read_d, args=2, view=lambda m, a: (a[0], a[1] != 0))
DTAG = Stub(ret=0, args=3, view=lambda m, a: (a[0], a[1] != 0, a[2], m.model.read(a[1], 32) if a[1] else b""))
for i, (addr, off, flag) in enumerate([(0x1000, 0, 0), (0x1000, 4, 1), (0xA800000000002345, 0x20, 1), (M64, M64, 0), (0x1F, 1, 7), (0, 0, 1)]):
    case("print_dcache_line.%d" % i, 0x37F30, (addr, off, flag), {READ_D: DREAD, DTAGS: DTAG}, slot_table={-31112: READ_D, -31104: DTAGS},
         ret_bits=64, note="the address masked to 32 bytes and the offset added; the line read into a buffer only when asked; 0 given")
for i, (index, base, flag, size) in enumerate([(0, 0x1000, 0, 0x8000), (5, 0x1000, 1, 0x8000), (1023, 0, 1, 0x8000), (1024, 0, 1, 0x8000), (0x7FFFFFFF, 0, 1, 0x8000),
                                               (0x80000000, 0, 1, 0x8000), (0xFFFFFFFF, 0x2000, 0, 0x8000), (0, 0, 1, 0), (0, 0, 1, 31), (3, 0x40, 0, 0xFFFFFFFF80000000)]):
    case("print_dcache_line_by_index.%d" % i, 0x3868C, (index, base, flag), {DSIZE: Stub(ret=size, args=0), READ_D: DREAD, DTAGS: DTAG},
         slot_table={-31232: DSIZE, -31112: READ_D, -31104: DTAGS}, ret_bits=64,
         note="1 when the index (32 bits, signed) is not below size over 32; else the line at base plus 32 bytes to the index printed")

# ---- 0x37ffc: the secondary cache tag or line
for i, (tag, line) in enumerate([(0, 0), (M64, 0), (0x123456789ABCDEF, 0), (0x8000_0000, 0), (0x7FFF_FFFF, 0), (R.getrandbits(64), 0),
                                 (R.getrandbits(64), LINE), (0, LINE), (M64, LINE)]):
    case("print_scache_tag_state.%d" % i, 0x37FFC, (tag, line), {}, init=[(LINE, bytes(R.getrandbits(8) for _ in range(128)))],
         note="the tag fields (state with its name, virtual index, ECC, MRU) without a line; eight lines of four words with one")

# ---- 0x3812c: the instruction cache record
for i in range(8):
    rec = dword(R.getrandbits(64) if i else 0x40) + b"".join(dword(R.getrandbits(64)) for _ in range(16)) + bytes(R.getrandbits(1) for _ in range(16))
    case("print_cache_tag_lru.%d" % i, 0x3812C, (REC,), {POPCOUNT: Stub(ret=lambda m, a: bin(a[0]).count("1"), args=1, view=lambda m, a: (a[0],))},
         slot_table={-31088: POPCOUNT}, init=[(REC, rec)],
         note="the tag as address, LRU bit and parity; each word masked to 36 bits with its ECC byte, OK when it equals the parity, two to a line")

# ---- 0x38318: the primary data cache tag fields and the line's words
for i, (tag, line, ln) in enumerate([(0, 0, 0), (M64, LINE, 0), (M64, LINE, 16), (0x123456789ABCDEF, LINE, 32), (R.getrandbits(64), LINE, 64), (R.getrandbits(64), 0, 32),
                                     (0xE000000000000000 | 0xFF, LINE, 48), (R.getrandbits(64), LINE, 128)]):
    case("print_dcache_tag_fields.%d" % i, 0x38318, (tag, line, ln), {}, init=[(LINE, bytes(R.getrandbits(8) for _ in range(128)))],
         note="the two state fields with their names and the sp, scw and LRU bits; then the line's words 16 bytes at a time while bytes and a line remain")

# ---- 0x38464, 0x384dc and 0x3856c: secondary cache lines by set


def read_s(m, a):
    m.model.write(a[1], dword((a[0] * 0x9E3779B97F4A7C15) & M64))
    if a[3]:
        m.model.write(a[3], bytes((a[0] + i) & 0xFF for i in range(128)))
    return 0


SREAD = Stub(ret=read_s, args=4, view=lambda m, a: (a[0], a[2], a[3] != 0))
STAG = Stub(ret=0, args=2, view=lambda m, a: (a[0], a[1] != 0, m.model.read(a[1], 128) if a[1] else b""))
for i, (sset, way, flag) in enumerate([(0, 0, 0), (1, 1, 1), (0x7FFF, 1, 0), (0x1FFFFFF, 0, 1), (0x80000000, 1, 1), (M64, 0, 1), (0x12345, 5, 2)]):
    case("print_scache_set_way.%d" % i, 0x38464, (sset, way, flag), {READ_S: SREAD, STAGS: STAG}, slot_table={-31128: READ_S, -31120: STAGS},
         note="the address from the set shifted up 7 (32 bits) and the way; the tag read, and the line when asked; printed by 0x37ffc")
SET = Stub(ret=0, args=3, view=lambda m, a: (a[0] & 0xFFFFFFFF, a[1], a[2]))
for i, (size, flag) in enumerate([(0x80000, 1), (0x4000, 0), (0x100, 1), (0xFF, 1), (0, 1), (0xFFFFFFFF80000000, 1), (0xFFFFFFFFFFFFFF00, 0), (0x1000, 5), (0x2FF, 1)]):
    case("print_scache_all_sets.%d" % i, 0x384DC, (flag,), {SSIZE: Stub(ret=size, args=0), SSET: SET},
         slot_table={-31360: SSIZE, -31096: SSET},
         note="both ways of every set up to the size over 256, the size signed 32 bits; none for a smaller size")
