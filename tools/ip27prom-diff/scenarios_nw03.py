"""Seeded random scenarios for package nw03: 20 functions no slice runs (flash 0xc4dc-0xf688), rebuilt in Rust.

Each scenario runs one routine on SGI's bytes and on the rebuild with the same device reads, RAM and callee results and compares
stores, calls and returns. The PROM's setting pointers are patched into the data block both images carry."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import NODE_RAM

CELLB = 0xC00000001FCE5DD0                      # the PROM data block the settings' pointers and flag words live in
FLASH = 0xC00000001FC00000
BUF = FZ + 0x400
BYTES = FZ + 0x3800                              # byte cells the pointers address
cell = lambda base, items: [(base + o - FLASH, b) for o, b in items]
D = lambda v: struct.pack(">Q", v & M64)
W = lambda v: struct.pack(">I", v & 0xFFFFFFFF)
SEL = lambda r: r.choice((0, 39, 41, 49, 51, 69, 71, 79, 81, 89, 94, 96, 200))


def results(*values):
    """A callee stub that answers with one of `values` picked by its first argument and the scenario's seed, so both runs see the same answers."""
    def make(rng):
        seed = rng.getrandbits(32)
        return lambda m, args: values[(args[0] * 0x9E3779B1 + seed) % len(values)] & M64
    return make


# 0xd4b0: the record word of a node, through 0x45884 and 0x0f1bc.
def d4b0_init(r, a):
    base = NODE_RAM + (a[0] << 32)
    return [(base + 0x2048, D(r.choice((0, 0x4000, 0x8000)))), (base + 0x4000 + 20, W(r.choice((0, 0x100, 0x5000)))),
            (base + 0x8000 + 20, W(r.choice((0, 0x100, 0x5000)))), (FZ + 0x100 + 504, rand_bytes(r, 8)), (FZ + 0x200 + 504, rand_bytes(r, 8))]


fuzz("nw03.fn_0d4b0.node_record_word", 0xD4B0, 12, lambda r: (r.choice((0, 2)),),
     {0x45884: (2, "q", (FZ + 0x100, FZ + 0x200)), 0xF1BC: (1, "q", (FZ + 0x100, FZ + 0x200))}, init=d4b0_init, noise=False,
     note="the word zero and not, both lookups found and not")

# 0xd540: the window verdict on an address and a key.
KEYS = (0, 1 << 14, 7 << 14, 0x2A << 14)
WIN = lambda key: (key & (0x3FFFFF << 14)) << 4
LOWS = (0, 0x40, 0x7FFFC0, 0x15F7C0)
VERDICTS = (0, 5, M64, (1 << 63) | (0xFF << 32), 0xFF << 32) + tuple(WIN(k) | lo | f for k in KEYS for lo in LOWS for f in (0, 0xFF << 32, 1 << 63, 3))
fuzz("nw03.fn_0d540.check_window", 0xD540, 40,
     lambda r: (r.choice((0xFFFFFFFF80000000, 0xFFFFFFFFC0000000, 0xFFFFFFFF80001000, r.getrandbits(64))) & ~0x7FFFC0 | r.choice(LOWS), r.choice(KEYS + (r.getrandbits(64),))),
     {0xD4B0: ("callrng", 1, results(*VERDICTS))}, noise=False, note="the record word matching the key's window and not, the node bits 255 and not")

# 0xd634: two verdicts, the larger or a limit, with 0xd540 and 0xd4b0 behind it.
fuzz("nw03.fn_0d634.two_window_verdict", 0xD634, 60,
     lambda r: (r.choice((0, 1 << 26, 1 << 27, 3 << 26, r.getrandbits(64))) | r.choice((0, 0xFFFFFFFF80000000)) | r.choice((0, WIN(KEYS[1]), WIN(KEYS[2]))) | r.choice(LOWS), 0,
                r.choice(KEYS), r.choice(KEYS)),
     {0xD4B0: ("callrng", 1, results(*VERDICTS))}, real=(0xD540,), noise=False, note="bits 26 and 27 of the key, the verdicts folded")

# 0xe49c: the entries of a slot, all passing 0x0c278.
FLAGS = 0xC00000001FC74CC8
SLOT = lambda i: FLAGS + (i << 3) + 0x60000


def slot_init(r, a):
    out = []
    for i in range(0, 4):
        s = SLOT(i) + 19552 - FLASH
        out.append((s, W(r.choice((-1, 5, 7)))))
        out.append((s + 8, W(r.choice((-1, 5, 7)))))
    return out


fuzz("nw03.fn_0e49c.slot_entries_pass", 0xE49C, 12, lambda r: (r.randrange(0, 4),), {0xC278: (1, "b")}, patch=slot_init, noise=False,
     note="an empty slot, one entry and more, each passing or not")

# 0xf594: the record over the one 0x0c01c finds when that one's byte at +48 is lower.
fuzz("nw03.fn_0f594.store_record", 0xF594, 10, lambda r: (BUF,), {0xC01C: (1, "q", (FZ + 0x1000, FZ + 0x1100))},
     init=lambda r, a: [(BUF, rand_bytes(r, 168)), (FZ + 0x1000, rand_bytes(r, 168)), (FZ + 0x1100, rand_bytes(r, 168))],
     out=[(BUF, 168), (FZ + 0x1000, 168), (FZ + 0x1100, 168)], noise=False, note="no match, a lower byte and a higher one")

# 0xc4dc: the clamps of the byte at the first pointer and the second pointer's.
def c4dc_patch(r, a):
    return cell(CELLB, [(12696, D(r.choice((0, BYTES)))), (12552, D(r.choice((0, BYTES + 8))))])


fuzz("nw03.fn_0c4dc.set_limit_bytes", 0xC4DC, 40,
     lambda r: (r.getrandbits(52) | (r.randrange(0, 8) << 52) | (r.getrandbits(1) << 55) | (r.choice((0, 1, 1, 2, 3)) << 58),),
     {0xC3C8: (3, "b"), 0xC318: (1, "b")}, init=lambda r, a: [(BYTES, bytes([SEL(r)])), (BYTES + 8, bytes([SEL(r)]))], patch=c4dc_patch, noise=False,
     note="both pointers set and not, every selector, the 95 floor")


def rec_view(m, args):
    """What a log call sees of its record: the words and byte the writers fill in, not the frame address."""
    b = bytes(m.model.read(args[0], 168)) if args[0] else b""
    if not b:
        return ("rec", 0)
    return ("rec",) + tuple(struct.unpack(">I", b[o:o + 4])[0] for o in (8, 12, 16, 20, 24, 28)) + (b[48],)


LOG = ("view", 1, rec_view)
RANDREC = lambda r, a: [(BUF, rand_bytes(r, 168))] + [(BYTES + 16 * k, bytes([SEL(r)])) for k in range(8)]
PTR = lambda r, k: D(r.choice((0, BYTES + 16 * k, BYTES + 16 * k)))
CELLS = {n: n for n in (12520, 12528, 12536, 12544, 12552, 12560, 12568, 12640, 12696, 12752)}

# 0xc680: a record logged, or the byte at the first pointer raised.
fuzz("nw03.fn_0c680.log_or_raise", 0xC680, 24, lambda r: (r.choice((0, BUF)),), {0xE49C: (1, "b"), 0xF594: LOG}, init=RANDREC,
     patch=lambda r, a: cell(CELLB, [(12560, PTR(r, 1)), (12696, PTR(r, 2)), (13120, D(r.getrandbits(1) << 63 | r.randrange(8) | r.getrandbits(40) << 8))]),
     out=[(BUF, 168)], noise=False, note="a record and none, both pointers set and not, the flag word's bit 63 and low bits")

# 0xc7f8: a record logged twice, or two bytes raised and 0xc4dc run over fifteen values.
fuzz("nw03.fn_0c7f8.log_limits", 0xC7F8, 30, lambda r: (r.choice((0, BUF)),), {0xC4DC: (1, "b"), 0xF594: LOG}, init=lambda r, a: RANDREC(r, a) + [(BYTES + 16, bytes([r.choice((95, 95, 7))]))],
     patch=lambda r, a: cell(CELLB, [(13000 + 8 * k, D(r.getrandbits(64))) for k in range(15)] + [(12552, PTR(r, 1)), (12752, PTR(r, 2)), (12944, D(r.getrandbits(64)))]),
     out=[(BUF, 168)], noise=False, note="a record and none, the pointer's byte 95 and not, bit 32 of the word")

# 0xd70c: a record logged for six bytes, or the six clamped.
fuzz("nw03.fn_0d70c.log_six", 0xD70C, 24, lambda r: (r.choice((0, BUF)),), {0xF594: LOG}, init=RANDREC,
     patch=lambda r, a: cell(CELLB, [(12648 + 8 * k, PTR(r, k)) for k in range(6)] + [(12640, PTR(r, 6)), (12696, PTR(r, 7))]
                             + [(13136 + 8 * k, D(r.choice((0, 1 << 24, 1 << 33, 1 << 34, r.getrandbits(64))))) for k in range(6)]),
     out=[(BUF, 168)], noise=False, note="a record and none, the pointers set and not, the flag words")

# 0xe0e4: the tag at the pointer picks the next routine.
TAGP = FZ + 0x2000
fuzz("nw03.fn_0e0e4.dispatch_tag", 0xE0E4, 30, lambda r: (FZ + 0x2400, TAGP, r.choice((0, BUF))), {0xDC20: (3, "b"), 0xD8E8: LOG, 0xD70C: LOG, 0xF594: LOG},
     init=lambda r, a: RANDREC(r, a) + [(TAGP, bytes([r.choice((1, 1, 2, 9, 3))])), (TAGP + 28, W(r.getrandbits(32))), (TAGP + 48, W(r.getrandbits(32))), (FZ + 0x2400 + 10, bytes([r.getrandbits(8)]))],
     patch=lambda r, a: cell(CELLB, [(12520, PTR(r, 0))]), out=[(BUF, 168)], noise=False, note="every tag, with a record and without")
