"""Scenarios for package at: routines the stock run never executes (0x2174, 0x3af0-0x40b0). SGI's code runs the same inputs as the rebuild."""
import random
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64, Scenario, Stub
from scenarios import GP, NODE_WIN, add

MACHINE_TYPE = 0x9000000010000090
LOCAL = 0x9200000001000000
PI_CPU_NUM = LOCAL + 0x20
BUF = FZ + 0x1000
WORDS = (0, 1, 2, 0x80000000, 0xFFFFFFFF, 0x100000000, 0x8000000000000000, M64, 0x5555555555555555, 0xAAAAAAAAAAAAAAAA)


def word(r):
    return r.choice(WORDS) if r.random() < 0.4 else r.getrandbits(r.choice((8, 16, 32, 64)))


def seeds(name, function, count, make):
    """`count` scenarios; make(rng) returns the Scenario's keyword arguments."""
    for i in range(count):
        r = random.Random("%s/%d" % (name, i))
        kw = make(r)
        regs = {"gp": GP, **kw.pop("regs", {})}
        add(Scenario("%s.s%d" % (name, i), function, ram=[(FZ, FZ + 0x10000)] + NODE_WIN, regs=regs, **kw))


# 0x2174: the three marks go to the Hub register the machine type picks; each call is followed by the next mark.
for kind in (0, 1, 2, 0x1234):
    for cpu in (0, 3):
        add(Scenario("at.fn_02174.mark_type_%d_cpu_%d" % (kind, cpu), 0x2174, dev={MACHINE_TYPE: kind, PI_CPU_NUM: cpu},
                     stubs={0x3470: Stub(0, 0, "fn_03470"), 0x34EC: Stub(0, 0, "fn_034ec"), 0x356C: Stub(0, 0, "fn_0356c")},
                     ret_bits=0, reach=(("CALL", "fn_0356c"),), note="the machine type word zero or not: each register choice, three marks and three calls"))

# 0x3af0: doublewords read while the byte count is nonzero.
seeds("at.fn_03af0.read_dwords", 0x3AF0, 12, lambda r: dict(
    args=(FZ + 0x100, r.choice((0, 8, 16, 64, 24))), init=[(FZ + 0x100, rand_bytes(r, 64))], note="no bytes, one doubleword and several"))


def tags(r, n):
    return {(28, 0): [r.getrandbits(32) for _ in range(n)], (29, 0): [r.getrandbits(32) for _ in range(n)]}


# 0x3c40 and 0x3c88: the cache line reader with and without a buffer; 0x3cd4 with each of its three outputs.
for fn, words in ((0x3C40, 16), (0x3C88, 8)):
    seeds("at.fn_%05x.line" % fn, fn, 8, lambda r, words=words: dict(
        args=(FZ + 0x400 * r.randrange(1, 8), r.choice((0, BUF))), cp0=tags(r, words + 4), cp0_keep=((28, 0), (29, 0)), out=[(BUF, 64)],
        note="a buffer or none: each word read through CP0 register 28"))


def scache(r):
    flag = r.choice((0, 1))
    return dict(args=(FZ + 0x200 * r.randrange(1, 40) + r.choice((0, 1)), r.choice((0, BUF)), flag, r.choice((0, BUF + 0x100))),
                cp0=tags(r, 40), cp0_keep=((28, 0), (29, 0)), stubs={0x3070: Stub(r.choice((0x1000, 0x400000, 0x800000)), 0, "fn_03070")},
                out=[(BUF, 8), (BUF + 0x100, 136)], note="each of the tag store, the size and the data copy on or off")


seeds("at.fn_03cd4.scache_line", 0x3CD4, 24, scache)

# 0x3df4, 0x3e04, 0x3e08, 0x3e2c: the tag writers and the hit op, both ways.
# Unicorn faults on the mtc0 in the jr's delay slot (the first word of 0x3e04), on both builds, so 0x3df4 cannot be driven: 0x3e04 and 0x3e08
# below run the same CP0 writes and cache op, and the rebuild's bytes equal SGI's.
seeds("at.fn_03df4.set_tag", 0x3DF4, 2, lambda r: dict(args=(FZ + 0x40 * r.randrange(1, 9), r.getrandbits(32), r.getrandbits(32)), ret_bits=0,
                                                       expect_divergence="both runs fault in Unicorn on the mtc0 in the delay slot",
                                                       note="TagLo and TagHi written, the cache op at the address"))
seeds("at.fn_03e04.entry", 0x3E04, 8, lambda r: dict(args=(FZ + 0x40 * r.randrange(1, 9), r.getrandbits(32), r.getrandbits(32), r.choice((0, 1))),
                                                       ret_bits=0, note="the entry that writes TagLo, then the hit op with the way flag"))
seeds("at.fn_03e08.hit_op", 0x3E08, 8, lambda r: dict(args=(FZ + 0x40 * r.randrange(1, 9), r.getrandbits(32), r.getrandbits(32), r.choice((0, 1))),
                                                        ret_bits=0, note="the hit op with the way flag set or not"))
seeds("at.fn_03e2c.pad", 0x3E2C, 4, lambda r: dict(args=(word(r),), note="the padding word falls into the parity routine"))

# The Rust routines.
fuzz("at.fn_03d74.check_bits", 0x3D74, 30, lambda r: (word(r),), {}, noise=False, note="every data word against the 14-word table")
fuzz("at.fn_03e68.count_bits", 0x3E68, 30, lambda r: (word(r),), {}, noise=False, note="zero, one bit, all bits and random words")
fuzz("at.fn_03e8c.lowest_bit", 0x3E8C, 30, lambda r: (word(r) if r.random() < 0.5 else 1 << r.randrange(64),), {}, noise=False,
     note="zero (64), each bit position and random words")
# With the top bit set (a negative operand) SGI's loop never ends: b % a leaves b alone when a is huge unsigned and smaller signed.
fuzz("at.fn_03f08.gcd", 0x3F08, 40, lambda r: tuple((word(r) if r.random() < 0.6 else r.randrange(0, 5000)) & (M64 >> 1) for _ in range(2)), {},
     noise=False, note="a zero operand, either order, small and large positive values")
add(Scenario("at.fn_03f64.fcr0", 0x3F64, note="the floating-point revision register"))
add(Scenario("at.fn_03ff8.baud", 0x3FF8, note="the constant"))

# The register moves: the stack and global pointers, the return address and the floating-point scratch registers.
for fn, nm in ((0x401C, "set_sp"), (0x402C, "set_gp")):
    seeds("at.fn_%05x.%s" % (fn, nm), fn, 4, lambda r: dict(args=(FZ + 0x8000 + 8 * r.randrange(64),), ret_bits=0, note="the register takes the argument"))
for fn, nm in ((0x4024, "get_sp"), (0x4034, "get_gp"), (0x403C, "get_ra")):
    add(Scenario("at.fn_%05x.%s" % (fn, nm), fn, note="the register is returned"))
for fn, n in zip((0x4044, 0x4050, 0x405C, 0x4068, 0x4074, 0x4080, 0x408C, 0x4098, 0x40A4), range(14, 23)):
    seeds("at.fn_%05x.set_f%d" % (fn, n), fn, 3, lambda r, n=n: dict(args=(word(r),), ret_bits=0, fout=(n,), note="f%d takes the argument" % n))
seeds("at.fn_040b0.get_f14", 0x40B0, 3, lambda r: dict(regs={"gp": GP, "f14": word(r)}, note="f14 is returned"))
