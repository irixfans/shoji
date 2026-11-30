"""Seeded random scenarios for package bc: functions the CPU PROM never runs at 0x18a8c to 0x1c3f8.

Twenty-six are SGI's instructions in assembly (equal to SGI's bytes), so their scenarios show reach; 0x18e78 is Rust.
Slots off SGI's global pointer read the flash image, so the scenarios need no set-up for them."""
import random

from fuzz import FZ, fuzz, rand_bytes
from harness import KSEG1, Scenario
from scenarios import GP, NODE_RAM, NODE_WIN, add

BUF = FZ + 0x400
TBL = FZ + 0x800
OUT = FZ + 0x1000
CTX = FZ + 0x2000
LST = FZ + 0x4000
STR = FZ + 0x6000


def w32(v):
    return (v & 0xFFFFFFFF).to_bytes(4, "big")


def gslot(m, d):
    off = ((GP + d) & 0xFFFFFFF) - 0xFC00000
    return int.from_bytes(m.model.flash[off:off + 8], "big")


# The address-returning routines: one run each.
for off, nm in ((0x18A8C, "ptr_67f0"), (0x18A98, "ptr_6810"), (0x18AA4, "ptr_6830"), (0x18AB0, "ptr_6858"), (0x18ABC, "ptr_6878"), (0x1C0D8, "ptr_7e50"),
                (0x1C0E4, "ptr_31c0"), (0x1C0F0, "ptr_31f8"), (0x1C0FC, "ptr_3218"), (0x1C108, "ptr_3230"), (0x1C114, "ptr_3250"), (0x1C120, "ptr_3270")):
    fuzz("bc.fn_%05x.%s" % (off, nm), off, 1, lambda r: (), {}, noise=False, note="a gp slot plus a constant")

# 0x18e78: bit 5 of the word at +316 of each of the eight 64-byte records, the index taken modulo 8.
fuzz("bc.fn_18e78.port_bit5", 0x18E78, 12, lambda r: (TBL, r.getrandbits(8)), {}, noise=False, ret_bits=64,
     init=lambda r, a: [(TBL + 64 * i + 316, w32(r.getrandbits(32) | (r.choice((0, 0x20)) if r.getrandbits(1) else 0))) for i in range(8)],
     note="every record, bit 5 set and clear, indexes past 7")


# 0x18eb4: the eight slots at +776 of the node's hub window, each valid or not and with the key or not, then the flush register at +904.
def flush_case(i):
    rng = random.Random("bc.flush/%d" % i)
    node, key = rng.choice((0, 1, 2, 3)), rng.getrandbits(8)
    slots = [((rng.getrandbits(1) << 56) | ((key if rng.getrandbits(2) else rng.getrandbits(8)) << 24) | (rng.getrandbits(64) & 0xFF00FFFF00FFFFFF)) & ~0x0100000000000000
             | (rng.getrandbits(1) << 56) for _ in range(8)]
    busy = [rng.randrange(0, 4) for _ in range(8)]

    def dev(m, ea, w):
        base = (node << 32) + gslot(m, -30888)
        d = ea - base
        if 776 <= d < 840 and d % 8 == 0:
            return slots[(d - 776) // 8]
        if d == 904:
            n = m.state.get("poll", 0)
            m.state["poll"] = n + 1
            return 0x10 if n % 4 < busy[n // 4 % 8] else 0
        return 0
    add(Scenario("bc.fn_18eb4.flush_slot.%d" % i, 0x18EB4, args=(node, key), dev_default=dev, ram=[], regs={"gp": GP}, ret_bits=0, budget=20000, note="slots that match, do not match and are invalid; the flush wait"))


for i in range(10):
    flush_case(i)


# 0x18f44 and 0x18ff4: the table 0x50320 returns, with its link records in node RAM.
def link_init(r, a):
    wr = []
    for i in range(6):
        h = r.choice((0, 0, 2, -1))
        off = r.randrange(0, 0x3FF00) & ~7
        wr.append((TBL + 8 * i + 80, (h & 0xFFFF).to_bytes(2, "big")))
        wr.append((TBL + 8 * i + 84, w32(off)))
        if h != -1:
            wr.append((NODE_RAM + ((h & 0xFF) << 32) + off + 5, bytes((r.choice((17, 17, r.getrandbits(8))),))))
    wr.append((a[0] + 5, bytes((r.choice((0x31, 0x31, 0x31, r.getrandbits(8))),))))
    return wr


def table_stub(rng):
    t = rng.choice((TBL, TBL, TBL, 0))
    return lambda m, a: t


fuzz("bc.fn_18f44.has_peer", 0x18F44, 24, lambda r: (STR,), {0x50320: ("callrng", 2, table_stub)}, init=link_init, noise=False, ret_bits=64,
     note="record byte 5 '1' or not, no table, each link match and miss")
fuzz("bc.fn_18ff4.collect_peers", 0x18FF4, 24, lambda r: (STR, OUT, r.getrandbits(8)), {0x50320: ("callrng", 2, table_stub)}, init=link_init, noise=False,
     ret_bits=64, out=[(OUT, 64)], note="a mask of links, the addresses stored and the count")

# 0x1957c: 0x3d2a8's answer, then the four-character read.
fuzz("bc.fn_1957c.read_id_string", 0x1957C, 6, lambda r: (CTX, BUF), {0x3D2A8: (1, "g"), 0x3D138: (4, "g")}, noise=False, ret_bits=64,
     init=lambda r, a: [(BUF, rand_bytes(r, 8))], out=[(BUF, 8)], note="a negative first answer, then each second answer")


# 0x1a35c: the line reader's three branches, from the ring indexes, the callback and the compare.
def ctx_init(r, a):
    b = bytearray(r.randrange(33, 127) for _ in range(0x240))
    b[0:0x200] = rand_bytes(r, 0x200)
    def put(off, v, n=4):
        b[off:off + n] = (v & ((1 << 8 * n) - 1)).to_bytes(n, "big")
    put(132, r.randrange(0, 128))
    put(136, r.randrange(0, 128))
    put(404, r.randrange(0, 128))
    put(408, r.randrange(0, 128))
    put(416, r.choice((0, KSEG1 + 0x3470)), 8)
    put(424, r.getrandbits(64), 8)
    b[536 + r.randrange(0, 4)] = 0 if r.getrandbits(2) == 0 else b[536]
    b[542 + r.randrange(0, 24)] = 0
    if r.getrandbits(3) == 0:
        b[542] = 0
    if r.getrandbits(3) == 0:
        b[536] = 0
    return [(CTX, bytes(b))]


fuzz("bc.fn_1a35c.read_line_step", 0x1A35C, 40, lambda r: (CTX,),
     {0x581B4: (2, "z"), 0x541C0: (2, "g"), 0x3726C: (3, "b"), 0x54E20: (1, "s"), 0x3470: (2, "z")}, init=ctx_init, noise=False, ret_bits=64,
     out=[(CTX, 0x240)], note="line echo, the callback, the ring copies and the full-ring refusal")

# 0x1a554 and 0x1a59c: two calls.
fuzz("bc.fn_1a554.call_54794_ok", 0x1A554, 4, lambda r: (), {0x54794: (0, "g")}, ret_bits=64, note="negative, zero and positive answers")
fuzz("bc.fn_1a59c.call_19e08_of_4010", 0x1A59C, 3, lambda r: (), {0x4010: (0, "s"), 0x19E08: (1, "s")}, ret_bits=64, note="the first answer passed on")

# 0x1a7f4 and 0x1a828: the table word and the flag string.
fuzz("bc.fn_1a7f4.table_word", 0x1A7F4, 10, lambda r: (r.getrandbits(16) if r.getrandbits(1) else r.getrandbits(64),), {}, noise=False, ret_bits=64, note="bit 12 set and clear")
fuzz("bc.fn_1a828.flag_string", 0x1A828, 10, lambda r: (BUF, r.getrandbits(64)), {}, noise=False, ret_bits=0, out=[(BUF, 16)],
     init=lambda r, a: [(BUF, rand_bytes(r, 16))], note="each bit of the flag field, the digit and the NUL")

# 0x1b444: the field dump, with and without the second half.
fuzz("bc.fn_1b444.print_config_fields", 0x1B444, 12, lambda r: (r.getrandbits(32), r.choice((0, 1, 5))), {0x57844: "printf"}, noise=False, ret_bits=0,
     note="random words, the second half shown and hidden")


# 0x1bb4c: the record with the largest key leaves a list of up to four 112-byte records.
def list_init(r, a):
    n = r.randrange(0, 5)
    return [(LST, w32(n))] + [(LST + 8 + 112 * k, r.randrange(0, 300).to_bytes(8, "big")) for k in range(5)]


fuzz("bc.fn_1bb4c.take_largest", 0x1BB4C, 14, lambda r: (LST,), {0x5AD4C: (0, "s"), 0x5AD88: (1, "z"), 0x549DC: (3, "z"), 0x5AEA4: (2, "z")}, init=list_init, noise=False,
     ret_bits=0, out=[(LST, 0x240)], note="no, one and several records; the largest first, in the middle and last; the clock below and above it")

# 0x1c09c: the jump table by index.
fuzz("bc.fn_1c09c.jump_by_index", 0x1C09C, 12, lambda r: (r.choice((-7, -6, -5, -4, -3, -2, -1, 0, 1, 2, -8, r.getrandbits(64))) & 0xFFFFFFFFFFFFFFFF,), {}, noise=False,
     ret_bits=64, note="every table entry and the out-of-range answer")


# 0x1c294: a seconds string and its fraction.
def strchr_stub(m, a):
    p = a[0]
    for i in range(40):
        c = m.model.read(p + i, 1)[0]
        if c == a[1] & 0xFF:
            return p + i
        if c == 0:
            return 0
    return 0


def str_init(r, a):
    s = "".join(r.choice("0123456789") for _ in range(r.randrange(0, 4)))
    if r.getrandbits(2):
        s += "." + "".join(r.choice("0123456789") for _ in range(r.randrange(0, 9)))
    return [(STR, s.encode() + b"\0")]


fuzz("bc.fn_1c294.parse_micros", 0x1C294, 16, lambda r: (STR,), {0x55590: (1, "s"), 0x5566C: ("call", 2, strchr_stub)}, init=str_init, noise=False, ret_bits=64,
     note="no point, a point and no digits, and up to eight digits")

# 0x1c3f8: a zero word.
fuzz("bc.fn_1c3f8.clear_word", 0x1C3F8, 2, lambda r: (BUF,), {}, noise=False, ret_bits=0, out=[(BUF, 16)], init=lambda r, a: [(BUF, rand_bytes(r, 16))], note="the word cleared")
