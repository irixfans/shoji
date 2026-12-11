"""Seeded random scenarios for package bd: the topology, queue and request routines no stock run reaches (0x1c7c4 to 0x228f0).

Most are SGI's instructions in assembly, so a run shows the scenario's reach; 0x1d984, 0x1ea9c and 0x200ac are Rust."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from scenarios import ALL

TOPO = FZ + 0x1000        # up to six 512-byte records, the first holding the header
Q = FZ + 0x3000
LOG = FZ + 0x4100
MAT = FZ + 0x6000         # matrices with 2,048-byte rows
MAT2 = FZ + 0xA000
BUF = FZ + 0x400
FLASH = 0xC00000001FC00000
STATE = 0xC00000001FCDDDD0   # the PROM's debug word, its first word
VERBOSE = 0xC00000001FCC4CC8 + 28736
POLL = 0xC00000001FCCCCC8 + 20736
PRINTF = "printf"
NODES = (0, 2)


def topo(r, n=None, hdr=True, flag=None):
    """Writes for a topology of `n` 512-byte records: a header (counts at +4, +8 and +20) and in each record a type byte at +32,
    the half at +34, bytes +36 and +37, the flags half at +38, a doubleword at +40 and six link entries at +64 of sixteen bytes."""
    n = n or r.randrange(2, 7)
    b = bytearray(rand_bytes(r, 512 * n))
    if hdr:
        struct.pack_into(">III", b, 4, n, n, 0)
        struct.pack_into(">I", b, 20, r.choice((0, 1, 5)))
    for i in range(n):
        o = 512 * i
        b[o + 32] = 2 if r.random() < .85 else r.choice((0, 1, 3))
        struct.pack_into(">h", b, o + 34, r.choice((0, 16, 32, 48, r.randrange(0, 0x300))))
        b[o + 36] = r.choice((0, 0, 1))
        b[o + 37] = r.choice((0, 1, 2))
        struct.pack_into(">H", b, o + 38, r.choice((0, 1, 0x100, r.getrandbits(16))))
        struct.pack_into(">Q", b, o + 40, r.choice((0, 1, 2, 0xDEAD)))
        for k in range(6):
            e = o + 64 + 16 * k
            struct.pack_into(">h", b, e, r.choice((-1, -1, *range(n))))
            b[e + 2] = r.choice((7, 0, 1, 2, 5, r.getrandbits(8)))
            b[e + 3] = r.choice((0, 0x10, 0x20, r.getrandbits(8)))
    if flag is not None:    # a clean topology: every record type 2 with the flag's bit, links to valid records on some ports
        for i in range(n):
            b[512 * i + 32] = 2
            struct.pack_into(">H", b, 512 * i + 38, (r.getrandbits(15) << 1) | (flag if r.random() < .85 else 1 - flag))
            for k in range(6):
                struct.pack_into(">h", b, 512 * i + 64 + 16 * k, r.choice(range(n)) if k < 3 else -1)
                b[512 * i + 66 + 16 * k] = r.choice((0, 1, 2, 3))
    return [(TOPO, bytes(b))], n


def tinit(r, a=None):
    return topo(r)[0]


def mats(r, n):
    out = []
    for base, vals in ((MAT, (-1, 0, 1, 2, 3, 4, 7)), (MAT2, (1, 1, 1, 0, 2, 3, -1))):
        for i in range(n):
            out.append((base + 2048 * i, b"".join(struct.pack(">i", r.choice(vals)) for _ in range(n))))
    return out


def chain(r, a=None):
    """A topology whose links only lead on (record i to i+1 by one port), so a recursive walk ends."""
    w, n = topo(r)
    b = bytearray(w[0][1])
    for i in range(n):
        for k in range(6):
            struct.pack_into(">h", b, 512 * i + 64 + 16 * k, i + 1 if k == r.randrange(0, 6) and i + 1 < n else -1)
    return [(TOPO, bytes(b))]


def tm(r, a=None):
    w, n = topo(r, n=r.choice((2, 3, 4, 4, 4, 5)), flag=a[1] if r.random() < .75 else None)
    return w + mats(r, n)


def flag(r, a=None):
    return [(STATE - FLASH, struct.pack(">I", r.choice((0, 1, 1)))), (VERBOSE - FLASH, struct.pack(">I", r.choice((0, 1))))]


FLAGS = dict(patch=flag, noise=False)


def walk_patch(r, a):
    stop = r.choice((0, TOPO + (a[1] << 9) + (a[2] << 4) + 48, r.getrandbits(40)))
    return flag(r, a) + [(STATE - FLASH + 8, rand_bytes(r, 0x80)), (STATE - FLASH + 28680, struct.pack(">Q", stop))]

# 0x1c7c4: the difference of two counter reads.
fuzz("bd.fn_1c7c4.counter_delta", 0x1C7C4, 6, lambda r: (r.getrandbits(64), BUF), {0x2A840: (2, "a")}, init=lambda r, a: [(BUF, rand_bytes(r, 64))],
     out=[(BUF + 52, 4)], ret_bits=64, note="the first reading below and above the second")

# 0x1c838: a record from the node's table, empty or not.
fuzz("bd.fn_1c838.node_record", 0x1C838, 12, lambda r: (r.choice(NODES), BUF), {}, init=lambda r, a: [(BUF, rand_bytes(r, 64))],
     dev=lambda r, a: {0x9200000001A20000 + (a[0] << 32) + 72: r.getrandbits(64)}, out=[(BUF, 64)], ret_bits=64, note="each table index of the node's word")

# 0x1d984 (Rust): the digits in reverse.
fuzz("bd.fn_1d984.reverse_nibbles", 0x1D984, 12, lambda r: (r.choice((0, 1, 0x10, 0x1234, r.getrandbits(64), r.getrandbits(20), 0xF0F0)),), {}, ret_bits=64, noise=False,
     note="zero, trailing zero digits and a full word")

# 0x1dbe8: a request through the node's registers. Status words reach each error code and the match.
BASE = 0x9200000001E00000


def req_dev(r, a):
    status = r.choice((3, 4, 5, 6, 4, 5, 6, 0, 1, 2, 7))
    hit = (1 << 63) | (789 << 40) | ((a[2] & 0xFF) << 32) | (a[3] & 0xFFFFFFF8 & 0xFFFFFFFF) | 3
    word = r.choice((hit, hit ^ 1 << 33, (1 << 63) | status, (1 << 63) | status, (1 << 63) | (1 << 62) | status, (1 << 63) | (r.getrandbits(40) << 8) | status))
    first = r.choice((0, 0, 0, 1 << 63))
    polls = r.choice(([0] * 60, [0, 0] + [word] * 60, [word] * 60, [word] * 60))
    return {BASE + (a[1] << 32) + 0x300: [first] + polls,
            BASE + (a[1] << 32) + 0x310: [r.getrandbits(64) for _ in range(8)]}


fuzz("bd.fn_1dbe8.request", 0x1DBE8, 70, lambda r: (r.getrandbits(32), r.choice(NODES), r.getrandbits(8), r.getrandbits(32), BUF), {0x5AA80: (1, "b")},
     init=lambda r, a: [(BUF, rand_bytes(r, 8))], dev=req_dev, out=[(BUF, 8)], ret_bits=64,
     patch=lambda r, a: [(POLL - FLASH, struct.pack(">i", r.choice((0, 1, 3, -1, 3))))], noise=False, note="busy at the start, each status code, a match and the tries run out")

# 0x1dffc: the recursive walk over the records.
fuzz("bd.fn_1dffc.walk", 0x1DFFC, 24, lambda r: (TOPO, r.randrange(0, 4), r.randrange(1, 6), r.randrange(0, 6)), {0x569CC: PRINTF, 0x57844: PRINTF},
     init=chain, ret_bits=64, patch=walk_patch, noise=False, note="a walk with the debug word set and clear, a stop link")

# 0x1ea64, 0x1ff40: a message through a formatter and the printer.
fuzz("bd.fn_1ea64.print_pair", 0x1EA64, 3, lambda r: (r.getrandbits(64), r.getrandbits(64)), {0x581B4: (3, "s"), 0x57844: PRINTF}, ret_bits=0, noise=False, note="a formatted pair")
fuzz("bd.fn_1ff40.print_one", 0x1FF40, 3, lambda r: (r.getrandbits(64),), {0x57844: PRINTF}, ret_bits=0, noise=False, note="one value")

# 0x1ea9c (Rust): the word steps and wraps.
fuzz("bd.fn_1ea9c.step_wrap", 0x1EA9C, 8, lambda r: (BUF,), {}, init=lambda r, a: [(BUF, struct.pack(">i", r.choice((0, 520, 521, 522, -1, 7, 0x7FFFFFFF))))],
     ret_bits=0, out=[(BUF, 4)], noise=False, note="below, at and above the wrap")

# 0x1f00c and 0x1f5b4: the matrices over the records.
fuzz("bd.fn_1f00c.matrices", 0x1F00C, 40, lambda r: (TOPO, r.choice((0, 1)), r.choice((0, 1, 1)), MAT2, MAT), {0x569CC: PRINTF}, init=tm, ret_bits=64,
     out=[(MAT, 64), (MAT2, 64)], budget=2000000, note="the matrix filled or kept, each flag, the trace line",
     patch=lambda r, a: [(STATE - FLASH, struct.pack(">I", r.choice((0, 1, 1, 1))))], noise=False)
fuzz("bd.fn_1f5b4.matrices", 0x1F5B4, 24, lambda r: (TOPO, r.choice((0, 1)), r.choice((0, 1, 1)), MAT2, MAT), {}, init=tm, ret_bits=64,
     out=[(MAT, 64), (MAT2, 64)], note="the matrix filled or kept, each flag", **FLAGS)

# 0x1f820: each record's id, or -1.
fuzz("bd.fn_1f820.ids", 0x1F820, 6, lambda r: (TOPO, BUF), {}, init=lambda r, a: tinit(r) + [(BUF, rand_bytes(r, 64))], ret_bits=64, out=[(BUF, 24)], note="type 2 with the flag clear and others")

# 0x1fe10, 0x1ffcc: id comparison between neighbours, and the mask of links.
fuzz("bd.fn_1fe10.compare_ids", 0x1FE10, 10, lambda r: (TOPO,), {0x569CC: PRINTF}, init=tinit, ret_bits=64, note="a neighbour with another id", **FLAGS)
fuzz("bd.fn_1ffcc.link_mask", 0x1FFCC, 12, lambda r: (TOPO + 32, r.randrange(0, 4)), {}, init=lambda r, a: topo(r, flag=0)[0], ret_bits=64, noise=False, note="a record's links to type 2 records of another word")

# 0x20070, 0x200fc, 0x2013c, 0x20150: the queue.
def qinit(r, a=None):
    return [(Q, struct.pack(">hh", r.choice((0, 1, 5, 0x3FF, 0x400, -1, -5, 0x7FFF, -0x400)), r.choice((0, 1, 5, 0x3FF, -1, -5, 0x7FFF))) + rand_bytes(r, 4096))]


fuzz("bd.fn_20070.queue_push", 0x20070, 10, lambda r: (Q, r.getrandbits(32)), {}, init=qinit, ret_bits=0, out=[(Q, 16)], noise=False, note="the count wrapping at 10 bits, either sign")
fuzz("bd.fn_200fc.queue_pop", 0x200FC, 10, lambda r: (Q,), {}, init=qinit, ret_bits=64, out=[(Q, 16)], noise=False, note="the head wrapping at 10 bits, either sign")
fuzz("bd.fn_2013c.queue_empty", 0x2013C, 4, lambda r: (Q,), {}, init=lambda r, a: [(Q, struct.pack(">hh", *r.choice(((0, 0), (3, 3), (1, 2), (-1, 1)))))], ret_bits=64, noise=False,
     note="equal and unequal")
fuzz("bd.fn_20150.queue_clear", 0x20150, 2, lambda r: (Q,), {}, init=qinit, ret_bits=0, out=[(Q, 64), (Q + 4080, 32)], noise=False, note="the whole queue")

# 0x200ac (Rust): the bit in a bitmap.
fuzz("bd.fn_200ac.bit_clear", 0x200AC, 20, lambda r: (r.choice((-1, 0, 1, 63, 64, 65, 127, 130, -5, -64, -65, 3, 100)), FZ + 0x900), {},
     init=lambda r, a: [(FZ + 0x800, rand_bytes(r, 0x200))], ret_bits=64, noise=False, note="a bit set and clear, in either word, and a negative index")

# 0x2026c: two records linked.
fuzz("bd.fn_2026c.link_records", 0x2026C, 6, lambda r: (TOPO, r.randrange(0, 4), r.randrange(0, 4), r.randrange(0, 6)), {}, init=tinit, ret_bits=0, noise=False,
     out=[(TOPO, 2048)], note="two records linked on a port")

# 0x202b4, 0x203d8: searches over the records.
fuzz("bd.fn_202b4.partner_search", 0x202B4, 30, lambda r: (TOPO, r.randrange(0, 4)), {0x569CC: PRINTF},
     init=lambda r, a: tinit(r) + [(TOPO + 20, struct.pack(">I", r.choice((0, 5))))], ret_bits=64, note="found, not found, and the trace line", **FLAGS)
def scan_init(r, a):
    nib = r.getrandbits(4)
    w = []
    for rec in (a[0], a[1]):
        w.append((rec + 2, struct.pack(">H", r.getrandbits(12) << 4 | (nib if rec == a[0] or r.random() < .7 else r.getrandbits(4)))))
        w.append((rec + 6, struct.pack(">H", r.getrandbits(15) << 1 | r.choice((0, 1)))))
    return w


fuzz("bd.fn_203d8.bit_scan", 0x203D8, 30, lambda r: (TOPO + 512 * r.randrange(0, 2), TOPO + 512 * r.randrange(0, 2)), {0x569CC: PRINTF},
     init=lambda r, a: tinit(r) + scan_init(r, a), ret_bits=64,
     note="equal and unequal nibbles, bit counts", **FLAGS)

# 0x20b84: the decoder of a status byte.
fuzz("bd.fn_20b84.decode", 0x20B84, 40, lambda r: (r.choice((0x40, 0x80, 0xC0, 0)) | r.choice((0, 0x10, 0x20, 0x30)) | r.choice((0, 1, 2, 3)), BUF),
     {0x581B4: (3, "s"), 0x4CF50: (2, "s"), 0x3AAF0: (2, "s")}, ret_bits=0, noise=False, note="each class and each nibble")

# 0x21dac, 0x21de0: a byte from a table, or 240.
fuzz("bd.fn_21dac.table_a", 0x21DAC, 6, lambda r: (r.choice((0, 3, 15, 16, 20, -1)),), {}, ret_bits=64, noise=False, note="in and out of range")
fuzz("bd.fn_21de0.table_b", 0x21DE0, 6, lambda r: (r.choice((0, 3, 15, 16, 20, -1)),), {}, ret_bits=64, noise=False, note="in and out of range")

# 0x21e14, 0x21eec: add a record, find one by its word.
fuzz("bd.fn_21e14.add_record", 0x21E14, 8, lambda r: (TOPO, r.getrandbits(64)), {0x47364: ("call", 3, lambda m, a: (m.model.write(a[0], bytes([a[1] & 0xFF]) * a[2]), a[0])[1])},
     init=lambda r, a: tinit(r) + [(TOPO + 4, struct.pack(">II", *r.choice(((3, 3), (3, 2), (4, 3)))))], ret_bits=64, out=[(TOPO, 2560)], noise=False, note="the list full and with room")
fuzz("bd.fn_21eec.find_record", 0x21EEC, 10, lambda r: (TOPO, r.choice((0, 1, 2, 0xDEAD, 7))), {}, init=tinit, ret_bits=64, noise=False, note="found and not found")

# 0x228f0: an entry into the log, and the full-ring message.
fuzz("bd.fn_228f0.log_entry", 0x228F0, 8, lambda r: (LOG, FZ + 0x500), {0x57844: PRINTF},
     init=lambda r, a: [(LOG, bytes((r.randrange(0, 6), r.choice((0, 1, 2, 3, 4, 5)))) + rand_bytes(r, 6000)), (FZ + 0x500, rand_bytes(r, 24))], ret_bits=0, noise=False,
     note="the slot step meeting the limit and not")


# Random matrices can send 0x1f00c's index-following loop round forever, on SGI's bytes too: those seeds are left out.
HANGS = {"bd.fn_1f00c.matrices.fuzz%d" % i for i in (24, 28, 33)}
ALL[:] = [s for s in ALL if s.name not in HANGS]
