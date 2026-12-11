"""Package decompress-1 of the IP35 PROM rebuild: the block decoders in ip35/prom/src/decompress.rs.

The decompressor keeps its state in a block past the end of the payload, which the scenarios patch into the flash image. Rebuilt
routines retire fewer instructions than SGI's, so these scenarios do not require the same count. The table builder, the
dynamic block, the window flush and the input and output callbacks are stubs.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, dword, word

MAPPED = 0xC00000001FC00000
STATE = 0x1686A8                  # flash offset of the state block
GET_BYTE = 0x300000               # a flash offset inside the stubbed tail, where the input callback sits
WINDOW = BUF + 0x10000
LAST = BUF + 0x400
TL, TD, SUB = BUF + 0x1000, BUF + 0x3000, BUF + 0x5000
RAM = [(BUF, BUF + 0x20000)]
WINDOW_SIZE = 0x8000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def state(held=0, bit_count=0, bit_buf=0, heap=0, window=WINDOW):
    """The state block from +23344 to +23404, as a patch."""
    blk = bytearray(60)
    blk[0:8] = dword(window)
    blk[8:12] = word(held)
    blk[16:24] = dword(heap)
    blk[32:40] = dword(MAPPED + GET_BYTE)
    blk[52:56] = word(bit_buf)
    blk[56:60] = word(bit_count)
    return [(STATE + 23344, bytes(blk))]


def entry(e, bits, val=0, ptr=0):
    return bytes([e, bits]) + bytes(6) + (dword(ptr) if ptr else struct.pack(">H", val) + bytes(6))


def table(rng, nbits, dist, subs, depth=0):
    """Entries for every `nbits`-bit index: literals (16), end of block (15), lengths or distances (0 to 13 extra bits),
    subtables (16 + their bits) and invalid codes (99)."""
    out = []
    for _ in range(1 << nbits):
        bits = rng.randint(1, nbits)
        k = rng.random()
        if k < 0.1:
            out.append(entry(99, bits))
        elif k < 0.3 and depth < 2 and len(subs) < 40:
            nb = rng.randint(1, 3)
            at = SUB + 0x100 * len(subs)
            subs.append((at, table(rng, nb, dist, subs, depth + 1)))
            out.append(entry(16 + nb, bits, ptr=at))
        elif dist:
            out.append(entry(rng.randint(0, 6), bits, rng.randint(1, 3000)))
        elif k < 0.6:
            out.append(entry(16, bits, rng.randint(0, 0xFFFF)))
        elif k < 0.7:
            out.append(entry(15, bits))
        else:
            out.append(entry(rng.randint(0, 4), bits, rng.randint(3, 40)))
    return out


def stream(rng, n):
    """Input bytes, then 0xFF forever: the all-ones index of the literal table is its end of block."""
    return [rng.getrandbits(8) for _ in range(n)] + [0xFF]


# ---- 0x2de40: the decoding loop
for seed in range(160):
    rng = random.Random(seed)
    bl, bd = rng.randint(1, 9), rng.randint(1, 6)
    subs = []
    tl = table(rng, bl, False, subs)
    td = table(rng, bd, True, subs)
    tl[-1] = entry(15, bl)
    init = [(TL, b"".join(tl)), (TD, b"".join(td))] + [(at, b"".join(t)) for at, t in subs]
    k = rng.choice((0, 0, 1, 3, 8, 13))
    held = rng.choice((0, 5, WINDOW_SIZE - 3, WINDOW_SIZE - 40, WINDOW_SIZE - 1)) if seed % 3 else 0
    add(Scenario(name="decompress.decode_codes.%d" % seed, function=0x2DE40, args=(TL, TD, bl, bd), ram=RAM, init=init,
                 patch=state(held=held, bit_count=k, bit_buf=rng.getrandbits(k)),
                 stubs={GET_BYTE: Stub(ret=stream(rng, rng.randint(2, 30)), args=0), 0x2F420: Stub(ret=0, args=0)},
                 out=[(WINDOW, WINDOW_SIZE)], budget=2_000_000,
                 note="literals, lengths with distances (window wrap and flush at 0x8000), end of block, invalid codes (-2), subtables"))

# ---- 0x2ea18: the fixed block, with the table builder stubbed


def builder(tl_value, bl_value, td_value, bd_value, results):
    def view(m, a):
        n = a[1]
        return (bytes(m.model.read(a[0], 4 * n)), n, a[2], a[3], a[4], bytes(m.model.read(a[6], 4)))

    def ret(m, a):
        i = m.state.get("build", 0)
        m.state["build"] = i + 1
        m.model.write(a[5], dword(tl_value if i == 0 else td_value))
        m.model.write(a[6], word(bl_value if i == 0 else bd_value))
        return results[min(i, len(results) - 1)]
    return Stub(ret=ret, args=7, view=view)


for i, (r1, r2) in enumerate([(0, 0), (0, 5), (0, M64 - 2), (0, 1 << 63), (1, 0), (M64, 0), (7, 0), (M64 - 4, 0), (1 << 40, 0)]):
    add(Scenario(name="decompress.inflate_fixed_block.%d" % i, function=0x2EA18, ram=RAM,
                 stubs={0x2E3B4: builder(TL + 16 * i, 7 + i % 3, TD + 16 * i, 5 + i % 2, [r1, r2]),
                        0x2DE40: Stub(ret=[0x1234 + i], args=4)},
                 note="the 288 and 30 code lengths handed to the builder, its results (-2 for a positive one) and the decoder's arguments"))

# ---- 0x2eb64: the stored block


def stored(rng, seed):
    k = rng.choice((0, 1, 7, 8, 9, 15, 16, 17, 23, 24))
    skip = k & 7
    n = rng.choice((0, 1, 5, 20, 100))
    data = [rng.getrandbits(8) for _ in range(n)]
    nlen = (~n) & 0xFFFF
    if seed % 5 == 4:
        nlen ^= rng.randint(1, 0xFFFF)
    seq = [n & 0xFF, n >> 8, nlen & 0xFF, nlen >> 8] + data
    held = rng.choice((0, 3, WINDOW_SIZE - 2, WINDOW_SIZE - 1, WINDOW_SIZE - n if n else 0))
    have = (k - skip) // 8
    buf = skip and rng.getrandbits(skip)
    for j, v in enumerate(seq[:have]):
        buf |= v << (skip + 8 * j)
    return k, buf, held, seq[have:] or [0], n


for seed in range(30):
    rng = random.Random(1000 + seed)
    k, buf, held, rest, n = stored(rng, seed)
    add(Scenario(name="decompress.inflate_stored_block.%d" % seed, function=0x2EB64, ram=RAM,
                 patch=state(held=held, bit_count=k, bit_buf=buf),
                 stubs={GET_BYTE: Stub(ret=rest, args=0), 0x2F420: Stub(ret=0, args=0)}, out=[(WINDOW, WINDOW_SIZE)],
                 note="alignment to a byte, the length and its complement (-2 when they disagree), the copy and the flush when the window fills"))

# ---- 0x2f4b0: the block header
for seed in range(24):
    rng = random.Random(2000 + seed)
    k = rng.choice((0, 1, 2, 3, 8, 13, 24))
    buf = rng.getrandbits(k)
    add(Scenario(name="decompress.read_block.%d" % seed, function=0x2F4B0, args=(LAST,), ram=RAM,
                 patch=state(bit_count=k, bit_buf=buf, heap=0x1000 + seed), out=[(LAST, 4)],
                 stubs={GET_BYTE: Stub(ret=[rng.getrandbits(8) for _ in range(4)] + [seed], args=0),
                        0x2ED64: Stub(ret=[0x20 + seed], args=0), 0x2EB64: Stub(ret=[0x30 + seed], args=0),
                        0x2EA18: Stub(ret=[M64 - seed], args=0)},
                 note="the last-block bit, the two type bits (stored, fixed, dynamic, or -2 for 3) and the table memory word written back"))
