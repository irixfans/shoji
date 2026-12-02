"""Seeded random scenarios for package ba: 27 CPU PROM functions no slice runs (0xa4ec to 0x14574).

Each is SGI's own instruction sequence in assembly, so the scenarios show what the rebuild reaches, and the byte
comparison in the overlay carries the rest. The two that run on into a neighbour (0xc9d0, 0xcfbc) enter SGI's bytes there on both sides."""
import struct

import harness
from fuzz import ENTRY_SP, FZ, fuzz, rand_bytes
from harness import M64
from scenarios import NODE_RAM

CELL = 0xC00000001FCDDDD0                       # the PROM's RAM data, which the model backs as RAM
DATA = [(FZ, FZ + 0x10000), (CELL + 0xA000, CELL + 0x12000)]
BUF = FZ + 0x400
TAB = FZ + 0x1000
MACHINE = 0x9000000010000090
RECS = CELL + 0x10000 - 19552                    # 0xbb0c's five 168-byte records
PTRS = CELL + 0x10000 - 20312                    # 0xc0ac's table of byte pointers
MASKS = CELL + 0x10000 - 19912                   # 0xc13c's operand masks
FLASH = 0xC00000001FC00000
CELLB = 0xC00000001FCE5DD0                      # the second block of PROM data 0xc9d0 and 0xcfbc read
PRINTF = "printf"
cell = lambda base, items: [(base + o - FLASH, b) for o, b in items]
W = lambda v: struct.pack(">I", v & 0xFFFFFFFF)
D = lambda v: struct.pack(">Q", v & M64)
KEYS = lambda r: (r.getrandbits(64) & ~(0xFF << 32)) | (r.choice((0, 2)) << 32)
NODE_BLK = lambda n: NODE_RAM + (n << 32)

# 0xa4ec: the erase command sequence, six writes then the poll.
fuzz("ba.fn_0a4ec.flash_erase", 0xA4EC, 3, lambda r: (BUF, r.getrandbits(32), r.getrandbits(32)), {0xA6DC: (3, "z"), 0xA164: (3, "g")}, ram=DATA, noise=False,
     note="the six writes and the wait")

# 0xa5fc: the +112 flag flips and two word pairs swap.
fuzz("ba.fn_0a5fc.swap_pairs", 0xA5FC, 3, lambda r: (BUF,), {}, ram=DATA, init=lambda r, a: [(BUF, rand_bytes(r, 0x100))], out=[(BUF, 0x100)], noise=False,
     note="the flag word zero, one and other")

# 0xadcc: a format into the caller's buffer, then its end.
fuzz("ba.fn_0adcc.format_name", 0xADCC, 3, lambda r: (BUF, r.getrandbits(64), r.getrandbits(64)), {0x26310: (4, "z")}, ram=DATA,
     init=lambda r, a: [(BUF, rand_bytes(r, 16))], out=[(BUF, 16)], noise=False, note="the buffer ended after the format")

# 0xb53c: the 36-byte record whose key matches, or the default.
def keyed(r, a):
    return [(TAB, b"".join(W(r.choice((a[0], r.getrandbits(8)))) + rand_bytes(r, 32) for _ in range(6)))]
fuzz("ba.fn_0b53c.find_record", 0xB53C, 8, lambda r: (r.getrandbits(8), TAB, r.choice((-1 & M64, 0, 1, 4, 6))), {}, ram=DATA, init=keyed, noise=False,
     note="no record, the first, a later one, none")

# 0xbb0c: the five records ordered by their byte at +48.
fuzz("ba.fn_0bb0c.order_records", 0xBB0C, 6, lambda r: (), {}, ram=DATA,
     patch=lambda r, a: [(RECS + 168 * i - FLASH, rand_bytes(r, 48) + bytes([r.choice((0, 1, 5, 9, 70, 200))]) + rand_bytes(r, 119)) for i in range(5)],
     out=[(RECS, 840)], noise=False, note="keys in any order, ties")

# 0xbf00: two 56-byte records.
def pair(r, a):
    x = rand_bytes(r, 56)
    y = r.choice((x, x[:48] + rand_bytes(r, 8), x[:20] + b"\0" + x[21:]))
    return [(BUF, x), (BUF + 0x100, y)]
fuzz("ba.fn_0bf00.compare_records", 0xBF00, 8, lambda r: (BUF, BUF + 0x100), {}, ram=DATA, init=pair, noise=False, note="differ in the body, equal with each ordering of byte 48")

# 0xc0ac: raise the bytes the entries name.
def raise_init(r, a):
    out = [(BUF, rand_bytes(r, 80))]
    for i in range(r.choice((0, 1, 3, 4))):
        out.append((TAB + 12 * i, W(r.choice((0, 0, 1))) + W(r.randrange(4)) + W(r.getrandbits(8))))
    return out
fuzz("ba.fn_0c0ac.raise_bytes", 0xC0AC, 8, lambda r: (TAB,), {}, ram=DATA, init=lambda r, a: [(TAB + 12 * k, W(0xFFFFFFFF)) for k in range(5)] + raise_init(r, a),
     patch=lambda r, a: [(PTRS + 8 * i - FLASH, D(r.choice((0, BUF + 16 * i)))) for i in range(4)],
     out=[(BUF, 80)], noise=False, note="an empty list, entries that raise, skip and find no pointer")

# 0xc13c: the postfix list of masks and operators.
def postfix(r, a):
    out = []
    n = r.choice((0, 1, 2, 3, 5, 5))
    for i in range(n):
        kind = r.choice((0, 0, 0, 1, 1))
        out.append((TAB + 24 * i, W(kind) + W(0) + W(r.choice((0, 1, 2)) if kind else r.randrange(4)) + W(0) + D(r.choice((0, r.getrandbits(64), -1)) if not kind else 0)))
    out.append((TAB + 24 * n, W(0xFFFFFFFF)))
    return out
fuzz("ba.fn_0c13c.evaluate_list", 0xC13C, 32, lambda r: (TAB,), {}, ram=DATA, init=postfix,
     patch=lambda r, a: [(MASKS + 8 * i - FLASH, D(r.choice((0, r.getrandbits(64), -1)))) for i in range(4)], noise=False, note="operands, and, or and not, each depth")

# 0xc318: one run of set bits in the low word.
def runs(r):
    v = r.choice(((1 << r.randrange(1, 33)) - 1, 0, r.getrandbits(32), r.getrandbits(64)))
    v = (v << r.randrange(0, 4)) & M64 if r.random() < 0.7 else v
    return v ^ (r.choice((0, 0, 1 << r.randrange(32))))
fuzz("ba.fn_0c318.single_run", 0xC318, 16, lambda r: (runs(r),), {}, noise=False, note="one run, none, a gap, bits above 31")

# 0xc3c8: the two addresses of a node's record.
def node_words(r, a):
    out = []
    for n in (0, 2):
        out += [(NODE_BLK(n) + 0x2048, D(r.choice((0, 0x3000)))), (NODE_BLK(n) + 0x3014, W(r.choice((0, 0x4000)))), (NODE_BLK(n) + 0x402C, W(r.choice((0, 0x5000)))),
                (NODE_BLK(n) + 0x5030, W(r.getrandbits(16)))]
    return out
fuzz("ba.fn_0c3c8.node_record_addrs", 0xC3C8, 16, lambda r: (KEYS(r), BUF, BUF + 8), {0x45884: (2, "p", (0, NODE_RAM + 0x4000, NODE_BLK(2) + 0x4000))}, ram=DATA,
     init=node_words, out=[(BUF, 16)], noise=False, note="no record, no component, both addresses")

# 0xc9d0: the entry of the routine at 0xca54, with a record or none.
# fn_0f594 and fn_0e49c take one argument, so leftovers in the other argument registers are not compared.
fuzz("ba.fn_0c9d0.record_entry", 0xC9D0, 6, lambda r: (r.choice((0, BUF)),), {0x45884: (2, "z"), 0xF594: (1, "z"), 0xE49C: (1, "b")}, ram=DATA, init=lambda r, a: [(BUF, rand_bytes(r, 168)), (FZ + 0x3800, bytes([r.choice((95, 0, 7))]))],
     patch=lambda r, a: cell(CELLB, [(12544, D(r.choice((0, FZ + 0x3800))))]), budget=20000, noise=False, note="a record and none, the byte 95 and not")

# 0xcfbc: the clamps of the routine at 0xcd64, entered with the registers it has by then.
def clamp_init(r, a):
    return [(ENTRY_SP + 176, D(harness.SENTINEL)), (BUF, bytes([r.choice((0, 39, 41, 69, 71, 79, 81, 200))])), (BUF + 8, bytes([r.choice((0, 39, 41, 69, 71, 79, 81, 200))]))]


def clamp_patch(r, a):
    bits = lambda: sum(b for b in (1 << 13, 1 << 14, 1 << 16, 1 << 48, 1 << 42) if r.random() < 0.5)
    return cell(CELLB, [(14192, struct.pack(">h", r.choice((0, 1, 2)))), (12528, D(r.choice((0, BUF)))), (12568, D(r.choice((0, BUF + 8)))), (12896, D(bits())), (12904, D(bits()))])


def clamp_key(r):
    return (1 << 63) | (r.choice((0, 1, 2)) << 54) | r.randrange(4)
fuzz("ba.fn_0cfbc.clamp_bytes", 0xCFBC, 24, lambda r: (clamp_key(r),), {}, ram=DATA, init=clamp_init, patch=clamp_patch, entry=0xCFBC, budget=5000, noise=False,
     regs=lambda r, a: {12: 0xFFFFFFFFC0000000, 2: clamp_key(r), 8: r.choice((0, BUF)), 7: r.choice((0, BUF + 8))}, note="the pointers, node ids and flag words, entered at 0xcfbc")

# 0xdfb0: a value of a named variable, copied up to its semicolon.
def text_init(r, a):
    s = bytes(r.choice(b"abcXYZ019=;") for _ in range(24)) + b";\0" if r.random() < 0.8 else b"abc\0"
    return [(FZ + 0x3000, s), (FZ + 0x3100, s[::-1]), (BUF, rand_bytes(r, 40))]
fuzz("ba.fn_0dfb0.copy_variable", 0xDFB0, 8, lambda r: (KEYS(r), r.choice((0, 1, 0x10)), BUF, FZ + 0x3000),
     {0x4791C: (2, "b"), 0x41E5C: (2, "p", (0, FZ + 0x3000, FZ + 0x3100)), 0x54E20: (1, "n")}, ram=DATA, init=text_init, out=[(BUF, 40)], noise=False,
     note="no name, no entry, text with and without a semicolon")

# 0xe2b0: -1.
fuzz("ba.fn_0e2b0.minus_one", 0xE2B0, 1, lambda r: (), {}, noise=False, note="the constant")

# 0xf14c, 0xf1bc, 0xf210: an address from a node's record.
fuzz("ba.fn_0f14c.record_addr", 0xF14C, 6, lambda r: (KEYS(r),), {0x45884: (2, "q", (NODE_RAM + 0x4000,)), 0x50320: (2, "p", (NODE_RAM + 0x4000, NODE_BLK(2) + 0x4000))},
     ram=DATA, init=lambda r, a: [(NODE_RAM + 0x4030, rand_bytes(r, 8)), (NODE_BLK(2) + 0x4030, rand_bytes(r, 8))], noise=False, note="no board, a board")
fuzz("ba.fn_0f1bc.record_addr2", 0xF1BC, 4, lambda r: (KEYS(r),), {0x50320: (2, "p", (NODE_RAM + 0x4000, NODE_BLK(2) + 0x4000))},
     ram=DATA, init=lambda r, a: [(NODE_RAM + 0x4030, rand_bytes(r, 8)), (NODE_BLK(2) + 0x4030, rand_bytes(r, 8))], noise=False, note="each node")
fuzz("ba.fn_0f210.next_record_addr", 0xF210, 6, lambda r: (KEYS(r), BUF), {0x474A8: (3, "q", (NODE_RAM + 0x4000, NODE_BLK(2) + 0x4000))},
     ram=DATA, init=lambda r, a: [(BUF, rand_bytes(r, 8)), (NODE_RAM + 0x4030, rand_bytes(r, 8)), (NODE_BLK(2) + 0x4030, rand_bytes(r, 8))], out=[(BUF, 8)], noise=False,
     note="the cursor ends or finds a record")

# 0xf99c: a name for a value from one of three tables.
fuzz("ba.fn_0f99c.name_value", 0xF99C, 16, lambda r: (BUF, r.choice((0, 1, 2)), r.choice((0, 1, 2, 3, 5, 7, 8, 127, r.getrandbits(7)))),
     {0x581B4: PRINTF, 0x3AAF0: (2, "z"), 0x4CF50: (2, "z")}, ram=DATA, init=lambda r, a: [(BUF, bytes(r.choice((1, 65, 66)) for _ in range(r.randrange(0, 8))) + b"\0" * 8)],
     out=[(BUF, 16)], noise=False, note="each table, a value found and not found, zero and 127")

# 0xfc40, 0xfd70: the memory fault lines.
for off, name, n in ((0xFC40, "fault_line", 3), (0xFD70, "fault_line2", 3)):
    fuzz("ba.fn_%05x.%s" % (off, name), off, 12, lambda r: (0, r.getrandbits(40), r.choice((-1, 0, 5, 15, 16, 40)) & M64, r.getrandbits(32)), {0x581B4: PRINTF},
         dev=lambda r, a: {MACHINE: r.choice((0, 1))}, noise=False, note="each bank, the machine word zero and set, a negative and a large count")

# 0xfea4, 0x14244: fixed text.
fuzz("ba.fn_0fea4.print_text", 0xFEA4, 1, lambda r: (), {0x57844: PRINTF}, noise=False, note="one string")
fuzz("ba.fn_14244.print_menu", 0x14244, 1, lambda r: (), {0x57844: PRINTF}, noise=False, note="nine strings")

# 0x1173c: twelve words of -1.
fuzz("ba.fn_1173c.fill_ones", 0x1173C, 2, lambda r: (BUF,), {}, ram=DATA, init=lambda r, a: [(BUF, rand_bytes(r, 64))], out=[(BUF, 64)], ret_bits=64, noise=False,
     note="48 bytes set, the rest left")

# 0x1240c: step back through the log ring.
def ring(r, a):
    lo = r.choice((0, 4, 16))
    return [(BUF, rand_bytes(r, 0x100)), (BUF + 116, W(r.choice((lo, 40)))), (BUF + 124, W(r.choice((lo, lo, 64)))), (BUF + 128, W(r.choice((lo, 64, 128)))),
            (BUF + 132, W(r.choice((lo, lo + 4, 40, 128)))), (BUF + 136, W(r.choice((r.getrandbits(32), 0x80000000 | r.getrandbits(29)))))]
fuzz("ba.fn_1240c.walk_back", 0x1240C, 24, lambda r: (BUF, r.choice((0, 1, 2, 3, 98))), {0x12B14: (1, "g")}, ram=DATA, init=ring, out=[(BUF + 116, 24)], budget=30000, noise=False,
     note="the ring already at its start, wrapped, each mode and entry status")

# 0x1349c: poll a callback until a deadline.
def poll_init(r, a):
    return [(FZ + 0x2000, rand_bytes(r, 64)), (FZ + 0x2008, D(harness.KSEG1 + 0x3F80)), (FZ + 0x2010, D(harness.KSEG1 + 0x3F74))]
fuzz("ba.fn_1349c.poll_until", 0x1349C, 10, lambda r: (r.choice((0, 0, 5, 100)),),
     {0x3F98: (0, "p", (FZ + 0x2000,)), 0x54E84: (0, "z"), 0x5AD4C: (0, "s"), 0x5AB14: (1, "z"), 0x3F80: (0, "b"), 0x3F74: (0, "s")}, ram=DATA, init=poll_init, budget=20000, noise=False,
     note="no deadline and a deadline, a callback that succeeds and one that does not")

# 0x13c3c and the wrapper after it.
node = lambda r, a: [(NODE_BLK(n) + 0x20D0, D(r.choice((0, NODE_BLK(n) + 0x4000)))) for n in (0, 2)] + [(NODE_BLK(n) + 0x4030, D(r.choice((0, 1)))) for n in (0, 2)]
fuzz("ba.fn_13c3c.clear_status_bit", 0x13C3C, 8, lambda r: (), {0x3F80: (0, "a"), 0x3F74: (1, "z"), 0x57844: PRINTF, 0x5AC1C: (0, "g")}, ram=DATA, init=node, noise=False,
     note="the bit set, and clear with and without a node record")
fuzz("ba.fn_13c3c.wrapper", 0x13C3C, 3, lambda r: (), {0x3F80: (0, "a"), 0x3F74: (1, "z"), 0x57844: PRINTF, 0x5AC1C: (0, "g")}, ram=DATA, init=node, entry=0x13D48,
     real=(0x13C3C,), noise=False, note="the wrapper's call")

# 0x14574: a decoded word printed.
fuzz("ba.fn_14574.print_fields", 0x14574, 40, lambda r: (0, r.choice((0, 1)), r.getrandbits(32) & ~(r.choice((0, 7 << 13)) | r.choice((0, 1 << 12))), r.getrandbits(64)), {0x581B4: PRINTF}, noise=False,
     note="each branch of the field decode, both layouts")
