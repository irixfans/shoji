"""Scenarios for the base I/O PROM monitor rebuild (`run.py --machine io6`), one group per work package.

The image is the monitor's ELF as the CPU PROM carries it, run at its load address (harness profile io6). Inputs are
synthetic, from the specs (docs/research/specs/spec-io6prom-*.md) and the rebuild's source; nothing of SGI's is stored
here. The routines the rebuild keeps as SGI's instructions can only show reach; the Rust ones are compared event for event.
"""
import random

from harness import M64, Scenario, Stub

ALL = []

NODE_REG = 0x9200000001600000       # bits 16 to 8: the node number
COUNTER = 0x9200000001030100        # the real-time counter
CLEAR_BLOCK = 0x9200000001210000
BASE = 0xC000000011C00000
FZ = 0xFFFFFFFF80200000             # a RAM window for strings and records
UART = 0x9200000008620160           # a UART block's address, as the console routine keeps it
UART_PTR = 0xC000000011CA1BB8       # where the console routine keeps that address
ARGPOOL = (0, 1, 2, 3, 4, 7, 8, 10, 13, 0x20, 0x41, 0xFF, 0x100, 0xFFFF, 0xFFFFFFFF, 0x1_0000_0001, M64)


def add(scn):
    ALL.append(scn)
    return scn


def mix(seed, addr, width):
    x = (seed * 0x9E3779B97F4A7C15 + addr * 0xBF58476D1CE4E5B9 + 0x1234567) & M64
    x ^= x >> 31
    x = (x * 0x94D049BB133111EB) & M64
    x ^= x >> 29
    return x & ((1 << (8 * width)) - 1)


def ticking(start, step):
    """A counter that advances `step` on each read; the count lives in the run's own state, so each run starts at `start`."""
    def read(m, ea, w):
        k = m.state["n"] = m.state.get("n", -1) + 1
        return (start + k * step) & M64
    return read


# ---- package a: the start-up to the first console word (flash-free: offsets from the load address)

add(Scenario(name="a.clear_regs", function=0x2B0, ret_bits=0, note="seven doublewords of the register block cleared, in SGI's order"))
add(Scenario(name="a.stack_top", function=0x7B4, ret_bits=64, note="the start-up stack pointer"))

for i, v in enumerate((0, 0x100, 0x1FF00, 0xFFFFFFFFFFFFFFFF, 0x12345678, 0x0A00, 0xDEAD0000)):
    add(Scenario(name="a.node_number.%d" % i, function=0x7E8CC, dev={NODE_REG: v}, ret_bits=64,
                 note="bits 16 to 8 of the node register, with the rest random"))

for i, (us, start, step) in enumerate(((0, 100, 1), (1, 100, 1), (8, 100, 1), (100, 5, 7), (250, 0, 500), (0x1_0000_0005, 9, 1 << 28),
                                       (7, 0xFFFFFFFFFFFFFFF0, 3), (3, 1000, 100))):
    add(Scenario(name="a.delay_us.%d" % i, function=0x7EBA8, args=(us,), dev={COUNTER: ticking(start, step)}, ret_bits=64, budget=2_000_000,
                 note="the deadline of 10 * us / 8 ticks over a counter that steps, including a wrapped multiply and a counter near the top"))


def seeded(name, function, count, args=None, stubs=(), stops=(), regs=None, budget=300000, ram=(), init=None, entry=0, ret_bits=64, out=None):
    """One scenario per seed: arguments, callee results, device reads and unwritten RAM all come from the seed, so the scenario
    reproduces from its name. `stubs` are callees whose results are drawn; `stops` end the run (a jump that never comes back)."""
    for s in range(count):
        rng = random.Random(function * 7919 + s)
        a = args(rng) if args else tuple(rng.choice(ARGPOOL) for _ in range(4))
        st = {off: Stub([rng.choice((0, 1, M64, 2, 3, 5, rng.randrange(64), rng.getrandbits(32))) for _ in range(6)], 4) for off in stubs}
        st.update({off: Stub(0, 4, stop=True) for off in stops})

        def dev(m, ea, w, seed=s + 1):
            k = m.state[ea] = m.state.get(ea, 0) + 1
            return mix(seed, ea + k * 0x1000003, w)
        add(Scenario(name="%s.s%d" % (name, s), function=function, args=a, ram=list(ram), fill=s + 1 | 1 << 40, init=init(rng) if init else [],
                     dev_default=dev, stubs=st, regs=(regs(rng) if callable(regs) else regs) or {}, ret_bits=ret_bits, budget=budget, entry=entry, out=list(out or []),
                     note="seeded: inputs drawn from the seed"))


# Every routine below is SGI's instruction sequence in the rebuild: these show that it is reached and runs to its end.
seeded("a.start", 0x140, 4, args=lambda r: (r.choice(ARGPOOL),), stubs=(0x7E8CC, 0x854, 0x2B0, 0x7B4, 0x650), stops=(0x7CD2C,), ret_bits=0)
add(Scenario(name="a.clear_bss", function=0x650, real=(0x7BB64,), stubs={0x7E8CC: 0, 0x6D440: 0}, budget=3_000_000, ret_bits=0,
             ram=[(0xA800000001C00000, 0xA800000001C00000 + 0x400000)],
             note="the memory past the image cleared in 64-byte blocks, then the canary and the stack pointer stored"))
seeded("a.write_tlb", 0x7F0, 3, ret_bits=0)
seeded("a.map_memory", 0x854, 4, args=lambda r: (r.choice((0, 1, 2, 5)),), stubs=(0x7F0,), ret_bits=0)
seeded("a.console_flag", 0x33EC, 4, stubs=(0x66CB8,))
seeded("a.emit_console_byte", 0x3460, 4, args=lambda r: (r.choice((0x41, 10, 13, 0xFF)),), stubs=(0x33EC, 0x33C0, 0x172A0), ret_bits=0)
seeded("a.uart_putc", 0x172A0, 4, args=lambda r: (r.choice((0x41, 10, 0x1B, 0xFF)),), stubs=(0x7BB44, 0x7E8CC), ret_bits=0,
       init=lambda r: [(UART_PTR, UART.to_bytes(8, "big"))])
seeded("a.console_putc", 0x6FC98, 4, args=lambda r: (r.choice((0x41, 10, 9, 13, 0x20)),), stubs=(0x3460, 0x771AC, 0xF108))
seeded("a.delay_us32", 0x7BB44, 3, args=lambda r: (r.choice((0, 10, 0x1_0000_0000 + 5, M64)),), stubs=(0x7EBA8,))
seeded("a.to_uncached", 0x7BB64, 5, args=lambda r: (r.choice((0, BASE + 0x100, 0xC000000011F00000, 0x9000000012345678, 0xFFFFFFFF80000000)),),
       stubs=(0x7E8CC, 0x6D440))
seeded("a.main", 0x7CD2C, 2, args=lambda r: (r.choice(ARGPOOL),), stubs=(0x7B624, 0x7B79C, 0x7B864, 0x7BB44, 0x7BB64, 0x7BC38, 0x7D41C, 0x7E8CC), budget=500000, ret_bits=0)
seeded("a.printf", 0x7D41C, 3, args=lambda r: (BASE + 0x84330, r.choice((0, 1, 7)), r.choice((0, 5)), 0), stubs=(0x771AC, 0xF494, 0x11BA4, 0x7D388, 0x7E994), ret_bits=64)
FORMATS = (b"plain\n\0", b"%d %s\n\0", b"%x|%08lx %c\n\0", b"%-10s|%5d|\0", b"%lld %u %%\0", b"%s\0")


def format_args(r):
    """The output routine (a stubbed function's address), a format string in RAM and a block of argument doublewords."""
    return (BASE + 0x172A0, FZ + 0x100, FZ + 0x200, 0)


def format_ram(r):
    return [(FZ + 0x100, r.choice(FORMATS)), (FZ + 0x200, b"".join(r.getrandbits(64).to_bytes(8, "big") for _ in range(8))),
            (FZ + 0x400, b"text from the seed\0")]


seeded("a.format", 0xF494, 4, args=format_args, stubs=(0x172A0, 0x1010, 0x1148, 0x22E50, 0x6D3D0, 0x6D514, 0xF09C, 0xFB8, 0xFD8), budget=500000,
       ram=[(FZ, FZ + 0x10000)], init=format_ram)
seeded("a.print_flush", 0x11BA4, 3, stubs=(0x11BA4, 0x12524, 0x3460, 0x6FC98, 0x771AC, 0xF108), budget=500000, ret_bits=0)

# ---- packages b to d (slices 2 to 4): the routines rebuilt in Rust (src/pk_j.rs). Strings and records live in the RAM window at FZ.

GLOBALS_A = 0xC000000011C9CD48
GLOBALS_B = 0xC000000011CACD48
GLOBALS_C = 0xC000000011CB5070
HUB_ID = 0x9200000001000020
HUB_STATUS = 0x9200000001400150
SB, SD, SBUF = FZ + 0x100, FZ + 0x200, FZ + 0x400    # two source strings and a destination buffer
WIN = [(FZ, FZ + 0x10000)]
ALPHA = b"abAB \x01\x7f\x80\xff"


def word(v, n=8):
    return (v & ((1 << (8 * n)) - 1)).to_bytes(n, "big")


def text(r, most=10):
    return bytes(r.choice(ALPHA) for _ in range(r.randrange(most))) + b"\0"


def pair(r):
    """Two strings that often share a prefix, equal now and then, and a count that cuts them at times."""
    a = text(r)
    kind = r.randrange(4)
    if kind == 0:
        b = a
    elif kind == 1 and len(a) > 1:
        i = r.randrange(len(a) - 1)
        b = a[:i] + bytes([r.choice(ALPHA)]) + a[i + 1:]
    elif kind == 2:
        b = a[:r.randrange(len(a))] + b"\0"
    else:
        b = text(r)
    return a, b


COUNTS = (0, 1, 2, 3, 5, 12, 0xFFFFFFFF, 0x80000000, 0x1_0000_0003, M64)


def two_strings(r, count=False, dest=False):
    """(args, init) for a routine of two strings: a at SB, b at SD, an optional count, an optional destination text at SBUF."""
    a, b = pair(r)
    init = [(SB, a), (SD, b)]
    args = (SB, SD)
    if dest:
        init = [(SBUF, text(r, 6)), (SD, b)]
        args = (SBUF, SD)
    if count:
        args += (r.choice(COUNTS),)
    return args, init


def seeded_pair(name, function, count, **kw):
    """`seeded` with arguments and RAM from one draw: the case is made once per seed and its two halves handed out."""
    made = {}

    def args(r):
        made["case"] = kw["case"](r)
        return made["case"][0]
    seeded(name, function, count, args=args, init=lambda r: made["case"][1], ram=WIN, out=kw.get("out"), ret_bits=kw.get("ret_bits", 64),
           stubs=kw.get("stubs", ()))


for off, v in ((0x19A38, 1), (0xEA98, 0), (0x10B54, 3), (0x2E064, 0), (0x2E2E4, 0), (0x2E6AC, 0), (0x2EC50, 0), (0x454A0, 0), (0x45548, 0), (0x6C160, 0)):
    add(Scenario(name="b.constant.%x" % off, function=off, ret_bits=64, note="a routine that gives a constant (%d)" % v))
for i, v in enumerate((0, 0x8000, 0x7FFF, 0xFFFF, 0x1234_5678_9ABC_8001, 0xFFFF_FFFF_FFFF_7FFF)):
    add(Scenario(name="b.hub_id_low.%d" % i, function=0xAB0, dev={HUB_ID: v}, ret_bits=64, note="the low 16 bits of the Hub register, sign-extended"))
    add(Scenario(name="b.hub_id.%d" % i, function=0x7E730, dev={HUB_ID: v}, ret_bits=64, note="the whole Hub register"))
for i, (x, y) in enumerate(((0, 0), (0x400000, 0), (0, 0x800000), (0x400000, 0x800000), (0xC00000, 0), (0x3FFFFF, 0x7FFFFF))):
    add(Scenario(name="b.hub_status_bits.%d" % i, function=0x16C14, dev={HUB_STATUS: [x, y]}, ret_bits=64, note="the status register read twice, one bit from each read"))
for i, v in enumerate((0, 1, 0x1234_5678_9ABC_DEF0, M64)):
    add(Scenario(name="b.global_7d2c8.%d" % i, function=0x7D2C8, init=[(GLOBALS_A + 19680, word(v))], ret_bits=64, note="a doubleword of the monitor's globals"))
    add(Scenario(name="b.global_36578.%d" % i, function=0x36578, init=[(GLOBALS_B + 28024, word(v, 4))], ret_bits=64, note="a word of the monitor's globals, sign-extended"))
    add(Scenario(name="b.set_global_7ccc0.%d" % i, function=0x7CCC0, args=(v,), ret_bits=0, note="a word stored to the monitor's globals"))
    add(Scenario(name="b.set_65464.%d" % i, function=0x65464, args=(v,), ret_bits=0, note="two words stored, zero then the argument"))
    add(Scenario(name="b.set_second.%d" % i, function=0x372B4, args=(FZ + 0x100, v), ram=WIN, ret_bits=64, note="the argument stored in the record's second doubleword"))
    add(Scenario(name="b.set_pair.%d" % i, function=0xCF8, args=(v, FZ + 0x100), ram=WIN, ret_bits=0, note="the argument stored in the second doubleword, then zero in the first"))
add(Scenario(name="b.set_global_5bbe8", function=0x5BBE8, ret_bits=0, note="a constant stored to the monitor's globals"))
for i in range(3):
    add(Scenario(name="b.global_or_field.%d" % i, function=0x6D824, args=(0 if i == 0 else FZ + 0x100,), ram=WIN, fill=i + 1,
                 init=[(GLOBALS_A + 22568, word(0x1122334455667788))], ret_bits=64, note="a global when the pointer is null, else a field of the record"))
for i in range(2):
    add(Scenario(name="b.clear_6e180.%d" % i, function=0x6E180, fill=i + 1, ret_bits=0, note="three stores of zero in the monitor's globals"))
    add(Scenario(name="b.clear_6e430.%d" % i, function=0x6E430, fill=i + 1, ret_bits=0, note="a word of the monitor's globals cleared"))
    add(Scenario(name="b.clear_6e450.%d" % i, function=0x6E450, fill=i + 1, ret_bits=0, note="four doublewords cleared in the order SGI's routine does"))
for i, (t, idx) in enumerate(((0, 5), (FZ + 0x100, 3), (FZ + 0x100, 0x1_0000_0002), (FZ + 0x100, M64 & 0xFFFFFFFF))):
    add(Scenario(name="b.table_byte.%d" % i, function=0x749B4, args=(idx,), ram=WIN, init=[(GLOBALS_C + 120, word(t)), (FZ + 0x100, bytes(range(1, 9)))],
                 ret_bits=64, note="a byte of a table the globals point at (zero extended index), 0 without a table"))
add(Scenario(name="b.init_list", function=0x74904, args=(FZ + 0x1000,), ram=WIN, fill=3, ret_bits=0, note="a list head: two fields cleared and a pointer set"))
add(Scenario(name="b.clear_table", function=0x7961C, args=(FZ + 0x2000,), ram=WIN, fill=3, ret_bits=0, budget=400000,
             out=[(FZ + 0x2000, 6200)], note="a 6144-byte table of 24-byte entries cleared in SGI's store order"))
for i in range(4):
    r = random.Random(77 + i)
    rec = bytes(r.getrandbits(8) for _ in range(64))
    add(Scenario(name="b.field_sum_a.%d" % i, function=0x2A844, args=(FZ + 0x100,), ram=WIN, init=[(FZ + 0x100, rec)], ret_bits=64, note="a byte plus a signed halfword times 32"))
    add(Scenario(name="b.field_sum_b.%d" % i, function=0x2A85C, args=(FZ + 0x100,), ram=WIN, init=[(FZ + 0x100, rec)], ret_bits=64, note="a byte plus a word times 32"))
    add(Scenario(name="b.field_word.%d" % i, function=0x2A870, args=(FZ + 0x100,), ram=WIN, init=[(FZ + 0x100, rec)], ret_bits=64, note="a word, sign-extended"))
CTYPE = bytes(random.Random(5).getrandbits(8) for _ in range(512))
for i, c in enumerate((0, 0x41, 0x61, 0x7A, 0x30, 0x20, 0x7F, 0xFF)):
    add(Scenario(name="b.other_case.%d" % i, function=0xB494, args=(c,), ram=WIN, init=[(GLOBALS_A + 18081, CTYPE), (GLOBALS_A + 18338, CTYPE[::-1])], ret_bits=64,
                 note="a character, or its counterpart when the table's first flag is set"))
for i, v in enumerate((0, 1, 2, 8, 0x80, 0x8000_0000, 0x1_0000_0000, 0x1_0000_0000_0000, 0x7FFF_FFFF, M64, 0xFFFF_FFFF_8000_0000, 0x6)):
    add(Scenario(name="b.lowest_bit.%d" % i, function=0xD04, args=(v,), ret_bits=64, note="the lowest set bit among 32, bit 31 standing for the bits above"))

seeded_pair("b.str_len", 0x7134C, 6, case=lambda r: ((SB,), [(SB, text(r, 20))]))
seeded_pair("b.str_find", 0x7140C, 8, case=lambda r: (lambda t: ((SB, r.choice((0, 0x41, 0x61, 0x62, 0x80, 0x141, M64) + tuple(t))), [(SB, t)]))(text(r)))
seeded_pair("b.str_find_nul", 0x47F54, 8, case=lambda r: (lambda t: ((SB, r.choice((0, 0x41, 0x61, 0x62, 0x80, 0x141, M64) + tuple(t))), [(SB, t)]))(text(r)))
seeded_pair("b.str_cmp", 0x73960, 8, case=two_strings)
seeded_pair("b.str_ncmp", 0x69938, 10, case=lambda r: two_strings(r, count=True))
seeded_pair("b.str_copy", 0x71318, 6, case=lambda r: ((SBUF, SB), [(SB, text(r))]), out=[(SBUF, 32)])
seeded_pair("b.str_ncopy", 0x698C0, 10, case=lambda r: ((SBUF, SB, r.choice((0, 1, 2, 3, 5, 12, 0x1_0000_0003, 0xFFFFFFFF))), [(SB, text(r, 8)), (SBUF, bytes([0x55]) * 32)]),
            out=[(SBUF, 32)])
seeded_pair("b.str_cat", 0x72C04, 6, case=lambda r: two_strings(r, dest=True), out=[(SBUF, 40)])
seeded_pair("b.str_ncat", 0x35F7C, 10, case=lambda r: two_strings(r, count=True, dest=True), out=[(SBUF, 40)])

EDGES = (0, 1, M64, 0x7FFFFFFFFFFFFFFF, 0x8000000000000000, 0x1234567, 0xFFFFFFFF00000000)


def sum_case(r):
    rec = lambda: word(r.choice(EDGES)) + word(r.choice(EDGES))
    return (SB, SD, SBUF), [(SB, rec()), (SD, rec())]


seeded_pair("b.add128", 0xA8E4, 24, case=sum_case, out=[(SBUF, 16)])

# ---- package e (slice 5, the command monitor): the leaf routines rebuilt in Rust (src/pk_l.rs)

add(Scenario(name="e.constant.21ed4", function=0x21ED4, ret_bits=64, note="a routine that gives zero"))
seeded_pair("e.str_last", 0x11308, 8, case=lambda r: (lambda t: ((SB, r.choice((0, 0x41, 0x61, 0x62, 0x80, 0x141, M64) + tuple(t))), [(SB, t)]))(text(r)))
TAG_REC = word(0, 24) + word(0x4B45565E, 4) + word(0, 4) + word(0x1122334455667788)
for i, (p, rec) in enumerate(((0, b""), (FZ + 0x100, TAG_REC), (FZ + 0x100, TAG_REC[:24] + word(0x4B45565F, 4) + TAG_REC[28:]),
                              (FZ + 0x100, TAG_REC[:24] + word(0xFFFF_FFFF_4B45565E, 8) + TAG_REC[32:]), (FZ + 0x100, bytes(40)))):
    add(Scenario(name="e.tagged_field.%d" % i, function=0xBA10, args=(p,), ram=WIN, init=[(FZ + 0x100, rec), (0xC000000011EC21C0, word(0x99AABBCCDDEEFF00))],
                 ret_bits=64, note="the field of a record with the right tag, 0 for another tag, a global for no record"))
NIBBLE_TABLE = bytes(random.Random(9).getrandbits(8) for _ in range(800))
for i, b in enumerate((0x00, 0x01, 0x10, 0x11, 0x1B, 0x1C, 0x81, 0x8B, 0x8C, 0x91, 0x9B, 0xF1, 0xFB, 0x4A, 0x40, 0x45, 0x05, 0xFF)):
    add(Scenario(name="e.nibble_entry.%d" % i, function=0x627C4, args=(FZ + 0x100,), ram=WIN, init=[(FZ + 0x100, bytes(5) + bytes([b])), (GLOBALS_A + 19008, NIBBLE_TABLE)],
                 ret_bits=64, note="a table entry for a byte whose nibbles are in range, else the default"))

# ---- package f (slice 6): the leaf routines rebuilt in Rust (src/pk_n.rs)

GLOBALS_F = 0xC000000011F45070
for i, (head, tail) in enumerate(((5, 3), (3, 5), (0, 0), (1024, 0), (0x1_0000_0003, 2), (0x7FFF_FFFF, 0xFFFF_FFFF), (M64, 1), (0x1_0000_0000, 0))):
    add(Scenario(name="f.ring_count.%d" % i, function=0x28378, args=(SB,), ram=WIN, init=[(SB, bytes(8) + word(head) + word(tail))], ret_bits=64,
                 note="head minus tail as 32 bits, 1024 added when negative"))
add(Scenario(name="f.clear_flag", function=0x38404, fill=3, ret_bits=0, note="a word of the monitor's globals cleared"))
add(Scenario(name="f.set_flag", function=0x6F708, fill=3, ret_bits=0, note="a word of the monitor's globals set to 1"))

# The Rust routines are the ones whose bytes differ from SGI's; these are the ones that must keep the event order.
MUTATION_FUNCTIONS = (0x2B0, 0x7E8CC, 0x7EBA8)
MUTATION_SCENARIOS = [s for s in ALL if s.function in MUTATION_FUNCTIONS]
