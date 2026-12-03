"""Seeded random scenarios for the node board pointer binder (0xf688), the Bridge error printer (0x158dc) and the node fault header (0x381f0).

Every callee is stubbed, so a scenario compares the calls, their arguments, the stores and the return value of SGI's bytes with the Rust."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import NODE_RAM
from scenarios_ba import CELLB, DATA, D, W
from scenarios_ip27_error_report_1 import LOG
from scenarios_y import DISC0, DISC1

NR = lambda n: NODE_RAM + (n << 32)
H = lambda v: struct.pack(">H", v & 0xFFFF)


def fixed(*vals):
    """A callee stub that answers with one of `vals` for every call, by the scenario's seed."""
    return lambda rng: rng.choice(vals)


def keyed(*vals):
    """A callee stub that answers with one of `vals` picked by its first argument and the scenario's seed."""
    return lambda rng: (lambda seed: lambda m, args: vals[(args[0] * 0x9E3779B1 + seed) % len(vals)] & M64)(rng.getrandbits(32))


# 0x0f688: the settings' pointers at the bytes of the node's two kind 0x11 entries and the words of its type 2 board record.
ENTRY_A, ENTRY_B, BOARD, SLOT = FZ + 0x1000, FZ + 0x1400, FZ + 0x2000, FZ + 0x3000


def pointer_init(r, a):
    base = NR(a[0])
    return [(base + 0x2000 + 72, D(0x3000)), (base + 0x3000 + 20, W(r.choice((0, 0x4000, 0x4000)))), (ENTRY_A, rand_bytes(r, 64)), (ENTRY_B, rand_bytes(r, 64)),
            (BOARD, rand_bytes(r, 0x330)), (SLOT, rand_bytes(r, 64))]


def cursor_answers(rng):
    return [rng.choice((0, ENTRY_A, ENTRY_A)), rng.choice((0, ENTRY_B, ENTRY_B))]


fuzz("ip27er7.fn_0f688.bind_node_board_pointers", 0xF688, 8, lambda r: (r.choice((0, 2)),),
     {0x45884: ("call", 2, lambda m, a: FZ + 0x800), 0xF210: ("callrng", 2, cursor_answers), 0xF1BC: ("call", 1, lambda m, a: BOARD), 0xF14C: ("callrng", 1, fixed(0, SLOT, SLOT))},
     init=pointer_init, ram=DATA, noise=False,
     note="no first board entry, one, two, the second alone, no slot record and one, each node, no first record link")


# 0x158dc: the Bridge's error registers of the part at +8 or +48.
REC, CFG = FZ + 0x400, FZ + 0x600


def bridge_init(r, a):
    part = bytearray(rand_bytes(r, 0x100))
    for off in (8, 48):
        part[off + 36:off + 40] = W(r.choice((0, 0x100, 0x7FFFFF00, 0x80000100, 0x80000000, 0x00FF0000, r.getrandbits(32))))
        part[off + 8:off + 12] = W(r.choice((0, 0x200, 0x200, r.getrandbits(32))))
        part[off + 12:off + 16] = W(r.choice((0, 0x200, 0x200, r.getrandbits(32))))
    cfg = bytearray(rand_bytes(r, 16))
    cfg[12:16] = W(r.choice((0, 1, 2, 3)))
    return [(REC, bytes(part)), (CFG, bytes(cfg))]


fuzz("ip27er7.fn_158dc.print_bridge_errors", 0x158DC, 12, lambda r: (REC, CFG), LOG, init=bridge_init, ram=DATA, ret_bits=0, noise=False,
     note="each part, a status word with no bit 8 to 30, a bit 31 alone, one bit and many pending bits, the command and auxiliary words with and without bit 9")


# 0x381f0: the current node's error table of nodes, else the node and the discovery table's.
TABLE_AT = lambda n: FZ + 0x4000 + 0x400 * n
RAM = DATA + [(DISC0, DISC0 + 0x4000), (DISC1, DISC1 + 0x4000)]
LIST_NODES = (0xFFFF, 0xFFFF, 0, 2, 5, 7)


def fault_init(r, a):
    out = []
    for n in (0, 2):
        out.append((NR(n) + 0x2000 + 0xD0, D(r.choice((0, TABLE_AT(n), TABLE_AT(n), TABLE_AT(n))))))
        words = bytearray(rand_bytes(r, 0x100))
        words[0:4] = W(r.choice((0x58464552, 0x58464552, 0x58464552, r.getrandbits(32))))
        for k in range(64):
            words[128 + 2 * k:130 + 2 * k] = H(r.choice(LIST_NODES))
        out.append((TABLE_AT(n), bytes(words)))
    for base in (DISC0, DISC1):
        out.append((base + 8, W(r.choice((0, 1, 2, 3, 4, M64)))))
        for k in range(5):
            out.append((base + 32 + 512 * k, bytes([r.choice((1, 1, 1, 0, 2))])))
            out.append((base + 34 + 512 * k, H(r.choice((0xFFFF, 0, 2, 2, 5, 7)))))
    return out


fuzz("ip27er7.fn_381f0.print_node_fault_header", 0x381F0, 16, lambda r: (r.choice((0, 0x1234, FZ + 0x100)),),
     {0x5AC1C: ("callrng", 0, fixed(0, 2)), 0x11B84: (0, "z"), 0x11760: (0, "z"), 0x1173C: (1, "z"), 0x116C0: (1, "z"), 0x11910: ("callrng", 2, keyed(0, 0, 1)),
      0x117E8: ("call", 3, lambda m, a: 0)},
     init=fault_init, ram=RAM, ret_bits=64, noise=False,
     note="a usable error table and none (null, a bad magic, a first slot of -1), the discovery table empty, short and long, entries of another type, of this node and of -1, every probe answering 0 and 1")
