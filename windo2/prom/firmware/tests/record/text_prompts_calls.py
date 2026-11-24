"""Record SGI's prompt routines that call out to the rest of the firmware: the key wait (0x81042870), the
address text (0x81042cf0), the tab pane (0x81042d40 to 0x810430ac) and the line reader (0x81047090). Writes
tests/text_prompts_calls_stock.txt, which the text_prompts tests replay.

    tools/re-run --workspace DIR python3 rec/text_prompts_calls.py > text_prompts_calls_stock.txt

DIR/rec holds this script, uc.py and fw418.flat (the 4.18 firmware segment at its run-time addresses, load
0x81000000). The routines these call (clock, signals, console input and output, jump buffers, the heap and the
window list) are replaced by stubs that log their arguments and answer from scripts in memory; the display's
operations table logs the colour, move and blit calls. The tab drawer, the toolkit's blit and the string
routines are SGI's own.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, SENTINEL, STACK, se

DEVICE = 0x81072140
OPS = 0x80600000
OPS_STUB = 0x80601000
CELLS = 0x80602000
STATUS_Q, READ_Q, CHAR_Q = 0x80603000, 0x80604000, 0x80605000
LABEL = 0x80611000
KEYS = 0x80612000
LINE = 0x80613000
HEAP = 0x80620000
SIGNAL_OLD = 0x81234560

# fields of the cell block (offsets from CELLS)
C_CLOCK, C_STEP, C_STATUS, C_READ, C_CHAR, C_HEAP, C_SIGNAL, C_SETJMP = 0, 4, 8, 12, 16, 20, 24, 28

GETTIME, SIGNAL, READ, STATUS = 0x81003360, 0x8100E2A0, 0x8100ECC0, 0x8100F3D0
FREE, GREY, LINK, DOWN, ALLOC, TEXT = 0x8103B484, 0x8103C7A8, 0x8103CCE0, 0x8103CD04, 0x8103D108, 0x8103F054
GETCHAR, PUTCHAR, CURSOR, SETJMP, LONGJMP = 0x81043720, 0x810439D4, 0x810457AC, 0x810464C0, 0x810464FC

WAIT, FORMAT, PANE_EVENT, TAB_EVENT, NEW_PANE, ADD_TAB = 0x81042870, 0x81042CF0, 0x81042D40, 0x81042DA0, 0x81042E14, 0x81042ED0
CLEAR, SELECT, CURRENT, DRAW_PANE, READ_LINE = 0x81042FE0, 0x81043064, 0x810430A4, 0x810430AC, 0x81047090

V0, A0, A1, T0, T1, T2 = 2, 4, 5, 8, 9, 10
JR_RA, NOP = 0x03E00008, 0


def i_type(op, rs, rt, imm):
    return op << 26 | rs << 21 | rt << 16 | (imm & 0xFFFF)


def lui(rt, imm):
    return i_type(0x0F, 0, rt, imm)


def ori(rt, rs, imm):
    return i_type(0x0D, rs, rt, imm)


def xori(rt, rs, imm):
    return i_type(0x0E, rs, rt, imm)


def addiu(rt, rs, imm):
    return i_type(0x09, rs, rt, imm)


def lw(rt, off, rs):
    return i_type(0x23, rs, rt, off)


def sw(rt, off, rs):
    return i_type(0x2B, rs, rt, off)


def sb(rt, off, rs):
    return i_type(0x28, rs, rt, off)


def addu(rd, rs, rt):
    return rs << 21 | rt << 16 | rd << 11 | 0x21


BASE = lui(T0, 0x8060)


def cell(n):
    return CELLS - 0x80600000 + n


def returns(value):
    return [lui(V0, value >> 16), JR_RA, ori(V0, V0, value & 0xFFFF)]


def pop(cell_no, words):
    """Answer with the next word of a queue; `words` is 1 for a status or character, 2 for status then byte."""
    code = [BASE, lw(T1, cell(cell_no), T0), lw(V0, 0, T1)]
    if words == 2:
        code += [lw(T2, 4, T1), sb(T2, 0, A1)]
    return code + [addiu(T1, T1, 4 * words), sw(T1, cell(cell_no), T0), JR_RA, NOP]


STUBS = {
    # address: (log name, number of arguments, code or None for "do nothing and return")
    GETTIME: ("now", 0, [BASE, lw(V0, cell(C_CLOCK), T0), lw(T1, cell(C_STEP), T0), addu(T1, V0, T1),
                         sw(T1, cell(C_CLOCK), T0), JR_RA, NOP]),
    SIGNAL: ("signal", 2, [BASE, lw(V0, cell(C_SIGNAL), T0), JR_RA, NOP]),
    READ: ("read", 3, pop(C_READ, 2)),
    STATUS: ("status", 1, pop(C_STATUS, 1)),
    FREE: ("free", 1, None),
    GREY: ("grey", 1, None),
    LINK: ("link", 1, None),
    DOWN: ("down", 1, None),
    ALLOC: ("alloc", 1, [BASE, lw(V0, cell(C_HEAP), T0), addu(T1, V0, A0), addiu(T1, T1, 7), ori(T1, T1, 7),
                         xori(T1, T1, 7), sw(T1, cell(C_HEAP), T0), JR_RA, NOP]),
    TEXT: ("text", 3, None),
    GETCHAR: ("getchar", 0, pop(C_CHAR, 1)),
    PUTCHAR: ("putc", 1, [JR_RA, i_type(0, A0, 0, 0) | V0 << 11 | 0x25]),  # move v0,a0
    CURSOR: ("cursor", 0, None),
    SETJMP: ("setjmp", 1, [BASE, lw(V0, cell(C_SETJMP), T0), JR_RA, NOP]),
    LONGJMP: ("longjmp", 2, None),
}


def s32(v):
    return struct.unpack(">i", struct.pack(">I", v & 0xFFFFFFFF))[0]


class Run:
    def __init__(self, tab_state=None):
        self.fw = fw = Fw(0x81000000, open("/work/rec/fw418.flat", "rb").read())
        mu = fw.mu
        self.log = []
        self.stopped = False
        for addr, (_, _, code) in STUBS.items():
            for k, word in enumerate(code if code is not None else [JR_RA, NOP]):
                fw.w32(addr + 4 * k, word)
        # the display device: operations table and handle, then one stub per slot (colour, move, blit are logged)
        fw.w32(DEVICE + 0xC, OPS)
        fw.w32(DEVICE + 0x10, 0x1234)
        for slot in range(10):
            fw.w32(OPS + 4 * slot, OPS_STUB + 8 * slot)
            fw.w32(OPS_STUB + 8 * slot, JR_RA)
            fw.w32(OPS_STUB + 8 * slot + 4, NOP)
        fw.w32(CELLS + C_HEAP, HEAP)
        fw.w32(CELLS + C_SIGNAL, SIGNAL_OLD)
        mu.hook_add(UC_HOOK_CODE, self.hook)
        self.before = {}

    def reg(self, n):
        return self.fw.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def u(self, a, n):
        return bytes(self.fw.mu.mem_read(a & 0x1FFFFFFF, n))

    def hook(self, mu, addr, size, user):
        pc = addr & 0xFFFFFFFF
        if pc in STUBS:
            name, n, _ = STUBS[pc]
            a = [self.reg(4 + i) for i in range(n)]
            if name in ("text",):
                self.log.append("text %x %d %d" % (a[0], a[1], s32(a[2])))
            elif name in ("putc", "alloc"):
                self.log.append("%s %d" % (name, a[0]))
            elif name == "read":
                self.log.append("read %d %d" % (a[0], a[2]))
            elif name == "signal":
                self.log.append("signal %d %x" % (a[0], a[1]))
            elif name == "longjmp":
                self.log.append("longjmp %x %d" % (a[0], a[1]))
                self.stopped = True
                mu.emu_stop()
            else:
                self.log.append(" ".join([name] + ["%x" % x for x in a]))
        elif OPS_STUB <= pc < OPS_STUB + 0x80 and (pc - OPS_STUB) % 8 == 0:
            slot = (pc - OPS_STUB) // 8
            if slot == 1:
                self.log.append("c %d" % self.reg(5))
            elif slot == 5:
                self.log.append("m %d %d" % (s32(self.reg(5)), s32(self.reg(6))))
            elif slot == 6:
                d, w, h, x, y, adv, res, stride = struct.unpack(">IHHhhHHH", self.u(self.reg(5), 18))
                self.log.append("b 0x%x %d %d %d %d %d %d" % (d, w, h, x, y, adv, stride))
            else:
                self.log.append("ops %d" % slot)

    def watch(self, name, base, size):
        self.before[name] = (base, self.u(base, size))

    def diff(self):
        out = []
        for name, (base, was) in self.before.items():
            now = self.u(base, len(was))
            i = 0
            while i < len(was):
                if now[i] != was[i]:
                    j = i
                    while j < len(was) and now[j] != was[j]:
                        j += 1
                    out.append("%s+%x=%s" % (name, i, now[i:j].hex()))
                    i = j
                else:
                    i += 1
            self.before[name] = (base, now)
        return ",".join(out) or "-"

    def call(self, addr, args=()):
        mu = self.fw.mu
        for i, a in enumerate(args):
            mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(int(a) & 0xFFFFFFFF))
        mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
        mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        del self.log[:]
        self.stopped = False
        mu.emu_start(se(addr), se(SENTINEL), count=2_000_000)
        if not self.stopped and mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF != SENTINEL & 0xFFFFFFFF:
            raise RuntimeError("did not finish: pc %x" % (mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF))
        return self.reg(2)

    def result(self, ret, void=False):
        r = "-" if self.stopped or void else "%x" % ret
        return " | ".join(["ret " + r, ";".join(self.log) or "-", self.diff()])


def queue(run, base, cell_no, words):
    run.fw.wb(base, b"".join(struct.pack(">I", w & 0xFFFFFFFF) for w in words))
    run.fw.w32(CELLS + cell_no, base)


def hexs(s):
    return s.hex() if s else "-"


def wait_cases():
    keys = (b"yY", b"nN")
    cases = []
    c = lambda **kw: cases.append(kw)
    c(timeout=0, yes=keys[0], no=keys[1], clock=(100, 3), jmp=0, st=[0], rd=[(0, 0x79)])
    c(timeout=0, yes=keys[0], no=keys[1], clock=(100, 3), jmp=0, st=[0], rd=[(0, 0x4E)])
    c(timeout=0, yes=keys[0], no=keys[1], clock=(100, 3), jmp=0, st=[1, 1, 0, 0, 0], rd=[(0, 0x78), (0, 0x59)])
    c(timeout=0, yes=keys[0], no=keys[1], clock=(100, 3), jmp=0, st=[0, 0], rd=[(1, 0x79), (0, 0x6E)])
    c(timeout=0, yes=b"y", no=b"y", clock=(100, 3), jmp=0, st=[0], rd=[(0, 0x79)])
    c(timeout=0, yes=None, no=keys[1], clock=(100, 3), jmp=0, st=[0, 0], rd=[(0, 0x79), (0, 0x6E)])
    c(timeout=0, yes=keys[0], no=None, clock=(100, 3), jmp=0, st=[0, 0], rd=[(0, 0x6E), (0, 0x79)])
    c(timeout=10, yes=b"", no=b"", clock=(100, 3), jmp=0, st=[0, 0, 0], rd=[(0, 0), (0, 0x79), (0, 0x79)])
    c(timeout=0, yes=b"", no=keys[1], clock=(100, 3), jmp=0, st=[0, 0], rd=[(0, 0x79), (0, 0x4E)])
    c(timeout=0, yes=keys[0], no=keys[1], clock=(100, 3), jmp=1, st=[0], rd=[(0, 0x79)])
    c(timeout=10, yes=keys[0], no=keys[1], clock=(100, 3), jmp=0, st=[1] * 8, rd=[])
    c(timeout=10, yes=keys[0], no=keys[1], clock=(100, 3), jmp=0, st=[1, 0, 1], rd=[(0, 0x6E)])
    c(timeout=10, yes=keys[0], no=keys[1], clock=(100, 3), jmp=0, st=[0, 0, 0, 0, 0, 0], rd=[(0, 0x78), (0, 0x78), (0, 0x78), (0, 0x78)])
    c(timeout=1, yes=keys[0], no=keys[1], clock=(5, 1), jmp=0, st=[0] * 3, rd=[(0, 0x79)])
    c(timeout=0x20, yes=keys[0], no=keys[1], clock=(0xFFFFFFF0, 3), jmp=0, st=[0] * 3, rd=[(0, 0x79)])
    c(timeout=0x40, yes=keys[0], no=keys[1], clock=(0xFFFFFFF0, 8), jmp=0, st=[1] * 12, rd=[])
    c(timeout=10, yes=keys[0], no=keys[1], clock=(100, 3), jmp=1, st=[0], rd=[(0, 0x79)])
    return cases


def run_wait(cs):
    run = Run()
    fw = run.fw
    args = [cs["timeout"], 0, 0]
    for k, key in ((1, "yes"), (2, "no")):
        if cs[key] is not None:
            addr = KEYS + 0x40 * k
            fw.wb(addr, cs[key] + b"\0")
            args[k] = addr
    fw.w32(CELLS + C_CLOCK, cs["clock"][0])
    fw.w32(CELLS + C_STEP, cs["clock"][1])
    fw.w32(CELLS + C_SETJMP, cs["jmp"])
    queue(run, STATUS_Q, C_STATUS, cs["st"] + [1] * 4)
    queue(run, READ_Q, C_READ, [w for s, b in cs["rd"] for w in (s, b)] + [1, 0] * 4)
    ret = run.call(WAIT, args)
    show = lambda k: "null" if cs[k] is None else hexs(cs[k])
    text = "wait %d %s %s clock=%d,%d jmp=%d st=%s rd=%s" % (
        cs["timeout"], show("yes"), show("no"), cs["clock"][0], cs["clock"][1], cs["jmp"],
        ",".join(map(str, cs["st"])) or "-", ",".join("%d:%x" % x for x in cs["rd"]) or "-")
    print(text + " | " + run.result(ret))


def run_format():
    for v in (0, 1, 0x7F000001, 0xC0A80102, 0x0A000001, 0x01020304, 0x80000000, 0xFFFFFFFF, 0xFF00FF00, 0x00010203):
        run = Run()
        ret = run.call(FORMAT, (v,))
        text = run.u(ret, 24).split(b"\0")[0]
        print("addr %x | ret %s | %s | -" % (v, hexs(text), ";".join(run.log) or "-"))


def line_cases():
    esc = lambda s: [ord(ch) for ch in s]
    cases = [
        ("hi", esc("hi\n")), ("cr", esc("hi\r")), ("empty", esc("\n")),
        ("backspace", esc("abc\x08\x08x\n")), ("delete", esc("abc\x7fd\n")), ("backspace-empty", esc("\x08\x7fa\n")),
        ("kill", esc("abc\x15xy\n")), ("kill-empty", esc("\x15a\n")), ("eot", esc("ab\x04")), ("escape", esc("ab\x1b")),
        ("low-controls", esc("a\x01\x02\x03b\x1a\x1c\n")), ("high", [0x61, 0xE9, 0xFF, 0x80, 0x7E, 10]),
        ("eof-char", [0x61, -1, 0x62, 10]), ("negative", [0x61, -5, 10]),
        ("full", esc("a" * 130)), ("full-after-backspace", esc("a" * 100 + "\x08" * 3 + "b" * 40)),
        ("kill-full", esc("x" * 126 + "\x15z\n")),
    ]
    return cases


def run_line(name, chars):
    run = Run()
    fw = run.fw
    fw.wb(LINE, b"\xaa" * 0x100)
    run.watch("line", LINE, 0x100)
    queue(run, CHAR_Q, C_CHAR, chars + [10] * 4)
    ret = run.call(READ_LINE, (LINE,))
    print("line %s %s | %s" % (name, ",".join(str(c) for c in chars), run.result(ret)))


def pane_session():
    run = Run()
    fw = run.fw
    run.watch("heap", HEAP, 0x1000)
    out = []

    def step(text, addr, args, void=False, label=None):
        if label is not None:
            fw.wb(LABEL, label + b"\0")
        ret = run.call(addr, args)
        out.append("pane %s | %s" % (text, run.result(ret, void)))
        return ret

    pane = step("new 24 600 300 120", NEW_PANE, (24, 600, 300, 120))

    def add(label, select):
        return step("add %x %s %d" % (pane, hexs(label), select), ADD_TAB, (pane, LABEL, select), label=label)

    t0 = add(b"First", 0)
    t1 = add(b"Second", 0)
    t2 = add(b"Third", 1)
    t3 = add(b"", 0)
    add(b"Fifth", 0)
    step("current %x" % pane, CURRENT, (pane,))
    for i in (1, 0, 3, 4, 9, -1):
        step("select %x %d" % (pane, i), SELECT, (pane, i))
    step("current %x" % pane, CURRENT, (pane,))
    step("draw %x" % pane, DRAW_PANE, (pane,), void=True)
    step("event-tab %x 1" % t1, TAB_EVENT, (t1, 1), void=True)
    step("event-tab %x 4" % t2, TAB_EVENT, (t2, 4), void=True)
    step("event-tab %x 4" % t2, TAB_EVENT, (t2, 4), void=True)
    step("event-tab %x 4" % t0, TAB_EVENT, (t0, 4), void=True)
    step("event-tab %x 2" % t0, TAB_EVENT, (t0, 2), void=True)
    step("event-tab %x 3" % t0, TAB_EVENT, (t0, 3), void=True)
    step("event-pane %x 1" % pane, PANE_EVENT, (pane, 1), void=True)
    step("event-pane %x 3" % pane, PANE_EVENT, (pane, 3), void=True)
    fw.w32(pane + 8, 0x80610000)
    run.diff()
    out.append("pane parent %x 80610000 | ret - | - | -" % pane)
    step("draw %x" % pane, DRAW_PANE, (pane,), void=True)
    step("clear %x" % pane, CLEAR, (pane,), void=True)
    step("current %x" % pane, CURRENT, (pane,))
    add(b"Again", 0)
    step("event-pane %x 2" % pane, PANE_EVENT, (pane, 2), void=True)
    for line in out:
        print(line)

    # shapes the first session does not reach: no room for a tab, exactly one tab, a one-pixel pane
    for geometry in ((10, 20, 40, 27), (10, 20, 40, 28), (0, 0, 1, 1), (5, 5, 5, 57)):
        run = Run()
        run.watch("heap", HEAP, 0x1000)
        run.fw.wb(LABEL, b"x\0")
        pane = run.call(NEW_PANE, geometry)
        print("pane new %d %d %d %d | %s" % (geometry + (run.result(pane),)))
        ret = run.call(ADD_TAB, (pane, LABEL, 0))
        print("pane add %x %s 0 | %s" % (pane, hexs(b"x"), run.result(ret)))
        ret = run.call(ADD_TAB, (pane, LABEL, 1))
        print("pane add %x %s 1 | %s" % (pane, hexs(b"x"), run.result(ret)))


def main():
    for cs in wait_cases():
        run_wait(cs)
    run_format()
    for name, chars in line_cases():
        run_line(name, chars)
    pane_session()


main()
