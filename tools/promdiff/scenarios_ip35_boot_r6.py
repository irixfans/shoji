"""Package ip35-boot-r6 of the IP35 PROM rebuild: ten more boot routines in ip35/prom/src/boot.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; RAM tables are built from a seed.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word

POOL_LOW = 0xC000_0000_1FC6_EFA8
R = random.Random(0xB007_0006)
TABLE = BUF + 0x1000
LIST = BUF + 0x9000
TEXT = BUF + 0xA000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


# ---- 0x647c8: four reads of one register, one bit of 4 to 7 from each
FLAGS = 0x9200000001400150
for i, v in enumerate([[0] * 4, [0xF0] * 4, [0x10, 0x20, 0x40, 0x80], [0x10, 0, 0, 0x80], [M64] * 4, [0x8F, 0x70, 0x0F, 0xE0], [0x40, 0x40, 0x10, 0x20]]):
    add(Scenario(name="boot_r6.count_processor_flags.%d" % i, function=0x647C8, dev={FLAGS: v}, dev_default=lambda m, a, w: 0,
                 note="bits 4, 5, 6 and 7 of four separate reads, counted"))

# ---- 0x67b90: two read-modify-writes of the register 0x3a20 reads
for flags in (0, 1, 2, 3, 0xFFFF_FFFF_FFFF_FFFC, 5, M64):
    for j, (a, b) in enumerate([(0, 0), (M64, M64), (0x0003_0000_0000_0000, 0x0001_0000_0000_0000), (R.getrandbits(64), R.getrandbits(64))]):
        add(Scenario(name="boot_r6.set_f0_bits_from_flags.%x.%d" % (flags & 0xFF, j), function=0x67B90, args=(flags,), ret_bits=0,
                     stubs={0x3A20: Stub(ret=[a, b], args=0), 0x3A14: Stub(ret=0, args=1)},
                     note="bit 49 follows flag bit 0 and bit 48 flag bit 1, each written back through 0x3a14"))

# ---- 0x5aae0 and 0x5ad40: the table of 1,024-byte entries
def table(n, kinds, bits, seed):
    r = random.Random(seed)
    data = bytearray(n * 1024 + 8)
    data[8:12] = word(n)
    for i in range(n):
        e = i * 1024
        data[e + 32] = kinds[i % len(kinds)]
        data[e + 36:e + 40] = word(bits[i % len(bits)] | (r.getrandbits(8) << 4))
        data[e + 38:e + 40] = half(r.choice([0, 4, 0xFFFB, 0xFFFF, 4]))
        data[e + 40] = r.getrandbits(8)
        data[e + 193] = r.getrandbits(8)
        for p in range(8):
            to = r.choice([-1, -1] + list(range(n)))
            data[e + 64 + 16 * p:e + 66 + 16 * p] = half(to)
            data[e + 67 + 16 * p] = r.getrandbits(8)
    return bytes(data)


for i, (n, kinds, bits) in enumerate([(0, [1], [0]), (1, [1], [0x10000000]), (4, [1, 2, 3], [0, 0x10000000]), (6, [1, 2, 3, 0], [0x10000000, 0]),
                                      (8, [2, 1], [0, 0x10000000, 0, 0]), (5, [3], [0]), (7, [1, 2, 1, 2, 3], [0x10000000])]):
    t = table(n, kinds, bits, i)
    for fn, name in ((0x5AAE0, "clear_marks_of_unflagged_entries"), (0x5AD40, "drop_links_to_flagged_entries")):
        add(Scenario(name="boot_r6.%s.%d" % (name, i), function=fn, args=(TABLE,), ram=RAM, ret_bits=64 if fn == 0x5AD40 else 0, init=[(TABLE, t)], out=[(TABLE, max(len(t), 8))],
                     note="entries of kind 1 and the other kinds, with and without bit 28 of the word at +36 and bit 2 of the halfword at +38"))

# ---- 0x5837c: take an entry off its neighbour
for i in range(14):
    t = bytearray(table(4, [1], [0], 100 + i))
    idx = R.randrange(4)
    word_ = (R.choice([0, 0, 1, 0x3FFF]) | (R.randrange(1, 9) << 14) | (R.choice([0, 1 << 20]))) & 0xFFFFFFFFFFFFFFFF
    t[idx * 1024 + 784:idx * 1024 + 792] = dword(word_)
    port = R.randrange(1, 9)
    t[idx * 1024 + 48 + 16 * ((word_ >> 14) & 0xF) + 2] = R.choice([1, 2, 3, 8, 9, 32, 33])
    nb = R.randrange(4)
    t[idx * 1024 + 48 + 16 * ((word_ >> 14) & 0xF):idx * 1024 + 50 + 16 * ((word_ >> 14) & 0xF)] = half(nb)
    t[nb * 1024 + 784:nb * 1024 + 792] = dword(R.getrandbits(64) | (0xFFFF << 6 if i % 3 == 0 else 0)) if nb != idx else t[nb * 1024 + 784:nb * 1024 + 792]
    add(Scenario(name="boot_r6.unlink_idle_entry_from_neighbour.%d" % i, function=0x5837C, args=(TABLE, idx), ram=RAM, ret_bits=0, init=[(TABLE, bytes(t))],
                 out=[(TABLE, len(t))], note="when bits 13:0 of the entry's word are clear, the port bit is taken from the neighbour and the entry's word zeroed"))


# ---- 0x5ed3c: the list of entries
def clear(m, a):
    m.model.write(a[0], bytes(a[1]))
    return 0


def grow(m, a):
    """0x58400 appends the entry that follows the current one to the list, up to a total of 5."""
    base = a[2]
    n = int.from_bytes(m.model.read(base, 2), "big")
    if n < 5:
        m.model.write(base, half(n + 1))
        m.model.write(base + 2 + 2 * n, half(a[1] + 1))
    return 0


for i, stub_grow in enumerate((False, True, True)):
    add(Scenario(name="boot_r6.unlink_entries_reachable_from_first.%d" % i, function=0x5ED3C, args=(TABLE, LIST), ram=RAM,
                 init=[(LIST, bytes(0x200))], out=[(LIST, 258)],
                 stubs={0x64198: Stub(ret=clear, args=2), 0x58400: Stub(ret=grow if stub_grow else 0, args=3, view=lambda m, a: a[:2]),
                        0x5837C: Stub(ret=0, args=2), 0x582A0: Stub(ret=0, args=3)},
                 note="the list starts with entry 1, 0x58400 may add to it, 0x5837c then runs over it from the last entry back"))

# ---- 0x5babc: the node configuration builder between two barrier markers
for i, (leader, node, flags) in enumerate([(1, 0, 0), (1, 3, 5), (0, 7, 1), (1, 255, 0xFFFF_FFFF_FFFF_FFFF), (0, 1, 2)]):
    add(Scenario(name="boot_r6.build_node_config_staggered.%d" % i, function=0x5BABC, args=(TABLE + i, flags), ram=RAM, ret_bits=0 if not leader else 64,
                 stubs={0x68FE0: Stub(ret=0, args=0), 0x5EA08: Stub(ret=0, args=1), 0x6B5D0: Stub(ret=node, args=0), 0x6B79C: Stub(ret=0, args=1),
                        0x68F64: Stub(ret=leader, args=0), 0x578EC: Stub(ret=0x1234_5678_9ABC_DEF0 + i, args=2)},
                 note="markers 7714 and 7715 around the builder, a delay of 1,000 microseconds a node first; the builder's result returned when the processor leads"))

# ---- 0x55940: the paged print
for i, (n, text, answers) in enumerate([(0, b"hello\0", [0]), (3, b"a\nb\nc\0", [0]), (0x7FFFFFFE, b"x\ny\0", [0]), (0x7FFFFFFE, b"x\ny\0", [0x7FFFFFFF]),
                                        (0x7FFFFFFF, b"\0", [0x7FFFFFFE]), (5, b"\0", [0]), (0x7FFFFFFF, b"q\n", [0xFFFFFFFF80000001]), (M64 - 1, b"\n\n\0", [0]),
                                        (0x7FFFFFFF, b"\n\0", [0x7FFFFFFF])]):
    add(Scenario(name="boot_r6.print_paged.%d" % i, function=0x55940, args=(TABLE, TEXT, 11, 12, 13, 14, 15, 16), ram=RAM,
                 init=[(TABLE, word(n)), (TEXT, text)], out=[(TABLE, 4)],
                 stubs={0x30434: Stub(ret=answers, args=0), 0x303F4: Stub(ret=0x77, args=2, view=lambda m, a: (a[0], bytes(m.model.read(a[1], 48))))},
                 note="newlines counted into the line count; a count of 0x7fffffff or more asks 0x30434, whose answer 0x7fffffff ends it with -1"))
# the arguments past the eighth stay on the caller's stack, after the six it spills (the memory error report passes 16)
add(Scenario(name="boot_r6.print_paged.stack_args", function=0x55940, args=(TABLE, TEXT, 11, 12, 13, 14, 15, 16), ram=RAM,
             sp_args=(0x2121212121212121, 0x2222222222222222), init=[(TABLE, word(0)), (TEXT, b"a\0")], out=[(TABLE, 4)],
             stubs={0x30434: Stub(ret=0, args=0), 0x303F4: Stub(ret=0, args=2, view=lambda m, a: (a[0], bytes(m.model.read(a[1], 64))))},
             note="0x303f4 is handed the text's arguments as one list, the caller's stack arguments included"))


# ---- 0x69438: the failure LEDs
def clock(m, a):
    t = m.state.get("clock", 1000)
    m.state["clock"] = t + 120_000
    return t


LED = 0x9200000001000000
for i, (led, flags, cpu, klass, keys, ready, ctl, sel) in enumerate([
        (0x5A, 0, 0, 0, [0, 1], 3, 0x100, 0), (0x5A, 1, 1, 0, [1], 3, 0, 1), (0x33, 2, 0, 0, [0, 0, 1], 3, 0x1F0, 0), (0x0F, 3, 1, 3, [1], 3, 0x10, 1),
        (0x81, 0, 0, 3, [0, 1, 1], 3, 0xFF, 0), (0x41, 4, 0, 3, [1], 3, 0, 0), (0x41, 0, 1, 3, [1, 0, 1], [1, 3], 0x100, 1), (0xFFFF_FFFF_8000_0001, 1, 1, 0, [1, 0, 1], 3, 0, 0)]):
    if flags & 4:
        continue
    add(Scenario(name="boot_r6.show_failure_leds.%d" % i, function=0x69438, args=(led, flags), ram=RAM, ret_bits=0, budget=200000,
                 dev={0x9200000001400150: [ctl, ctl, ctl, 0xFFFF], LED + 0x20: [sel]}, dev_default=lambda m, a, w: 0,
                 stubs={0x6B73C: Stub(ret=clock, args=0), 0x6B530: Stub(ret=cpu, args=0), 0x6B54C: Stub(ret=0, args=1), 0x6B5D0: Stub(ret=2, args=0),
                        0x68BA0: Stub(ret=klass, args=1), 0x675F4: Stub(ret=0, args=3, view=lambda m, a: a[1:3]), 0x3AD4: Stub(ret=0x4000, args=0),
                        0x68D20: Stub(ret=0, args=2), 0x68AD8: Stub(ret=0, args=2, view=lambda m, a: a[:1]),
                        0x50CC4: Stub(ret=keys, args=0), 0x50C9C: Stub(ret=ready, args=0), 0x5608: Stub(ret=0, args=3), 0x50C34: Stub(ret=0, args=0)},
                 note="the LED words and the control register, the class 3 text and wait, flashing until a key and state 3, then the report and 0x50c34"))
