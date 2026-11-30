"""Seeded random scenarios for the console functions 0x169d4, 0x32d30, 0x57558 and 0x8c5c.

Every callee is stubbed except the string helpers the log writer uses, which run as SGI's code. The node number stub is quiet: the rebuild asks
once where SGI's code asks many times, and the answer is the same."""
import random

from fuzz import FZ, fuzz
from harness import M64
from scenarios import ALL, in_frame
from scenarios_nw06 import scripted, seq

BUF = FZ + 0x400
STR = FZ + 0x800
CNT = FZ + 0x100
OUT = FZ + 0x200
LOG = 0x9600000001BD0000
LOG_WIN = [(LOG, LOG + 0x8000)]


def lookup_answer(rng):
    """0x185a0: a failure or a record at some distance below the address (the second word is the address on the way in)."""
    d = rng.choice((0, 1, 100, 8191, 8192, 8193, 0x100000, rng.getrandbits(40)))
    nm = rng.getrandbits(48)
    fail = rng.random() < 0.2

    def run(m, a):
        if fail:
            return M64
        addr = int.from_bytes(m.model.read(a[0] + 8, 8), "big")
        m.model.write(a[0], nm.to_bytes(8, "big"))
        m.model.write(a[0] + 8, ((addr - d) & M64).to_bytes(8, "big"))
        return 0
    return run


for i in range(16):
    fuzz("ip27ci1.fn_169d4.lookup_symbol_distance.%d" % i, 0x169D4, 1,
         lambda r: (r.choice((0x1000, 0xFFFFFFFFBFC12345, r.getrandbits(64))), OUT), {0x185A0: ("callrng", 1, lookup_answer)}, ret_bits=64, out=((OUT, 8),),
         note="no record, the distance at 0, either side of 8192 and far away; the out word untouched on a failure")

for i in range(16):
    rng = random.Random("ip27ci1.page.%d" % i)
    lines = rng.choice((23, 23, 1, 2, rng.randrange(1, 40)))
    keys = [rng.choice((0, 7, 99, 0x1FF, -1 & M64)) for _ in range(rng.randrange(0, 3))] + [rng.choice((13, 10, 113, 81, 32, 3, 13, 32))]
    count = rng.choice((lines - 1, lines - 1, lines - 1, rng.getrandbits(32), 0xFFFFFFFF))
    fuzz("ip27ci1.fn_32d30.page_output.%d" % i, 0x32D30, 1, lambda r: (CNT, lines),
         {0x57844: "printf", 0x3812C: seq(0, keys), 0x32740: (1, "z")}, init=lambda r, a: [(CNT, (count & 0xFFFFFFFF).to_bytes(4, "big"))],
         ret_bits=64, out=((CNT, 4),), note="a count short of the page, at it, and past it; every stopping and continuing key, and keys that are neither first")


KEYS = [8, 127, 9, 21, 18, 10, 13, 3, 11, 0, 200] + list(range(32, 127))


def key_script(rng):
    ks = [rng.choice(KEYS) if rng.random() < 0.4 else rng.choice((97, 98, 99, 100, 8, 9, 127)) for _ in range(rng.randrange(0, 22))]
    ks.append(rng.choice((13, 10, 13, 3, -1 & M64)))
    return ks


for i in range(48):
    rng = random.Random("ip27ci1.line.%d" % i)
    ks = key_script(rng)
    n = rng.choice((3, 6, 9, 17, 40, 40))
    dflt = rng.choice((0, STR, STR, STR + 0x40))
    text = rng.choice((b"dflt", b"", b"a longer default"))
    fuzz("ip27ci1.fn_57558.read_edited_line.%d" % i, 0x57558, 1, lambda r: (BUF, n, rng.choice((0, 5_000_000)), dflt),
         {0x1349C: seq(1, ks), 0x32740: (1, "z"), 0x57844: "printf",
          0x4CF50: scripted(2, lambda r: (0, [(0, b"copied\0")]))},
         init=lambda r, a: [(STR, text + b"\0"), (STR + 0x40, b"\0"), (BUF, bytes(r.getrandbits(8) for _ in range(48)))],
         ret_bits=64, out=((BUF, 48),),
         note="every editing key, a full line, tabs to a multiple of 8, a backslash before return, ^C, a timeout, and a default that is empty or not")


def fmt_text(rng):
    return rng.choice((b"", b"ok", b"x" * rng.randrange(1, 30), b"y" * rng.randrange(200, 300), b"z" * 254, b"w" * 255))


def args_log(rng):
    return (rng.choice((0, 1, 2, 3, 4, 5, 5, 5, 0x10, 0x13, 0x15, 0x25, 0x35, 0x20, 0x24)), FZ + 0xA00) + tuple(rng.getrandbits(64) for _ in range(6))


def init_log(rng, a):
    w = [(LOG, rng.choice((0, 0, 4, 100, 16000, 16300, 16380, 16383)).to_bytes(4, "big"))]
    for j in range(6):
        if rng.random() < 0.5:
            w.append((LOG + 16440 + 256 * j, b"!" + b"s" * rng.randrange(0, 60) + b"\0"))
    w.append((FZ + 0xA00, b"fmt %d\0"))
    return w


for i in range(48):
    before = len(ALL)
    fuzz("ip27ci1.fn_08c5c.log_message_at_level.%d" % i, 0x8C5C, 1, args_log,
         {0x5AC1C: seq(0, [0]),
          0x0ADCC: scripted(3, lambda r: (0, [(0, fmt_text(r) + b"\0")]), lambda m, a: in_frame(m, a[:2]) + (bytes(m.model.read(a[2], 48)),))},
         init=init_log, ram=[(FZ, FZ + 0x10000)] + LOG_WIN, ret_bits=0, out=((LOG, 0x4700),), real=(0x54E20, 0x3DA24, 0x549DC),
         note="levels 0 to 5 with and without bits 4 and 5, a log nearly full, text from none to over 255 bytes, stale lines in every level")
    for scn in ALL[before:]:
        scn.stubs[0x5AC1C].quiet = True
