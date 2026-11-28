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


def seeded(name, function, count, args=None, stubs=(), stops=(), regs=None, budget=300000, ram=(), init=None, entry=0, ret_bits=64):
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
                     dev_default=dev, stubs=st, regs=(regs(rng) if callable(regs) else regs) or {}, ret_bits=ret_bits, budget=budget, entry=entry,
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

# The Rust routines are the ones whose bytes differ from SGI's; these are the ones that must keep the event order.
MUTATION_FUNCTIONS = (0x2B0, 0x7E8CC, 0x7EBA8)
MUTATION_SCENARIOS = [s for s in ALL if s.function in MUTATION_FUNCTIONS]
