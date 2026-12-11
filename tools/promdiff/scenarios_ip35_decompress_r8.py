"""Package ip35-decompress-r8 of the IP35 PROM rebuild: the code table builder (0x2e3b4), the running CRC-32 (0x2f6ac), the error
text lookup (0x2f864) and the gzip stream entry (0x2f974) in ip35/prom/src/decompress.rs.

The decompressor keeps its state in a block past the end of the payload and the CRC word and table in the data before it; the
scenarios patch both into the flash image, which the model reads but never writes. Rebuilt routines retire fewer instructions than
SGI's, so these scenarios do not require the same count.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, dword, word

MAPPED = 0xC00000001FC00000
STATE = 0x1686A8                  # flash offset of the state block
GET_BYTE = 0x300000               # a flash offset inside the stubbed tail, where the input callback sits
CRC_STATE = 0x13A2E0              # flash offset of the running CRC word
RAM = [(BUF, BUF + 0x40000)]

LENS, BASE, EXTRA = BUF, BUF + 0x1000, BUF + 0x1100
TABLE, BITS = BUF + 0x1200, BUF + 0x1210
HEAP = BUF + 0x2000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x2f6ac: the running CRC-32

def crc_state(value):
    return [(CRC_STATE, word(value))]


for i, (buf, state, n) in enumerate([(0, 0x12345678, 5), (0, 0, 0), (BUF, 0xFFFFFFFF, 0), (BUF, 0x80000001, 0),
                                     (BUF, 0xFFFFFFFF, 1), (BUF, 0x0BADF00D, 37), (BUF, 0xDEADBEEF, 300)]):
    data = bytes(random.Random(i).getrandbits(8) for _ in range(n))
    add(Scenario(name="decompress.crc_update.%d" % i, function=0x2F6AC, args=(buf, n), ram=RAM, init=[(BUF, data)], ret_bits=64,
                 patch=crc_state(state),
                 note="no buffer restarts the CRC; an empty buffer returns the complemented word; bytes are folded in one table step each"))

# ---- 0x2f864: the error text

for i, code in enumerate([0, -1, -2, -3, -4, -5, -6, 1, 5, -(1 << 40), M64 - 99, 1 << 63]):
    add(Scenario(name="decompress.decompress_error_text.%d" % i, function=0x2F864, args=(code & M64,),
                 note="a text for each of the six results and the unknown one for anything else"))

# ---- 0x2f974: the gzip stream entry
WINDOW = BUF + 0x20000
SINK = 0x1234560


def stream_state(bit_count=0, bit_buf=0, out_len=0):
    """The input callback, bit count, bit buffer and byte count of the state block. The model never writes the flash, so the
    callback the routine stores is not read back and the stubbed block loop leaves the rest as it is."""
    return [(STATE + 23376, dword(MAPPED + GET_BYTE)), (STATE + 23392, word(out_len) + word(bit_buf) + word(bit_count))]


def header(method=8, flags=0, extra=None, name=None, comment=None, magic=(0x1F, 0x8B)):
    out = list(magic) + [method, flags] + [0x11, 0x22, 0x33, 0x44, 0x02, 0x03]
    if flags & 2:
        out += [0xAA, 0xBB]
    if flags & 4:
        out += [len(extra) & 0xFF, len(extra) >> 8] + [0x5A] * len(extra)
    if flags & 8:
        out += list(name) + [0]
    if flags & 0x10:
        out += list(comment) + [0]
    return out


def gunzip(name, calls, blocks=0, size=0x10000, patch=None, note="", trailer=()):
    seq = list(calls) + list(trailer) + [0xEE]
    add(Scenario(name="decompress.inflate_stream." + name, function=0x2F974, args=(MAPPED + GET_BYTE, SINK, WINDOW, size), ram=RAM,
                 patch=patch or stream_state(), real=(0x2F6AC,),
                 stubs={GET_BYTE: Stub(ret=seq, args=0), 0x2F648: Stub(ret=blocks, args=0)}, note=note))


tail = [0, 0, 0, 0, 0, 0, 0, 0]
gunzip("small", [], size=0xFFFF, note="a window under 64 KiB: -3 after the three state stores")
gunzip("small2", [], size=-5, note="a negative size is under 64 KiB too")
gunzip("magic0", header(magic=(0x1E, 0x8B)), note="the first magic byte wrong: -1")
gunzip("magic1", header(magic=(0x1F, 0x8C)), note="the second magic byte wrong: -1")
gunzip("method", header(method=7, flags=1), note="a method other than 8 with a flag set: -2")
gunzip("method0", header(method=7, flags=0), trailer=tail, note="a method other than 8 with no flag set goes on")
gunzip("plain", header(), trailer=tail, note="no optional field; CRC and length both zero")
gunzip("fields", header(flags=2 | 4 | 8 | 0x10, extra=[1] * 7, name=b"abc", comment=b"xy"), trailer=tail,
       note="header CRC, extra field, name and comment skipped")
gunzip("extra_long", header(flags=4, extra=[2] * 300), trailer=tail, note="an extra field whose length needs both bytes")
gunzip("extra_empty", header(flags=4, extra=[]), trailer=tail, note="a zero-length extra field")
gunzip("name_only", header(flags=8, name=b""), trailer=tail, note="an empty name is just its terminator")
gunzip("comment_only", header(flags=0x10, comment=b"q" * 40), trailer=tail, note="a comment skipped to its terminator")
gunzip("blocks_fail", header(), blocks=-2, note="the block loop's failure is returned")
gunzip("blocks_fail2", header(flags=8, name=b"n"), blocks=7, note="a positive block loop result is returned too")
ok = [0, 0, 0, 0, 0x10, 0x20, 0, 0]
bad_len = [0, 0, 0, 0, 0x11, 0x20, 0, 0]
bad_crc = [1, 0, 0, 0, 0x10, 0x20, 0, 0]
gunzip("crc_bad", header(), trailer=bad_crc, note="a trailer CRC that differs: -4")
gunzip("len_bad", header(), trailer=bad_len, patch=stream_state(out_len=0x2010), note="a length that differs: -5")
gunzip("ok", header(), trailer=ok, patch=stream_state(out_len=0x2010), note="CRC and length agree: the length is returned")
gunzip("ok_big", header(), trailer=[0, 0, 0, 0, 0x01, 0x02, 0x03, 0x84], patch=stream_state(out_len=0x84030201),
       note="a length with bit 31 set comes back sign-extended")
# The CRC word the trailer is checked against: the complement of the stored one.
gunzip("crc_ok", header(), trailer=[0x78, 0x56, 0x34, 0x12, 0, 0, 0, 0], patch=crc_state(~0x12345678 & 0xFFFFFFFF) + stream_state(),
       note="the stored CRC equals the complement of the running word")
gunzip("crc_neg", header(), trailer=[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0], patch=crc_state(0) + stream_state(),
       note="a stored CRC with bit 31 set compares as a sign-extended word")
for i, (k, buf) in enumerate([(0, 0), (7, 0x55), (8, 0xA5), (16, 0xBEEF), (23, 0x7FFFFF), (31, 0x7FFFFFFF), (32, 0xDEADBEEF)]):
    gunzip("bits.%d" % i, header(), patch=stream_state(bit_count=k, bit_buf=buf), trailer=[0x90 + j for j in range(8)],
           note="the trailer bytes come from the bit buffer while it holds a whole byte, then from the input (the low bits of an unaligned count drop)")

# ---- 0x2e3b4: the Huffman table builder


def heap_state(size, start=HEAP):
    blk = bytearray(16)
    blk[0:8] = dword(start)
    blk[8:16] = dword(start + size)
    return [(STATE + 23360, bytes(blk))]


def complete_lengths(rng, n, symbols, deepest):
    """`symbols` code lengths of a complete prefix code (at most `deepest` deep), placed at random among `n` entries."""
    leaves = [0]
    symbols = min(symbols, 1 << deepest)
    while len(leaves) < symbols:
        cand = [i for i, d in enumerate(leaves) if d < deepest]
        i = rng.choice(cand)
        d = leaves.pop(i) + 1
        leaves += [d, d]
    out = [0] * n
    for pos, d in zip(rng.sample(range(n), symbols), leaves):
        out[pos] = d
    return out


def build(name, lens, s=0, bits=7, heap=0x20000, note="", rng=None):
    rng = rng or random.Random(sum(lens) + len(lens))
    base = b"".join(rng.getrandbits(16).to_bytes(2, "big") for _ in range(64))
    extra = b"".join(rng.getrandbits(16).to_bytes(2, "big") for _ in range(64))
    init = [(LENS, b"".join(word(v) for v in lens)), (BASE, base), (EXTRA, extra), (BITS, word(bits)), (TABLE, dword(0xABCD))]
    add(Scenario(name="decompress.build_table." + name, function=0x2E3B4, args=(LENS, len(lens), s, BASE, EXTRA, TABLE, BITS), ram=RAM,
                 init=init, patch=heap_state(heap), out=[(TABLE, 8), (BITS, 4), (HEAP, min(heap, 0x6000))], budget=3_000_000, note=note))


build("empty", [0] * 12, note="no code lengths at all: the table pointer and bit count are zeroed")
build("fixed_lit", [8] * 144 + [9] * 112 + [7] * 24 + [8] * 8, s=257, bits=7, note="the fixed literal and length code: second-level tables")
build("fixed_dist", [5] * 30, s=0, bits=5, note="the fixed distance code, incomplete (30 of 32 codes)")
build("single", [0, 0, 1, 0], bits=3, note="one code of length 1: incomplete, but accepted")
build("single2", [0, 3, 0, 0], bits=9, note="one code of length 3: incomplete, bits clamped to 3")
build("over_loop", [1, 1, 1], note="three codes of length 1: over-subscribed at the first length")
build("over_last", [1, 2, 2, 2], note="over-subscribed at the longest length")
build("clamp_low", [2, 2, 2, 2], bits=1, note="bits below the shortest code are raised to it")
build("clamp_high", [1, 2, 3, 3], bits=12, note="bits above the longest code are lowered to it")
build("sixteen", [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 16], bits=8, note="a length of 16, subtables of several levels")
build("nomem0", [8] * 144 + [9] * 112 + [7] * 24 + [8] * 8, s=257, heap=0, note="no heap: -3 at the first table")
build("nomem1", [8] * 144 + [9] * 112 + [7] * 24 + [8] * 8, s=257, heap=0x800, note="the first table fits, the second does not")
build("nomem2", [8] * 144 + [9] * 112 + [7] * 24 + [8] * 8, s=257, heap=(1 << 7) * 16 + 16 + 2 * 16 + 16, note="the heap ends inside a table")
for seed in range(24):
    rng = random.Random(7000 + seed)
    n = rng.choice((3, 19, 30, 64, 100, 288))
    symbols = rng.randint(2, min(n, 40 if seed % 3 else 150))
    lens = complete_lengths(rng, n, symbols, rng.choice((4, 9, 15, 16)))
    kind = seed % 4
    if kind == 1:                                    # incomplete: one code shortened out
        lens[lens.index(max(lens))] = 0
    elif kind == 2:                                  # over-subscribed: one more code
        lens[rng.choice([i for i, v in enumerate(lens) if v == 0] or [0])] = rng.randint(1, 8)
    s = rng.choice((0, 0, 16, n // 2, n + 1))
    build("random.%d" % seed, lens, s=s, bits=rng.randint(1, 11), heap=rng.choice((0x20000, 0x20000, 0x400, 0x1000)),
          note="random complete, incomplete and over-subscribed codes: literals, base and extra bits, subtables, heap shortage", rng=rng)
