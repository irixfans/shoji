"""Package ip35-monitor-r10 of the IP35 PROM rebuild: the coprocessor 0 register commands, the register field printer and
the expression evaluator in ip35/prom/src/monitor.rs (0x3b6ac, 0x3ba68, 0x3be14, 0x3bedc, 0x3bf88, 0x3c4b0, 0x3c504, 0x3d65c).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs, so the formatter's stack buffer is shown as the text a stub wrote into it, not as an address.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, mix, word

CODE = 0xC000_0000_1FC0_0000
POOL = 0xC000_0000_1FC7_6FA8
STRINGS = 0xC000_0000_1FC6_EFA8
RECORDS = 0xC000_0000_1FC8_A958
DATA = 0xC000_0000_1FD3_A958
MARKS = 0xC000_0000_1FC8_6FA8
ARGS = BUF + 0x40
TABLE = BUF + 0x400
REGS = BUF + 0x600
FIELDS = BUF + 0x800
CMD = BUF + 0x900
NAMES = BUF + 0xA00
PRINT = CODE + 0x680CC


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


SLOTS = {-31400: POOL, -31392: PRINT, -31384: RECORDS, -31376: STRINGS, -30824: DATA, -30568: MARKS, -31280: CODE + 0x3D28C,
         -30752: CODE + 0x3D948, -31272: CODE + 0x3C40, -31264: CODE + 0x3D68, -30560: CODE + 0x39244, -30552: CODE + 0x3915C,
         -30992: CODE + 0x675C8, -30984: CODE + 0x57264, -30840: CODE + 0x3B6AC}
GPI = [(GP + off, dword(v)) for off, v in SLOTS.items()]


def scn(name, fn, args, stubs, note, init=(), **kw):
    add(Scenario(name="monitor_r10.%s" % name, function=fn, args=args, ram=RAM, regs={"gp": GP}, ret_bits=kw.pop("ret_bits", 0),
                 init=GPI + [(ARGS, dword(REGS))] + list(init), dev_default=lambda m, a, w: mix(5, a, w), stubs=stubs, note=note, **kw))


def cstr(m, at):
    return bytes(m.model.read(at, 64)).split(b"\0")[0]


POP = lambda *v: Stub(ret=list(v), args=1, view=lambda m, a: (a[0] - ARGS,))
PUSH = Stub(ret=0, args=2, view=lambda m, a: (a[0] - ARGS, a[1]))
SAVED = [(REGS + 8 * i, dword(0x1000 + i)) for i in range(40)]


def printer(formats):
    """The formatter: `formats` maps a format address to (arguments read, index of a stack buffer or None)."""
    def view(m, a):
        n, buf = formats[a[0]]
        out = list(a[:n])
        if buf is not None:
            out[buf] = cstr(m, a[buf])
        return tuple(out)
    return Stub(ret=0, args=5, view=view)


# ---- 0x3d65c: the doubleword at +0 of a 16-byte table entry
for i, (index, base) in enumerate([(0, TABLE), (1, TABLE), (5, TABLE), ((1 << 60) + 3, TABLE), (M64, TABLE + 32)]):
    scn("table_entry_first_word.%d" % i, 0x3D65C, (index, base), {}, "the doubleword at +0 of entry `index`; the shift drops index bits past 59",
        init=[(TABLE + 16 * k, dword(0x1111 * (k + 1))) for k in range(8)],
        ret_bits=64)

# ---- 0x3c4b0 and 0x3c504: two popped words joined into one pushed word
for i, (low, high) in enumerate([(0, 0), (0x1234, 1), (0xFFFF_FFFF, 0x3F), (M64, M64), (0x55, 1 << 40), (1 << 63, 0x7FFF_FFFF)]):
    scn("push_word_pair_shift_30.%d" % i, 0x3C4B0, (ARGS,), {0x3D28C: POP(low, high), 0x3D948: PUSH},
        "the first pop ORed with the second shifted left 30 is pushed")
    scn("push_word_pair_window_24.%d" % i, 0x3C504, (ARGS,), {0x3D28C: POP(low, high), 0x3D948: PUSH},
        "the first pop ORed with the second shifted left 24 plus the node register window base is pushed")

# ---- 0x3be14 and 0x3bedc: write and push a coprocessor 0 register by number
MSG = {POOL + 936: (1, None)}
for i, code in enumerate([12, 13, 14, 8, 30, 0, 5, 31, 0x10C, M64]):
    scn("write_cp0_register.%d" % i, 0x3BE14, (ARGS, code),
        {0x3D28C: POP(0xABCD0000 + i), 0x3D68: Stub(ret=0, args=2), 0x680CC: printer(MSG)},
        "the five saved registers take the popped value and a note; any other number goes to the register write, the whole argument compared",
        init=SAVED, out=[(REGS, 8 * 40)])
    scn("push_cp0_register.%d" % i, 0x3BEDC, (ARGS, code),
        {0x3C40: Stub(ret=0x7700 + (code & 0xFF), args=1), 0x3D948: PUSH}, "the saved register is pushed, else the register read by number", init=SAVED)

# ---- 0x3ba68: print a coprocessor 0 register
FMT = {POOL + 1104: (1, None), POOL + 1144: (3, None), POOL + 1168: (3, None)}
for i, sel in enumerate([5, 12, 13, 14, 8, 30, 0x10C, 0x11E, 0x105, 31, 0x1FF, 0x20D, 0x300 | 14, 255, 0x100 | 31, 0]):
    scn("print_cp0_register.%d" % i, 0x3BA68, (ARGS, sel),
        {0x3D28C: POP(0xCAFE0000 + i), 0x3C40: Stub(ret=0x6600 + sel, args=1), 0x680CC: printer(FMT),
         0x3B6AC: Stub(ret=0, args=7, view=lambda m, a: (a[0], a[1], a[2], a[3], a[4], a[5], a[6] - CODE))},
        "the low byte is the register (past 30 refused); bit 8 pops the value, else the saved copy of the five or the register read; "
        "the name, the value with its source's text and the field print", init=SAVED)

# ---- 0x3b6ac: the bit fields of a register
FMT_FIELDS = {MARKS + 8976: (2, None), MARKS + 8984: (4, 2), MARKS + 9000: (2, None), MARKS + 9016: (3, None), MARKS + 9032: (4, 3),
              MARKS + 9048: (3, 2), STRINGS + 1092: (1, None)}


def number(m, a):
    m.model.write(a[0], b"<%x/%d/%d>" % (a[2], a[3] & 0xFFFF_FFFF, a[1]) + b"\0")
    return 0


def copy(m, a):
    m.model.write(a[0], b"[" + cstr(m, a[1])[:8].hex().encode() + b"]\0")
    return 0


def parse(m, a):
    m.model.write(a[1], bytes([0]))
    m.model.write(a[2], bytes([(a[0] & 7) * 2]))
    return 0


def field(name, high, low, kind, flag, fixed):
    return word(name) + bytes([high, low, kind, flag]) + dword(fixed)


FIELD_TABLE = (field(0x00, 7, 4, 0, 1, 0x55) + field(0x08, 3, 3, 1, 0, 0x66) + field(0x10, 63, 0, 2, 1, 0x77) + field(0x18, 31, 16, 3, 1, M64) +
               field(0x20, 63, 60, 4, 0, 5) + field(0x28, 0, 0, 0, 1, 0) + field(0x30, 15, 8, 1, 1, 0x80))
SETS = {"three": (0, 3), "middle": (2, 2), "one": (5, 1), "tail": (4, 3)}
for ci, (compact, literal) in enumerate([(0, 0), (1, 0), (0, 1), (1, 1)]):
    for name, (first, count) in SETS.items():
        for vi, value in enumerate([0x123456789ABCDEF0, M64]):
            scn("print_register_fields.%d.%s.%d" % (ci, name, vi), 0x3B6AC, (TABLE, CMD, compact, literal, 16, value, PRINT),
                {0x680CC: printer(FMT_FIELDS), 0x39244: Stub(ret=number, args=5, view=lambda m, a: (a[1], a[2], a[3], a[4])),
                 0x675C8: Stub(ret=copy, args=2, view=lambda m, a: (a[1],)),
                 0x57264: Stub(ret=lambda m, a: a[0] + 2 if (a[0] >> 4) & 1 else 0, args=2),
                 0x3915C: Stub(ret=parse, args=3, view=lambda m, a: (a[0], a[2] - a[1]))},
                "compact or one per line, the value or the fixed values; each field's bits by its range, the range, kind text, name, and the shifted "
                "value when the name holds a marker",
                init=[(TABLE + 8, dword(FIELDS)), (TABLE + 16, dword(NAMES)), (FIELDS, FIELD_TABLE), (CMD + 16, bytes([first >> 8, first & 0xFF, count]))])
for compact in (0, 1):
    scn("print_register_fields.none.%d" % compact, 0x3B6AC, (TABLE, CMD, compact, 0, 16, 5, PRINT),
        {0x680CC: printer(FMT_FIELDS)}, "a count of zero prints nothing (the opening bracket of the compact form excepted)",
        init=[(TABLE + 8, dword(FIELDS)), (TABLE + 16, dword(NAMES)), (FIELDS, FIELD_TABLE), (CMD + 16, bytes([0, 2, 0]))])

# ---- 0x3bf88: the expression operators
FMT_EVAL = {POOL + 848: (1, None), POOL + 880: (1, None), POOL + 912: (2, None)}
SETS2 = [(7, 3), (3, 7), (M64, 1 << 63), (4, 4), (0, 1), (70, 0xF0F0)]
BINARY = (37, 38, 42, 43, 45, 47, 60, 62, 94, 124, 412, 413, 414, 415, 418, 419, 420, 421)
for op in BINARY:
    for si, (right, left) in enumerate(SETS2):
        if op in (37, 47) and right == 0:
            continue
        scn("evaluate_expression.%d.%d" % (op, si), 0x3BF88, (ARGS, op),
            {0x3D28C: POP(right, left), 0x3D948: PUSH, 0x680CC: printer(FMT_EVAL)}, "the binary operator on the right (popped first) and left operands, pushed")
for op in (412, 413, 33):
    for si, (right, left) in enumerate([(0, 0), (0, 1), (1, 0), (1, 1)]):
        scn("evaluate_expression.logic.%d.%d" % (op, si), 0x3BF88, (ARGS, op),
            {0x3D28C: POP(right, left), 0x3D948: PUSH, 0x680CC: printer(FMT_EVAL)}, "each side tested for zero")
for op in (37, 47):
    scn("evaluate_expression.zero.%d" % op, 0x3BF88, (ARGS, op),
        {0x3D28C: POP(0, 9), 0x3D948: PUSH, 0x680CC: Stub(ret=0, args=1, stop=True)},
        "a zero divisor warns; the run ends at the warning, since the divide's trap after it is beyond the harness")
DATA_AT = REGS + 0x80
LOADS = dword(0x8899AABBCCDDEEFF)
for op in (33, 105, 110, 126, 264, 265, 266, 267):
    for si, left in enumerate([DATA_AT, DATA_AT + 4, 0, 7]):
        if op in (105, 267) and si != 0 or op in (264, 265, 266) and si > 1:
            continue
        scn("evaluate_expression.unary.%d.%d" % (op, si), 0x3BF88, (ARGS, op | 0x10000),
            {0x3D28C: POP(left), 0x3D948: PUSH, 0x680CC: printer(FMT_EVAL)}, "bit 16 pops one operand; the loads read 1, 2, 4 and 8 bytes at it, zero-extended",
            init=[(DATA_AT, LOADS + LOADS)])
for op in (43, 62, 126):
    scn("evaluate_expression.nopush.%d" % op, 0x3BF88, (ARGS, op | 0x20000),
        {0x3D28C: POP(5, 9), 0x3D948: PUSH, 0x680CC: printer(FMT_EVAL)}, "bit 17 leaves the result unpushed")
    scn("evaluate_expression.high.%d" % op, 0x3BF88, (ARGS, op | 0xFFFC0000),
        {0x3D28C: POP(5, 9), 0x3D948: PUSH, 0x680CC: printer(FMT_EVAL)}, "only the low 18 bits of the operator count")
for i, op in enumerate([0, 34, 36, 41, 125, 127, 263, 268, 411, 416, 417, 422, 0x7FFF, 0xFFFF]):
    for push in (0, 0x20000):
        scn("evaluate_expression.invalid.%d.%d" % (i, bool(push)), 0x3BF88, (ARGS, op | push),
            {0x3D28C: POP(5, 9), 0x3D948: Stub(ret=0, args=2, view=lambda m, a: (a[0] - ARGS,)), 0x680CC: printer(FMT_EVAL)},
            "an unknown operator warns with its low seven bits (what is pushed after it is a stack leftover, not compared)")
