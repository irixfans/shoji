"""Record SGI's menu-action text builders under Unicorn: the message a failed tools load gets (0x81012ec0), the
one-line description of an install device (0x810130c4) and the first screen of the text install dialog
(0x81013f00, which source it preselects). Writes tests/menu_actions_stock.txt, which the
menu_actions_choices tests replay.

    tools/re-run --workspace DIR python3 rec/menu_actions.py > menu_actions_stock.txt

DIR/rec holds uc.py, fw418.flat (the 4.18 firmware segment at its run-time addresses) and this script. The
environment lookup, the error-text routine and the wait-for-menu routine are replaced by `jr ra` stubs whose entry
is hooked; the formatter, the string routines and the tree accessors are SGI's own.
"""
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import load_flat, se

REPORT, DESCRIBE = 0x81012EC0, 0x810130C4
GETENV, ERRNO_TEXT, SHOW = 0x81040850, 0x81046550, 0x81012FF8
SOURCE_NUMBER, DEVICE_COUNT = 0x81060CCC, 0x81060CB0
JR_RA = 0x03E00008
HEAP = 0x81400000
NODE, PARENT, OUT = 0x81430000, 0x81430100, 0x81440000
NODE_TYPE, NODE_KEY, NODE_PARENT = 4, 0x10, 0x24
FILL = 0xAA
NOT_SET = None


class World:
    def __init__(self, env):
        self.fw = load_flat("/work/rec/fw418.flat")
        self.mu = self.fw.mu
        self.env = env
        self.heap = HEAP
        self.shown = []
        for addr, fn in ((GETENV, self.hook_getenv), (ERRNO_TEXT, self.hook_errno), (SHOW, self.hook_show)):
            self.fw.w32(addr, JR_RA)
            self.fw.w32(addr + 4, 0)
            self.mu.hook_add(UC_HOOK_CODE, fn, None, se(addr), se(addr))

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def string(self, text):
        a = self.heap
        self.fw.wb(a, text + b"\0")
        self.heap += (len(text) + 8) & ~3
        return a

    def hook_getenv(self, uc, addr, size, user):
        value = self.env.get(self.fw.cstr(self.reg(4)))
        uc.reg_write(mc.UC_MIPS_REG_2, 0 if value is None else se(self.string(value)))

    def hook_errno(self, uc, addr, size, user):
        uc.reg_write(mc.UC_MIPS_REG_2, se(self.string(b"REASON")))

    def hook_show(self, uc, addr, size, user):
        self.shown.append(self.fw.cstr(self.reg(4)))


def hexs(b):
    return b.hex() if b else "-"


def text_arg(v):
    return "-" if v is NOT_SET else v.hex() or "00"


def env_of(host, file):
    env = {}
    if host is not NOT_SET:
        env[b"netinsthost"] = host
    if file is not NOT_SET:
        env[b"netinstfile"] = file
    return env


def record_report(out):
    for source in (0, 1, 2, 4):
        for host, file in ((b"HOST", b"FILE"), (NOT_SET, NOT_SET)):
            for code in (0, 1, 13, 14, 15, 19, 20, 21, 30, 31, 32, 33, 34, 35, 36, 0xFFFFFFFF):
                w = World(env_of(host, file))
                w.fw.w32(SOURCE_NUMBER, source)
                name, tool = w.string(b"NAME"), w.string(b"TOOL")
                w.fw.call(REPORT, [code, name, tool])
                text = hexs(w.shown[0]) if len(w.shown) == 1 else "calls=%d" % len(w.shown)
                out.append("report %d %d %s %s => %s" % (source, code, text_arg(host), text_arg(file), text))


def record_describe(out):
    cases = []
    for kind in (0x10, 0x11):
        for ptype in (12, 7):
            for key in (0, 3):
                for pkey in (0, 2):
                    cases.append((kind, ptype, key, pkey, 0, 1, NOT_SET, NOT_SET))
    for key in (0, 1):
        for source in (0, 1, 2):
            for count in (0, 1, 2, 3):
                for file in (NOT_SET, b"/dev/tape", b"/x/y"):
                    for host in (NOT_SET, b"HOST"):
                        cases.append((0x14, 7, key, 0, source, count, file, host))
    cases.append((0x05, 7, 1, 1, 0, 1, NOT_SET, NOT_SET))
    cases.append((0x12, 12, 1, 1, 1, 2, b"/dev/tape", b"HOST"))
    for kind, ptype, key, pkey, source, count, file, host in cases:
        w = World(env_of(host, file))
        w.fw.w32(SOURCE_NUMBER, source)
        w.fw.w32(DEVICE_COUNT, count)
        w.fw.w32(NODE + NODE_TYPE, kind)
        w.fw.w32(NODE + NODE_KEY, key)
        w.fw.w32(NODE + NODE_PARENT, PARENT)
        w.fw.w32(PARENT + NODE_TYPE, ptype)
        w.fw.w32(PARENT + NODE_KEY, pkey)
        w.fw.wb(OUT, bytes([FILL]) * 0x100)
        w.fw.call(DESCRIBE, [NODE, OUT])
        raw = bytes(w.mu.mem_read(OUT & 0x1FFFFFFF, 0x100))
        text = "untouched" if raw[0] == FILL else raw.split(b"\0")[0].hex()
        out.append("describe %#x %d %d %d %d %d %s %s => %s" % (
            kind, ptype, key, pkey, source, count, text_arg(file), text_arg(host), text))


FIND_BY_TYPE, GET_CHILD, GETS, DEVICE_IOCTL, SET_SIGNAL, SETJMP, PRINTF = (
    0x81046AB8, 0x8100BFC0, 0x810439B0, 0x8100E2A0, 0x81016EBC, 0x810464C0, 0x810442DC)
DIALOG = 0x81013F00
SOURCE_TYPES = (0x14, 0x14, 0x11, 0x10)


class Dialog(World):
    """The text dialog up to its first read of a line: which source types the tree has, whether tapedevice is set."""

    def __init__(self, env, present):
        super().__init__(env)
        self.present = present
        self.out = b""
        self.done = False
        for addr, fn in ((FIND_BY_TYPE, self.hook_find), (GET_CHILD, self.hook_child), (GETS, self.hook_gets),
                         (DEVICE_IOCTL, self.hook_zero), (SET_SIGNAL, self.hook_zero), (SETJMP, self.hook_zero),
                         (PRINTF, self.hook_printf)):
            self.fw.w32(addr, JR_RA)
            self.fw.w32(addr + 4, 0)
            self.mu.hook_add(UC_HOOK_CODE, fn, None, se(addr), se(addr))

    def hook_find(self, uc, addr, size, user):
        uc.reg_write(mc.UC_MIPS_REG_2, 1 if self.reg(5) in self.present else 0)

    def hook_child(self, uc, addr, size, user):
        uc.reg_write(mc.UC_MIPS_REG_2, se(NODE) if self.reg(4) == 0 else 0)

    def hook_zero(self, uc, addr, size, user):
        uc.reg_write(mc.UC_MIPS_REG_2, 0)

    def hook_gets(self, uc, addr, size, user):
        self.done = True
        uc.emu_stop()

    def hook_printf(self, uc, addr, size, user):
        fmt = self.fw.cstr(self.reg(4))
        sp = self.reg(29)
        args = [self.reg(5), self.reg(6), self.reg(7)] + [self.word(sp + 16 + 4 * k) for k in range(8)]
        out, i, k = b"", 0, 0
        while i < len(fmt):
            if fmt[i] != 0x25:
                out += fmt[i:i + 1]
                i += 1
                continue
            v, conv = args[k], chr(fmt[i + 1])
            k += 1
            i += 2
            out += {"d": lambda: b"%d" % (v - (1 << 32) if v & 0x80000000 else v), "c": lambda: bytes([v & 0xFF]),
                    "s": lambda: self.fw.cstr(v)}[conv]()
        self.out += out

    def word(self, a):
        import struct
        return struct.unpack(">I", bytes(self.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]


def record_dialog(out):
    """Which source the dialog preselects: the bracketed one on its first screen."""
    for mask in range(16):
        present = {t for i, t in enumerate(SOURCE_TYPES) if mask >> i & 1}
        for tape in (NOT_SET, b"/dev/nst0"):
            env = {} if tape is NOT_SET else {b"tapedevice": tape}
            w = Dialog(env, present)
            w.fw.mu.reg_write(mc.UC_MIPS_REG_4, se(w.string(b"")))
            w.fw.call(DIALOG, [w.string(b"")])
            assert w.done
            out.append("dialog %d %s => %s" % (mask, text_arg(tape), w.out.hex()))


def main():
    out = []
    record_report(out)
    record_describe(out)
    record_dialog(out)
    print("# SGI's menu-action text builders run under Unicorn (tests/record/menu_actions.py).")
    print("# report SOURCE CODE HOST FILE => hex of the message the wait-for-menu routine is given")
    print("# describe KIND PARENT_TYPE KEY PARENT_KEY SOURCE COUNT FILE HOST => hex of the description")
    print("# dialog MASK TAPEDEVICE => hex of what the text install dialog prints before it first reads a line; MASK bit n")
    print("# says the tree has a device of install source n+1's type (the two network sources share one type)")
    print("# Text arguments are hex, - when the variable is unset; a name is NAME, a tool TOOL, an error text REASON.")
    for line in out:
        print(line)


main()
