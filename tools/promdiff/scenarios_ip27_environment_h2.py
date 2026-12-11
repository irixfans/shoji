"""Scenarios for 0x55220, the CPU and memory-bank disable change: each setting name, temporary or permanent, enable or disable, a value
missing, empty or listed, and the stored mask readable or not. Callees are stubs; the strings the function prints come from SGI's data."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios import cstr
from scenarios_bc import strchr_stub
from scenarios_nw06 import scripted

NAME = FZ + 0x100
VALUE = FZ + 0x200
REASON = FZ + 0x300
FLAG = 0x9000000010000090       # the word gp-30880 points at: nonzero on an Origin 200
NEG = M64


def text_at(m, addr, n=64):
    out = b""
    while len(out) < n:
        c = m.model.read(addr + len(out), 1)
        if c == b"\0":
            break
        out += c
    return out.decode("latin-1")


def strcmp_stub(m, a):
    x, y = text_at(m, a[0]), text_at(m, a[1])
    return 0 if x == y else (1 if x > y else NEG)


def copy_stub(m, a):
    m.model.write(a[0], text_at(m, a[1]).encode("latin-1") + b"\0")
    return a[0]


def decimal_stub(m, a):
    t = text_at(m, a[0])
    return int(t) & M64 if t.lstrip("-").isdigit() else 0


def sprintf_stub(m, a):
    m.model.write(a[0], b"n%d\0" % (a[2] & 0xFFFF))
    return 1


def label_stub(m, a):
    m.model.write(a[1], b"slot%d\0" % (a[0] & 0xFF))
    return 0


def line_view(m, a):
    """The change line's arguments: the format, counter, module and the texts, then the three stacked words (kind, setting, reason)."""
    sp = m.r(29)
    stacked = [int.from_bytes(bytes(m.model.read(sp + 8 * i, 8)), "big") for i in range(3)]
    return (a[0], a[1], text_at(m, a[2]), a[3], a[4], text_at(m, a[5]), text_at(m, a[6]), text_at(m, a[7]),
            text_at(m, stacked[0]), text_at(m, stacked[1]), stacked[2])


def lookup_draw(r):
    """0x58b60: a number or a list of bank digits; a failure now and then."""
    return (r.choice((0, 0, 0, NEG)), [(2, r.choice((b"3", b"12", b"0", b"", b"0123", b"7", b"45", b"-1")) + b"\0")])


STUBS = {0x4791C: ("call", 2, strcmp_stub), 0x4CF50: ("call", 2, copy_stub), 0x54E20: ("call", 1, lambda m, a: cstr(m, a[0])),
         0x5566C: ("call", 2, strchr_stub), 0x55590: ("call", 1, decimal_stub), 0x581B4: ("call", 3, sprintf_stub),
         0x5485C: ("call", 1, lambda m, a: 0x10 + (a[0] & 7)), 0x54924: ("call", 2, label_stub), 0x3D0B4: ("view", 8, line_view),
         0x58B60: scripted(5, lookup_draw, lambda m, a: (a[0], text_at(m, a[1]), text_at(m, a[3]) if a[3] else 0, a[4])),
         0x55104: scripted(4, lambda r: (r.choice((0, 0, NEG)), []), lambda m, a: (a[0], text_at(m, a[1]), text_at(m, a[2]), a[3])),
         0x55030: scripted(3, lambda r: (r.choice((0, 0, NEG)), []), lambda m, a: (a[0], text_at(m, a[1]), a[2]))}


def case(label, names, temporary, enable, values, count):
    def args(r):
        return (r.choice((0, 1, 2)), NAME, r.choice(values) and VALUE, REASON, r.choice(temporary), r.choice(enable))

    def init(r, a):
        text = r.choice((b"0", b"12", b"3", b"0123", b"7", b"45", b"2"))
        return [(NAME, r.choice(names).encode() + b"\0"), (VALUE, text + b"\0"), (REASON, b"why\0")]

    fuzz("ip27_environment_h2.fn_55220.change_disable_setting." + label, 0x55220, count, args, STUBS, init=init, ret_bits=64, noise=False,
         dev=lambda r, a: {FLAG: r.choice((0, 1))}, note=label)


MASK, CPU = ("DisableMemMask",), ("DisableA", "DisableB")
case("mask_disable_copies_value", MASK, (0, 1), (0,), (1,), 12)
case("mask_enable_reads_stored_mask", MASK, (0, 1), (1, 5), (0, 0, 1), 16)
case("mask_enable_merges_value", MASK, (0, 1), (1, 7), (1,), 30)
case("cpu_permanent", CPU, (0,), (0, 1), (0, 1, 1), 24)
case("cpu_temporary", CPU, (1, 9), (0, 1), (0, 1), 24)
case("mask_temporary", MASK, (1,), (0, 1), (0, 1), 10)
