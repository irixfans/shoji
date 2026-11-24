"""Record SGI's exception reports and handler tables under Unicorn, as tests/exception_tables_stock.txt.

    tools/toolchain/ctr DIR python3 -I /src/windo2/prom/firmware/tests/record/exception_tables.py

DIR/rec/fw418.flat is the 4.18 firmware segment; its chunks are placed by their load-map addresses.
Stand-ins log in the form the host test expects, and the calls that never return stop the run.
"""
import re
import struct
import sys

import unicorn.mips_const as mc
from unicorn import UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_MIPS64, Uc

FLAT = sys.argv[1] if len(sys.argv) > 1 else "/w/rec/fw418.flat"
OUT = sys.argv[2] if len(sys.argv) > 2 else "/w/exception_tables_stock.txt"
IMG = open(FLAT, "rb").read()

RAM = 0x02000000
SENTINEL = 0x80700000
STACK = 0x80800000
RECORD = 0x81061838
FRAME = 0x81062000
DUMP = 0x81058A58
CURRENT = 0x81061824
DEF = 0x8101883C
FCR31 = 0x800

CALLS = dict(
    install=0x81018514, remove=0x8101867C, unexpected=0x8101883C, report=0x810188CC,
    report_current=0x81018D70, saved_regs=0x81018D98, cache_decode=0x81018FE0,
)
PRINTF, PUTS, PANIC, LONGJMP = 0x810442DC, 0x810393E0, 0x8103A76C, 0x810464FC
CRASH_ECC, SPIN, RESET, CURRENT_CPU, FCR_READ = 0x81002AB8, 0x81017DD0, 0x81018320, 0x8103A678, 0x81022C1C
TABLE_NAMES = {0x81058958: "@T_EXC", 0x81058AD0: "@T_STATUS", 0x81058DD4: "@T_CAUSE", 0x8105953C: "@T_CACHE"}
FAULT, INT, CACHE = 0x81058980, 0x81058A00, 0x81058A40

CONV = re.compile(r"%(?:[-#0 +]*\d*(?:\.\d+)?)(ll|l|h)?([a-zA-Z])")


def tok(n):
    n &= 0xFFFFFFFF
    if n == DEF:
        return "@DEF"
    return TABLE_NAMES.get(n, "0x%x" % n)


def hexs(b):
    return b.hex()


def cstr_of(mu, a):
    out = b""
    while True:
        c = bytes(mu.mem_read(a & 0x1FFFFFFF, 1))
        if c == b"\0":
            return out
        out += c
        a += 1


def se(a):
    return a | 0xFFFFFFFF00000000 if a & 0x80000000 else a


def patch(uc, addr, words):
    uc.mem_write(addr & 0x1FFFFFFF, b"".join(struct.pack(">I", w) for w in words))


def load(uc):
    uc.mem_write(0x81000000 & 0x1FFFFFFF, IMG[0x0:0x48E70])
    uc.mem_write(0x81048E70 & 0x1FFFFFFF, IMG[0x48E78:0x48E78 + 0xB290])
    uc.mem_write(0x81054100 & 0x1FFFFFFF, IMG[0x54110:0x54110 + 0xBEE0])
    uc.mem_write(SENTINEL & 0x1FFFFFFF, bytes(8))


class Run:
    """One case: a fresh image with the stand-ins in place."""

    def __init__(self):
        self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        self.mu.mem_map(0, RAM)
        load(self.mu)
        self.log = []
        self.stopped = False
        mu = self.mu
        patch(mu, PRINTF, [0x03E00008, 0])
        patch(mu, PUTS, [0x03E00008, 0])
        patch(mu, RESET, [0x03E00008, 0])
        patch(mu, CURRENT_CPU, [0x03E00008, 0x00001025])
        patch(mu, FCR_READ, [0x03E00008, 0x34020000 | FCR31])
        mu.hook_add(UC_HOOK_CODE, self.h_printf, begin=se(PRINTF), end=se(PRINTF))
        mu.hook_add(UC_HOOK_CODE, self.h_puts, begin=se(PUTS), end=se(PUTS))
        mu.hook_add(UC_HOOK_CODE, self.h_reset, begin=se(RESET), end=se(RESET))
        mu.hook_add(UC_HOOK_CODE, self.h_panic, begin=se(PANIC), end=se(PANIC))
        mu.hook_add(UC_HOOK_CODE, self.h_longjmp, begin=se(LONGJMP), end=se(LONGJMP))
        mu.hook_add(UC_HOOK_CODE, self.h_crash, begin=se(CRASH_ECC), end=se(CRASH_ECC))
        mu.hook_add(UC_HOOK_CODE, self.h_spin, begin=se(SPIN), end=se(SPIN))

    # memory and registers
    def w32(self, a, v):
        self.mu.mem_write(a & 0x1FFFFFFF, struct.pack(">I", v & 0xFFFFFFFF))

    def r32(self, a):
        return struct.unpack(">I", bytes(self.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def arg(self, i):
        return self.reg(4 + i) if i < 4 else self.r32(self.reg(29) + 16 + 4 * (i - 4))

    def stop(self, line):
        self.log.append(line)
        self.stopped = True
        self.mu.emu_stop()

    # stand-ins
    def h_printf(self, uc, addr, size, user):
        fmt = cstr_of(uc, self.reg(4))
        tokens = []
        slot = 1
        for m in CONV.finditer(fmt.decode("latin1")):
            if m.group(2) == "%":
                continue
            if m.group(2) == "s":
                tokens.append("s:" + hexs(cstr_of(uc, self.arg(slot))))
                slot += 1
            elif m.group(2) in "rR":
                # the value, then the field table the printf reads
                tokens.append(tok(self.arg(slot)))
                tokens.append(tok(self.arg(slot + 1)))
                slot += 2
            else:
                tokens.append(tok(self.arg(slot)))
                slot += 1
        self.log.append(" ".join(["P", hexs(fmt)] + tokens))
        uc.reg_write(mc.UC_MIPS_REG_2, 0)

    def h_puts(self, uc, addr, size, user):
        self.log.append("S " + hexs(cstr_of(uc, self.reg(4))))

    def h_reset(self, uc, addr, size, user):
        self.log.append("R")

    def h_panic(self, uc, addr, size, user):
        self.stop("X " + hexs(cstr_of(uc, self.reg(4))))

    def h_longjmp(self, uc, addr, size, user):
        self.stop("J 0x%x %d" % (self.reg(4), self.reg(5)))

    def h_crash(self, uc, addr, size, user):
        self.stop("E")

    def h_spin(self, uc, addr, size, user):
        self.stop("Z")

    def call(self, name, args):
        self.stopped = False
        for i, a in enumerate(args):
            self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(a & 0xFFFFFFFF))
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        self.mu.emu_start(se(CALLS[name]), se(SENTINEL), 0, 5_000_000)
        if self.stopped:
            return "stop"
        if name in ("install", "remove"):
            return str(self.reg(2))
        return "void"

    def state(self):
        rec = [tok(self.r32(RECORD + 4 * i)) for i in range(128)]
        fault = [tok(self.r32(FAULT + 4 * i)) for i in range(32)]
        ints = [tok(self.r32(INT + 4 * i)) for i in range(8)]
        cache = [tok(self.r32(CACHE + 4 * i)) for i in range(3)]
        return [
            "state rec " + " ".join(rec),
            "state fault " + " ".join(fault),
            "state int " + " ".join(ints),
            "state cache " + " ".join(cache),
            "state flag 0x%x" % self.r32(DUMP),
            "state cur " + tok(self.r32(CURRENT)),
        ]


def case_text(name, sets, calls):
    """Run `calls` in order after `sets`, writing the case's lines."""
    run = Run()
    out = ["case " + name]
    for s in sets:
        kind, key, val = s
        keytxt = "0x%x" % key if kind == "mem" else str(key)
        out.append("set %s %s 0x%x" % (kind, keytxt, val))
        if kind == "rec":
            run.w32(RECORD + 4 * key, val)
        elif kind == "frame":
            run.w32(FRAME + key, val)
        elif kind == "mem":
            run.w32(key, val)
        elif kind == "dump":
            run.w32(DUMP, val)
    for fn, args in calls:
        run.log = []
        ret = run.call(fn, args)
        out.append("call %s %s" % (fn, " ".join("0x%x" % a for a in args)))
        out.append("ret " + ret)
        out.extend("log " + line for line in run.log)
        out.extend(run.state())
    return out


def std_report(sets_extra=(), code=0, cause=0x04):
    """A report's record and frame: EPC, BadVAddr, Status, cause and code, and a return address."""
    base = [
        ("rec", 1, 0x80100010), ("rec", 4, 0x80100040), ("rec", 5, cause), ("rec", 7, 0x34000003),
        ("rec", 8, code), ("rec", 18, FRAME), ("frame", 0x7C, 0x80100020),
    ]
    for i in range(0x40):
        base.append(("frame", 4 * i, 0x10000000 + 0x101 * i))
    return base + list(sets_extra)


def main():
    lines = ["# Recorded by tests/record/exception_tables.py under Unicorn from the 4.18 firmware segment.",
             "# Words print as @DEF (the default handler), @T_* (a field table) or hex."]
    cases = []
    cases.append(("install-ok", [], [
        ("install", [0x105, 0x81000100]), ("install", [0x207, 0x81000200]), ("install", [0x502, 0x81000300])]))
    cases.append(("install-refused", [], [
        ("install", [0x100, 0x81000002]), ("install", [0x100, 0x81000100]), ("install", [0x120, 0x81000100]),
        ("install", [0x208, 0x81000100]), ("install", [0x503, 0x81000100]), ("install", [0x300, 0x81000100]),
        ("install", [0x12345105, 0x81000100]), ("install", [0x0, 0x81000100])]))
    cases.append(("install-fill", [], [("install", [0x400, 0x81000400])]))
    cases.append(("remove", [], [
        ("install", [0x105, 0x81000100]), ("remove", [0x105]), ("remove", [0x207]), ("remove", [0x502])]))
    cases.append(("remove-refused", [], [
        ("remove", [0x100]), ("remove", [0x120]), ("remove", [0x208]), ("remove", [0x503]),
        ("remove", [0x300]), ("remove", [0x10000005])]))
    cases.append(("remove-fill", [], [("install", [0x105, 0x81000100]), ("remove", [0x400])]))
    cases.append(("unexpected-longjmp", [("rec", 19, 0x81062100)], [("unexpected", [])]))
    cases.append(("unexpected-panic", std_report(), [("unexpected", [])]))
    cases.append(("report-nested", std_report([("rec", 13, 1)], code=3), [("report", [0])]))
    cases.append(("report-nested-ecc", std_report([("rec", 13, 2), ("rec", 21, 0x80100050)], code=5),
                  [("report", [0])]))
    cases.append(("report-code2", std_report(cause=0x08, code=2), [("report", [0])]))
    cases.append(("report-code5", std_report([("rec", 21, 0x80100050), ("rec", 20, 0x40000000 | 0x10000000)],
                                             code=5, cause=0x10), [("report", [0])]))
    cases.append(("report-no-regs", std_report([("dump", 0, 0)], code=1), [("report", [0])]))
    cases.append(("report-current", std_report(code=0), [("report_current", [])]))
    cases.append(("saved-regs-empty-frame", [("rec", 18, 0)], [("saved_regs", [0])]))
    cases.append(("saved-regs", std_report(), [("saved_regs", [0])]))
    for c in range(32):
        extra = []
        if c == 10:
            extra = [("mem", 0x80100010, 0xDEADBEEF)]
        cases.append(("report-cause-%d" % c, std_report(extra, code=0, cause=c << 2), [("report", [0])]))
    cases.append(("report-cause-bd", std_report(code=0, cause=0x80000000 | (6 << 2)), [("report", [0])]))
    cases.append(("cache-decode", [], [("cache_decode", [v]) for v in (
        0x00000000, 0x80000000, 0x40000000, 0x20000000, 0x30000000, 0x10000000, 0x08000000, 0x04000000,
        0x02000000, 0x01000000, 0x3C000000, 0x2C000000, 0x28000000, 0x24000000, 0x80000000 | 0x08000000,
        0x80000000 | 0x04000000, 0x40000000 | 0x20000000, 0x7F000000, 0xFFFFFFFF)]))
    for name, sets, calls in cases:
        lines.extend(case_text(name, sets, calls))
    open(OUT, "w").write("\n".join(lines) + "\n")
    print("wrote", OUT, len(lines), "lines")


if __name__ == "__main__":
    main()
