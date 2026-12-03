"""Scenarios for the Hub clock ratio check (0x4f770), the node indexed register store (0x5ab98), the local Hub word test (0x5aa9c) and the
stack-switching call (0x5af80). Callees are stubbed at their real argument counts; the clock words and the block answers are drawn so every
ratio range and every failed access is reached."""
import struct

from fuzz import FZ, fuzz
from harness import M64, Scenario, Stub
from scenarios import GP, add, in_frame
from scenarios_nw06 import run_index, scripted

CLOCK_HUB = 0x9000000010000078      # the word gp-30712 points at: the Hub clock in Hz
CLOCK_CPU = 0x9000000010000070      # gp-30720: the processor clock in Hz
RANGES = {
    (90, 225): (56, 57, 62, 63, 68, 69, 70),
    (100, 250): (2700, 2701, 3124, 3125, 3126, 3499, 3500),
    (97, 250): (2700, 2701, 3124, 3125, 3126, 3499, 3500),
    (100, 300): (3100, 3101, 3749, 3750, 3751, 4499, 4500),
    (97, 300): (3100, 3101, 3749, 3750, 3751, 4499, 4500),
}


def plan(rng):
    """One plan per scenario, shared by the stubs and the clock words: the clocks, the answers that fail, and the count and elapsed time
    that give a chosen ratio (the count equals the multiplier, so the elapsed time is the ratio)."""
    if not hasattr(rng, "h3_plan"):
        hub, cpu = rng.choice(list(RANGES)) if rng.random() < 0.85 else (rng.choice((90, 97, 100, 80)), rng.choice((180, 195, 225, 250, 300, 200)))
        ratio = rng.choice(RANGES.get((hub, cpu), (0, 5000)) + (0, 5000))
        count = {90: 26}.get(hub, 1170)
        if rng.random() < 0.08:
            count = 0
        extra = rng.choice((0, 0, 0, 0xFFFFFFFF))
        rng.h3_plan = dict(hub=hub, cpu=cpu, ratio=ratio, count=count, elapsed=ratio + extra, start=rng.getrandbits(64),
                              fail_read=rng.choice((0,) * 6 + (1, 2)), fail_write=rng.choice((0,) * 6 + (1, 2, 3)))
        if (hub, cpu) == (90, 225) and rng.random() < 0.3:
            rng.h3_plan["fail_write"] = 3
    return rng.h3_plan


def reads(rng):
    p = plan(rng)

    def f(m, a):
        k = run_index(m, st)
        if p["fail_read"] == k + 1:
            return M64
        word = rng_word if k == 0 else (p["count"] << 48) | 0x1234_5678_9ABC
        m.model.write(a[3], struct.pack(">Q", word))
        return 0
    st = [None, 0]
    rng_word = rng.getrandbits(64)
    return f


def writes(rng):
    p = plan(rng)

    def f(m, a):
        return M64 - 4 if p["fail_write"] == run_index(m, st) + 1 else 0
    st = [None, 0]
    return f


def counts(rng):
    p = plan(rng)

    def f(m, a):
        k = run_index(m, st)
        return p["start"] if k == 0 else (p["start"] + p["elapsed"]) & M64
    st = [None, 0]
    return f


def clocks(rng, a):
    p = plan(rng)
    return {CLOCK_HUB: p["hub"] * 1_000_000 + rng.choice((0, 999_999, 5)), CLOCK_CPU: p["cpu"] * 1_000_000 + rng.choice((0, 7))}


# 0x4f770: each Hub and processor clock pair against ratios at and beside the range edges, a zero count, and a failed block read or write at each position.
fuzz("ip27hub_h3.fn_4f770.hub_block_readback_test", 0x4F770, 120, lambda r: (r.getrandbits(64), r.getrandbits(64), r.choice((0, 1, 5, M64))),
     {0x569CC: "printf", 0x57844: "printf", 0x54ECC: (2, "z"), 0x581B4: (2, "z"), 0x55104: (4, "z"), 0x5AD88: (1, "z"),
      0x53954: ("callrng", 4, reads), 0x5390C: ("callrng", 4, writes), 0x411C: ("callrng", 1, counts)},
     dev=clocks, ret_bits=64, noise=False,
     note="clock pairs 90/225, 97 and 100 with 250 and 300, others; ratios at each range edge, count 0, elapsed past 2^32, each block access failing")

# 0x5ab98: the node's machine-type word zero or not picks the bank and its stride.
fuzz("ip27hub_h3.fn_5ab98.write_node_indexed_register", 0x5AB98, 8, lambda r: (r.choice((0, 1, 3, 0x7F)), r.choice((0, 1, 7, 0x1F)), r.getrandbits(64)), {},
     dev=lambda r, a: {0x9000000030000090 + (a[0] << 32): r.choice((0, 0, 1, 0x20))}, ret_bits=0, noise=False,
     note="the machine-type word of the node zero (8-byte stride) and non-zero (32-byte stride)")

# 0x5aa9c: bit 0 of the first word, the second word non-zero, and the low byte of the third below, at and above 3.
fuzz("ip27hub_h3.fn_5aa9c.unknown_5aa9c", 0x5AA9C, 12, lambda r: (),
     {}, dev=lambda r, a: {0x90000000100000A8: r.choice((0, 1, 2, 3)), 0x9000000010000090: r.choice((0, 0, 1, 0x20)),
                           0x9200000001220048: r.choice((0, 2, 3, 4, 0x100, 0x102, M64))},
     ret_bits=64, noise=False, note="each early return, and the low byte of the third word below and not below 3")

# 0x5af80: the entry runs on the given stack with the list and the argument, then the list's largest record is taken.
for n, stack in enumerate((FZ + 0x4000, FZ + 0x8000, FZ + 0x2000)):
    add(Scenario("ip27hub_h3.fn_5af80.run_on_stack_then_take_largest_%d" % n, 0x5AF80,
                 args=(FZ + 0x100 * (n + 1), 0xC00000001FC00000 + 0x5AD88, stack, 0x1234 + n),
                 ram=[(FZ, FZ + 0x10000)], regs={"gp": GP},
                 stubs={0x5AD88: Stub(0x77, 2, "fn_5ad88", in_frame), 0x1BB4C: Stub(0, 1, "fn_1bb4c", in_frame, stop=True)},
                 ret_bits=0, note="the entry called with the list and the argument on the new stack; the list passed on to take_largest"))
