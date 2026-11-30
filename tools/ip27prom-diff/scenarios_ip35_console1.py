"""Package console-1 of the IP35 PROM rebuild: the console routines in ip35/prom/src/console.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Every callee is a stub; its arguments, the memory the routine leaves and its return value are what is compared.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, mix

POOL = 0xC000_0000_1FC7_6FA8        # the text pool most routines name by the global pointer table
POOL_A = 0xC000_0000_1FC6_EFA8      # the pool the lui-formed addresses name
TABLE = 0xC000_0000_1FC8_A958       # the PROM's data table
TEXT = BUF + 0x4000
COUNT = BUF + 0x5000
OUT = BUF + 0x5100
LINE = BUF + 0x5200


def ptr(off):
    return 0xC000_0000_1FC0_0000 + off


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# the global pointer table slots these routines read
SLOTS = {-31608: POOL, -31496: POOL, -31480: TABLE, -32680: 0x9200000001800000, -32424: 0x9200000001000000, -31400: POOL,
         -31376: POOL_A, -30376: POOL_A}
# the routines SGI's code calls through the table, which the rebuilt code calls by name
SLOTS.update({-31280: ptr(0x3D28C), -31392: ptr(0x680CC), -30496: ptr(0x3CA6C), -30440: ptr(0x3CCB0), -30400: ptr(0x3CEFC)})
GP_INIT = [(GP + k, dword(v)) for k, v in SLOTS.items()]
BASE = dict(ram=RAM, regs={"gp": GP}, init=GP_INIT)

ARGS = {POOL + 12464: 2, POOL + 11448: 2, POOL + 10784: 2, POOL + 10840: 2, POOL + 10904: 2, POOL + 10888: 3, POOL + 21704: 2,
        POOL + 7152: 1, POOL + 7224: 6, POOL + 6560: 1, POOL + 6584: 1, POOL + 992: 2, POOL + 1000: 2, POOL + 1008: 2,
        POOL + 1016: 2, POOL_A + 23976: 1}


def print_view(m, a):
    """The text pointer and the arguments its conversions take; SGI's call leaves stale values in the registers a text does not read."""
    return a[:ARGS.get(a[0], 1)]


def sprint_view(m, a):
    return a[:{POOL_A + 17816: 4, POOL_A + 17832: 3, POOL_A + 17840: 3}.get(a[1], 2)]


def one(m, a):
    return a[:1]


# ---- 0x63dc: the address folded to its alias, named by 0x18ac0
def namer(name, offset):
    def f(m, a):
        m.model.write(a[1], dword(offset))
        return name
    return f


for i, (addr, name, offset) in enumerate([
        (0x80001234, 0, 0), (0xFFFFFFFFBFC01234, 0x1111, 0), (0xFFFFFFFFBFC00000, 0x2222, 0x40), (0xFFFFFFFFBFCFFFFF, 0, 0x99),
        (0xFFFFFFFFBFD00000, 0x3333, 0x8), (0xFFFFFFFFBFBFFFFF, 0x4444, 0), (0xC000000000100000, 0x5555, 0x7FFF), (0, 0, 0),
        (0xBFC01234, 0x6666, 3), (0xFFFFFFFFBFC7FFFF, 0, 0), (M64, 0x7777, 0x2000), (0x1_BFC00000, 0x8888, 1)]):
    add(Scenario(name="console.format_address.%d" % i, function=0x63DC, args=(addr, TEXT), ram=RAM,
                 stubs={0x18AC0: Stub(ret=namer(name, offset), args=2, view=lambda m, a: a[:1]),
                        0x675F4: Stub(ret=0x1000 + i, args=4, view=sprint_view)},
                 note="an address in the boot PROM's window folded to the mapped alias; the text is the name and offset, the name, or the address"))

# ---- 0xd650: a string to the port, a character at a time
for i, (s, fails) in enumerate([(b"hello", None), (b"hello", 2), (b"x", 0), (b"", None), (b"\xff\x80\x01", None), (b"abcdef", 5), (None, None), (None, 3)]):
    ret = [0] * 8 if fails is None else [0] * fails + [M64]
    add(Scenario(name="console.put_string_to_port.%d" % i, function=0xD650, args=(0x1234 + i, TEXT if s is not None else 0), ret_bits=64,
                 init=GP_INIT + ([(TEXT, s + b"\0")] if s is not None else []), ram=RAM, regs={"gp": GP},
                 stubs={0xD3B4: Stub(ret=ret, args=2)},
                 note="each byte through 0xd3b4 until the zero byte; a negative answer ends it with -1; no text is the default text"))

# ---- 0x16354
for i in range(2):
    add(Scenario(name="console.print_banner.%d" % i, function=0x16354, stubs={0x680CC: Stub(ret=0x77 + i, args=2, view=print_view)},
                 note="the banner text with the doubleword at +8 of the data table"))

# ---- 0x18ac0: the symbol that covers an address
def finder(result, start, name=0x5A5A5A):
    def f(m, a):
        if result == -1:
            return M64
        m.model.write(a[0], dword(name))
        m.model.write(a[0] + 8, dword(start))
        return result
    return f


for i, (addr, start, result) in enumerate([
        (0x1000, 0xF00, 0), (0x1000, 0x1000, 0), (0x3000, 0x1000, 0), (0x3001, 0x1000, 0), (0x1000, 0x2000, 0), (5, 0, 0),
        (0x1000, 0, -1), (M64, M64 - 8192, 0), (M64, M64 - 8193, 0), (0x8000_0000_0000_0000, 0x7FFF_FFFF_FFFF_FFFF, 0),
        (0x2000, 0xFFF, 3), (0x1000, 0x1000, 7)]):
    add(Scenario(name="console.symbol_for_address.%d" % i, function=0x18AC0, args=(addr, OUT), ram=RAM,
                 init=[(OUT, dword(0xDEADBEEF))], out=[(OUT, 8)],
                 stubs={0x1A684: Stub(ret=finder(result, start), args=1, view=lambda m, a: (int.from_bytes(m.model.read(a[0] + 8, 8), "big"),))},
                 note="the name is given and the distance stored only when the lookup succeeds and the address is at most 8192 past the start"))

# ---- 0x1adec: set or show the partition id
for i, (setf, value) in enumerate([(1, 5), (1, 0), (1, 0x12345), (1, 0x80000000), (1, 0xFFFFFFFF), (1, (1 << 40) + 3), (1, M64), (0, 0), (0, 9), (0, M64),
                                   (M64, 1), (1 << 40, 2)]):
    add(Scenario(name="console.partition_id_command.%d" % i, function=0x1ADEC, args=(0xD0D0 + i, setf),
                 stubs={0x3D28C: Stub(ret=value, args=1), 0x3AD4: Stub(ret=0xAA00 + i, args=0), 0x5358C: Stub(ret=0x55 + i, args=2),
                        0x5E784: Stub(ret=value, args=1), 0x680CC: Stub(ret=0x99 + i, args=2, view=print_view)},
                 note="a set flag takes the value off the stack and sets the node's id as 32 bits; else the node's id is printed"))


# ---- 0x1b71c: the controller NVRAM command
def nvram_stubs(pops, read_bytes=(0x11,), lines=(), read_fail=None, write_fail=None, parsed=0x42):
    def pop(m, a):
        n = m.state.get("pop", 0)
        m.state["pop"] = n + 1
        return pops[min(n, len(pops) - 1)]

    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n == read_fail:
            return M64 - 2
        m.model.write(a[2], bytes([read_bytes[min(n, len(read_bytes) - 1)]]))
        return 0

    def write(m, a):
        n = m.state.get("wr", 0)
        m.state["wr"] = n + 1
        return M64 - 4 if n == write_fail else 0

    def line(m, a):
        n = m.state.get("ln", 0)
        m.state["ln"] = n + 1
        if n >= len(lines):
            return 0
        m.model.write(a[0], lines[n] + b"\0")
        return 1

    return {0x3D28C: Stub(ret=pop, args=1), 0x3AD4: Stub(ret=0x4100, args=0),
            0x1B714: Stub(ret=read, args=4, view=lambda m, a: (a[0], a[1], a[3])),
            0x1B4BC: Stub(ret=write, args=4, view=lambda m, a: (a[0], a[1], m.model.read(a[2], 1)[0], a[3])),
            0x1B4D8: Stub(ret=0x7E57, args=1), 0x43968: Stub(ret=line, args=2, view=lambda m, a: (a[1],)),
            0x683B8: Stub(ret=parsed, args=3, view=lambda m, a: (a[1], a[2], m.model.read(a[0], 4))),
            0x680CC: Stub(ret=0, args=3, view=print_view)}


NV = dict(ram=RAM, ret_bits=0)
CASES = [
    ("edit.blank", 0, [0x10], dict(read_bytes=(1, 2, 3), lines=(b"", b"", b"", b"x"))),
    ("edit.mode1", 1, [0x10], dict(read_bytes=(1, 2, 3), lines=(b"", b"zz"))),
    ("edit.value", 0, [0x20], dict(lines=(b"12", b"34", b"", b"ab", b"q"), parsed=0x1FF)),
    ("edit.chars_ok", 0, [0x30], dict(lines=(b"0", b"9", b"a", b"f", b"A", b"F", b"x"))),
    ("edit.slash", 0, [0x30], dict(lines=(b"/",))),
    ("edit.colon", 0, [0x30], dict(lines=(b":",))),
    ("edit.at", 0, [0x30], dict(lines=(b"@",))),
    ("edit.backtick", 0, [0x30], dict(lines=(b"`",))),
    ("edit.g", 0, [0x30], dict(lines=(b"g",))),
    ("edit.G", 0, [0x30], dict(lines=(b"G",))),
    ("edit.no_line", 0, [0x30], dict(lines=())),
    ("edit.range_first", 0, [0x800], dict()),
    ("edit.range_big", 1, [1 << 40], dict()),
    ("edit.range_after", 0, [0x7FE], dict(lines=(b"", b"", b""))),
    ("edit.read_error", 0, [0x40], dict(read_fail=0)),
    ("edit.read_error_later", 0, [0x40], dict(lines=(b"", b""), read_fail=2)),
    ("edit.write_error", 0, [0x50], dict(lines=(b"1", b"2"), write_fail=1)),
    ("fill.one", 2, [0x5A, 0x100], dict()),
    ("fill.high_value", 2, [0x1AB, 0x100], dict()),
    ("fill.count", 3, [4, 0x77, 0x200], dict()),
    ("fill.count_zero", 3, [0, 0x77, 0x200], dict()),
    ("fill.count_wide", 3, [(1 << 33) + 2, 0x77, 0x7F0], dict()),
    ("fill.count_max", 3, [M64, 0x77, 0x7FE], dict()),
    ("fill.range_end", 3, [5, 0x66, 0x7FE], dict()),
    ("fill.range_first", 2, [0x66, 0x900], dict()),
    ("fill.range_wide", 2, [0x66, 1 << 63], dict()),
    ("fill.write_error", 3, [6, 0x66, 0x10], dict(write_fail=2)),
    ("fill.last", 3, [1, 0x66, 0x7FF], dict()),
]
for name, mode, pops, kw in CASES:
    add(Scenario(name="console.modify_controller_nvram.%s" % name, function=0x1B71C, args=(0xD1D0, mode), stubs=nvram_stubs(pops, **kw),
                 note="the values popped (count, byte, address), then the interactive edit or the fill, with its range and controller errors", **NV))

# ---- 0x23368
for i, msg in enumerate((0, 0x1234, M64, POOL + 40)):
    add(Scenario(name="console.print_route_error.%d" % i, function=0x23368, args=(msg,), stubs={0x680CC: Stub(ret=0x31 + i, args=2, view=print_view)}, **BASE,
                 note="the route error text with the message"))

# ---- 0x289a4
for i, (remote, node) in enumerate([(0, 0), (1, 0), (1, 1), (1, 0x7F), (1, 0x8000), (1, 0xFFFF), (1, 0x12345), (1, M64), (M64, 5), (1 << 40, 3)]):
    add(Scenario(name="console.print_crb_table.%d" % i, function=0x289A4, args=(0xD2D0, remote), **BASE,
                 dev_default=lambda m, a, w, s=i: mix(s, a, w),
                 stubs={0x3D28C: Stub(ret=node, args=1), 0x680CC: Stub(ret=0x6000, args=6, view=print_view)},
                 note="the heading, then 15 rows of four doublewords read from the node's window; the node is popped only when the flag is set"))

# ---- 0x29498
for i, readable in enumerate((0, 1, 5, M64)):
    add(Scenario(name="console.switch_console_to_elsc.%d" % i, function=0x29498, **BASE,
                 stubs={0x29474: Stub(ret=readable, args=0), 0x680CC: Stub(ret=0x61, args=1, view=print_view), 0x697BC: Stub(ret=0, args=1),
                        0x3C9AC: Stub(ret=0x62, args=1)},
                 note="a readable revision switches the console port to the controller's record and ends the line; else one text"))

# ---- 0x3bd7c: a popped value in four bases (any other base printed from a format word SGI never set; not compared)
for i, (base, value) in enumerate([(16, 0x1234), (10, M64), (8, 0x40), (2, 5), (16, 0), (10, 1 << 63), (8, M64), (2, 0)]):
    add(Scenario(name="console.print_popped_value.%d" % i, function=0x3BD7C, args=(0xD3D0, base), **BASE,
                 stubs={0x3D28C: Stub(ret=value, args=1), 0x680CC: Stub(ret=0x63 + i, args=2, view=print_view)},
                 note="the text for the base and the value popped off the stack"))

# ---- 0x3cb2c, 0x3cd74, 0x3d080: a string to a character routine
for fn, callee, label in ((0x3CB2C, 0x3CA6C, "put_string_uart"), (0x3CD74, 0x3CCB0, "put_string_uart_b"), (0x3D080, 0x3CEFC, "put_string_slice_console")):
    for i, (s, ret) in enumerate([(b"hello", [0]), (b"hello", [0, 0, M64]), (b"x", [M64]), (b"", [0]), (b"\xff\x80\x01", [0, 5, 1 << 63]), (b"abcdef", [1, 2, 3, 4, 5, 6]),
                                  (None, [0]), (None, [0, 0, M64 - 4])]):
        add(Scenario(name="console.%s.%d" % (label, i), function=fn, args=(TEXT if s is not None else 0,), ram=RAM, regs={"gp": GP},
                     init=GP_INIT + ([(TEXT, s + b"\0")] if s is not None else []), stubs={callee: Stub(ret=ret, args=1)},
                     note="each byte to the character routine until the zero byte; a negative answer ends it with -1; no text is the default text"))

# ---- 0x3d304: the --More-- pager
PAGER = [
    (4, 5, [13]), (4, 5, [10]), (4, 5, [113]), (4, 5, [81]), (4, 5, [32]), (4, 5, [3]), (4, 5, [65, 0, 13]), (4, 5, [1, 2, 3]),
    (0, 5, []), (5, 5, []), (4, 4, []), (0x7FFFFFFF, 0xFFFFFFFF80000000, [32]), (0x7FFFFFFF, 0x80000000, []), (0xFFFFFFFF, 0, [10]),
    (0xFFFFFFFF, M64, [13]), (0, 1, [113, 0]), (9, 10, [7, 8, 9, 99, 32]), (0x80000000, 0x80000001, []),
]
for i, (count, limit, keys) in enumerate(PAGER):
    add(Scenario(name="console.page_output.%d" % i, function=0x3D304, args=(COUNT, limit), ram=RAM, regs={"gp": GP},
                 init=GP_INIT + [(COUNT, struct.pack(">I", count))], out=[(COUNT, 8)],
                 stubs={0x680CC: Stub(ret=0, args=1), 0x43C78: Stub(ret=keys or [0], args=0), 0x3C9AC: Stub(ret=0, args=1)},
                 note="the count moves on; at the limit the prompt waits for a key; q, Q and Control-C stop, Return and Line feed allow one more line, space a full page"))
