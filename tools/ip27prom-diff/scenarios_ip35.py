"""Scenarios for the IP35 PROM rebuild (`run.py --machine ip35`), one group per work package.

Inputs are synthetic, from the specs (docs/research/specs/spec-ip35prom-*.md) and the rebuild's source; nothing of
SGI's is stored here. A scenario's `reach` events prove the stock run took the path it claims.
"""
import random

from harness import Scenario

ALL = []

DIVIDER = 0x9200000001604200       # the node-local block's real-time clock divider
COUNTER = 0x9200000001030100       # the real-time counter
CONFIG = 0x9000000018000060        # the CPU configuration record in the boot flash, uncached


def add(scn):
    # QEMU schedules the two processors by instruction count, so a rebuilt function must retire SGI's.
    scn.same_count = True
    ALL.append(scn)
    return scn


# ---- package a (flash 0x6b600-0x6b84c): the microsecond timer

def divider_values(n, seed):
    """Divider register values: the field in bits 13:4 anywhere in its range, other bits random."""
    r = random.Random(seed)
    return [(r.getrandbits(64) & ~0x3FF0) | (r.randrange(0x400) << 4) for _ in range(n)]


for i, (bus, rt) in enumerate([(200_000_000, 1_250_000), (133_000_000, 1_250_000), (1 << 40, 3), (7, 9), (0, 5),
                               (2, 1), (3, 1), (0xFFFFFFFFFFFFFFFF, 0x10001)]):
    add(Scenario(
        name="a.timer_start.%d" % i, function=0x6B600, ret_bits=0,
        dev={CONFIG + 0x18: bus, CONFIG + 0x20: rt},
        note="the divider and counter writes and the quotient of the record's two clocks, in SGI's order"))

for i, v in enumerate(divider_values(12, 1)):
    add(Scenario(name="a.timer_hold.%d" % i, function=0x6B68C, ret_bits=0, dev={DIVIDER: v},
                 note="bit 0 of the divider cleared, the rest written back as read"))
    add(Scenario(name="a.timer_release.%d" % i, function=0x6B6B4, ret_bits=0, dev={DIVIDER: v},
                 note="bit 0 of the divider set, the rest written back as read"))

for i, v in enumerate(divider_values(12, 2)):
    r = random.Random(100 + i)
    us = [0, 1, 200, 0xFFFFFFFF, 1 << 56, r.getrandbits(64), r.getrandbits(40)][i % 7]
    add(Scenario(name="a.timer_set.%d" % i, function=0x6B6D8, args=(us,), ret_bits=0, dev={DIVIDER: v},
                 note="microseconds scaled by 200 (modulo 2^64) over the divider's ticks, stored to the counter"))

for i, v in enumerate(divider_values(12, 3)):
    r = random.Random(200 + i)
    c = [0, 1, 0xFFFFFFFFFFFFFFFF, 1 << 63, r.getrandbits(64), r.getrandbits(48), 200][i % 7]
    add(Scenario(name="a.timer_read.%d" % i, function=0x6B73C, dev={DIVIDER: v, COUNTER: c},
                 note="the counter times the divider's ticks (modulo 2^64) over 200, divider read first"))


def ticking(start, step):
    """A counter that advances `step` on each read; the count lives in the run's own state, so each run starts at `start`."""
    def read(machine, address, width):
        n = machine.state.get(address, 0)
        machine.state[address] = n + 1
        return start + n * step
    return read


for i, (us, step, div) in enumerate([(5, 3, 0x1230), (100, 7, 0x0), (1, 1, 0x3FF0), (0, 1, 0x40)]):
    add(Scenario(name="a.delay.%d" % i, function=0x6B79C, args=(us,), ret_bits=0, budget=2_000_000,
                 dev={DIVIDER: div, COUNTER: ticking(10, step)},
                 note="the wait reads the counter until it passes the deadline; SGI's instructions, so the same pass"))


# ---- package b: leaf routines of the first slice

CPU_NUM = 0x9200000001000020
SCRATCH3 = 0x9200000001608018
BUF = 0xFFFFFFFF80100000
RAM = [(BUF, BUF + 0x10000)]
WORDS = [0, 1, 2, 0xFFFFFFFFFFFFFFFF, 0x8000000000000000, 0x12345678ABCDEF01, 0x10000, 0xFFFE0000]

for i, v in enumerate(WORDS):
    add(Scenario(name="b.set_f3.%d" % i, function=0x3A2C, args=(v,), ret_bits=0, note="$f3 written from the argument"))
    add(Scenario(name="b.get_f3.%d" % i, function=0x3A38, regs={"f3": v}, note="$f3 returned"))
    add(Scenario(name="b.f0_bit16.%d" % i, function=0x3A70, regs={"f0": v}, note="bit 16 of $f0"))
    add(Scenario(name="b.set_f4.%d" % i, function=0x3A80, args=(v,), ret_bits=0, note="$f4 written from the argument"))
    add(Scenario(name="b.set_lladdr.%d" % i, function=0x6B890, args=(v,), ret_bits=0, note="LLAddr written from the argument"))
for i, n in enumerate([0, 1, 2, 7, 1000]):
    add(Scenario(name="b.count_down.%d" % i, function=0x40E0, args=(n,), ret_bits=0, budget=100000,
                 note="a counted loop: the instruction count is SGI's"))
for i, v in enumerate([0, 1, 2, 3, 0xFFFFFFFFFFFFFFFF]):
    add(Scenario(name="b.cpu_number.%d" % i, function=0x6B530, dev={CPU_NUM: v}, note="the processor interface's CPU number read"))
add(Scenario(name="b.clear_scratch3.0", function=0x66DC, ret_bits=0, note="a zero doubleword written to local scratch 3"))
for i, (a, b) in enumerate([(0x11, 0x22), (0xFFFFFFFFFFFFFFFF, 0), (0x123456789ABCDEF0, 0x0FEDCBA987654321)]):
    node = BUF - 0x400000
    add(Scenario(name="b.copy_pair.%d" % i, function=0xB4D8, args=(node, BUF + 0x100), ret_bits=0, ram=RAM,
                 init=[(node + 0x400220, a.to_bytes(8, "big")), (node + 0x400228, b.to_bytes(8, "big"))],
                 dev={}, out=[(BUF + 0x100 + 184, 16)], note="two doublewords copied between records"))
for i, w in enumerate([0, 2, 0xFFFFFFFF, 0x5555AAAA, 0xFFFFFFFD]):
    add(Scenario(name="b.clear_flag.%d" % i, function=0xFA38, args=(BUF,), ret_bits=0, ram=RAM,
                 init=[(BUF + 732, w.to_bytes(4, "big"))], out=[(BUF + 732, 4)], note="bit 1 of the flag word cleared, the others kept"))
for i, (idx, v) in enumerate([(0, 0x11), (2, 0xFFFFFFFFFFFFFFFF), (100, 0x123456789ABCDEF0)]):
    add(Scenario(name="b.table_store.%d" % i, function=0x128F4, args=(BUF, idx, v), ret_bits=0, ram=RAM,
                 init=[(BUF, (BUF + 0x1000).to_bytes(8, "big"))], out=[(BUF + 0x1000 + idx * 4, 8)],
                 note="a doubleword stored at the table base plus four times the index"))
