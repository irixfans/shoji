"""Scenarios for the base I/O PROM monitor rebuild (`run.py --machine io6`), one group per work package.

The image is the monitor's ELF as the CPU PROM carries it, run at its load address (harness profile io6). Inputs are
synthetic, from the specs (docs/research/specs/spec-io6prom-*.md) and the rebuild's source; nothing of SGI's is stored
here. The routines the rebuild keeps as SGI's instructions can only show reach; the Rust ones are compared event for event.
"""
import random
import struct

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


def seeded(name, function, count, args=None, stubs=(), stops=(), regs=None, budget=300000, ram=(), init=None, entry=0, ret_bits=64, out=None, seeds=None, fixed=None, arity=None):
    """One scenario per seed: arguments, callee results, device reads and unwritten RAM all come from the seed, so the scenario
    reproduces from its name. `stubs` are callees whose results are drawn; `stops` end the run (a jump that never comes back)."""
    for s in (range(count) if seeds is None else seeds):
        rng = random.Random(function * 7919 + s)
        a = args(rng) if args else tuple(rng.choice(ARGPOOL) for _ in range(4))
        st = {off: Stub([rng.choice((0, 1, M64, 2, 3, 5, rng.randrange(64), rng.getrandbits(32))) for _ in range(6)], (arity or {}).get(off, 4)) for off in stubs}
        st.update({off: Stub(0, 4, stop=True) for off in stops})
        st.update(fixed or {})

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

# ---- package g (no capture): go, reset, pod and exit with their callees, run by the harness only (src/pk_o.rs)
# Every routine is SGI's instruction sequence, so the scenarios show that each path is reached and ends. A callee that leaves the monitor
# (the boot ROM entry, the node's reset register) ends the run where the call or store happens.

import struct


def gl(hi, lo):
    """An address the monitor builds from a lui and a signed offset in the monitor's data."""
    return 0xC000000000000000 + (hi << 16) + lo


GB = gl(0x11EC, -12176)
REGIONS, CUR, CUR2 = GB + 20816, GB + 11872, GB + 11888       # the memory region list, the loaded-program list and a second one
G7 = gl(0x11F4, 20592)                                       # the monitor's globals (GLOBALS_F)
G9 = gl(0x11EB, 20592)
ENVTAB = gl(0x11CB, -12984) - 32120                          # a null-ended array of pointers
PTRTAB = 0xA800000000001000                                   # the boot-time pointer table the launcher reads
PTRWIN = [(PTRTAB, PTRTAB + 0x1000)]
NODETAB = 0x9600000000002000                                 # the per-node table the pod search reads (node 0)
NODEWIN = [(NODETAB, NODETAB + 0x1000)]
RESET_REG = 0x9200000001600008
P = lambda a, v, n=8: (a, word(v, n))
FNPTR = BASE + 0x172A0                                       # a function pointer to a stubbed routine
GZ = FZ + 0x7000                                             # text the callees return pointers to
TXT = [(GZ, b"abc.d:e)f/g\0"), (GZ + 0x100, b"x\0"), (GZ + 0x200, b"dks:text\0"), (FZ + 0x1F00, b"\0"), (FZ + 0x1F10, b"x\0")]


def stop_on(addr):
    def wr(m, a, w, v):
        if a == addr:
            m.stopped = m.done = True
            m.mu.emu_stop()
    return wr


def pair_writer(pairs):
    """A callee that stores a halfword and a word through its second and third arguments, call k getting pairs[k] (the last one repeats)."""
    def f(m, a):
        k = m.state["pw"] = m.state.get("pw", -1) + 1
        h, w = pairs[min(k, len(pairs) - 1)]
        m.model.write(a[1], word(h, 2))
        m.model.write(a[2], word(w, 4))
        return 0
    return f


def word_writer(vals):
    """A callee that stores a word through its third argument."""
    def f(m, a):
        k = m.state["ww"] = m.state.get("ww", -1) + 1
        m.model.write(a[2], word(vals[min(k, len(vals) - 1)], 4))
        return 0
    return f


add(Scenario(name="g.reset.exit", function=0x77500, ret_bits=0, on_dev_write=stop_on(RESET_REG), stubs={0x7D41C: Stub(0, 4)},
             note="the reset message, then 0x81 in the node's reset register and a spin: the run ends at the store"))

# pod: the loop over the 128 slots, its calls into the boot ROM (patched to the image's own first words so the harness can stub them)
POD_PATCH = [(0x77574, struct.pack(">I", 0x3C15A1C0)), (0x77660, struct.pack(">I", 0x3C05A1C0))]
TBL = FZ + 0x1000


def pod(name, pairs, entry, v7, v771=None, v7bc=0, note=""):
    s = {0x77230: Stub(pair_writer(pairs), 3), 0x7E8CC: 0, 0x7BC38: v7bc, 0x20: Stub(0, 6), 0x38: Stub(0, 6)}
    if v771 is not None:
        s[0x771AC] = Stub(v771, 0)
    add(Scenario(name=name, function=0x7754C, ret_bits=64, ram=WIN + NODEWIN, patch=POD_PATCH, stubs=s, budget=400000,
                 init=TXT + [P(NODETAB + 208, TBL), P(TBL + 128 + 2 * pairs[0][0], entry, 2)], note=note))


pod("g.pod.no_entry", [(3, 5)], 0xFFFF, 0, note="the first slot has no table entry: the end message and the ROM entry at 0x20")
pod("g.pod.skip_all", [(3, 0xFFFFFFFF)], 0x1234, 0, note="no slot has a value: 128 slots skipped, then the end message")
pod("g.pod.same_slot", [(3, 5)], 0x1234, 0, v771=lambda m, a: m.r(16), note="the lookup answers the slot itself: every slot skipped")
pod("g.pod.no_helper", [(3, 5)], 0x1234, 0, v771=77, v7bc=0, note="the lookup differs, the second helper finds nothing: every slot skipped")
pod("g.pod.enter", [(3, 5), (3, 0xFFFFFFFF), (3, 7)], 0x1234, 0, v771=77, v7bc=[1, 0, 1], note="some slots call the ROM entry at 0x38 with their halfword and word")

# the helper of pod's search: a slot number's record in the node table
REC1, REC2 = FZ + 0x2000, FZ + 0x2100
for i, (n, h, val, finds, note) in enumerate(((200, 3, 0x1234, [0], "a slot past 127: a message, zero"),
                                              (5, M64, 0x1234, [0], "no halfword for the slot: zero"),
                                              (5, 3, 0xFFFF, [0], "no table entry: zero"),
                                              (5, 3, 0x1234, [REC1], "the first record is the slot's"),
                                              (5, 3, 0x1234, [REC2, REC1], "the second record is the slot's"),
                                              (5, 3, 0x1234, [REC2, REC2], "no record is the slot's"),
                                              (5, 3, 0x1234, [0, 0], "no record"))):
    add(Scenario(name="g.pod_slot.%d" % i, function=0x7BC38, args=(n,), ret_bits=64, ram=WIN + NODEWIN, stubs={0x7E8CC: 0, 0x70E9C: h, 0x70EC8: finds},
                 init=TXT + [P(NODETAB + 208, TBL), P(TBL + 128 + 2 * 3, val, 2), P(REC1 + 28, 5, 4), P(REC2 + 28, 6, 4)], note=note))
for i, (a, h) in enumerate(((5, 0x8000), (0x12345, 0x1234), (0xFFFF, 0xFFFF), (0, 0x7FFF))):
    add(Scenario(name="g.slot_half.%d" % i, function=0x70E9C, args=(a,), ret_bits=64, stubs={0x77230: Stub(pair_writer([(h, 0)]), 3)}, note="the halfword the lookup stores, sign-extended"))

# the region list and the loaded-program list
N1, N2, N3 = FZ + 0x100, FZ + 0x200, FZ + 0x300
REG = [P(REGIONS, N1), P(N1, 0, 4), P(N1 + 8, 0x100), P(N1 + 16, 0x10), P(N1 + 32, N2), P(N2, 3, 4), P(N2 + 8, 0x110), P(N2 + 16, 4), P(N2 + 32, N3),
       P(N3, 3, 4), P(N3 + 8, 0x114), P(N3 + 16, 8), P(N3 + 32, 0)]
for i, (page, init, note) in enumerate(((0x105, REG, "the first region holds the page: marked, then merged with the two after it"),
                                        (0x112, REG, "the second region holds it: marked again, nothing to merge before it"),
                                        (0x500, REG, "no region holds the page: a message, one"),
                                        (0x105, [], "an empty list: a message, one"),
                                        (0x100, REG[:1] + [P(N1, 0, 4), P(N1 + 8, 0x100), P(N1 + 16, 0x10), P(N1 + 32, 0)], "a single region"))):
    add(Scenario(name="g.region_mark.%d" % i, function=0x982C, args=(page,), ret_bits=64, ram=WIN, init=init, stubs={0x6C784: 0}, note=note))

H, H2, X1, X2 = FZ + 0x400, FZ + 0x440, FZ + 0x500, FZ + 0x540
LST = [P(CUR, H), P(H, H2), P(H + 8, X1), P(X1 + 8, 0x120), P(X1 + 16, 4), P(H2, 0), P(H2 + 8, X2), P(X2 + 8, 0x130), P(X2 + 16, 2)]
for i, (arg, init, v982, note) in enumerate(((H, LST, 0, "the head, with a record after it: the head moves on, the record is freed"),
                                              (H, LST, 1, "the head, its region cannot be released: a message, one"),
                                              (H, [P(CUR, H), P(H, 0), P(H + 8, X1), P(X1 + 8, 0x120), P(X1 + 16, 4)], 0, "the only record: the head is cleared"),
                                              (H, [P(CUR, H), P(H, 0), P(H + 8, X1), P(X1 + 8, 0x120), P(X1 + 16, 4)], 1, "the only record, its region cannot be released"),
                                              (H2, LST, 0, "the second record: unlinked and freed"),
                                              (H2, LST, 1, "the second record, its region cannot be released"),
                                              (FZ + 0x600, LST, 0, "a record that is not in the list: a message, one"),
                                              (H, [], 0, "no list: a message, one"))):
    add(Scenario(name="g.unload.%d" % i, function=0x9A4C, args=(arg,), ret_bits=64, ram=WIN, init=init, stubs={0x982C: v982, 0x6C784: 0}, note=note))

# small helpers
for i, w in enumerate((0, 5, 0xFFFFFFFF, 0x80000000, 0x1234)):
    add(Scenario(name="g.word_query.%d" % i, function=0x99D8, args=(7,), ret_bits=64, stubs={0x64914: Stub(word_writer([w]), 3)}, note="a word a lookup stores through its third argument, sign-extended"))
add(Scenario(name="g.scan_slots", function=0x9A00, ret_bits=0, stubs={0x99D8: [0, 1, 0, 2, 0, 0, 3, 0, 1, 0, 0, 0, 5, 0, 0, 1, 0, 0, 0, 7], 0x672B0: Stub(0, 4)},
             note="twenty slots asked, those with a non-zero answer passed on"))
add(Scenario(name="g.scan_slots_none", function=0x9A00, ret_bits=0, stubs={0x99D8: 0}, note="no slot answers"))
for i, (a, node) in enumerate(((0x1234, 0), (0xBFFFFFFFFFFFFFFF, 3), (0xC000000000000000, 0), (0xC000000000001000, 5), (0xC0000FBFEFFFFFFF, 2), (0xC0000FBFF0000000, 2),
                               (M64, 1), (0xC000000012345678, 0x7F))):
    add(Scenario(name="g.physical.%d" % i, function=0xB990, args=(a,), ret_bits=64, stubs={0x7E8CC: node},
                 note="the low 40 bits of an address, or 24 bits with the node number above them for the window of the node's own memory"))
add(Scenario(name="g.pass_through", function=0xEEBC, args=(FZ + 0x100, FZ + 0x200), ret_bits=64, stubs={0x55500: Stub(FZ + 0x300, 4)}, note="its callee's answer, arguments untouched"))
add(Scenario(name="g.call_on_stack.new", function=0x7DF50, args=(1, 2, 3, FNPTR, FZ + 0x4000), ret_bits=64, ram=WIN, stubs={FNPTR - BASE: Stub(0x55, 6)}, note="the routine called on a stack of its own, the old one restored"))
add(Scenario(name="g.call_on_stack.same", function=0x7DF50, args=(1, 2, 3, FNPTR, 0), ret_bits=64, ram=WIN, stubs={FNPTR - BASE: Stub(0x66, 6)}, note="no stack given: the routine runs below the current one"))
for i, (v9c, ent) in enumerate(((0, FNPTR), (0, 0))):
    add(Scenario(name="g.run_program.%d" % i, function=0x9C20, args=(ent, FZ + 0x3000, FZ + 0x100, 5), ret_bits=64, ram=WIN, init=[P(FZ + 0x100 + 1800, 9, 4)],
                 stubs={0x9A00: 0, 0x7DF50: Stub(0, 6)}, note="the program's start: the slots scanned, then the program called with its arguments"))

# go: the argument list, the start address and the launcher's answer
ARGV = FZ + 0x1000
ARGS = [P(ARGV + 8 * k, FZ + 0x1100 + 0x10 * k) for k in range(4)] + [(FZ + 0x1100 + 0x10 * k, b"40\0") for k in range(4)]
EMPTY, MORE = FZ + 0x1F00, FZ + 0x1F10
for i, (argc, tail, opt, ans39, ans, note) in enumerate((
        (0, EMPTY, 0, 0, 0, "no argument count: one"),
        (1, EMPTY, 0, 0, 0, "no argument: the default address, the launcher answers 0"),
        (1, EMPTY, 0, 0, 16, "the launcher answers 16"),
        (1, EMPTY, 0, 0, 7, "the launcher answers 7"),
        (2, EMPTY, 0, 0, 0, "an address argument that parses whole: the options after it (none)"),
        (2, MORE, 0, 0, 0, "an argument that does not parse as an address is an option"),
        (2, MORE, 0, 1, 0, "an option the parser refuses: zero, nothing started"),
        (3, EMPTY, 0, [0, 0], 0, "an address and one option"),
        (3, EMPTY, 0, [1], 0, "an address and an option the parser refuses"),
        (1, EMPTY, 0x1234, 1, 0, "the global option text is refused: zero"),
        (1, EMPTY, 0x1234, 0, 0, "the global option text is accepted"))):
    add(Scenario(name="g.go.%d" % i, function=0xEED8, args=(argc, ARGV), ret_bits=64, ram=WIN, init=ARGS + TXT + [P(G7 + 31000, opt), P(G7 + 30992, 0x1F00)],
                 stubs={0xEEBC: Stub(tail, 4), 0x39B58: ans39, 0x37DC4: ans}, note=note))

# the launcher: the program's address checked against the loaded-program list, the argument lists, then the start
R1, XR = FZ + 0x2000, FZ + 0x2100
LOADED = [P(CUR, R1), P(R1, 0), P(R1 + 8, XR), P(XR + 8, 0x100), P(XR + 16, 0x10)]
A3, A4 = FZ + 0x2200, FZ + 0x2300
LISTS = [P(A3, FZ + 0x7100), P(A3 + 8, FZ + 0x7100), P(A3 + 16, 0), P(A4, FZ + 0x7100), P(A4 + 8, 0), P(ENVTAB, GZ), P(ENVTAB + 8, 0)]
for i, (a0, init, pa, a2, a3, a4, s, note) in enumerate((
        (0, [], 0, 0, 0, 0, {}, "no address: a message, 7"),
        (0x1000, [], 0x100800, 0, 0, 0, {}, "no loaded program: a message, 7"),
        (0x1000, LOADED, 0x900000, 0, 0, 0, {}, "the address is past the program's region: a message, 7"),
        (0x1000, LOADED, 0x100800, 0, 0, 0, {0x9C20: 5}, "the program starts and answers 5"),
        (0x1000, LOADED, 0x100800, 0, 0, 0, {0x9C20: 0, 0x9A4C: 0}, "the program ends well: the second list is empty"),
        (0x1000, LOADED, 0x100800, 0, 0, 0, {0x9C20: 0, 0x9A4C: 1}, "the program cannot be unloaded: 16"),
        (0x1000, LOADED + [P(CUR2, R1)], 0x100800, 0, 0, 0, {0x9C20: 0, 0x9A4C: [0, 0]}, "a second list is unloaded and cleared"),
        (0x1000, LOADED + [P(CUR2, R1)], 0x100800, 0, 0, 0, {0x9C20: 0, 0x9A4C: [0, 1]}, "the second list cannot be unloaded: 16"),
        (0x1000, LOADED + LISTS, 0x100800, 1, A3, 0, {0x39B58: 1}, "an argument the parser refuses: 16"),
        (0x1000, LOADED + LISTS, 0x100800, 1, A3, 0, {0x39B58: 0, 0x10CD0: 1, 0x9C20: 0, 0x9A4C: 0}, "arguments parsed, no environment entry is a match"),
        (0x1000, LOADED + LISTS, 0x100800, 1, A3, 0, {0x39B58: 0, 0x10CD0: 0, 0x739A0: 0, 0x9C20: 0, 0x9A4C: 0}, "arguments parsed, the environment has no value"),
        (0x1000, LOADED + LISTS, 0x100800, 1, A3, 0, {0x39B58: 0, 0x10CD0: 0, 0x739A0: GZ, 0x745B8: 1}, "an environment entry applies: 16"),
        (0x1000, LOADED + LISTS, 0x100800, 1, A3, 0, {0x39B58: 0, 0x10CD0: 0, 0x739A0: GZ, 0x745B8: 0, 0x9C20: 0, 0x9A4C: 0}, "no environment entry applies"),
        (0x1000, LOADED + LISTS, 0x100800, 0, 0, A4, {0x39B58: [0, 1]}, "the second argument list has an argument the parser refuses: 16"),
        (0x1000, LOADED + LISTS, 0x100800, 0, 0, A4, {0x39B58: 0, 0x9C20: 0, 0x9A4C: 0}, "the second argument list parsed"),
        (0x1000, LOADED + LISTS + [P(G9 + 15744, A4)], 0x100800, 0, 0, 0, {0x39B58: 0, 0x9C20: 0, 0x9A4C: 0}, "the default second list parsed"),
        (0x1000, LOADED + LISTS + [P(G9 + 15744, A4)], 0x100800, 0, 0, 0, {0x39B58: [0, 1]}, "the default second list has a refused argument: 16"))):
    s = {**s, 0xB990: pa}
    add(Scenario(name="g.launch.%d" % i, function=0x37DC4, args=(a0, 3, a2, a3, a4), ret_bits=64, ram=WIN, init=TXT + init, stubs=s, budget=400000, note=note))

# exit: the handler enters the middle of the launcher's function and restarts the device walk
add(Scenario(name="g.exit", function=0x1132C, entry=0x118AC, ret_bits=64, stubs={0x388: Stub(7, 4)}, note="the exit command: the device walk restarted, its answer passed on"))

add(Scenario(name="g.launch_wrapper", function=0x37DC4, entry=0x380F4, args=(0, 3), ret_bits=64, ram=WIN, note="the small routine at the end of the launcher's range, which calls the launcher with its own arguments"))

# the launcher's helper: a four-byte prefix stepped over when the name starts with the tag
STR = FZ + 0x2400
for i, (r, c) in enumerate(((0, 0), (REC1, 0), (REC1, 1))):
    add(Scenario(name="g.skip_tag.%d" % i, function=0x1127C, ret_bits=64, ram=WIN + PTRWIN,
                 init=TXT + [P(PTRTAB + 0x40, TBL), P(TBL + 80, BASE + 0x66C34), P(REC1 + 48, GZ + 0x200)], stubs={0x66C34: Stub(r, 4), 0x69938: c},
                 note="the string of the table's first entry, four bytes on when its first three bytes match the tag"))

# the launcher's function: the table pointers, the argument list, the program's start
MAGIC = FZ + 0x6000
for s in range(40):
    rng = random.Random(0x1132C * 7 + s)
    ptrs = lambda: rng.choice((0, GZ, GZ + 0x100))
    st = {0x11308: [ptrs() for _ in range(4)], 0x53AEC: rng.choice((0, 1)), 0x739A0: [ptrs() for _ in range(4)], 0x39B58: [rng.choice((0, 0, 1)) for _ in range(4)],
          0x1127C: GZ + 0x200, 0x698C0: GZ, 0x66C60: rng.choice((0, 1)), 0x77800: 0, 0x7F1B0: 0, 0x71318: 0}
    magic = rng.choice((0, 0xFEEDDEAD)) if s > 2 else 0
    argc = (0, 1, 1)[s] if s < 3 else 1
    a1 = (ARGV, 0, ARGV)[s] if s < 3 else ARGV
    tab = [P(PTRTAB + 0x20, MAGIC), P(MAGIC, magic, 4), P(PTRTAB + 0x40, TBL), P(TBL + 16, rng.choice((BASE + 0x66C60, BASE + 0x66C60, 0))), P(ARGV, FZ + 0x1100 + (0 if s != 2 else 0x7000 - 0x1100)), P(ARGV + 8, 0)]
    if s == 2:
        tab[4] = P(ARGV, 0)
    add(Scenario(name="g.launch_args.%d" % s, function=0x1132C, args=(argc, a1, FZ + 0x7300, FZ + 0x7380), ret_bits=64, ram=WIN + PTRWIN, fill=0,
                 init=ARGS + TXT + [(FZ + 0x7300, b"\0"), (FZ + 0x7380, b"\0")] + tab, stubs=st, budget=600000,
                 note="seeded: the table pointers, the option text and the callees' answers drawn from the seed"))

# ---- package h (no capture): single, ping, diag_scsi and diag_enet with their callees, run by the harness only (src/pk_p.rs, src/pk_q.rs)
# The routines of pk_p are SGI's instruction sequences, so their scenarios show that each path is reached and ends. The four of pk_q are
# Rust and are compared event for event. Each routine is driven by seeds: arguments, callee answers and unwritten RAM come from the seed.

# the routines of pk_p with the monitor's functions each calls (found from the image's call words), which the scenarios stub
H_CALLEES = {
    0x11DC: (0x388, 0x6F9F8, 0x7D41C, 0x7F4E8), 0x1860: (), 0x10320: (), 0x10490: (), 0x10604: (),
    0x1067C: (0x10320, 0x10490, 0x10604, 0x14CE8, 0x17054, 0x66C34, 0x66C60), 0x10B5C: (0x388, 0x6F9F8, 0x6FB24, 0x6FB68, 0x6FC98, 0x6FE44, 0x702A0, 0x702E0, 0x70328, 0x703D4, 0x73944, 0x7D41C),
    0x14CE8: (0x15860,), 0x15860: (), 0x17054: (), 0x17130: (0x1860,), 0x18F00: (0x73B74, 0x771AC, 0x7D9E0), 0x1D688: (0xF494, 0x11BA4, 0x771AC),
    0x26E9C: (0x49F2C,), 0x26F70: (0x18EE8, 0x18F00), 0x27040: (0x49FB8,), 0x28134: (0x3460, 0x6D3D0, 0x6D514), 0x46AFC: (), 0x46BA0: (0x27040, 0x4BB3C, 0x7D41C, 0x7F1B0),
    0x46F78: (0x46AFC, 0x46BA0, 0x46CF8, 0x46D3C, 0x4982C, 0x66408, 0x66E94, 0x672B0, 0x6E5FC, 0x73960, 0x739A0, 0x73BE8, 0x771AC, 0x7BB44, 0x7D41C, 0x7EC48, 0x7F1B0),
    0x48C44: (0x30434, 0x6D440, 0x7D41C), 0x49FB8: (), 0x4BB3C: (0x26E9C, 0x26F70, 0x48C44, 0x66408, 0x7D388, 0x7D41C, 0x7E960, 0x7EC48, 0x7F1B0),
    0x555FC: (0x16C50,), 0x56960: (0x7D41C,), 0x5BB3C: (0x698C0, 0x7D41C), 0x5BC18: (0x7D41C, 0x7E900, 0x7E90C, 0x7E918),
    0x5BCB0: (0x5EAD8, 0x68DF4, 0x69EE4, 0x77800, 0x7D41C), 0x5BDD4: (0x7D41C,), 0x5BE08: (0x7D41C,), 0x5BE3C: (0x5BE78,), 0x5BE78: (0x75780, 0x7E8CC),
    0x5C1B4: (0x55630, 0x55B90, 0x561D4, 0x56960, 0x56B44, 0x598B0, 0x59B1C, 0x5A7F0, 0x5AAA4, 0x5B598, 0x5BB3C, 0x5BBE8, 0x5BC18, 0x5BCB0, 0x5BDD4, 0x5BE08, 0x5BE78, 0x5EAD8, 0x69938, 0x73960, 0x7B410, 0x7D41C, 0x7E9D4, 0x7EA3C),
    0x5EAD8: (0x555FC,), 0x6D440: (0x11DC, 0x1D688, 0x28134, 0x6FC98), 0x70328: (0x1067C, 0x17130, 0x7D180), 0x73BE8: (0x77800,),
    0x7D9E0: (), 0x7E900: (), 0x7E90C: (), 0x7E918: (), 0x7F4E8: (),
}
# A screen record, its table of drawing routines and the list the monitor keeps: laid out in RAM so the pointer calls land on a stubbed routine.
HOPS, HREC2, HCTX, HGLY, HBMP, HNODE1, HNODE2, HTXT = (FZ + 0x2000 + 0x100 * k for k in range(8))
HHEAD = G7 + 24008


def screen(rng):
    """The globals' screen state: the record at +24024, the drawing table at +24032 and its context at +24040, the list at +24008."""
    st = [P(HOPS + 8 * k, FNPTR) for k in range(10)]
    st += [P(HREC2, HOPS), P(HREC2 + 8, HCTX), P(HREC2 + 16, HGLY), P(HREC2 + 48, rng.choice((4, 6, 20, 700, 1024)), 4), P(HREC2 + 52, rng.choice((1, 3, 0x40000002, 0x20000003)), 4),
           P(HREC2 + 56, HTXT), P(HREC2 + 64, rng.choice((0, 7, 600)), 4), P(HREC2 + 68, rng.choice((2, 5, 9)), 4),
           P(G7 + 24024, HREC2), P(G7 + 24032, HOPS), P(G7 + 24040, HCTX), P(G7 + 24056, rng.choice((0, 1, 0x10001)), 4)]
    st += [P(HGLY + 24 * k, HBMP) for k in range(8)] + [P(HGLY + 24 * k + 8, HBMP + 0x40) for k in range(8)]
    st += [P(HHEAD, HNODE1), P(HNODE1, HNODE2), P(HNODE1 + 48, FNPTR), P(HNODE2, HHEAD), P(HNODE2 + 48, FNPTR)]
    st += [(HTXT, b"ab cd ef gh ij kl mn op qr st uv wx yz 01 23 45 67 89 ab cd ef gh ij kl mn op qr st uv wx yz\0"), (HBMP, bytes(rng.getrandbits(8) for _ in range(0x80)))]
    return st


def h_args(off):
    return {0x15860: lambda r: (HREC2, r.choice((0, 3, 6, 7, 0x41, 0x80, 0x90, 200)), r.choice((0, 1, 2))),
            0x14CE8: lambda r: (HTXT, r.choice((0, 1, 5))),
            0x17054: lambda r: (HREC2, r.choice((0, 1, 3)), r.choice((0, 2)), r.choice((0, 1, 5)), r.choice((0, 1, 2, 4))),
            0x10490: lambda r: (HTXT, r.choice((0, 3, 10)), r.choice((0, 2)), r.choice((0, 1, 5)), r.choice((0, 1, 2, 4))),
            0x10604: lambda r: (HTXT + 1, r.choice((0, 1, 2)), r.choice((0, 2)), 0, 0),
            0x46AFC: lambda r: (FZ + 0x100, r.choice((0, 1, 2, 3, 6, 7, 9, 20))),
            0x27040: lambda r: (r.choice((0, 5, 0x1234)),),
            0x46BA0: lambda r: (HCONN,),
            0x4BB3C: lambda r: (HCONN, FZ + 0x2900)}.get(off)


HCONN, HCONN2, HCONN3 = FZ + 0x2800, FZ + 0x2A00, FZ + 0x2C00


def conn(rng):
    """A connection record: its type word at +24, the transport it names at +80 (halfwords at +256 and +258, a table pointer at +312)."""
    return [P(HCONN + 24, rng.choice((28161, 28163, 7)), 8), P(HCONN + 32, FZ + 0x2900), P(HCONN + 40, FNPTR), P(HCONN + 80, HCONN2), P(HCONN + 12, rng.getrandbits(32), 4),
            P(HCONN2 + 258, rng.choice((0, 5, 0xFFFF)), 2), P(HCONN2 + 312, HCONN3), P(HCONN3 + 48, FNPTR), P(HCONN3 + 4, rng.choice((0, 2)), 2),
            (FZ + 0x2900, bytes(rng.getrandbits(8) for _ in range(16)))]


HSTATE = gl(0x11EB, 20592)                                   # the diagnostics' state words (flags, node number, register pointers)
HSLOTS = gl(0x11CB, 20592) + 0x210000 - 12160                # the 16-byte slots the table routines scan (five)
H_INIT = {
    0x46BA0: conn, 0x4BB3C: conn,
    0x18F00: lambda r: [P(G7 + 23924, r.choice((0, 1, 3, 5, 0xFFFFFFF0)), 4), P(G7 + 23920, r.choice((99, 200)), 4), P(G7 + 23928, r.choice((1, 7, 1000)), 4)],
    0x56960: lambda r: [P(HSTATE + 9208, 0, 2), P(HSTATE + 9212, r.choice((0, 1)), 4), P(HSTATE + 9232, 0x9200000001C00130), P(HSTATE + 9240, FZ + 0x440), P(HSTATE + 9248, FZ + 0x400), P(HSTATE + 9264, FZ + 0x480), P(HSTATE + 9256, FZ + 0x4C0), P(HSTATE + 9224, FZ + 0x500),
                        P(FZ + 0x440, r.choice((0, 0x40, 0x80, 0xC0, 0xFFFFFFFF)), 4), P(FZ + 0x400, r.getrandbits(32), 4)],
    0x27040: lambda r: [P(HSLOTS + 16 * k, r.choice((0, 1, 2)), 4) for k in range(5)],
    0x46AFC: lambda r: [(FZ + 0x100, bytes(r.getrandbits(8) for _ in range(24)))],
}
H_STUBS = {0x555FC: {0x16C50: Stub([0, 1, 5, 0x80], 1)}, 0x27040: {0x49FB8: Stub([0, FZ + 0x200, FZ + 0x240], 4)}, 0x11DC: {0x6F9F8: Stub([65, 66, 13, 10], 4)},
           0x46BA0: {0x27040: Stub([0, FZ + 0x2B00], 4)}, 0x4BB3C: {0x48C44: Stub([0, FZ + 0x3000], 4), 0x7E960: Stub([0, 1], 4), 0x26F70: Stub(0, 4)},
           0x48C44: {0x30434: Stub([FZ + 0x3000, 0, FZ + 0x3800], 4)}}
H_SKIP = {0x18F00: (1, 14)}        # seeds whose callee answers make the time loop run past the budget on SGI's code too
H_SCREEN = (0x1860, 0x10320, 0x10490, 0x10604, 0x1067C, 0x14CE8, 0x15860, 0x17054, 0x17130)
for off, callees in H_CALLEES.items():
    if off in (0x7F4E8, 0x5BE78, 0x5C1B4, 0x5BE3C, 0x46F78):
        continue                     # a `break` instruction the harness refuses to run; the diagnostics are driven below with their option lists
    init = H_INIT.get(off)
    if off in H_SCREEN:
        init = (lambda r, i=init: screen(r) + (i(r) if i else []))
    seeded("h.fn_%05x" % off, off, 24 if off == 0x1067C else 16, args=h_args(off), stubs=tuple(c for c in callees if c not in H_STUBS.get(off, {})), ram=WIN, init=init, budget=600000,
           fixed=H_STUBS.get(off), seeds=[s for s in range(16) if s not in H_SKIP.get(off, ())] if off in H_SKIP else None)

# diag_enet and diag_scsi: the entries set a flag pair and call the option parser (0x5be78), whose jump table lands on 0x5c1b4 and in it (the body is one
# routine the function map split in two), so a run that starts in the parser lets 0x5c1b4 run as SGI's code
DIAG_ARGV, DIAG_STR = FZ + 0x1000, FZ + 0x1100
DIAG_CASES = (("diag",), ("diag", "-h"), ("diag", "-e"), ("diag", "-v"), ("diag", "-N", "0"), ("diag", "-m", "1", "-s", "2"), ("diag", "-p", "3", "-v"),
              ("diag", "-x"), ("diag", "-N"), ("diag", "-N", "12", "-e", "-v", "-h"))
DIAG_CALLEES = (0x75780, 0x7E8CC, 0x55630, 0x55B90, 0x561D4, 0x56960, 0x56B44, 0x598B0, 0x59B1C, 0x5A7F0, 0x5AAA4, 0x5B598, 0x5BB3C, 0x5BBE8, 0x5BC18, 0x5BCB0,
                0x5BDD4, 0x5BE08, 0x5EAD8, 0x69938, 0x73960, 0x7B410, 0x7D41C, 0x7E9D4, 0x7EA3C)
for k, words in enumerate(DIAG_CASES):
    argv = [P(DIAG_ARGV + 8 * i, DIAG_STR + 16 * i) for i in range(len(words))] + [(DIAG_STR + 16 * i, w.encode() + b"\0") for i, w in enumerate(words)]
    for entry, fn, real, tag in ((0, 0x5BE78, (0x5C1B4,), "parse"), (0x5D0E0, 0x5C1B4, (0x5BE78,), "enet"), (0, 0x5BE3C, (0x5BE78, 0x5C1B4), "scsi")):
        rng = random.Random(0x5BE78 * 31 + k)
        st = {c: Stub(rng.choice((0, 1, 2, 3, 5)), 4) for c in DIAG_CALLEES}
        st.update({0x7B410: Stub(0, 4), 0x7E8CC: Stub(0, 4)})       # a node number: the registers of other nodes are not in the model
        add(Scenario(name="h.diag_%s.%d" % (tag, k), function=fn, entry=entry, args=(len(words), DIAG_ARGV), ram=WIN + NODEWIN, init=argv, stubs=st, real=real, fill=k + 1 | 1 << 40,
                     budget=1_000_000, note="the option list %s through the %s entry" % (" ".join(words), tag)))

# ping: the function holds a unit-suffix parser at its start (K, k, M, m, P, p scale a number) and the command's option loop at 0x47020
SUFFIX = [(FZ + 0x1200 + 4 * i, s + b"\0") for i, s in enumerate((b"K", b"k", b"M", b"m", b"P", b"p", b"x", b""))]
for i in range(8):
    add(Scenario(name="h.ping_suffix.%d" % i, function=0x46F78, args=(FZ + 0x1300, FZ + 0x1310), ram=WIN, init=SUFFIX + [P(FZ + 0x1310, 7, 4)],
                 stubs={0x6E5FC: Stub(FZ + 0x1200 + 4 * i, 4)}, ret_bits=64, out=[(FZ + 0x1310, 8)], note="the unit suffix after a number scales it (1,024, 1,048,576 and so on); another character leaves it"))
PING_CASES = (("ping",), ("ping", "host"), ("ping", "-c", "3", "host"), ("ping", "-f", "host"), ("ping", "-i", "2", "host"), ("ping", "-s", "64", "host"),
              ("ping", "-c", "3", "-i", "5K", "host"), ("ping", "-x"), ("ping", "-c"), ("ping", "-v", "-c", "1", "10.0.0.1"))
PING_SALT = {2: 1}
PING_CALLEES = (0x46AFC, 0x46BA0, 0x46CF8, 0x46D3C, 0x4982C, 0x66408, 0x66E94, 0x672B0, 0x73960, 0x739A0, 0x73BE8, 0x771AC, 0x7BB44, 0x7D41C, 0x7EC48, 0x7F1B0)
for k, words in enumerate(PING_CASES):
    argv = [P(DIAG_ARGV + 8 * i, DIAG_STR + 16 * i) for i in range(len(words))] + [(DIAG_STR + 16 * i, w.encode() + b"\0") for i, w in enumerate(words)]
    rng = random.Random(0x47020 * 17 + k + 1000 * PING_SALT.get(k, 0))
    st = {c: Stub(rng.choice((0, 1, 2, 3, 5)), 4) for c in PING_CALLEES}
    st[0x6E5FC] = Stub(FZ + 0x1200 + 4 * (k % 8), 4)
    add(Scenario(name="h.ping.%d" % k, function=0x46F78, entry=0x47020, args=(len(words), DIAG_ARGV), ram=WIN, init=argv + SUFFIX, stubs=st, fill=k + 1 | 1 << 40,
                 budget=1_000_000, note="the option list %s" % " ".join(words)))

# the four routines of pk_q, in Rust
for i, (a, b) in enumerate(((0, 0), (1, 2), (2, 1), (M64, 0), (0, M64), (M64, M64 - 1), (0x8000000000000000, 0x7FFFFFFFFFFFFFFF), (0x7FFFFFFFFFFFFFFF, 0x8000000000000000),
                            (5, 5), (0xFFFFFFFF, 0x100000000), (0x100000000, 0xFFFFFFFF), (0xFFFFFFFF80000000, 0x80000000))):
    add(Scenario(name="h.max_signed.%d" % i, function=0x18EE8, args=(a, b), ret_bits=64, note="the larger of two signed 64-bit numbers, the second when they are equal"))
for i, v in enumerate((0, 1, 0xFFFFFFFF, 0x12345678)):
    add(Scenario(name="h.clear_word.%d" % i, function=0x49F2C, args=(FZ + 0x40,), ram=WIN, init=[P(FZ + 0x40, v, 4), P(FZ + 0x44, 0xFFFFFFFF, 4)], out=[(FZ + 0x38, 0x10)],
                 ret_bits=0, note="the word cleared, its neighbours kept"))
HREC = FZ + 0x3000
for fn, name, off in ((0x66C34, "word_68", 68), (0x66C60, "word_64", 64)):
    for i, v in enumerate((0, 1, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 0x1234ABCD)):
        add(Scenario(name="h.%s.%d" % (name, i), function=fn, ret_bits=64, ram=WIN,
                     init=[P(G7 + 24024, HREC), P(HREC + 64, v if off == 64 else 0x55555555, 4), P(HREC + 68, v if off == 68 else 0x66666666, 4)],
                     note="word %d of the record the global pointer names, sign-extended" % off))

# ---- group r (pk_r): leaf routines that were SGI's instructions, now Rust. The ones with a scenario in groups b and h are not repeated.
add(Scenario(name="r.nothing", function=0x7EC30, ret_bits=0, note="a routine that returns at once"))
for i, (t, idx) in enumerate(((0, 5), (FZ + 0x100, 0), (FZ + 0x100, 7), (FZ + 0x100, 0x1_0000_0003), (FZ + 0x100, 0xFFFFFFFF_00000002))):
    add(Scenario(name="r.table_byte.%d" % i, function=0x6160C, args=(t, idx), ram=WIN, init=[(FZ + 0x100, bytes(range(0x80, 0x90)))], ret_bits=64,
                 note="a byte of a table at an index taken as 32 bits, 0 for no table"))
for i, (byte, mask) in enumerate(((0, 0), (0, 0x12345678), (1, 0), (21, 0x1), (22, 0xFFFFFFFF), (31, 0x80000000), (0xFF, M64), (20, 0xFFFFFFFF00000000))):
    add(Scenario(name="r.set_slot_bit.%d" % i, function=0x72E50, args=(FZ + 0x100, FZ + 0x200, 0, mask), ram=WIN, init=[(FZ + 0x100 + 24, bytes([byte])), (FZ + 0x200, word(M64, 8))],
                 out=[(FZ + 0x1F8, 0x10)], ret_bits=0, note="bit (byte + 10) set in a 32-bit mask, the shift count taken modulo 32, stored as a word"))
for i, v in enumerate((0, 0xFFFFFFFF, 0xFFFFFFFF_FFFFFFFF, 0x1234_5678_9ABC_DEF0, 0xE000_0000, 0x1_0000_0000)):
    add(Scenario(name="r.swap_status.%d" % i, function=0x7D940, args=(v,), cp0={(12, 0): 0x34000FE1 ^ i}, ret_bits=64, note="Status read, then written with the argument"))
for i, v in enumerate((0, 0x0001_0000, 0x0002_0000, 0x0007_0000, 0x1234_5678, 0xFFFF_FFFF_FFFF_FFFF, 0xFFFF_FFFF_8000_0000, 0xE000_0000, 0x1C00_0000)):
    for fn, nm in ((0x7DFD0, "scache"), (0x7DFF0, "icache"), (0x7E014, "dcache")):
        add(Scenario(name="r.%s.%d" % (nm, i), function=fn, cp0={(16, 0): v}, ret_bits=64, note="a cache size from a field of Config"))
for i, v in enumerate((0, 1, 0x8000_0000_0000_0000, 0x1234_5678_9ABC_DEF0, M64)):
    add(Scenario(name="r.lladdr_read.%d" % i, function=0x7E924, cp0={(17, 0): v}, ret_bits=64, note="LLAddr read as a doubleword"))
    add(Scenario(name="r.lladdr_write.%d" % i, function=0x7E930, args=(v,), cp0={(17, 0): 5}, ret_bits=0, note="LLAddr written as a doubleword"))

REC = FZ + 0x100
GB = gl(0x11CA, -12984)
for i, v in enumerate((0, 1, 0x7FFF, 0x8000, 0xFFFF, 0x12345678, 0xFFFFFFFF)):
    add(Scenario(name="r.window_words.%d" % i, function=0x3EBD4, args=(REC,), ram=WIN, init=[P(REC + 104, v, 4)], ret_bits=0, note="four words derived from the word at +104, stored in SGI's order"))
seeded_pair("r.str_diff", 0x73960, 14, case=lambda r: two_strings(r))
for i, (idx, flag, other) in enumerate(((0, 0, 9), (0, 1, 9), (5, 1, 0xFE), (5, 3, 0), (7, 2, 4), (0x100, 1, 0x80), (0x1000, 0xFF, 0xAB))):
    add(Scenario(name="r.mapped_index.%d" % i, function=0xB494, args=(idx,), init=[(GB + idx + 18081, bytes([flag])), (GB + idx + 18338, bytes([other]))], ret_bits=64,
                 note="the flag's bit 0 picks the table's second byte, else the index comes back"))
LISTHEAD = 0xA800000000001018
for i, (head, keys, key) in enumerate(((0, (), 5), (1, (5,), 5), (1, (5,), 6), (1, (4, 5, 6), 6), (1, (4, 5, 6), 9), (1, (4, 5, 6, 7), 4), (1, (0,), 0))):
    nodes = [FZ + 0x100 + 0x100 * k for k in range(len(keys))]
    init = [P(LISTHEAD, nodes[0] if head else 0)]
    for k, (n, kv) in enumerate(zip(nodes, keys)):
        init += [P(n + 48, kv), P(n + 24, nodes[k + 1] if k + 1 < len(nodes) else 0)]
    add(Scenario(name="r.find_by_key.%d" % i, function=0xEADC, args=(key,), ram=WIN + PTRWIN, init=init, ret_bits=64, note="the first list entry whose key equals the argument"))
TABLE20 = gl(0x11CB, 20592) + 0x20BDC8
for i, idx in enumerate((0, 1, 7, 19, 20, 21, 1000, M64)):
    add(Scenario(name="r.table_entry_20.%d" % i, function=0x46CF8, args=(idx,), init=[P(TABLE20 + 8 * k, 0x1111000000000000 + k) for k in range(20)], ret_bits=64,
                 note="entry idx of a 20-entry table, 0 for an index past it"))
for i, v in enumerate((0, 1, 9, 10, 0x1234567, 0x1FFFFFFFFFFFFFFF, 0x2000000000000000, 0x7FFFFFFFFFFFFFFF, M64)):
    add(Scenario(name="r.counter_scaled.%d" % i, function=0x7EB6C, dev={COUNTER: v}, ret_bits=64, note="the counter shifted left 3 (bits lost) and divided by 10"))
for i, v in enumerate((0, 1, 2, 3, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 0x1_0000_0000, 0x1_0000_0001, 0x40000000, 0x3FFFFFFF, M64, 0x8000000000000000, 0x12345678)):
    add(Scenario(name="r.bit_index.%d" % i, function=0x47D80, args=(v,), ret_bits=64, note="31 minus the shifts that bring the top set bit into bit 31"))
for i, (x, v, off, val) in enumerate(((0, 0x100, 0x20, 0x1234), (1, 0x2000, 0x40, M64), (5, 0x8, 0xFFFFFFF0, 0xABC), (2, 0xFF_FFFF_FF00, 8, 7), (0x1F, 0x1_0000_0100, 0x10, 0), (0xFF, 0x80_0000_0000, 0x8, 5), (0x100, 0x1_00FF_FFFF_FF00, 0x20, 6))):
    hi = (x << 32) & M64
    base = (hi + ((-53 << 57) & M64)) & M64
    q = base | (v & 0xFF_FFFF_FFFF)
    dev = {(base | 0x2000) + 72: v, q + 16: off, (q + (off - (1 << 32) if off & 0x80000000 else off)) & M64: val}
    add(Scenario(name="r.node_table_word.%d" % i, function=0x513A0, args=(x,), dev=dev, ret_bits=64, note="two reads through node x's register block, the result tagged with x"))
for i, (rec, kind) in enumerate(((0, 0), (1, 3), (1, 2), (1, 0xFF), (1, 0))):
    add(Scenario(name="r.record_kind.%d" % i, function=0x6F6CC, ram=WIN, init=[P(G7 + 24024, REC if rec else 0), (REC + 112, bytes([kind]))], ret_bits=64,
                 note="1 when the record exists and its kind byte is 3"))

TAG = (-53 << 57) & M64                                       # the node register block's tag in bits 63 to 57 (a uncached window the node number selects)
MASK40 = 0xFF_FFFF_FFFF
for i, v in enumerate((0, 1, 2, 0x80, 0x8000_0000, 0xFFFF_FFFF, 0x1_0000_0000, 0x4000_0000_0000_0000, M64, 0x1_0000_0001, 0x100, 0x7FFF_FFFF)):
    add(Scenario(name="r.lowest_bit.%d" % i, function=0xD04, args=(v,), ret_bits=64, note="the lowest set bit's position, the scan through a sign-extended mask"))
T24 = gl(0x11CA, 19784) + 9960
for i, (flags, keys, key) in enumerate((((0,), (5,), 5), ((1, 0), (5, 6), 5), ((1, 0), (5, 6), 6), ((1, 1, 1, 0), (1, 2, 3, 4), 3), ((1, 1, 1, 0), (1, 2, 3, 4), 4),
                                         ((1, 1, 0), (0, 0, 0), 0), ((1, 1, 1, 1, 1, 0), (9, 8, 7, 6, 5, 4), 5))):
    init = []
    for k, (f, kv) in enumerate(zip(flags, keys)):
        init += [P(T24 + 24 * k, f, 4), P(T24 + 24 * k + 16, kv)]
    add(Scenario(name="r.table_has_key.%d" % i, function=0x2EDB0, args=(key,), init=init + [P(T24 + 24 * len(flags), 0, 4)], ret_bits=64, note="a table of 24-byte entries searched while the next entry's first word is set"))
G7B = gl(0x11CB, 20592)
for i, (n, hs) in enumerate(((0, ()), (1, (5,)), (3, (0, 31, 32)), (4, (1, 0xFFFF, 16, 8)), (-1, (3,)), (2, (0x8000, 31)), (5, (2, 4, 6, 8, 10)))):
    add(Scenario(name="r.entry_bit_mask.%d" % i, function=0x620A0, args=(FZ + 0x100,), ram=WIN, init=[P(G7B + 1328, n, 4)] + [P(G7B + 1368 + 32 * k, h, 2) for k, h in enumerate(hs)],
                 ret_bits=0, note="a mask of the entries' bit numbers, one bit each, stored at +16"))
CSIZE = gl(0x11F5, -13376)
for i, v in enumerate((0, 2, 256, 0x400, 0x1000, 0x2001)):
    add(Scenario(name="r.invalidate_cache.%d" % i, function=0x7E18C, init=[P(CSIZE, v, 4)], ret_bits=0, budget=400000,
                 note="a cache index invalidate per half line pair over half the size word, at least one pass"))
T7 = 0x9600000000001000
for i, (nodes, key) in enumerate((((0, 0), 0x41), ((0x41, 0), 0x41), ((0x40, 0x2000, 0x41, 0), 0x41), ((0x40, 0x2000, 0x40, 0), 0x41), ((0x40, 0x2000, 0x40, -0x2000 & 0xFFFFFFFF, ), 0x42),
                                  ((0x40, 0x2000, 0x40, 0x3000, 0x41, 0), 0x41))):
    dev, p, nxt = {}, T7, 0
    seq = list(nodes)
    # nodes lists (kind byte, link) pairs; the chain runs through uncached addresses the links make
    while seq:
        kind, link = seq[0], seq[1] if len(seq) > 1 else 0
        seq = seq[2:]
        dev[p + 5], dev[p] = kind, link
        p = TAG | (MASK40 & (link + (((p >> 32) & 0xFF) << 32)))
    add(Scenario(name="r.find_in_chain.%d" % i, function=0x7B520, args=(T7, key), dev=dev, ret_bits=64, note="a chain of records linked through the node-tagged form of a word, searched for a byte at +5"))
add(Scenario(name="r.find_in_chain.null", function=0x7B520, args=(0, 5), ret_bits=64, note="no start record"))
add(Scenario(name="r.find_in_chain.ram", function=0x7B520, args=(FZ + 0x100, 0x41), ram=WIN, init=[(FZ + 0x105, b"\x41")], ret_bits=64, note="the first record in memory matches"))
add(Scenario(name="r.find_in_chain.ram_link", function=0x7B520, args=(FZ + 0x100, 0x41), ram=WIN, init=[(FZ + 0x105, b"\x40"), P(FZ + 0x100, 0x10, 4)],
             dev={0x96_00FF_0000_0010 + 5: 0x41, 0x96_00FF_0000_0010: 0}, ret_bits=64, note="the link of an in-memory record leads to an uncached one"))
SL = FZ + 0x100
for i, (idx, cur, free) in enumerate(((0, 3, ()), (0, 3, (5,)), (1, 7, (1,)), (2, 6, (7, 1)), (0, 1, (2, 3)), (3, 0, (1, 2, 3, 4, 5, 6, 7)), (0, -1, (0,)), (1, 0xFFFFFFFE, (-1, 0)), (0, 5, (6, 7, 1, 2, 3, 4, 5)))):
    full = {s for s in range(-2, 9)} - set(free)
    init = [P(SL + 4 * idx + 128, cur & 0xFFFFFFFF, 4)] + [P(SL + (((s + 8 * idx) & M64) << 3) + 192, 0x1234 + s) for s in sorted(full)]
    add(Scenario(name="r.next_free_slot.%d" % i, function=0x1C830, args=(SL, idx), ram=WIN, init=init, ret_bits=64, note="the next free slot after the current one, wrapping from 7 to 1; none free comes back to 0"))
for i, (n, words) in enumerate(((0, b""), (4, b"\x11\x22\x33\x44"), (7, b"\x01\x02\x03\x04\x05\x06\x07\x08"), (16, bytes(range(1, 17))), (-4, b"\xAA" * 4), (-1, b"\xBB" * 4), (3, b"\xCC" * 4), (5, b"\x91\x92\x93\x94\x95\x96\x97\x98"), (11, bytes(range(0x30, 0x40))), (-8, b"\xDD" * 4))):
    add(Scenario(name="r.swap_words.%d" % i, function=0x1F6EC, args=(FZ + 0x100, n & M64), ram=WIN, init=[(FZ + 0x100, words + b"\xEE" * 4)], out=[(FZ + 0x100, 24)], ret_bits=0,
                 note="n / 4 words reversed in place (n as 32 bits, none for a count below 1)"))
G5 = gl(0x11EC, -12176)
for i, cur in enumerate((0, 1, M64)):
    add(Scenario(name="r.init_pointers.%d" % i, function=0x6F17C, init=[P(G5 + 20592, cur), P(gl(0x11CA, 19784) + 1216, 0x1122334455667788)], ret_bits=0,
                 note="one global copied to another, a third set only while it is 0"))
add(Scenario(name="r.clear_slot_pairs", function=0x738E8, fill=7, ret_bits=0, note="a word and 32 slots' pairs of doublewords cleared in SGI's order"))
for i, (x, v, a, w, val) in enumerate(((0, 0x100, 0x20, 0x13, 0x77), (1, 0x2000, 0x40, 0x20, 0x1234), (5, 0x8, 0x10, 0x0, M64 & 0xFFFFFFFF), (2, 0xFF_FFFF_FF00, 0x8, 0x21, 5), (3, 0, 0x30, -8 & 0xFFFFFFFF, 9),
                                         (0x1F, 0x1_0000_0100, 0x10, 0x7FFFFFF0, 0xABCD), (0xFF, 0x80_0000_0000, 0x4, 0x1, 0x11), (0x100, 0x1_00FF_FFFF_FF00, 0x8, 0x7, 0x22),
                                         (4, 0x10, 0xFFFFFFF8, 0x9, 0x33), (6, 0x40, 0x8, 0x8, 0x44), (7, 0x40, 0x8, 0xF, 0x55))):
    hi = (x << 32) & M64
    base = (TAG + hi) & M64
    q = base | (v & MASK40)
    a_signed = a - (1 << 32) if a & 0x80000000 else a
    rec = (q + a_signed) & M64
    w_signed = w - (1 << 32) if w & 0x80000000 else w
    size = (((w_signed + 7 + (1 << 31)) & 0xFFFFFFFF) - (1 << 31)) & ~7 & M64
    pt = TAG | (MASK40 & (hi + size + 16))
    add(Scenario(name="r.copy_section_word.%d" % i, function=0x763DC, args=(x,), dev={(base | 0x2000) + 72: v, q + 12: a, rec + 16: w, pt: val}, ret_bits=64,
                 note="a size read through a node's block rounds up to 8 and picks a word that is copied 8 bytes up"))
SLOT0 = G7B + 0x210000 - 12160
SLOT_CASES = ((((0, 0),) * 5, 7), (((1, 7),) + ((0, 0),) * 4, 7), (((1, 6), (1, 7)) + ((0, 0),) * 3, 7), (((0, 7), (0xFFFFFFFF, 7), (1, 7), (2, 8), (1, 9)), 7),
              (((1, 1), (1, 2), (1, 3), (1, 4), (1, 5)), 5), (((1, 1), (1, 2), (1, 3), (1, 4), (1, 5)), 6), (((1, 7),) * 5, 0x10007))
for i, (slots, tag) in enumerate(SLOT_CASES):
    init = []
    for k, (f, tg) in enumerate(slots):
        init += [P(SLOT0 + 16 * k, f, 4), P(SLOT0 + 16 * k + 4, tg, 2)]
    add(Scenario(name="r.find_slot_by_tag.%d" % i, function=0x49FB8, args=(tag,), init=init, ret_bits=64, note="the first of five slots in use with the halfword tag"))
for i, (t, idx) in enumerate(((0, 5), (FZ + 0x100, 3), (FZ + 0x100, 0x1_0000_0002))):
    add(Scenario(name="r.global_table_byte.%d" % i, function=0x749B4, args=(idx,), ram=WIN, init=[P(G7B + 120, t), (FZ + 0x100, bytes(range(1, 9)))], ret_bits=64, note="a byte of the table the globals point to"))

# ---- group s (pk_s): small callers rebuilt in Rust; the one callee is stubbed, so its four arguments and the result handed back are compared
WRAPS = {0x22E50: 0x1148, 0x2A130: 0x70450, 0x35FDC: 0x6C784, 0x6C144: 0x6C784, 0x6EFF4: 0x6D650, 0x13670: 0xEC4C, 0xEEBC: 0x55500, 0xEA7C: 0x771AC, 0x3F2D8: 0x3EC0C,
         0x792BC: 0x78224, 0xFB8: 0xF34, 0xB928: 0xB144, 0x2DCAC: 0x2DBCC, 0x7459C: 0x488C4, 0x73944: 0x488C4, 0x65444: 0x38568, 0x1C4E8: 0x749B4, 0x7BE04: 0x749B4}
for off, callee in WRAPS.items():
    seeded("s.fn_%05x" % off, off, 4, stubs=(callee,), ret_bits=64)
GROUP_S2 = (  # (function, callees, argument count, callee argument counts)
    (0x75B0C, (0x75780,), 4, {}), (0x30210, (0x1F7EC,), 4, {}), (0x4ECC0, (0x4DC5C,), 4, {}), (0x680BC, (0x7749C, 0x70E54), 4, {0x70E54: 1}),
    (0x62C80, (0x73654, 0x76500), 4, {0x73654: 1, 0x76500: 3}), (0x697C8, (0x6968C,), 5, {}), (0x52208, (0x7569C,), 1, {0x7569C: 3}),
    (0x48C1C, (0x73CB8,), 0, {0x73CB8: 3}), (0x634D8, (0x7749C, 0x63494), 4, {0x63494: 2}), (0x763AC, (0x7749C, 0x73204), 4, {0x73204: 2}))
for off, callees, nargs, arity in GROUP_S2:
    seeded("s.fn_%05x" % off, off, 8, args=lambda r, n=nargs, off=off: ((FZ + 0x100,) + tuple(r.choice(ARGPOOL) for _ in range(n - 1)) if off in (0x30210, 0x4ECC0) else tuple(r.choice(ARGPOOL) for _ in range(n))),
           stubs=callees, arity=arity, ram=WIN, ret_bits=64, out=[(FZ + 0x100, 0x80)] if off in (0x30210, 0x4ECC0) else None)
for off, rets in ((0x2C9CC, (0, 1, M64, 0x1234)), (0x4DC5C, (0, 1, M64, 0x1234))):
    for i, v in enumerate(rets):
        add(Scenario(name="s.fn_%05x.%d" % (off, i), function=off, args=(FZ + 0x100,), ram=WIN, init=[P(FZ + 0x100, FNPTR), P(FZ + 0x108, 0x5566 + i)], stubs={0x172A0: Stub(v, 4)}, ret_bits=64,
                     note="the hook the record names is called with the record's second word and fixed arguments, its answer returned"))
seeded("s.fn_448e0", 0x448E0, 5, args=lambda r: (FZ + 0x100, r.choice(ARGPOOL), r.choice(ARGPOOL), r.choice(ARGPOOL)), stubs=(0x4F814,), ret_bits=64, ram=WIN,
       init=lambda r: [P(FZ + 0x100 + 34, r.choice((0, 1, 0x7FFF, 0x8000, 0xFFFF, 0xFFFE)), 2)])

# The Rust routines are the ones whose bytes differ from SGI's; these are the ones that must keep the event order.
MUTATION_FUNCTIONS = (0x2B0, 0x7E8CC, 0x7EBA8)
MUTATION_SCENARIOS = [s for s in ALL if s.function in MUTATION_FUNCTIONS]
