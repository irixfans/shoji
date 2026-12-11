"""Seeded random scenarios for package al: the decompressor's helpers and the program loader of slice 6."""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64
from scenarios import in_frame, printf_view
from scenarios_ai import fails
from scenarios_y import POOL

REC = FZ + 0x1000
BUF = FZ + 0x2000
DATA = 0xC00000001FCC4CC8        # the PROM's data; the slots at gp-32504 and gp-32496 point into it
WIN = [(FZ, FZ + 0x10000)]
PASSED = {32216: 0, 32256: 1, 32072: 1, 32096: 1, 32136: 0, 32184: 2}


def printf(m, args):
    return in_frame(m, (printf_view(m, args)[0],) + tuple(args[1:1 + PASSED.get(args[0] - POOL, 0)]))


def sprintf_view(m, a):
    return in_frame(m, (a[0] if a[0] < 0xFFFFFFFF80EF0000 else "frame",) + printf_view(m, a[1:]))


def cb_stub(m, args):
    return 0


D1 = 0xC00000001FCDDDD0
# Windows over the data the routines use, kept clear of the global-pointer table in flash at 0x1fcdd000.
DATAW = (0xC00000001FCE4000, 0xC00000001FCE6000)
WIN = [(FZ, FZ + 0x10000), DATAW, (0xC00000001FCCB000, 0xC00000001FCCD000)]
CB = 0x2B000
CBP = 0xC00000001FC00000 + CB


FLASH = 0xC00000001FC00000


def flush_patch(r, a):
    """The PROM's data lies in the flash window, which the model reads as the image: values the routine reads are patched into it."""
    return [(D1 + 28728 - FLASH, struct.pack(">I", r.choice((0, 1, 2, 5)))), (D1 + 28720 - FLASH, struct.pack(">Q", BUF)), (D1 + 28760 - FLASH, struct.pack(">Q", CBP)),
            (D1 + 28768 - FLASH, struct.pack(">I", r.getrandbits(32)))]


# 0x29ef4: the output flush.
fuzz("al.fn_29ef4.flush_output", 0x29EF4, 8, lambda r: (), {0x2A144: (2, "z"), CB: (1, "z")}, ram=WIN, init=lambda r, a: [(BUF, rand_bytes(r, 16))], patch=flush_patch, ret_bits=0, noise=False,
     out=[(D1 + 28700, 80)], note="an empty buffer and some bytes, each handed to the callback")


def word_stub(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state[seed] = m.state.get(seed, 0) + 1
        m.model.write(args[0], ((1 if k >= 3 or mix(seed, k, 1) & 1 else 0)).to_bytes(4, "little" if False else "big"))
        return (-1 & M64) if mix(seed, k + 99, 4) % 9 == 0 else 0
    return stub


# 0x2a0f4: the decompression loop.
fuzz("al.fn_2a0f4.decompress_loop", 0x2A0F4, 12, lambda r: (), {0x29F70: ("callrng", 1, word_stub), 0x29EF4: (0, "z")}, ram=WIN,
     init=lambda r, a: [(D1 + 28772, rand_bytes(r, 8)), (D1 + 28728, rand_bytes(r, 4))], ret_bits=64, out=[(D1 + 28720, 64)], noise=False,
     note="the answer failing, the word set at once or later")


# 0x2a144: the running CRC.
fuzz("al.fn_2a144.crc_update", 0x2A144, 30, lambda r: (r.choice((0, BUF, BUF)), r.choice((0, 1, 2, 5, 9))), {}, ram=WIN,
     init=lambda r, a: [(BUF, rand_bytes(r, 16))], patch=lambda r, a: [(DATA + 30176 - FLASH, struct.pack(">I", r.getrandbits(32)))], ret_bits=64, out=[(DATA + 30176, 4)], noise=False,
     note="a null buffer, no bytes, some bytes")


def digit_stub(m, args):
    n = m.state["d"] = m.state.get("d", 0) + 1
    m.model.write(args[2], (b"-1\0", b"7\0", b"123\0", b"40000\0")[n % 4])
    return 0


# 0x2a614: the node's number from a variable.
fuzz("al.fn_2a614.node_number", 0x2A614, 8, lambda r: (r.choice((0, 2, 5)),),
     {0x581B4: ("view", 8, sprintf_view), 0x58B60: ("call", 5, digit_stub), 0x55590: (1, "a")}, ram=WIN, ret_bits=64, noise=False, note="each number")


def segment_init(r, a):
    out = [(REC, rand_bytes(r, 600))]
    for i in range(3):
        e = REC + 128 * i
        lo = r.choice((0x1000, 0x8000, 0))
        out += [(e + 160, struct.pack(">Q", lo + r.choice((0, 8, 0x100, 0x2000, 0xFFFF)))), (e + 168, struct.pack(">Q", lo)), (e + 176, struct.pack(">Q", r.choice((0x100, 0x1000, 0x3000))))]
    return out


# 0x2a674: a segment of the program.
fuzz("al.fn_2a674.place_segment", 0x2A674, 20, lambda r: (REC, r.choice((0, 1, 2)), r.choice((0, 0, 0x10000, 0x2468)), r.getrandbits(64), r.getrandbits(64)),
     {0x569CC: ("view", 8, printf), 0x57844: ("view", 8, printf), 0x45F8: (5, "z")}, ram=WIN, init=segment_init, ret_bits=64, noise=False,
     note="an address given or taken from the entry, in range and not")


def entry_init(r, a):
    out = [(REC, rand_bytes(r, 600)), (D1 + 28688, rand_bytes(r, 40))]
    for i in range(3):
        e = REC + 128 * i
        out += [(e + 144, struct.pack(">Q", r.choice((0, 3, 1, 8, 0x13)))), (e + 152, struct.pack(">Q", r.choice((0x100, 0x200)))), (e + 168, struct.pack(">Q", BUF + 0x100)),
                (e + 176, struct.pack(">Q", r.choice((5, 16, 100)))), (e + 192, struct.pack(">Q", r.choice((0x1111, 0x2222))))]
    return out


def sum_stub(m, args):
    return r_sum(m)


def r_sum(m):
    n = m.state["s"] = m.state.get("s", 0) + 1
    return 0x1111 if n % 2 else 0x2222


# 0x2a718: a program entry, copied or decompressed.
fuzz("al.fn_2a718.load_entry", 0x2A718, 50, lambda r: (REC, r.choice((0, 1, 2)), r.choice((0, BUF)), r.choice((0, BUF + 0x400)), r.getrandbits(64), r.getrandbits(64)),
     {0x549DC: (3, "z"), 0x2A220: ("callrng", 4, lambda rng: (lambda bad: lambda m, a: (-1 & M64) if bad else 0)(rng.choice((0, 0, 1)))), 0x2A1A8: (1, "p", (0x5000, 0x5100)), 0x2A840: ("call", 2, sum_stub),
      0x57844: ("view", 8, printf)}, ram=WIN, init=entry_init, ret_bits=64, out=[(D1 + 28688, 40)], noise=False,
     note="a copy, a decompression, another kind, the checksum right and wrong")

# 0x39508: the node's variable cleared.
fuzz("al.fn_39508.clear_node_variable", 0x39508, 3, lambda r: (r.choice((0, 2, 5)),), {0x55030: (3, "g")}, ram=WIN, ret_bits=64, noise=False, note="each node")


def board_init(r, a):
    return [(REC + 32, struct.pack(">h", r.choice((-3, 0, 17)))), (BUF + 2, bytes([r.getrandbits(8)])), (BUF + 24, bytes([r.getrandbits(8)]))]


# 0x3952c: the board's unit.
fuzz("al.fn_3952c.board_unit", 0x3952C, 12, lambda r: (r.choice((0, REC, REC)),), {0x50320: (2, "q", (0, BUF, BUF))}, ram=WIN, init=board_init, ret_bits=64, noise=False,
     note="a null record, no board, each value of the flag")

from scenarios_ak import NREC, units  # noqa: E402
from scenarios import NODE_RAM  # noqa: E402

# 0x3a5ac: a halfword at each unit.
fuzz("al.fn_3a5ac.set_unit_halfwords", 0x3A5AC, 12, lambda r: (r.choice(NREC), r.getrandbits(64)), {}, init=units, ret_bits=0, noise=False,
     out=[(NREC[0], 0x30), (NREC[1], 0x30)] + [(NODE_RAM + 0x4000 + 0x100 * i, 40) for i in range(4)] + [(NODE_RAM + 0x200004000 + 0x100 * i, 40) for i in range(4)],
     note="no units, some, on both nodes")

# 0x3a60c: a value in the top half of three doublewords.
fuzz("al.fn_3a60c.set_halfword_fields", 0x3A60C, 6, lambda r: (REC, r.getrandbits(64)), {}, init=lambda r, a: [(REC, rand_bytes(r, 48))], ret_bits=0, out=[(REC, 48)],
     noise=False, note="a value in the three fields")
