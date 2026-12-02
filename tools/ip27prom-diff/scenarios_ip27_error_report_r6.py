"""Seeded random scenarios for the board entry dispatcher (0xf284), the node board settings applier (0xf3b4) and the slot settings applier (0xeb00).

Every callee is stubbed, so a scenario compares the calls, their arguments, the stores and the return value of SGI's bytes with the Rust."""
from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import NODE_RAM
from scenarios_ba import CELLB, DATA, D, W, cell
from scenarios_ip27_error_report_1 import BUF
from scenarios_nw03 import BYTES, PTR, SEL, rec_view

NR = lambda n: NODE_RAM + (n << 32)


def keyed(*vals, arg=1):
    """A callee stub that answers with one of `vals` picked by one of its arguments and the scenario's seed."""
    return lambda rng: (lambda seed: lambda m, args: vals[(args[arg] * 0x9E3779B1 + seed) % len(vals)] & M64)(rng.getrandbits(32))


def scribble(rng):
    """0x0e2b8: writes over the text at its second argument, as the real one does."""
    return lambda m, args: m.model.write(args[1], b"\xa5" * 16) or 0


def with_frame(m, args):
    """What a bind call sees: its first two arguments and the record's words, not the frame's address."""
    return ("bind", args[0], args[1], rec_view(m, (args[2],)))


# 0x0f284: the board's name text, then each of its entries handed to the tag dispatcher.
BOARD = lambda n: NR(n) + 0x1000


def entries_init(r, a):
    b = bytearray(rand_bytes(r, 64))
    b[9] = r.choice((0, 0, 0, 4, 5, 0xFB))
    b[23] = r.choice((0, 1, 3, 3, 5))
    for i in range(10):
        b[36 + 4 * i:40 + 4 * i] = W(r.choice((0x2000, 0x2100, 0x3000, 0xFFFFFF00)))
    return [(BUF, rand_bytes(r, 168)), (a[0], bytes(b))]


fuzz("ip27er6.fn_0f284.dispatch_board_entries", 0xF284, 8, lambda r: (BOARD(r.choice((0, 2))), r.choice((0, BUF, BUF, BUF))),
     {0xE2B8: ("callrng", 2, scribble), 0xE0E4: ("callrng", 3, keyed(1, 1, 1, 1, 0, 2, 7))}, init=entries_init, out=[(BUF, 168)], noise=False,
     note="a record and none, bit 2 of the board's byte 9 set and clear, no entries and several, every entry answering 1 and one answering otherwise")


# 0x0f3b4: the node's type 0x41 board and its two kind 4 entries, else its type 0x21 board.
B65, B33, E4, E4B, E5 = NODE_RAM + 0x6000, NODE_RAM + 0x6400, FZ + 0x100, FZ + 0x200, FZ + 0x300


def node_init(r, a):
    base = NR(a[0])
    return [(base + 0x2000 + 72, D(r.choice((0, 0x3000, 0x3000)))), (base + 0x3000 + 20, W(r.choice((0, 0x4000, 0x4000)))),
            (B65 + 9, bytes([r.choice((0, 0, 4, 0xFB))])), (B33 + 10, bytes([r.getrandbits(8)])), (BUF, rand_bytes(r, 168))]


def node_stubs(r):
    return lambda m, args: 0


def finder(rng):
    pick65, pick33 = rng.choice((0, B65, B65, B65)), rng.choice((0, B33, B33))
    return lambda m, args: pick65 if args[1] == 65 else pick33


def entry_of(rng):
    kind4 = rng.choice((0, E4, E4, E4))
    return lambda m, args: kind4 if args[1] == 4 else E5


def second(rng):
    pick = rng.choice((0, E4B, E4B))
    return lambda m, args: pick


def bind_answer(rng):
    seed = rng.getrandbits(32)
    return lambda m, args: (3, 0, 1, 7)[(args[0] + seed) % 4]


fuzz("ip27er6.fn_0f3b4.apply_node_board_settings", 0xF3B4, 16, lambda r: (r.choice((0, 2)), r.choice((0, 0, BUF))),
     {0x45884: ("callrng", 2, finder), 0x50320: ("callrng", 2, entry_of), 0x474A8: ("callrng", 3, second), 0xEB00: ("callrng", 3, keyed(0, 1, 5, 9, arg=1)),
      0xE530: ("callrngview", 3, bind_answer, with_frame)},
     init=node_init, out=[(BUF, 168)], ram=DATA, noise=False,
     note="no type 0x41 board, one with bit 2 of byte 9, no kind 4 entry, one and two of them, no type 0x21 board, a record and none")


# 0x0eb00: the node entry's slots 8 to 15, each of whose class 2 boards has its settings bound, or its limit bytes raised.
PNODE = FZ + 0x2000
BOARDS = tuple(NR(n) + 0x4000 + 0x200 * j for n in (0, 2) for j in range(3))


def slots_init(r, a):
    n = (a[0] >> 32) & 0xFF
    off = r.choice((0x2000, 0x2100))
    e = NR(n) + off
    p = bytearray(rand_bytes(r, 192))
    p[1] = r.choice((0, 1, 2, 3, 5))
    p[48:52] = W(off)
    p[184:188] = W(r.choice((8, 9, 11, 15)))
    out = [(e, rand_bytes(r, 176))]
    for k in range(8):
        board = r.choice(BOARDS)
        nb = (board >> 32) & 0xFF
        p[56 + 8 * k:58 + 8 * k] = nb.to_bytes(2, "big")
        p[58 + 8 * k] = r.choice((4, 4, 4, 0, 0x14, 2))
        p[60 + 8 * k:64 + 8 * k] = W(board & 0xFFFFFFFF & 0xFFFFFF)
        out.append((board + 5, bytes([r.choice((0x20, 0x21, 0x2F, 0x2F, 0x11, 0x50, 0x30, 0x12))])))
        out.append((board + 10, bytes([r.getrandbits(8)])))
        out.append((board + 148, bytes([r.choice((0, 7, 69, 90))])))
        w = r.choice((0, 0x10010, 0x10000, 0x20000, 0x30000, 0x30010, 0x20, 1, 2, 0x23, 0x7FFFFFFF))
        out.append((e + 104 + 4 * k, W(w)))
        out.append((e + 136 + 4 * k, W(r.getrandbits(32))))
    out.append((e + 88, W(r.choice((0, 2, 2, 0xFFFFFFFF)))))
    out.append((e + 100, W(r.choice((8, 9, 12, 15, 3, 0)) << 24 | r.getrandbits(8))))
    out.append((e + 168, bytes([r.choice((0, 0, 7, 69, 90))])))
    out += [(PNODE, bytes(p)), (BUF, rand_bytes(r, 168)), (E5 + 48, W(r.choice((0x2000, 0x2100)))), (E5 + 5, b"\x00"), (BYTES, bytes([SEL(r)])), (BYTES + 16, bytes([SEL(r)]))]
    return out


def slots_patch(r, a):
    return cell(CELLB, [(12696, PTR(r, 0)), (12712, PTR(r, 1))])


fuzz("ip27er6.fn_0eb00.apply_slot_settings", 0xEB00, 40, lambda r: (r.choice((0, 2)) << 32, PNODE, r.choice((0, BUF, BUF))),
     {0x50320: (2, "p", (E5,)), 0xE530: ("callrngview", 3, bind_answer, with_frame), 0xF594: ("view", 1, rec_view), 0xE49C: (1, "s")},
     init=slots_init, patch=slots_patch, out=[(BUF, 168)], ram=DATA, noise=False,
     note="a record and none, the byte at the entry's +168 set and clear, each slot's flag and class, the flag word's bits, each pointer set and not, "
          "the entry's nibble and word 88's bit 1")
