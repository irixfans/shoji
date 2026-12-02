"""Seeded scenarios for 0x2f9a0, 0x2fa10, 0x2fb8c, 0x32770, 0x328ac, 0x329e4, 0x32a4c, 0x32b04, 0x32bb0, 0x32ea4, 0x32f2c, 0x33078, 0x33198 and 0x370cc.

Callees are stubs at their real argument counts, except the string and copy routines of libc, which run as SGI's code on both sides."""
import struct

from fuzz import FZ, FZ_WIN, fuzz
from harness import M64
from scenarios import GP
from scenarios_nw06 import scripted, seq

NEG = M64
RECS = FZ + 0x100
NODES = (0, 1, 5, 0x8001, 0xFFFF, 0x7F)
NODE = ("callrng", 0, lambda r: (lambda m, a, v=r.choice(NODES): v))
POPS = (0, 1, 0x7FFF, 0x8000, 0xFFFF_FFFF, 0x1_0005, M64)
POP = scripted(1, lambda r: (r.choice(POPS), []))


def rec_init(r, a):
    return [(RECS, r.getrandbits(64).to_bytes(8, "big")), (RECS + 8, r.choice((0, 0x40, 0x88, 0x1000)).to_bytes(8, "big"))]


# ---- the register print helpers: the value built from fields, or popped, printed at the record's offset in the local node's window ----
fuzz("ip27unk6.fn_2f9a0.print_local_table_value", 0x2F9A0, 4, lambda r: (FZ, RECS),
     {0x5AC1C: NODE, 0x2FB8C: (2, "a"), 0x2FCC8: (5, "z")}, init=rec_init,
     note="the local node number and the record's offset make the address, the field value is printed with flag 1")
fuzz("ip27unk6.fn_2fa10.pop_and_print_local_value", 0x2FA10, 4, lambda r: (FZ, RECS),
     {0x5AC1C: NODE, 0x32CBC: POP, 0x2FCC8: (5, "z")}, init=rec_init,
     note="the node number is taken before the value is popped; the value is printed with flag 0")

# ---- the field combiner: a table of 16-byte entries, a record naming a run of them ----
TBL, ENT = FZ + 0x2000, FZ + 0x3000


def field_init(r, a):
    first, count = r.choice((0, 1, 3, 0x105)), r.choice((0, 1, 2, 5, 9, 200))
    w = [(TBL + 8, ENT.to_bytes(8, "big")), (RECS + 16, first.to_bytes(2, "big")), (RECS + 18, bytes([count]))]
    for i in range(first + count + 1):
        e = ENT + 16 * i
        w += [(e + 5, bytes([r.choice((0, 1, 7, 8, 31, 63, 64, 65, 0xFF))])), (e + 7, bytes([r.choice((0, 0, 1, 2, 0x80))])),
              (e + 8, r.getrandbits(64).to_bytes(8, "big"))]
    return w


fuzz("ip27unk6.fn_2fb8c.combine_register_fields", 0x2FB8C, 10, lambda r: (TBL, RECS), {}, init=field_init, ram=FZ_WIN,
     note="no entries, one, several; entries skipped by their flag byte; shifts at and past 64 bits; a first index past 255")

# ---- the console and UART writers ----
HEX = (0, 0x0123_4567_89AB_CDEF, M64, 0xA000_0000_0000_0009, 0xF0F0_0F0F_5A5A_A5A5)
fuzz("ip27unk6.fn_32770.put_hex_doubleword.ok", 0x32770, 3, lambda r: (r.choice(HEX),), {0x32740: (1, "z")},
     note="all sixteen digits written, digits below and above ten")
for k in (0, 7, 15):
    fuzz("ip27unk6.fn_32770.put_hex_doubleword.fail%d" % k, 0x32770, 1, lambda r: (HEX[1],), {0x32740: seq(1, [0] * k + [NEG])},
         note="the write that fails ends the output with -1")

TEXT = FZ + 0x400
for tag, text in (("short", b"Hi\n"), ("empty", b""), ("long", b"The quick brown fox jumps over the lazy dog 0123456789")):
    fuzz("ip27unk6.fn_328ac.uart_put_string." + tag, 0x328AC, 1, lambda r, a=TEXT: (a,), {0x327F8: (1, "z")},
         init=lambda r, a, t=text: [(TEXT, t + b"\0")], note="the bytes go out one at a time and the string ends the loop")
fuzz("ip27unk6.fn_328ac.uart_put_string.null", 0x328AC, 1, lambda r: (0,), {0x327F8: (1, "z")}, note="a null pointer sends the PROM's own text")
fuzz("ip27unk6.fn_328ac.uart_put_string.fail", 0x328AC, 1, lambda r: (TEXT,), {0x327F8: seq(1, [0, 0, NEG])},
     init=lambda r, a: [(TEXT, b"abcdef\0")], note="a failing byte ends the output with -1")

# ---- the console byte wait: status polled 2000 times between LED writes that alternate ----
for n in (0, 5, 1999, 2000, 4003):
    fuzz("ip27unk6.fn_329e4.uart_wait_byte.polls%d" % n, 0x329E4, 1, lambda r: (), {0x3296C: seq(0, [0] * n + [1]), 0x5AB14: (1, "z"), 0x3294C: (0, "a")},
         budget=2_000_000, note="the byte comes back once the status says so; the LED pattern changes every 2000 empty polls")

# ---- one NIC transfer on the remote register ----


def rd_stub(r, plan):
    """0x53954: answers a code and writes a doubleword through the fourth argument; `plan` lists (code, word) per call."""
    st = {}

    def f(m, a):
        k = st[m.model] = st.get(m.model, 0) + 1
        code, v = plan[min(k, len(plan)) - 1]
        if code == 0:
            m.model.write(a[3], struct.pack(">Q", v))
        return code
    return f


def xfer_case(tag, plan, hi=3, lo=0x41):
    fuzz("ip27unk6.fn_32a4c.nic_transfer_remote." + tag, 0x32A4C, 1, lambda r: (r.getrandbits(8), hi, lo, r.choice((0, 5, 1000))),
         {0x5A908: (0, "a"), 0x5390C: (4, "a"), 0x53954: ("callrng", 4, lambda r, p=plan: rd_stub(r, p)), 0x5AD88: (1, "z")},
         note="the word is written, read until bit 1, the delay runs and bit 0 of the last word comes back")


xfer_case("done_first", [(0, 3)])
xfer_case("done_third", [(0, 0), (0, 1), (0, 0x7F3), (0, 2)], hi=0x7FFFFF, lo=0x20000001)
xfer_case("fail_first", [(NEG, 0)])
xfer_case("fail_second", [(0, 0), (NEG, 0)], hi=1, lo=0)
xfer_case("bit1_and_0", [(0, 0xFFFF_FFFF_FFFF_FFFF)])

# ---- the remote and local register accesses an index selects ----
for idx in (0, 1, 2, 3, 4, 5, 6, 7, 0x100, M64):
    fuzz("ip27unk6.fn_32b04.remote_register_access.i%d" % (idx & 0xFFFF), 0x32B04, 1, lambda r, i=idx: (i, RECS, r.choice(NODES)),
         {0x5390C: (4, "a"), 0x53954: (4, "a")}, init=rec_init,
         note="writes of 0x50, 0x60, 0x68, 0x70 and 0x78, reads of 0x50 and 0x58, and an index with no register")
LOCAL = {0: 0x32BFC, 1: 0x32BDC, 2: 0x32C9C, 3: 0x32C7C, 4: 0x32C5C, 5: 0x32C3C, 6: 0x32C1C}
for idx in (0, 1, 2, 3, 4, 5, 6, 7, 0x100, M64):
    fuzz("ip27unk6.fn_32bb0.local_register_access.i%d" % (idx & 0xFFFF), 0x32BB0, 1, lambda r, i=idx: (i, RECS, r.choice(NODES)),
         {off: (3, "a") for off in LOCAL.values()}, init=rec_init,
         note="each index reaches its own routine with the pointer and node, and gives that routine's answer; an index past 6 gives -999")

# ---- the capitalising copy ----
DST = FZ + 0x800
for tag, text in (("empty", b""), ("lower", b"hello world"), ("mixed", b"Reset_NI-7 `{@[az AZ\x7f\xe1"), ("edges", b"`a{z@AZ[")):
    fuzz("ip27unk6.fn_32ea4.copy_uppercase." + tag, 0x32EA4, 1, lambda r: (DST, TEXT), {}, init=lambda r, a, t=text: [(TEXT, t + b"\0")],
         out=[(DST, 32)], note="a to z become capitals, every neighbouring byte is kept and the NUL's address comes back")

# ---- the register record lookup ----
DESC, RECORDS, POOL = FZ + 0x1000, FZ + 0x1100, FZ + 0x1400
NAMES = [b"ALPHA", b"ALPHABET", b"BETA", b"GAMMA", b"GAMMAX", b"DELTA"]


def lookup_init(names):
    def init(r, a):
        w, pos = [(DESC, RECORDS.to_bytes(8, "big")), (DESC + 16, POOL.to_bytes(8, "big"))], 1
        for k, n in enumerate(names):
            w += [(RECORDS + 24 * k, struct.pack(">I", pos)), (POOL + pos, n + b"\0")]
            pos += len(n) + 1
        return w + [(RECORDS + 24 * len(names), b"\0" * 4)]
    return init


for tag, names, query, prefix in (("exact", NAMES, b"beta", 0), ("exact_miss", NAMES, b"bet", 0), ("exact_none", NAMES, b"zzz", 0),
                                  ("prefix_exact_wins", NAMES, b"alpha", 1), ("prefix_unique", NAMES, b"bet", 1),
                                  ("prefix_ambiguous", NAMES, b"gam", 1), ("prefix_none", NAMES, b"q", 1),
                                  ("prefix_last", NAMES, b"delt", 1), ("empty_table_exact", [], b"a", 0), ("empty_table_prefix", [], b"a", 1),
                                  ("prefix_single", [b"ONLY"], b"on", 1)):
    fuzz("ip27unk6.fn_32f2c.find_register_record." + tag, 0x32F2C, 1, lambda r, p=prefix: (DESC, TEXT, p),
         {}, init=lambda r, a, n=names, q=query: lookup_init(n)(r, a) + [(TEXT, q + b"\0")],
         real=(0x32EA4, 0x54E20, 0x3726C, 0x4791C), out=[],
         note="exact match, a unique prefix, an ambiguous one, an exact name among longer ones, no match and an empty table")

# ---- the record lookup by name through the global table ----
T, U = FZ + 0x8000, FZ + 0x20000
GPOFF = GP - 0xC000_0000_1FC0_0000      # the flash offset of the global pointer: its slots are flash words, so a scenario patches them
SLOTS = [(GPOFF - 32392, T.to_bytes(8, "big")), (GPOFF - 32408, U.to_bytes(8, "big"))]
RNAMES = [FZ + 0x2400 + 16 * k for k in range(4)]


def rname_init(count, null_at=None):
    def init(r, a):
        w = []
        for k in range(count):
            e = T + 24 * k
            w += [(e - 16240, (0 if k == null_at else RNAMES[k]).to_bytes(8, "big")), (e - 16224, (1).to_bytes(8, "big")),
                  (RNAMES[k], (b"nm%d" % k) + b"\0")]
        w += [(T + 24 * count - 16224, (0).to_bytes(8, "big")), (TEXT, b"nm2\0")]
        return w
    return init


for tag, count, null_at, q in (("first", 3, None, b"nm0"), ("third", 4, None, b"nm2"), ("missing", 3, None, b"nm9"), ("empty", 0, None, b"nm0"),
                               ("skips_null_name", 4, 1, b"nm2"), ("null_name_last", 3, 2, b"nm5")):
    fuzz("ip27unk6.fn_33078.find_record_by_name." + tag, 0x33078, 1, lambda r: (TEXT,), {}, patch=lambda r, a: SLOTS, real=(0x4791C, 0x3726C),
         init=lambda r, a, c=count, n=null_at, qq=q: rname_init(c, n)(r, a) + [(TEXT, qq + b"\0")],
         note="the record's address is the table base plus the entry's place; no match, an empty table and an entry with no name")

# ---- the string pushes ----
LIST = FZ + 0x40
for n in (0, 1, 7, 8, 9, 16, 17, 25):
    fuzz("ip27unk6.fn_33198.queue_string_pushes.len%d" % n, 0x33198, 1, lambda r: (LIST, TEXT), {0x335D4: (3, "a")},
         init=lambda r, a, k=n: [(TEXT, bytes(65 + (i % 26) for i in range(k)) + b"\0" + bytes(range(1, 40)))], real=(0x54E20, 0x549DC),
         note="the chunks go last first, each as the eight bytes at its start, then the length; an empty string only the length")

# ---- kernel symbol lookup ----
PAGE = lambda n: 0x9600_0000_0000_0000 + (n << 32) + 0x2000
BLOCK = FZ + 0x1000


def sym_case(tag, f0, blk, magic, ptr48):
    fuzz("ip27unk6.fn_370cc.enable_symbol_lookup." + tag, 0x370CC, 1, lambda r: (),
         {0x3F80: ("call", 0, lambda m, a: f0), 0x3F74: (1, "z"), 0x5AC1C: ("call", 0, lambda m, a: 3), 0x57844: "printf"},
         dev=lambda r, a: {PAGE(3) + 0xD0: blk},
         init=lambda r, a: [(BLOCK, struct.pack(">I", magic)), (BLOCK + 0x30, struct.pack(">Q", ptr48))],
         note="the bit already set, no block, a wrong magic, no table pointer, and the lookup turned on")


sym_case("already_on", 0x2000, BLOCK, 0x58464552, 1)
sym_case("no_block", 0, 0, 0x58464552, 1)
sym_case("bad_magic", 0x10, BLOCK, 0x58464553, 1)
sym_case("no_table", 0x1000, BLOCK, 0x58464552, 0)
sym_case("enabled", 0x1234, BLOCK, 0x58464552, FZ + 0x10)
