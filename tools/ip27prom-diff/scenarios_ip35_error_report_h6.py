"""Package ip35-error_report-h6 of the IP35 PROM rebuild: the instruction disassembler (0x18d5c).

One scenario per instruction word, chosen to reach every encoding the disassembler tells apart, with the printer, the symbol
formatter and the context saver stubbed. The register-name helpers and the word reader run as SGI's code on both sides. The
printer's view logs only the arguments a text takes (counted from the text itself), because SGI's code leaves stale values in
the other argument registers. The rebuild retires fewer instructions than SGI's, so the scenarios do not require the same count.
The cache operation with selector 3 prints a stack word nothing wrote, so it is not run.
"""
from harness import STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, word

FN = 0x18D5C
PRINT, SYMBOL, SAVE, HEX, PUTC = 0x680CC, 0x18C8C, 0x6B8C0, 0x18C28, 0x3D2D4
REAL = (0x18C84, 0x18B90, 0x18B58, 0x18B20)
SYM_TEXT = 0xC000_0000_1FC7_4500


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def takes(m, fmt):
    """How many arguments the text at `fmt` consumes: its conversions other than a doubled percent sign."""
    raw = bytes(m.model.read(fmt, 64)).split(b"\0")[0].decode("latin1")
    n, i = 0, 0
    while i < len(raw):
        if raw[i] == "%":
            if raw[i + 1:i + 2] == "%":
                i += 1
            else:
                n += 1
        i += 1
    return min(n, 4)


def text(m, x):
    if STACK_TOP - 0x100000 <= x < STACK_TOP:
        return bytes(m.model.read(x, 96)).split(b"\0")[0].decode("latin1")
    return x


def view(m, a):
    return (a[0],) + tuple(text(m, x) for x in a[1:1 + takes(m, a[0])])


def symbol(m, a):
    return SYM_TEXT if a[0] & 0x10 else 0


def stubs(save=0):
    return {PRINT: Stub(ret=0, args=5, view=view),
            SYMBOL: Stub(ret=symbol, args=3, view=lambda m, a: (a[0] & M64, a[2])),
            SAVE: Stub(ret=save, args=1, view=lambda m, a: ()),
            HEX: Stub(ret=0, args=1), PUTC: Stub(ret=0, args=1)}


def mk(op=0, rs=0, rt=0, rd=0, sa=0, f=0):
    return op << 26 | rs << 21 | rt << 16 | rd << 11 | sa << 6 | f


def case(label, words, regs=0, quiet=0, save=0, base=0, note=""):
    addr = BUF + 0x100 + base
    init = [(addr + 4 * i, word(w)) for i, w in enumerate(words)]
    init.append((addr + 4 * len(words), word(0)))
    return add(Scenario(name="error_report.disassemble_instruction.%s" % label, function=FN, args=(addr, regs, quiet), ram=RAM,
                        init=init, stubs=stubs(save), real=REAL, note=note))


N = [0]


def run(label, w, delay=0x27BDFFE0, **kw):
    """The word, and a delay-slot word after it for the jumps and branches that print one."""
    N[0] += 1
    case("%s.%d" % (label, N[0]), [w, delay, 0], regs=N[0] & 1, quiet=(N[0] >> 1) & 1, base=0x10 * (N[0] & 1), **kw)


case("fault", [0x24020001], save=1, note="the read faults: inaccessible is printed and 4 returned")
case("symbol", [0], base=0x10, note="a symbol covers the address")
case("negative_word", [0xFFFFFFFF, 0], note="the word is sign-extended")
run("nop", 0)
for f in range(64):
    run("special", mk(0, 5, 7, 3, 9, f))
for w in (mk(0, 0, 0, 0, 0, 0x21), mk(0, 0, 0, 4, 0, 0x21), mk(0, 6, 0, 0, 0, 0x21), mk(0, 6, 0, 4, 0, 0x2D),
          mk(0, 0, 0, 0, 0, 0x2D), mk(0, 6, 0, 4, 0, 0x25), mk(0, 0, 0, 0, 0, 0x25), mk(0, 0, 0, 0, 1, 0), mk(0, 0, 0, 2, 1, 0),
          mk(0, 3, 0, 0, 1, 0), mk(0, 0, 0, 0, 2, 0), mk(0, 0, 2, 0, 1, 0), mk(0, 0, 0, 0, 0, 0xD), mk(0, 1, 2, 0, 0, 0xD),
          mk(0, 0, 0, 3, 0, 0xD), mk(0, 0, 0, 0, 4, 0xD), mk(0, 0, 5, 0, 0, 1), mk(0, 0, 4, 0, 0, 1)):
    run("special_form", w)
for tf in (0, 1):
    for cc in (0, 3):
        run("movci", mk(0, 5, tf | cc << 2, 3, 0, 1))
for rt in range(32):
    run("regimm", mk(1, 6, rt, 0, 0, 0) | 0x8004)
run("regimm_branch", mk(1, 6, 1, 0) | 3)
for tgt in (0x0123456, 0x3FFFFFF, 0x2000000):
    run("jump", mk(2) | tgt)
    run("jump_link", mk(3) | tgt)
for op in (4, 5, 0x14, 0x15):
    for imm in (1, 3, 0xFFF9):
        run("branch", mk(op, 2, 3) | imm)
for op in (6, 7, 0x16, 0x17):
    for imm in (1, 3):
        run("branch_z", mk(op, 2) | imm)
run("branch_b", mk(4, 0, 0) | 3)
run("branch_b", mk(4, 0, 0) | 1, delay=mk(4, 1, 2) | 1)
for op in (8, 9, 0xA, 0xB, 0xC, 0xD, 0xE, 0xF, 0x18, 0x19, 0x1C, 0x1D, 0x1E, 0x1F, 0x3B):
    for rs in (0, 4):
        for imm in (0x1234, 0xFFF0):
            run("immediate", mk(op, rs, 5) | imm)
for sel in range(32):
    for f in (3, 0x18):
        run("cop0", mk(0x10, sel, 3, 12, 0, f))
    if sel == 8:
        for rt in (0, 1, 2, 3, 0x11):
            run("cop0_branch", mk(0x10, 8, rt) | 2)
for sel in range(0x17):
    run("cop1_move", mk(0x11, sel, 5, 6, 2, 3))
for rt in (0, 1, 2, 3, 4, 6):
    run("cop1_branch", mk(0x11, 8, rt) | 2)
for rt in (5, 0x1A):
    run("cop1_branch_cc", mk(0x11, 8, rt) | 2)
for fmt in range(0x10, 0x16):
    for f in range(64):
        run("cop1", mk(0x11, fmt, 2, 4, 3, f))
for f in range(0x30, 0x40):
    for sa in (19, 3):
        run("cop1_compare", mk(0x11, 0x10, 2, 4, sa, f))
run("cop1_movcf", mk(0x11, 0x11, 1 | 2 << 2, 4, 3, 0x11))
run("cop1_movcf", mk(0x11, 0x11, 2 << 2, 4, 3, 0x11))
for sel in range(32):
    run("cop2", mk(0x12, sel, 3, 12, 0, 0x2A))
run("cop2_branch", mk(0x12, 8, 3) | 2)
for f in range(64):
    run("cop1x", mk(0x13, 3, 5, 7, 9, f))
for rt in range(32):
    if rt >> 2 != 3:
        run("cache", mk(0x2F, 6, rt) | 0xFFF0)
for op in (0x1A, 0x1B, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x30, 0x31, 0x32,
           0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3C, 0x3D, 0x3E, 0x3F):
    run("memory", mk(op, 6, 9) | 0xFFF8)
