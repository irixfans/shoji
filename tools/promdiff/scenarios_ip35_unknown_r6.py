"""Package ip35-unknown-r6 of the IP35 PROM rebuild: sixteen routines of no common family, now in their subsystems: the IOC3
keyboard and mouse port's flush, write, register test and device identification (ip35/prom/src/ioc3.rs), a UART set-up, a
baud rate check and the default baud rate (uart.rs), a console string call (console.rs), the brick bus to widget table
(xtalk.rs), the crossbar and device diagnostic commands (diag.rs), and the CPU clock report, the error dump with a fixed
table and three empty callbacks (unknown.rs).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees
are stubs; locals live at different stack addresses on the two sides, so a stack address is logged as "stk".
"""
import struct

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, COUNTER, DIVIDER, M64, RAM, dword, ticking, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def norm(m, a):
    return tuple("stk" if STACK_TOP - STACK_SIZE <= x <= STACK_TOP else x for x in a)


def view(n):
    return lambda m, a: norm(m, a[:n])


def sx32(v):
    v &= 0xFFFFFFFF
    return v | 0xFFFFFFFF00000000 if v >> 31 else v


def text_view(m, a):
    """A print whose format has no conversions leaves the registers after it as they were, so only its format is logged; the pair of values is kept."""
    return a[:3] if a[0] == 0xC00000001FC87858 + 80 else a[:1]


DELAY = {0x6B79C: Stub(ret=0, args=1)}
IOC3 = 0x9200_0000_0080_0000
CSR, KRD, MRD, KWD, MWD = IOC3 + 156, IOC3 + 160, IOC3 + 164, IOC3 + 168, IOC3 + 172

# ---- 0xc2b4, 0xc2d0: flush the read word, write the write word
for mouse in (0, 1, 2, M64, 1 << 32):
    add(Scenario(name="ioc3.flush_read_word.%x" % (mouse & 0xFFFF), function=0xC2B4, args=(IOC3, mouse), dev={KRD: 0x80000041, MRD: 0x20000011}, ret_bits=0,
                 note="the device's read word is read once and dropped"))
    for v in (0xFF, 0xF4, 0x1_2345_6789):
        add(Scenario(name="ioc3.write_data.%x.%x" % (mouse & 0xFFFF, v & 0xFFFF), function=0xC2D0, args=(IOC3, mouse, v), ret_bits=0,
                     note="the low 32 bits of the value to the device's write word"))


# ---- 0xc2ec: the control word register test
def csr_device(corrupt_at=None, corrupt_xor=0, drop_nonlisted=False):
    """The control word keeps what was written, except that the `corrupt_at`th write reads back with `corrupt_xor` flipped."""
    def on_write(m, a, w, v):
        n = m.state.get("writes", 0)
        m.state["writes"] = n + 1
        m.state["csr"] = (v ^ corrupt_xor) if n == corrupt_at else v
    def read(m, a, w):
        return m.state.get("csr", 0)
    return read, on_write


MASK = 0xFC3CC0
CASES = [("ok", None, 0), ("first", 0, 0x40), ("second", 1, 0x80000), ("mid", 3, 0x10000), ("last", 7, 0x4000), ("last_bit", 6, 0x800000),
         ("unlisted_bit", 4, 0x1), ("unlisted_high", 2, 0x80000000)]
for tag, at, x in CASES:
    for verbose in (0, 1, 2, 3, M64):
        read, on_write = csr_device(at, x)
        add(Scenario(name="ioc3.test_control_register.%s.%x" % (tag, verbose & 0xFF), function=0xC2EC, args=(IOC3, verbose), dev={CSR: read}, on_dev_write=on_write,
                     stubs={0x680CC: Stub(ret=0, args=3, view=text_view)},
                     note="eight patterns written to the control word and read back under the mask; the heading and expected and actual values when bit 0 of the flag is set"))

# ---- 0xc084: what is on the port
KB_ACK = 0x80000000 | (0xFA << 16)


def reply(*bytes_):
    """A read word with the valid bit and the byte of position 0, 1 or 2 given (None leaves the position empty)."""
    w = 0
    for pos, b in enumerate(bytes_):
        if b is not None:
            w |= (0x80000000 >> pos) | (b << (16 - 8 * pos))
    return sx32(w)


IDENT = [
    ("keyboard", [reply(0xFA, 0xAB, 0x83)], [reply(0xFA, 0xAB, 0x83)]),
    ("keyboard_split", [reply(0xFA, 0xAB)], [reply(None, None, 0x83)]),
    ("keyboard_two", [reply(0xFA, 0xAB)], [reply(0xFA, 0xAB, 0x83)]),
    ("keyboard_47", [reply(0xFA, 0x47, 0x53)], [reply(0xFA, 0x47, 0x53)]),
    ("keyboard_47_split", [reply(0xFA)], [reply(0x47, 0x53)]),
    ("mouse", [reply(0xFA, 0x00)], [reply(0xFA, 0x00)]),
    ("mouse_late", [reply(0xFA)], [reply(0x00)]),
    ("mouse_no_ack", [reply(0x00)], [reply(0x00)]),
    ("nothing", [0], [0]),
    ("nothing_ack", [reply(0xFA)], [0]),
    ("ack_ab_only", [reply(0xFA, 0xAB)], [reply(0xFA, 0xAB)]),
    ("error_bit", [sx32(0x80000000 | 0x04000000 | (0xFA << 16))], [0]),
    ("wrong_83", [reply(0x83, 0xAB, 0xFA)], [reply(0x83)]),
    ("ab_after_83", [reply(0xFA, 0x83, 0xAB)], [reply(0xFA, 0x83, 0xAB)]),
    ("second_try", [0], [0, reply(0xFA, 0x00)]),
]
for tag, first, later in IDENT:
    for mouse in (0, 1):
        add(Scenario(name="ioc3.identify_device.%s.%d" % (tag, mouse), function=0xC084, args=(IOC3, mouse),
                     stubs={0xC2B4: Stub(ret=0, args=2), 0x6978: Stub(ret=first + [0] * 3, args=3), 0x695C: Stub(ret=later + [0] * 3, args=2), **DELAY},
                     note="flush and the read-ID command, then the table of byte positions sorts the reply; up to three tries"))

# ---- 0xcfa8: the UART set-up at a register block
UART = 0x9000_0000_3000_0080
BAUDS = (9600, 115200, 38400, 1, 0x0800_0000, (1 << 40) + 9600, 3_000_000, 57600)
for i, baud in enumerate(BAUDS):
    for tag, lsr, clock in (("ready", [0x40], [100]), ("late", [0, 0, 0x40], [100, 200, 300]), ("timeout", [0], [100, 200, 100_200, 100_300]),
                            ("edge", [0, 0], [100, 100_100, 100_100, 100_100])):
        add(Scenario(name="uart.init_uart_at.%d.%s" % (i, tag), function=0xCFA8, args=(UART, baud), dev={UART + 40: lsr}, ret_bits=0,
                     stubs={0x6B73C: Stub(ret=clock + [200_000], args=0), 0x40E0: Stub(ret=0, args=1)},
                     note="wait up to 100 ms for line status bit 6, then the divisor, line control, modem control, interrupt and FIFO writes, a count between"))

# ---- 0xd0c0, 0xd110: the baud rate list and the default
for i, rate in enumerate((300, 1200, 2400, 9600, 19200, 38400, 57600, 115200, 0, 1, 299, 301, 4800, 230400, (1 << 32) + 9600, M64, 0xFFFFFFFF, sx32(0x12C))):
    add(Scenario(name="uart.baud_rate_listed.%d" % i, function=0xD0C0, args=(rate,), note="1 for one of the eight words of the table, else 0"))
add(Scenario(name="uart.default_baud_rate", function=0xD110, note="57600"))

# ---- 0xd6d0: a string to the current port
for i, (port, s, r) in enumerate([(0x1234, BUF, 0), (0x9000, 0, 0), (M64, 0x1_0000_0000, M64), (5, 77, 1)]):
    add(Scenario(name="console.put_string_to_current_port.%d" % i, function=0xD6D0, args=(s,),
                 stubs={0x3AD4: Stub(ret=port, args=0), 0xD650: Stub(ret=r, args=2)},
                 note="0xd650 on the port $f5 holds, and its result"))

# ---- 0xdacc, 0xdad4, 0xdadc: callbacks that do nothing
for off in (0xDACC, 0xDAD4, 0xDADC):
    add(Scenario(name="unknown.noop_hook.%x" % off, function=off, args=(1, 2, 3), ret_bits=0, note="returns at once"))

# ---- 0xdd0c: the processor clock report
for i, (field, start, count, other) in enumerate([(0x3FF, 1000, 0x0F00_0000, 0), (0, 5, 0xC8000000, 7), (0x80, 0, 0x7FFF_FFFF, 1), (0x10, M64 - 5, 0x1_2345_6780, 2), (0x200, 9, 0, 3)]):
    ticks = ticking(start, 1 << 20)
    add(Scenario(name="unknown.print_cpu_clock.%d" % i, function=0xDD0C, ret_bits=0, budget=3_000_000,
                 dev={DIVIDER: field << 4 | other << 16, COUNTER: ticks},
                 stubs={0x3D68: Stub(ret=0, args=2), 0x3C40: Stub(ret=count, args=1), 0x680CC: Stub(ret=0, args=2)},
                 note="Count zeroed, the real-time counter waited out for 1e9 over ten times the divider field plus ten, then twice Count over a million printed"))

# ---- 0xf640: the widget number of a brick's bus
for brick in (114, 113, 112, 0, M64):
    for bus in (0, 1, 2, 3, 4, 5, 6, 7, M64, sx32(0xFFFFFFFE)):
        add(Scenario(name="xtalk.bus_widget.%x.%x" % (brick & 0xFFFF, bus & 0xFFFF), function=0xF640, args=(brick, bus), stubs={0x67D4C: Stub(ret=0, args=3)},
                     note="both arguments printed, then the table of buses of the two brick letters"))

# ---- 0xf754, 0xfdfc: the diagnostic commands
ID = 0x9000_0000_1400_0000
ARGS = BUF + 0x1000
FLAG = BUF + 0x2000


def parse(mode=None, slot=None, bank=None, cpu=None, ok=1):
    """0xfb58: stores the options it is given through the pointers, and says whether they parsed."""
    def f(m, a):
        for p, v in zip(a[2:6], (mode, slot, bank, cpu)):
            if p and v is not None:
                m.model.write(p, word(v) if p != a[3] else struct.pack(">H", v & 0xFFFF))
        return ok
    return f


def seen(m, a):
    """A parse stub's call as the rebuild and SGI's code both make it: the count and the defaults it was given."""
    d = [struct.unpack(">I", bytes(m.model.read(p, 4)))[0] if p else None for p in (a[2], a[4], a[5])]
    s = struct.unpack(">H", bytes(m.model.read(a[3], 2)))[0] if a[3] else None
    return (a[0], a[1], tuple(x for x in d), s, tuple(1 if x else 0 for x in a[2:6]))


for i, (mode, slot, bank, cpu, ok) in enumerate([(None, None, None, None, 1), (3, 5, 2, 1, 1), (4, 0x123, 6, 3, 1), (0x41, 0xFFFF, 0, 0, 1), (1, 2, 3, 4, 0), (4, 1, 1, 1, 1)]):
    add(Scenario(name="diag.xbow_diagnostic_command.%d" % i, function=0xFDFC, args=(ARGS, 3 + i), ret_bits=0,
                 stubs={0x6B5D0: Stub(ret=0x1F + i, args=0), 0xFB58: Stub(ret=parse(mode, slot, None, None, ok), args=6, view=lambda m, a: seen(m, a)[:2] + seen(m, a)[3:]),
                        0x4BE6C: Stub(ret=0, args=2)},
                 note="the options parsed with the local node as the slot; on success the crossbar diagnostic on that node's block with bit 6 of the mode set"))

TARGETS = {4: 0x2B9FC, 5: 0x4247C, 6: 0x4CA98, 7: 0x46FA0, 8: 0x2B0D4, 9: 0xC540}
n = 0
for kind in (4, 5, 6, 7, 8, 9, 3, 10, 15, 0):
    for idv, loc, flagged, cpuok, mode, slot, bank, cpu, ok in [
            (0x8000, 0, 1, 0, 3, 5, 2, 1, 1), (0x4000, 0, 1, 0, 4, 0x103, 6, 2, 1), (0x1000, 0, 1, 0, 0, 7, 0, 0, 1), (0x1000, 0, 0, 0, 4, 8, 3, 3, 1),
            (0x1000, 1, 1, 1, 1, 9, 4, 4, 1), (0x0, 0, 1, 1, 0x41, 0xFFFF, 5, 5, 1), (0x9000, 0, 1, 0, 4, 1, 1, 1, 0), (0x2000, 1, 0, 0, None, None, None, None, 1)]:
        stubs = {0x6B5D0: Stub(ret=0x21 + n, args=0), 0x68BA0: Stub(ret=loc, args=1), 0x2C7C0: Stub(ret=flagged, args=1),
                 0xF640: Stub(ret=lambda m, a: {1: 9, 2: 8, 3: 15, 4: 14, 5: 12, 6: 13}.get(a[1], M64), args=2),
                 0xFB58: Stub(ret=parse(mode, slot, bank, cpu, ok), args=6, view=lambda m, a: (a[0], a[1], tuple(1 if x else 0 for x in a[2:6]))),
                 **{t: Stub(ret=0, args=4) for t in TARGETS.values()}, 0x680CC: Stub(ret=0, args=1)}
        # the flag word the serial DMA test looks at: set for some, clear for others
        for dma in (1, 0) if kind == 7 else (1,):
            add(Scenario(name="diag.run_device_diagnostic.%d.%d.%d" % (kind, n, dma), function=0xF754, args=(ARGS, (kind << 4) | (n % 5 + 1)), ret_bits=0, ram=RAM,
                         init=[(ARGS + 8, dword(FLAG)), (FLAG, word(dma))], dev={ID: idv}, stubs=stubs,
                         note="the serial DMA test refused on a zero flag; the defaults for bank and processor; the options; the kind picks the diagnostic and its arguments"))
        n += 1

# ---- 0x11dc8: the error dump with the print routine
for i, (node, level) in enumerate([(0, 0), (1, 2), (M64, 16), (0x1234_5678_9ABC, 1 << 40)]):
    add(Scenario(name="unknown.walk_error_nodes_printing.%d" % i, function=0x11DC8, args=(node, level), ret_bits=0, ram=RAM,
                 stubs={0x119CC: Stub(ret=0, args=3, view=lambda m, a: (a[0], a[1], struct.unpack(">QII", bytes(m.model.read(a[2], 16)))))},
                 note="0x119cc with the two arguments and the record: the print routine 0x680cc, a zero word and a one word"))
