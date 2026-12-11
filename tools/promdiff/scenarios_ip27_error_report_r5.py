"""Seeded random scenarios for the side-byte logger (0xdc20), the board text reader (0xe2b8) and the entry setting binder (0xe530).

Every callee is stubbed, so a scenario compares the calls, their arguments, the stores and the return value of SGI's bytes with the Rust."""
from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import NODE_RAM
from scenarios_ba import CELLB, DATA, D, W, cell
from scenarios_ip27_error_report_1 import BUF
from scenarios_nw03 import BYTES, LOG, PTR, SEL, results

TABLE = 12456                                   # the pointer table's offset from CELLB


def sides(r, a):
    return cell(CELLB, [(TABLE + 8 * k, PTR(r, k)) for k in range(10)])


# 0x0dc20: a record logged for four setting bytes, or the bytes raised by the flag word.
def side_init(r, a):
    top = r.choice((0, 0x40000000, 0x40000000, 0x80000000, 0xC0000000))
    word = top | r.choice((0, 0x03800000, 0x00800000, 0x01000000)) | r.getrandbits(16)
    x = FZ + 0x2400
    return ([(BUF, rand_bytes(r, 168)), (x + 57, bytes([r.choice((1, 1, 1, 1, 1, 0))])), (x + 32, W(word)), (x + 40, rand_bytes(r, 8)), (x + 48, rand_bytes(r, 8))]
            + [(BYTES + 16 * k, bytes([r.choice((0, 7, 41, 69, 89, 91))])) for k in range(10)])


fuzz("ip27er5.fn_0dc20.log_or_raise_side_bytes", 0xDC20, 56, lambda r: (FZ + 0x2400, r.getrandbits(8), r.choice((0, 0, 0, BUF))),
     {0xF594: LOG, 0xD634: ("callrng", 4, results(0, 0, 5, 70, 90, 120))}, ram=DATA, init=side_init, patch=sides, out=[(BUF, 168)], noise=False,
     note="a record and none, each side, the entry's byte 1 and not, each flag word's top bits and low bits, each pointer set and not, the verdict zero and not")


# 0x0e2b8: a board's name variable, by the class in the high nibble of its byte +5.
ENTRIES = (FZ + 0x100, FZ + 0x200)


def text_init(r, a):
    return ([(BUF, bytes([0, 0, 0, 0, 0, r.choice((0x10, 0x20, 0x30, 0x50, 0x10, 0x20, 0x30, 0x50, 0x40, 0x2F))]) + rand_bytes(r, 40)), (FZ + 0x800, rand_bytes(r, 64))]
            + [(e + o, W(r.getrandbits(12))) for e in ENTRIES for o in (80, 92, 128, 136)])


def entry_stub(r):
    """0x50320: finds no entry for the kinds this scenario draws, one of the two records for the rest."""
    nulls = r.choice(((), (2, 5, 9, 10), (10,), (5,), (9,), (2,), (10, 5)))
    pick = r.choice(ENTRIES)
    return lambda m, args: 0 if args[1] in nulls else pick


fuzz("ip27er5.fn_0e2b8.read_board_text", 0xE2B8, 60, lambda r: (r.choice((0, BUF, BUF, BUF, BUF, BUF, BUF)), r.choice((0, FZ + 0x800, FZ + 0x800, FZ + 0x800, FZ + 0x800))),
     {0x4CF50: (2, "z"), 0x50320: ("callrng", 2, entry_stub), 0xDFB0: (4, "b")}, ram=DATA, init=text_init, noise=False,
     note="a null board and buffer, every class, the table entry found and not, the variable found and not, the second class 1 name")


# 0x0e530: the setting pointers bound to a node entry, its record logged or its bytes raised.
NODEX = lambda n: NODE_RAM + (n << 32) + 0x1000
PNODE = FZ + 0x2000


def e2b0_stub(r):
    ret = r.choice((-1, -1, 1, 0, 2)) & M64
    val = r.choice((0, 0x100, 0x200))

    def f(m, args):
        m.model.write(args[1], W(val))
        return ret
    return f


def bind_init(r, a):
    n = (a[0] >> 32) & 0xFF
    off = r.choice((0x2000, 0x2100))
    e = NODE_RAM + (n << 32) + off
    hi = r.choice((0, 1 << 28, 0x00FF0000, 1 << 28 | 0x00FF0000))
    w76 = r.choice((0, 1 << 20, 3 << 16 | 1 << 20, 5 << 16 | 1 << 20, 3 << 16))
    w84 = r.choice((0, 1 << 16, 1 << 16 | 0x7000, 1 << 16 | 0x3000, 0x0C00, 0x8000, 0x4000, 0xFFFFFFFF, 1 << 16 | 0x0400, 1 << 28 | 0x3000))
    return [(PNODE + 48, W(off)), (PNODE + 10, r.choice((W(0xC002)[2:], bytes([0, 0])))), (PNODE + 3, bytes([r.choice((0, 1, 2, 3, 7))])),
            (BUF, rand_bytes(r, 168)), (e + 72, W(hi)), (e + 76, W(w76)), (e + 84, W(w84)), (e + 88, rand_bytes(r, 11)), (a[0] + 5, rand_bytes(r, 1)), (a[0] + 10, rand_bytes(r, 1)),
            (a[0] + 148, bytes([SEL(r)])), (BYTES, bytes([SEL(r)])), (e + 97, bytes([SEL(r)])), (e + 88, bytes([r.choice((0, 1, 5, 50, 90))])), (e + 89, bytes([r.choice((0, 1, 5, 50, 90))]))]


fuzz("ip27er5.fn_0e530.bind_entry_settings", 0xE530, 40, lambda r: (NODEX(r.choice((0, 2))), PNODE, r.choice((0, 0, BUF))),
     {0xE2B8: (2, "z"), 0xF594: LOG, 0xE2B0: ("callrng", 2, e2b0_stub), 0xE49C: (1, "s")}, ram=DATA, init=bind_init,
     patch=lambda r, a: cell(CELLB, [(12696, PTR(r, 0))]), out=[(BUF, 168)], noise=False,
     note="a record and none, both nodes, the type word 0xc002 with each tag, each flag word's bits, the bytes cleared and not, the check's result -1, 1 and other")
