"""Seeded scenarios for package bb: 27 functions no slice runs (0x14a18 to 0x18a80), SGI's against the rebuild's.

The two Hub block commands poll a status doubleword, so each seed scripts its replies and patches the poll count word in the flash image."""
import struct

from fuzz import FZ, fuzz, rand_bytes

BUF = FZ + 0x400
HUB = 0x9200000001E00000
STATUS = 0x300
BUSY = 1 << 63
FAIL = 1 << 62


def reply(r, tag, hi, lo, ok):
    """One status word: not yet valid, a flagged reply, a reply that is wrong in one field, a reply code, or the right reply (`ok` is its low bits)."""
    kind = r.choice(("wait", "wait", "wait", "ok", "ok", "ok", "flag", "tag", "hi", "lo", "code4", "code5", "code6", "code2"))
    v = BUSY | (tag << 40) | (hi << 32) | (lo & 0xFFFF8) | ok
    if kind == "wait":
        return r.choice((0, r.getrandbits(40)))
    if kind == "flag":
        return v | FAIL
    if kind in ("tag", "hi", "lo"):
        return v ^ {"tag": 1 << 41, "hi": 1 << 33, "lo": 1 << 5}[kind]
    if kind.startswith("code"):
        return (v & ~7) | int(kind[4:])
    return v


def reply_ok(tag, hi, lo, ok):
    return BUSY | (tag << 40) | (hi << 32) | (lo & 0xFFFF8) | ok


def block_dev(tag, ok):
    def dev(r, a):
        base = HUB + (a[1] << 32)
        seq = [0 if r.random() < 0.9 else BUSY] + [reply(r, tag, a[2], a[3], ok) if r.random() < 0.7 else 0 for _ in range(r.randrange(2, 24))]
        if r.random() < 0.4:
            seq.append(r.choice((0, BUSY | FAIL)))      # a last reply that repeats: every attempt times out or is flagged
        return {base + STATUS: seq, base + 0x310: r.getrandbits(64)}
    return dev


def block_args(r):
    return (r.getrandbits(64), r.choice((0, 2)), r.getrandbits(8), r.getrandbits(32), BUF)


def counts(off):
    return lambda r, a: [(off, struct.pack(">i", r.choice((-1, 0, 1, 2, 3, 5))))]


CALLEES = {0x5AA80: (0, "b"), 0x5AD88: (1, "z")}
for name, off, tag, ok, cnt in (("write", 0x14C2C, 123, 1, 0xD1DC4), ("read", 0x14ED0, 456, 0, 0xD1DC0)):
    fuzz("bb.fn_%05x.hub_block_%s" % (off, name), off, 48, block_args, CALLEES, dev=block_dev(tag, ok), patch=counts(cnt),
         ret_bits=64, note="replies not yet valid, flagged, wrong in one field, with a code, or right, and a poll count of -1 to 5")

    # the two ends a random draw may miss: the right reply at once, and every attempt timing out
    def fixed(tag, ok, replies):
        def dev(r, a):
            base = HUB + (a[1] << 32)
            return {base + STATUS: [0] + [reply_ok(tag, a[2], a[3], ok) if x else 0 for x in replies], base + 0x310: r.getrandbits(64)}
        return dev

    for label, replies, count in (("answered", (1,), 2), ("answered_late", (0, 0, 1), 3), ("timeout", (0,), 1)):
        fuzz("bb.fn_%05x.hub_block_%s.%s" % (off, name, label), off, 2, block_args, CALLEES, dev=fixed(tag, ok, replies),
             patch=lambda r, a, c=count, o=cnt: [(o, struct.pack(">i", c))], ret_bits=64, note="the reply that matches, or none ever")


    for code in (2, 4, 5, 6):
        fuzz("bb.fn_%05x.hub_block_%s.code%d" % (off, name, code), off, 1, block_args, CALLEES, dev=lambda r, a, c=code: {HUB + (a[1] << 32) + STATUS: [0, (reply_ok(tag, a[2], a[3], ok) & ~7) | c]},
             patch=lambda r, a, o=cnt: [(o, struct.pack(">i", 2))], ret_bits=64, note="a reply with code %d" % code)


# 0x14a18: byte offsets in both buffers, a common prefix of 0 to n bytes.
def cmp_init(r, a):
    p, q, n = a
    prefix = r.randrange(0, 20)
    data = rand_bytes(r, 40)
    flip = bytes([data[prefix % 40] ^ r.randrange(1, 256)])
    return [(p & ~3, rand_bytes(r, 4)), (p, data), (q, data[:prefix] + flip + data[prefix + 1:])]


fuzz("bb.fn_14a18.find_mismatch", 0x14A18, 16, lambda r: (BUF + r.randrange(0, 8), BUF + 0x100 + r.randrange(0, 8), r.choice((0, 1, 3, 4, 5, 9, 24))), {}, init=cmp_init,
     ret_bits=64, noise=False, note="mismatch at each byte offset, equal spans and a zero count")

fuzz("bb.fn_157d4.set_node_word_ones", 0x157D4, 2, lambda r: (r.choice((0, 2)),), {}, ret_bits=0, noise=False, note="each node")


# 0x15be8: widget registers into the record; bit 0 of the info word picks the half; one reply selects the extra register.
def widget_dev(r, a):
    win = 0x9200000000000000 + (a[0] << 32) + (a[2] << 24)
    d = {win + o: r.getrandbits(32) for o in (4, 20, 28, 68, 92, 100, 108, 148, 212, 220, 260)}
    if r.random() < 0.5:
        d[win + 4] = (0xC002 << 12) | r.getrandbits(12)
    return d


fuzz("bb.fn_15be8.widget_regs_record", 0x15BE8, 12, lambda r: (r.choice((0, 2)), BUF, r.randrange(8, 16), BUF + 0x200),
     {0x5AEE4: (2, "b"), 0x57844: "printf", 0x47364: ("call", 3, lambda m, args: m.model.write(args[0], bytes(args[2])) or 0), 0x5AF4C: (1, "z")},
     dev=widget_dev, init=lambda r, a: [(BUF, rand_bytes(r, 64)), (BUF + 0x200, bytes(12) + struct.pack(">I", r.getrandbits(32)))], out=[(BUF, 64)],
     ret_bits=0, note="the half by bit 0, the extra register, and the lock call failing")

# 0x164c4 and the I2C copy: every code in range and either side of it. 0x18a18 enters a text routine with no argument that matters.
I2C_TEXT_GETTERS = {off: (0, "z") for off in (0x18A50, 0x18A5C, 0x18A68, 0x18A74, 0x18A80, 0x18A8C, 0x18A98, 0x18AA4, 0x18AB0, 0x18ABC)}
for code in range(-12, 3):
    fuzz("bb.fn_164c4.promlog_error_text.%d" % code, 0x164C4, 1, lambda r, c=code: (c & 0xFFFFFFFFFFFFFFFF,), {}, ret_bits=64, noise=False, note="code %d" % code)
    fuzz("bb.fn_18a18.i2c_error_text.%d" % code, 0x18A18, 1, lambda r, c=code: (c & 0xFFFFFFFFFFFFFFFF,), I2C_TEXT_GETTERS, ret_bits=64, noise=False,
         note="code %d; the call to the code's text routine is the result, its own scenario below checks the address" % code)

for off in (0x16524, 0x16544, 0x16564, 0x16584, 0x165C0, 0x165E0, 0x16600, 0x16620, 0x16640, 0x16660, 0x18A50, 0x18A5C, 0x18A68, 0x18A74, 0x18A80):
    fuzz("bb.fn_%05x.text_address" % off, off, 1, lambda r: (), {}, ret_bits=64, noise=False, note="the message address")

# 0x165a4 is entered only from the table, with v0 set by the dispatcher's delay slot.
fuzz("bb.fn_165a4.promlog_text_at_start", 0x165A4, 1, lambda r: (), {}, regs={2: 0xFFFFFFFFC0000000}, ret_bits=64, noise=False, note="entry as the table's jump leaves it")

for off, base in ((0x16A34, "a"), (0x16A6C, "b")):
    fuzz("bb.fn_%05x.table_entry_%s" % (off, base), off, 6, lambda r: (r.randrange(0, 90) | (r.getrandbits(32) << 32 if r.random() < 0.3 else 0),), {}, ret_bits=64,
         noise=False, note="the index with and without high bits set")

# 0x16aa4: a list of words, the value present at each position, absent, and an empty or negative count.
LIST = BUF + 0x40


def list_init(r, a):
    n = r.choice((-1, 0, 1, 3, 6))
    words = [r.randrange(0, 32) for _ in range(8)]
    return [(BUF, struct.pack(">i", n)), (LIST, b"".join(struct.pack(">i", w) for w in words))]


fuzz("bb.fn_16aa4.note_and_lookup", 0x16AA4, 18, lambda r: (r.randrange(0, 32), r.randrange(0, 3), BUF, LIST), {}, init=list_init, out=[(BUF, 8), (LIST, 40)], ret_bits=64,
     noise=False, note="a value present, absent, and a count of zero or less")

fuzz("bb.fn_16b98.load_word", 0x16B98, 4, lambda r: (BUF + 4 * r.randrange(0, 8),), {}, init=lambda r, a: [(BUF, rand_bytes(r, 32))], ret_bits=64, noise=False,
     note="words with the sign bit set and clear")
