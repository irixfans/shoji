"""Record SGI's Start System, boot and ls text routines under Unicorn and write boot_start_system_stock.txt
for the host tests in boot_start_system_tests.rs.

    tools/re-run --workspace DIR python3 rec/boot_start_system.py > boot_start_system_stock.txt

DIR/rec holds this script, uc.py and fw418.flat (the 4.18 firmware segment at its run-time addresses); the
container sees DIR as /work. Run directly: the word splitter (0x81047740), the candidate list (0x81047570),
the partition list text (0x81048d30) and the load-failure explanation (0x81047cc0). Run with the rest of
the firmware replaced by stand-ins that log their arguments: the boot command (0x81047a00), whose option
scan, flags and loader call are recorded, Start System (0x81045a20), whose messages for the loader's
answers are, the go command (0x810478c0), whose entry choice and words are, and the single command
(0x810474a0), whose calls are.

Text in the file is hex, `-` for the empty string and `~` for no string.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, SENTINEL, STACK, se

IMG = open("/work/rec/fw418.flat", "rb").read()

WORD, CANDIDATE, PARTITION, FAILURE = 0x81047740, 0x81047570, 0x81048D30, 0x81047CC0
BOOT, START = 0x81047A00, 0x81045A20
GETENV, STRCPY = 0x81040850, 0x81046C90
FIRST_START = 0x81054260
CURSORS, PARTITION_BUFFER, BOOT_FILE = 0x810F30C0, 0x810F3160, 0x810F3154
STACK_TOP = STACK - 0x100

TEXT, CELL, OUT = 0x81A00000, 0x81A00100, 0x81A00200
ARGV, STRINGS, ENVTEXT = 0x81A10000, 0x81A11000, 0x81A20000
JR_RA = 0x03E00008


def u(a):
    return a & 0xFFFFFFFF


def hx(b):
    """The file's text for bytes: hex, `-` for empty, `~` for none."""
    if b is None:
        return "~"
    return bytes(b).hex() or "-"


class Run:
    def __init__(self, stubs=()):
        self.fw = Fw(0x81000000, IMG)
        self.mu = self.fw.mu
        self.log = []
        self.env = {}
        self.stubs = {}
        for addr, name in stubs:
            self.stub(addr, name)

    def rd(self, a, n):
        return bytes(self.mu.mem_read(a & 0x1FFFFFFF, n))

    def rw(self, a):
        return struct.unpack(">I", self.rd(a, 4))[0]

    def cstr(self, a):
        out = b""
        while self.rd(a + len(out), 1) != b"\0":
            out += self.rd(a + len(out), 1)
        return out

    def reg(self, n):
        return u(self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)))

    def ret(self, v):
        self.mu.reg_write(mc.UC_MIPS_REG_2, se(u(v)))

    def stub(self, addr, name):
        self.fw.w32(addr, JR_RA)
        self.fw.w32(addr + 4, 0)
        self.stubs[addr] = name
        self.mu.hook_add(UC_HOOK_CODE, self.hit, begin=se(addr), end=se(addr))

    def hit(self, uc, addr, size, user):
        a = u(addr)
        getattr(self, "s_" + self.stubs[a])()

    def put(self, at, items):
        """Write zero-ended strings one after another from `at`; returns their addresses (0 for None)."""
        out = []
        for t in items:
            if t is None:
                out.append(0)
                continue
            out.append(at)
            self.fw.wb(at, t + b"\0")
            at += len(t) + 1
        return out

    def run(self, entry, args=(), count=2000000):
        for i, a in enumerate(args):
            self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(u(a)))
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(STACK_TOP))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        self.mu.emu_start(se(entry), se(SENTINEL), count=count)
        return self.reg(2)

    # stand-ins shared by the scenarios
    def s_getenv(self):
        name = self.cstr(self.reg(4))
        self.log.append("getenv " + hx(name))
        v = self.env.get(name)
        self.ret(0 if v is None else self.env_address[name])

    def seed_env(self, env):
        """env: name -> text or None; the texts are written where getenv will point."""
        self.env, self.env_address = {}, {}
        at = ENVTEXT
        for name, text in env.items():
            self.env[name] = text
            if text is not None:
                self.env_address[name] = at
                self.fw.wb(at, text + b"\0")
                at += len(text) + 1


def word_cases():
    return [b"", b"  ", b"\t\n ", b"abc", b" abc def", b"abc  ", b"a;b", b";", b";;a", b"a ;b", b"a; b", b"a;", b"  ;",
            b"'a b' c", b"\"x;y\" z", b"a'b c'd e", b"'unterminated more", b"\"\"", b"''x", b"x''y", b"a\"b\"c d",
            b"dksc(0,1,0)", b"dksc(0,1,0);dksc(0,2,0) net", b"p\xe9q r", b"\xe9", b"\x7f\x80 z", b"x\ty\nz", b"a\rb",
            b"\"q;r\";s", b"'q r'';t", b"a\x0bb\x0cc"]


def record_words(out):
    for text in word_cases():
        r = Run()
        r.fw.wb(TEXT, text + b"\0")
        r.fw.w32(CELL, TEXT)
        r.fw.wb(OUT, b"\xaa" * 64)
        v = r.run(WORD, [CELL, OUT])
        cursor = r.rw(CELL)
        out.append("word %s %d %s %d" % (hx(text), int(v != 0), hx(r.rd(OUT, 48)), cursor - TEXT))
    # a null cursor and a cursor at a null text leave everything alone
    r = Run()
    r.fw.w32(CELL, 0)
    r.fw.wb(OUT, b"\xaa" * 64)
    v = r.run(WORD, [CELL, OUT])
    out.append("wordnull %d %s %d" % (int(v != 0), hx(r.rd(OUT, 48)), r.rw(CELL)))


NAMES = [b"SystemPartition", b"OSLoader", b"OSLoadPartition", b"OSLoadFileName"]
CANDIDATE_ENVS = [
    (b"dksc(0,1,0)", b"unix"), (b"a;b;c", b"f"), (b"a", b"x;y;z"), (b"a;b", b"x;y;z"), (b"a;b;c", b"x;y"),
    (b"  p1  p2 ", b" f1 "), (b"'p 1';'p 2'", b"\"f;1\""), (b"p", None), (None, b"f"), (None, None), (b"", b"f"),
    (b"p", b""), (b" ", b" "), (b";", b";"), (b"a;;b", b"c"), (b"net(0)", b"bootp()host:/unix"),
]


def record_candidates(out):
    for first_start in (0, 1):
        for pair in CANDIDATE_ENVS:
            decoy = (b"decoy", b"decoy")
            values = (pair + decoy) if first_start else (decoy + pair)
            env = dict(zip(NAMES, values))
            r = Run([(GETENV, "getenv")])
            r.seed_env(env)
            r.fw.w32(FIRST_START, first_start)
            out.append("cand %d %s" % (first_start, " ".join(hx(env[n]) for n in NAMES)))
            for first in (1, 0, 0, 0, 1, 0, 0):
                r.log = []
                v = r.run(CANDIDATE, [first])
                names = ",".join(l.split()[1] for l in r.log) or "-"
                out.append("  call %d %s %s" % (first, names, hx(r.cstr(v)) if v else "~"))


PARTITION_ENVS = [(None, None), (b"", None), (None, b""), (b"a", None), (None, b"b"), (b"a", b"b"), (b"a;b", b"c;d"),
                  (b"a;b;", b";c"), (b";", b";"), (b"longer partition text;second one", b"x"), (b"", b"")]


def record_partitions(out):
    for system, load in PARTITION_ENVS:
        r = Run([(GETENV, "getenv")])
        r.seed_env({b"SystemPartition": system, b"OSLoadPartition": load})
        r.fw.wb(PARTITION_BUFFER, b"x" * 96)
        v = r.run(PARTITION)
        names = ",".join(l.split()[1] for l in r.log)
        out.append("part %s %s %s %d %s" % (hx(system), hx(load), names, int(v != 0), hx(r.rd(PARTITION_BUFFER, 64))))


class Failure(Run):
    def __init__(self):
        super().__init__([(0x81047E30, "restart"), (0x810442DC, "printf"), (0x810465B0, "errno")])

    def s_restart(self):
        self.log.append("restart %d" % self.reg(4))

    def s_printf(self):
        fmt = self.cstr(self.reg(4))
        arg = self.cstr(self.reg(5)) if b"%s" in fmt else None
        self.log.append("printf %s %s" % (hx(fmt), hx(arg)))

    def s_errno(self):
        self.log.append("errno %d %s" % (self.reg(4), "0x%x" % self.reg(5)))


def record_failures(out):
    for rc in (1, 7, 8, 14, 20, 34, 35, 99):
        for named in (0, 1):
            r = Failure()
            prog, boot = r.put(STRINGS, [b"progname", b"bootfile"])
            r.fw.w32(STRINGS + 0x100, prog)
            r.run(FAILURE, [rc, STRINGS + 0x100, boot, named])
            out.append("fail %d %d %s" % (rc, named, ",".join(r.log)))


class Boot(Run):
    """The boot command with the rest of the firmware replaced: every call out is logged."""

    NAMES = {
        0x81047570: "candidate", 0x8103AA80: "init", 0x8103ACD4: "delete", 0x8103AEFC: "byname",
        0x81047F70: "flags", 0x81014858: "load_n", 0x81014928: "load_an", 0x81014DB8: "load_a", 0x81014C6C: "load",
        0x8103F830: "memory", 0x810442DC: "printf", 0x81040810: "setenv", 0x81047E30: "restart", 0x810465B0: "errno",
    }

    def __init__(self, candidate, fail_at, rc, memory):
        super().__init__([(a, n) for a, n in self.NAMES.items()])
        self.candidate, self.fail_at, self.rc, self.memory = candidate, fail_at, rc, memory
        self.deletes = 0
        self.fw.wb(0x81A30000, b"\0")

    def s_candidate(self):
        self.log.append("candidate %d" % self.reg(4))
        self.ret(0 if self.candidate is None else self.fw_text)

    def s_init(self):
        self.log.append("init")
        self.fw.w32(self.reg(4), self.put(STRINGS + 0xC00, [b"progname"])[0])

    def s_delete(self):
        self.deletes += 1
        self.log.append("delete " + hx(self.cstr(self.reg(4))))
        self.ret(int(self.deletes == self.fail_at))

    def s_byname(self):
        self.log.append("byname %s %d" % (hx(self.cstr(self.reg(4))), self.reg(5)))
        self.fw.w32(self.reg(6), self.reg(4))
        self.ret(0)

    def s_flags(self):
        self.log.append("flags %d" % self.reg(4))

    def load(self, name, extra=""):
        self.log.append("%s %s%s" % (name, hx(self.cstr(self.reg(4))), extra))
        self.ret(self.rc)

    def s_load_n(self):
        self.load("load_n", " 0x%x 0x%x %d" % (self.reg(5), self.reg(6), int(self.reg(7) != 0)))

    def s_load_an(self):
        self.load("load_an", " 0x%x" % self.reg(5))

    def s_load_a(self):
        self.load("load_a")

    def s_load(self):
        self.load("load")

    def s_memory(self):
        self.fw.w32(0x81A30100 + 4, 0x300)
        self.fw.w32(0x81A30100 + 8, 0x100)
        self.log.append("memory")
        self.ret(0x81A30100 if self.memory else 0)

    def s_printf(self):
        fmt = self.cstr(self.reg(4))
        arg = self.cstr(self.reg(5)) if b"%s" in fmt else None
        self.log.append("printf %s %s" % (hx(fmt), hx(arg)))

    def s_setenv(self):
        self.log.append("setenv %s %s" % (hx(self.cstr(self.reg(4))), hx(self.cstr(self.reg(5)))))

    def s_restart(self):
        self.log.append("restart %d" % self.reg(4))

    def s_errno(self):
        self.log.append("errno %d" % self.reg(4))


BOOT_ARGS = [
    [], [b"x"], [b"-a"], [b"-n"], [b"-f", b"file"], [b"-f"], [b"-f", b"a", b"b"], [b"--foo"], [b"-x"], [b"-"], [b"--"],
    [b"-a", b"-n", b"x", b"-f", b"y", b"--z"], [None, b"a"], [b"a", None], [b"-an"], [b"-f", b"f", b"-f", b"g"],
    [b"-f", None], [b"-f", b"-a"], [b"p1", b"p2", b"p3"], [b"-a", b"-n"], [b"-n", b"-f", b"k", b"root=/dev/x", b"--s"],
    [b"-a", b"x", b"-x", b"y"], [b"-fx", b"y"], [b"--", b"--"],
]


def record_boot(out):
    for args in BOOT_ARGS:
        for candidate, fail_at, rc, memory in [(b"dksc(0,1,0)/unix", None, 0, 1), (None, None, 0, 1),
                                               (b"dksc(0,1,0)/unix", 2, 0, 1), (b"dksc(0,1,0)/unix", 3, 0, 1),
                                               (b"dksc(0,1,0)/unix", None, 7, 1), (b"dksc(0,1,0)/unix", None, 8, 0),
                                               (b"dksc(0,1,0)/unix", None, 0, 0)]:
            r = Boot(candidate, fail_at, rc, memory)
            addrs = r.put(STRINGS, [t for t in args])
            r.fw_text = r.put(STRINGS + 0x800, [candidate])[0]
            for i, a in enumerate(addrs):
                r.fw.w32(ARGV + 4 * (i + 1), a)
            r.fw.w32(ARGV, 0)
            v = r.run(BOOT, [len(args) + 1, ARGV, 0, 0])
            frame = STACK_TOP - 1216
            flags = [r.rw(frame + off) for off in (68, 76, 72)]
            f = r.rw(BOOT_FILE)
            out.append("boot %s %s %s %d %d %d" % (",".join(hx(a) for a in args) or "!", hx(candidate), fail_at or "-", rc, memory, v))
            out.append("  flags %d %d %d" % tuple(flags))
            out.append("  file %s" % (hx(r.cstr(f)) if f else "~"))
            for line in r.log:
                out.append("  log " + line)


class Start(Run):
    NAMES = {
        0x81046494: "display", 0x81016EBC: "ioctl", 0x8100E2A0: "signal", 0x810464C0: "setjmp", 0x8103BEC8: "gui",
        0x8103D4E4: "gui", 0x8103CE0C: "gui", 0x8103BDE0: "gui", 0x8103D61C: "gui", 0x8103D78C: "gui", 0x8103D464: "gui",
        0x8103CD04: "gui", 0x810458F0: "gui", 0x8104584C: "gui", 0x81045900: "gui", 0x81042870: "gui",
        0x8103AA80: "gui", 0x8103ACD4: "gui", 0x81040810: "gui", 0x81014C6C: "load", 0x810442DC: "printf", 0x810465B0: "errno",
        GETENV: "getenv",
    }

    def __init__(self, rc):
        super().__init__([(a, n) for a, n in self.NAMES.items()])
        self.rc = rc

    def s_display(self):
        self.ret(0)

    def s_ioctl(self):
        self.ret(0)

    def s_signal(self):
        self.ret(0)

    def s_setjmp(self):
        self.ret(0)

    def s_gui(self):
        self.ret(0)

    def s_load(self):
        self.log.append("load")
        self.ret(self.rc)

    def s_printf(self):
        fmt = self.cstr(self.reg(4))
        arg = self.cstr(self.reg(5)) if b"%s" in fmt else None
        self.log.append("printf %s %s" % (hx(fmt), hx(arg)))

    def s_errno(self):
        self.log.append("errno %d %s" % (self.reg(4), hx(self.cstr(self.reg(5))) if self.reg(5) else "-"))


def record_start(out):
    for rc in (0, 1, 7, 8, 14, 20, 34, 99):
        r = Start(rc)
        r.seed_env({b"OSLoadPartition": b"part", b"OSLoadFileName": b"file", b"SystemPartition": b"part",
                    b"OSLoader": b"file", b"OSLoadOptions": b"x"})
        r.fw.w32(FIRST_START, 0)
        v = r.run(START, [0, 0, 0])
        out.append("start %d %d %s" % (rc, v, ",".join(r.log)))


GO = 0x810478C0
SINGLE = 0x810474A0
BOOT_ENTRY_WORD, ENV_TABLE_WORD, VERBOSE_WORD = 0x810F3150, 0x81072430, 0x810720D4
PARSE, INIT, DELETE, RESTART_BLOCK, RUN_AT = 0x81046E98, 0x8103AA80, 0x8103ACD4, 0x81047E80, 0x8101499C
COUNT_WORD = 0x11B * 4
TEXT_LO, TEXT_HI = 0x81048E70, 0x81054100


class Go(Run):
    """The go command with the rest replaced: the number parser accepts a whole lowercase hex word, the
    table counts the words added, and the run-at-address entry logs what it was given."""

    def __init__(self, fail_at):
        super().__init__([(PARSE, "parse"), (INIT, "init"), (DELETE, "delete"), (RESTART_BLOCK, "restart"), (RUN_AT, "run")])
        self.fail_at, self.deletes = fail_at, 0

    def s_parse(self):
        text = self.cstr(self.reg(4))
        digits = len(text) - len(text.lstrip(b"0123456789abcdef"))
        self.log.append("parse " + hx(text))
        self.fw.w32(self.reg(5), int(text[:digits] or b"0", 16) & 0xFFFFFFFF)
        self.ret(self.reg(4) + digits)

    def s_init(self):
        self.log.append("init")
        self.fw.w32(self.reg(4) + COUNT_WORD, 0)

    def s_delete(self):
        self.deletes += 1
        self.log.append("delete " + hx(self.cstr(self.reg(4))))
        self.fw.w32(self.reg(5) + COUNT_WORD, self.rw(self.reg(5) + COUNT_WORD) + 1)
        self.ret(int(self.deletes == self.fail_at))

    def s_restart(self):
        self.log.append("restart")

    def s_run(self):
        sp = self.reg(29)
        self.log.append("run 0x%x %d %d env 0x%x" % (self.reg(4), self.reg(5), self.reg(7) and self.rw(self.reg(7) + COUNT_WORD), self.rw(sp + 16)))
        self.ret(0x1234)


GO_ARGS = [[b"go"], [b"go", b"80010000"], [b"go", b"zz"], [b"go", b"8001zz"], [b"go", b""], [b"go", b"80010000", b"a", b"b"],
           [b"go", b"x", b"y"], []]


def record_go(out):
    for args in GO_ARGS:
        for boot_file, fail_at in [(None, None), (b"unix", None), (b"unix", 1), (None, 1), (b"unix", 2)]:
            r = Go(fail_at)
            addrs = r.put(STRINGS, args)
            for i, a in enumerate(addrs):
                r.fw.w32(ARGV + 4 * i, a)
            r.fw.w32(BOOT_ENTRY_WORD, 0x80020000)
            r.fw.w32(ENV_TABLE_WORD, 0x81072000)
            file_at = r.put(STRINGS + 0x800, [boot_file])[0]
            r.fw.w32(BOOT_FILE, file_at)
            v = r.run(GO, [len(args), ARGV, 0, 0])
            out.append("go %s %s %s %d" % (",".join(hx(a) for a in args) or "!", hx(boot_file), fail_at or "-", v))
            for line in r.log:
                out.append("  log " + line)


class Single(Run):
    """The single command with every routine it calls replaced by a logging stand-in; the graphical-menu
    check answers `menu`. Arguments that point at the firmware's text are logged with the text."""

    CALLEES = [0x81040810, 0x810463B0, 0x81046414, 0x810457DC, 0x8104577C, 0x81045A20, 0x810439D4, 0x81043560, 0x810457AC,
               0x810442DC, 0x81043720, 0x81000578]

    def __init__(self, menu):
        super().__init__()
        self.menu = menu
        for a in self.CALLEES:
            self.stub(a, "call")

    def hit(self, uc, addr, size, user):
        a = u(addr)
        parts = []
        for n in (4, 5, 6):
            v = self.reg(n)
            parts.append("0x%x" % v + (":" + hx(self.cstr(v)) if TEXT_LO <= v < TEXT_HI else ""))
        self.log.append("call 0x%x %s" % (a, " ".join(parts)))
        self.ret(self.menu if a == 0x810463B0 else 0)


def record_single(out):
    for verbose in (0, 1):
        for menu in (0, 1):
            r = Single(menu)
            r.fw.w32(VERBOSE_WORD, verbose)
            v = r.run(SINGLE, [0, 0, 0, 0])
            out.append("single %d %d %d" % (verbose, menu, v))
            for line in r.log:
                out.append("  log " + line)


def main():
    out = ["# SGI's Start System, boot and ls routines run under Unicorn (tests/record/boot_start_system.py)."]
    record_words(out)
    record_candidates(out)
    record_partitions(out)
    record_failures(out)
    record_boot(out)
    record_start(out)
    record_go(out)
    record_single(out)
    print("\n".join(out))


main()
