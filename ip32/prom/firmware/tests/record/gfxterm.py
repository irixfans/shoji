"""Record SGI's framebuffer terminal (the routines at 0x81030270 to 0x810329b8) on scripted scenarios:
writes gfxterm.txt, the fixture tests/gfx_terminal_stock.txt of the Rust tests.

    tools/re-run --workspace DIR python3 rec/gfxterm.py

DIR/rec holds this script, uc.py and fw418.flat (the 4.18 firmware segment at its run-time addresses, load
0x81000000). The display operations table and the toolkit routines the terminal calls are replaced by stubs
that log their arguments, so what is recorded is the terminal's own behaviour: the order and arguments of
those calls, and the bytes it changes in the display record.
"""
import struct
import sys
import zlib

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, SENTINEL, STACK, se

RECORD = 0x8106FD70
RECORD_SIZE = 0x1A64
BUFFER = 0x80610000
OPS_TABLE = 0x80601000
OPS_STUB = 0x80602000
ENV_STR = 0x80611000
FIRST_START = 0x81054260
CAPTION = 0x81071808
JUMP_BUFFER = 0x8107180C
SUPPRESS = 0x81071810

# slot -> number of arguments the terminal passes (the handle first).
OPS_ARITY = {0: 2, 1: 2, 2: 5, 3: 5, 5: 3, 7: 7}
# stock routine -> (name the Rust tests use, number of arguments)
EXT = {
    0x8103CAA0: ("SetDisplay", 1), 0x8103CC80: ("ResetWindows", 0), 0x8103D48C: ("RedrawWindows", 0),
    0x8103D4E4: ("ScreenHeight", 0), 0x8103D4F4: ("ScreenWidth", 0), 0x8103D580: ("NewWindow", 4),
    0x8103D61C: ("WindowAttach", 1), 0x8103D464: ("WindowShow", 1), 0x8103D78C: ("WindowOnRedraw", 3),
    0x8103EF3C: ("TextWidth", 2), 0x810461A0: ("FillBackground", 5), 0x8104629C: ("DrawGlyph", 3),
    0x81048A10: ("DrawBanner", 0), 0x810201A4: ("PollPointer", 0), 0x81002A60: ("Bell", 0),
    0x810464FC: ("Longjmp", 2),
}
GETENV = 0x81040850

FUNCS = {
    "init_colormap": 0x81030270, "init_geometry": 0x81030890, "select_mode": 0x810309A0,
    "window_redraw": 0x81030B70, "draw_console_window": 0x81030BD0, "refresh": 0x810312AC,
    "init_fonts": 0x81032834, "init_terminal": 0x810328E8, "write": 0x810329B8,
}


class Run:
    def __init__(self, sc):
        self.fw = fw = Fw(0x81000000, open("/work/rec/fw418.flat", "rb").read())
        mu = fw.mu
        self.log = []
        self.ring = []
        self.tk = dict(sc.get("tk", {}))
        # The operations table, one stub per slot; the record's first word points at it.
        for slot in range(10):
            fw.w32(OPS_TABLE + 4 * slot, OPS_STUB + 0x10 * slot)
            fw.w32(OPS_STUB + 0x10 * slot, 0x03E00008)  # jr ra
            fw.w32(OPS_STUB + 0x10 * slot + 4, 0)
        # A routine that answers is replaced by `lui v0; jr ra; ori v0` (a hook must not write registers).
        pc_env = ENV_STR if sc.get("pagecolor") else 0
        for addr, value in [(a, self.tk.get(n, 0)) for a, (n, _) in EXT.items()] + [(GETENV, pc_env)]:
            fw.w32(addr, 0x3C020000 | (value >> 16))
            fw.w32(addr + 4, 0x03E00008)
            fw.w32(addr + 8, 0x34420000 | (value & 0xFFFF))
        fw.w32(RECORD + 0, OPS_TABLE)
        fw.w32(FIRST_START, sc.get("first_start", 0))
        if sc.get("pagecolor"):
            fw.wb(ENV_STR, sc["pagecolor"].encode() + b"\0")
        self.pagecolor = bool(sc.get("pagecolor"))
        for addr, data in sc.get("setup", []):
            fw.wb(addr, bytes.fromhex(data))
        self.before = bytes(mu.mem_read(RECORD & 0x1FFFFFFF, RECORD_SIZE))
        mu.hook_add(UC_HOOK_CODE, self.hook)

    def reg(self, n):
        return self.fw.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def stack(self, off):
        sp = self.fw.mu.reg_read(mc.UC_MIPS_REG_29) & 0xFFFFFFFF
        return struct.unpack(">I", bytes(self.fw.mu.mem_read((sp + off) & 0x1FFFFFFF, 4)))[0]

    def args(self, n):
        out = []
        for i in range(n):
            out.append(self.reg(4 + i) if i < 4 else self.stack(16 + 4 * (i - 4)))
        return out

    def hook(self, uc, addr, size, user):
        pc = addr & 0xFFFFFFFF
        self.ring.append(pc)
        del self.ring[:-24]
        if OPS_STUB <= pc < OPS_STUB + 0x100 and (pc - OPS_STUB) % 0x10 == 0:
            slot = (pc - OPS_STUB) // 0x10
            n = OPS_ARITY[slot]
            self.log.append("ops %d %s" % (slot, " ".join("%x" % a for a in self.args(n))))
        elif pc in EXT:
            name, n = EXT[pc]
            self.log.append(("ext %s %s" % (name, " ".join("%x" % a for a in self.args(n)))).rstrip())

    def call(self, name, args):
        fw = self.fw
        mu = fw.mu
        for i, x in enumerate(args):
            mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(int(x) & 0xFFFFFFFF))
        mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
        mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        try:
            mu.emu_start(se(FUNCS[name]), se(SENTINEL), count=20_000_000)
        except Exception:
            print("fault in", name, "pc %x" % (mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF), [hex(a) for a in self.ring], file=sys.stderr)
            for n in range(32):
                print(n, "%x" % (mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFFFFFFFFFF), file=sys.stderr)
            raise

    def diff(self):
        after = bytes(self.fw.mu.mem_read(RECORD & 0x1FFFFFFF, RECORD_SIZE))
        runs, i = [], 0
        while i < RECORD_SIZE:
            if after[i] != self.before[i]:
                j = i
                while j < RECORD_SIZE and (after[j] != self.before[j] or (j + 1 < RECORD_SIZE and after[j + 1] != self.before[j + 1])):
                    j += 1
                runs.append((i, after[i:j]))
                i = j
            else:
                i += 1
        return runs


def u32(v):
    return struct.pack(">I", v).hex()


def record_preset(width=1280, height=1024, handle=0x55):
    return [(RECORD + 4, u32(handle)), (RECORD + 0x28, u32(width)), (RECORD + 0x2C, u32(height))]


def text(s):
    return s.encode("latin-1")


SCENARIOS = []


def scenario(name, steps, **kw):
    SCENARIOS.append(dict(name=name, steps=steps, **kw))


# step: ("call", func, args...) or ("write", bytes)
def w(s):
    return ("write", text(s) if isinstance(s, str) else s)


base = dict(setup=record_preset(), tk={"ScreenHeight": 1024, "ScreenWidth": 1280, "NewWindow": 0x1234, "TextWidth": 40})
scenario("colormap-default", [("call", "init_colormap", RECORD)], **base)
scenario("colormap-pagecolor", [("call", "init_colormap", RECORD)], pagecolor="e0a0c0", **base)
scenario("colormap-pagecolor-short", [("call", "init_colormap", RECORD)], pagecolor="20", **base)
scenario("init-first-start", [("call", "init_terminal")], first_start=1, **base)
scenario("init-restart", [("call", "init_terminal")], first_start=0, **base)
scenario("init-small-screen", [("call", "init_terminal")], first_start=0,
         setup=record_preset(width=640, height=480), tk=base["tk"])
for m in (0x4702, 0x4703, 0x4705):
    scenario("select-mode-%x" % m, [("call", "select_mode", RECORD, m)], **base)
scenario("frame-and-window", [("call", "select_mode", RECORD, 0x4703), ("call", "draw_console_window", RECORD, 1, 1)],
         **base)
scenario("window-redraw", [("call", "window_redraw", 0x777, RECORD)],
         setup=base["setup"] + [(JUMP_BUFFER, u32(0x80612000))], tk=base["tk"])
scenario("window-redraw-no-jump", [("call", "window_redraw", 0x777, RECORD)], **base)
scenario("window-caption", [("call", "draw_console_window", RECORD, 1, 1)],
         setup=base["setup"] + [(CAPTION, u32(0x80613000))], tk=base["tk"])
scenario("window-caption-wide", [("call", "draw_console_window", RECORD, 1, 0)],
         setup=base["setup"] + [(CAPTION, u32(0x80613000))], tk={"TextWidth": 100, "NewWindow": 5})


def after_init(steps, first=0, **kw):
    scenario(kw.pop("name"), [("call", "init_terminal")] + steps, first_start=first, **base)


after_init([w("Hello, world\r\nline two\tTabbed\bX\n\x07")], name="text-basic")
after_init([w("Hello"), w("\r\n"), w("x" * 100), w("\r\nafter wrap")], name="text-no-wrap")
after_init([w("\x1b[37h"), w("y" * 170), w("\r\nafter wrap")], name="text-wrap")
after_init([w("abc\x1b[2J\x1b[H\x1b[1;1HABC\x1b[5CDEF\x1b[2A\x1b[3B\x1b[2D\x1b[K\x1b[1K\x1b[2K")], name="cursor-and-erase")
after_init([w("one\ntwo\nthree\nfour\x1b[2;3H\x1b[1J\x1b[3;2Hzz\x1b[J\x1b[0J\x1b[1K")], name="erase-display")
after_init([w("\x1b[1mBold\x1b[4mUl\x1b[7mRev\x1b[0mNorm\x1b[7mR\x1b[0m\x1b[4;7mUR")], name="attributes")
after_init([w("".join("line %d\n" % i for i in range(45)))], name="scroll")
after_init([w("a\nb\nc\nd\ne\x1b[3;1H\x1b[2L\x1b[M\x1b[1;1H\x1bM\x1bMtop\x1bD\x1bD")], name="insert-delete-lines")
after_init([w("\x1b[25l\x1b[25h\x1b[37h\x1b[39h\x1b[37l")], name="modes-flags")
after_init([w("\x1b[32h\x1b[20h\x1b[33htext\x1b[34h\x1b[40h")], name="modes-layout")
after_init([w("\x1b[35hmore\x1b[5Chidden"), w("\x1b[2Jback")], name="mode-graphics")
after_init([w("\x01a\x06b\x01\x01\x06\x06c")], name="special-glyphs")
after_init([w("\x1b[3A\x1b[99B\x1b[99C\x1b[99D\x1b[200;300H\x1b[0;0H\x1b[9;2;3H\x1b[10;10;10;10H")], name="clamps")
after_init([w("\x1b[1;31;40m\x1b\x1b[Mx \x1b[ \x1b[q9"), w(b"\x9b4mhi\x80\xa0\xff\x00\x01ok")], name="odd-sequences")
after_init([w("\t\t\t\t\t\t\t\t\t\t\tover\t\t\t\t\t\t\t\t\t\t\t")], name="tabs")
after_init([w("\x1b[37h\t\t\t\t\t\t\t\t\t\t\t\tover\tX\x08\x08\x08")], name="tabs-wrap")
after_init([w("12345"), w("\x08\x08\x08\x08\x08\x08\x08X\x0b\x0cY")], name="backspace-and-feeds")
after_init([w("\x1b[2J" + "".join("%d\n" % i for i in range(10))), w("\x1b[3;1H\x1b[0J"), w("\x1b[39h"), w("p")],
           name="clear-then-redraw-flag", first=1)
scenario("scroll-without-copy", [("call", "init_terminal"), w("".join("row %d\n" % i for i in range(45)))], first_start=0,
         setup=base["setup"] + [(OPS_TABLE + 28, "00000000")], tk=base["tk"])
scenario("geometry-tall", [("call", "init_geometry", RECORD)],
         setup=base["setup"] + [(RECORD + 0x70, "0010"), (RECORD + 0x5E, "0014"), (RECORD + 0x60, "0050"), (RECORD + 0x30, "00000014")],
         tk=base["tk"])
scenario("geometry-small", [("call", "init_geometry", RECORD)],
         setup=record_preset(width=100, height=50) + [(RECORD + 0x5E, "0014"), (RECORD + 0x60, "0050"), (RECORD + 0x30, "00000014")],
         tk=base["tk"])
scenario("refresh-modes", [("call", "init_terminal"), w("abc"), ("call", "refresh", RECORD)], first_start=0, **base)
scenario("write-suppressed", [("call", "init_terminal"), w("hello")], first_start=0,
         setup=base["setup"] + [(SUPPRESS, u32(1))], tk=base["tk"])
scenario("write-no-driver", [w("hello")], first_start=0, setup=base["setup"][1:] + [(RECORD, "00000000")], tk=base["tk"])
scenario("write-mode3-text", [("call", "init_terminal"), w("\x1b[35h"), w("text after graphics")], first_start=1, **base)
scenario("write-mode3-escape", [("call", "init_terminal"), w("\x1b[35h"), w("\x1b[Hok")], first_start=1, **base)
scenario("write-empty", [("call", "init_terminal"), w(b"")], first_start=0, **base)


def run(sc):
    r = Run(sc)
    fw = r.fw
    for step in sc["steps"]:
        if step[0] == "write":
            data = step[1]
            fw.wb(BUFFER, data + b"\0")
            r.call("write", [BUFFER, len(data)])
        else:
            _, name, *args = step
            if name in ("init_terminal", "init_fonts"):
                r.call(name, [])
            else:
                r.call(name, args)
    return r


def main():
    out = []
    full = []
    for sc in SCENARIOS:
        print(sc['name'], file=sys.stderr)
        r = run(sc)
        out.append("scenario %s" % sc["name"])
        out.append("first_start %d" % sc.get("first_start", 0))
        if sc.get("pagecolor"):
            out.append("pagecolor %s" % sc["pagecolor"])
        for k, v in sc.get("tk", {}).items():
            out.append("tk %s %d" % (k, v))
        for addr, data in sc.get("setup", []):
            out.append("setup %x %s" % (addr, data))
        for step in sc["steps"]:
            if step[0] == "write":
                out.append("write %s" % step[1].hex())
            elif step[1] in ("init_terminal", "init_fonts"):
                out.append("call %s" % step[1])
            else:
                out.append("call %s %s" % (step[1], " ".join("%x" % a for a in step[2:])))
        text_log = "\n".join(r.log)
        full.append("scenario %s\n%s" % (sc["name"], text_log))
        if len(r.log) <= 60:
            out += ["log " + l for l in r.log]
        out.append("log_count %d" % len(r.log))
        out.append("log_crc %08x" % zlib.crc32(text_log.encode()))
        after = bytes(r.fw.mu.mem_read(RECORD & 0x1FFFFFFF, RECORD_SIZE))
        out.append("head %s" % after[:0x114].hex())
        out.append("record_crc %08x" % zlib.crc32(after))
        full.append(after.hex())
        out.append("end")
    open("/work/gfxterm.txt", "w").write("\n".join(out) + "\n")
    open("/work/gfxterm-full.txt", "w").write("\n".join(full) + "\n")
    print(len(SCENARIOS), "scenarios,", sum(1 for l in out if l.startswith("log")), "log lines")


main()
