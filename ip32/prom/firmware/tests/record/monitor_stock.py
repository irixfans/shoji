"""Record SGI's command-monitor parsing routines, the error text, the byte swaps and the checksum
under Unicorn. Writes tests/monitor_stock.txt, which the monitor_commands, libc_errno_strings,
libc_endian_cksum and hinv unit tests replay, and tools/check_firmware.py reads the command table from.

    tools/re-run --workspace DIR python3 rec/monitor_stock.py > monitor_stock.txt

DIR/rec holds uc.py, fw418.flat (made by fw418_flat.py from the promkit segment) and this script.
getenv is replaced by a stub that saves the name
it was asked for and returns the word at ENV_VALUE; the failure routine (0x8103f7f8) is a hook that
records its message and stops. Every record is one line, bytes in hex.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import load_flat, se

EXPAND = 0x8103F350
NEXT_WORD = 0x8103E160
FAIL = 0x8103F7F8
GETENV = 0x81040850
RANGE_STATUS = 0x81039980
GET_DESCRIPTOR = 0x81016410
HEAD = 0x80710000          # the head the descriptor stub hands out
NODES = 0x80660000
SCALE32 = 0x81046E00
SCALE64 = 0x81046EB8
RANGE = 0x8103E4C8
FIND = 0x8103E30C
ERRNO = 0x81046550
CKSUM = 0x81040EDC
SWAP16 = 0x81040F54
SWAP32 = 0x81040F6C
SWAP32_ARRAY = 0x81040F94
SWAP16_ARRAY = 0x81040FDC
PATH_NAME = 0x810455D0
TABLE = 0x81054100
BUF = 0x80600000
ENV_SLOT = 0x80710000      # the name asked for
ENV_VALUE = 0x80710004     # what the stub returns
ENV_TEXT = 0x80610000
LINE = 0x80620000
CELL = 0x80630000
OUT = 0x80640000
NODE = 0x80650000
EXPANDED = 0x81072298


def word(fw, a):
    return struct.unpack(">I", bytes(fw.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]


def rd(fw, a, n):
    return bytes(fw.mu.mem_read(a & 0x1FFFFFFF, n))


def retval(fw):
    return fw.mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF


def hx(b):
    return b.hex() if b else "-"


class Machine:
    def __init__(self):
        self.fw = load_flat("/work/rec/fw418.flat")
        fw = self.fw
        for i, w in enumerate((0x3C018071, 0xAC240000, 0x8C220004, 0x03E00008, 0)):
            fw.w32(GETENV + 4 * i, w)
        self.failed = None
        fw.mu.hook_add(UC_HOOK_CODE, self.hook, begin=se(FAIL), end=se(FAIL))

    def hook(self, uc, address, size, user):
        a0 = uc.reg_read(mc.UC_MIPS_REG_4) & 0xFFFFFFFF
        self.failed = self.fw.cstr(a0)
        uc.emu_stop()

    def run(self, addr, args=()):
        self.failed = None
        self.fw.call(addr, args)
        return retval(self.fw)

    def cstr_at(self, a):
        return self.fw.cstr(a) if a else None

    def put(self, a, data):
        self.fw.wb(a, data + b"\0")


def expand_records(m):
    envs = [None, b"d", b"", b"a b", b"x" * 100]
    lines = [b"", b"plain", b"help version", b"$console", b"${console}", b"x$console", b"$console$console", b"$", b"$$",
             b"$ x", b"${}", b"${console", b"$console_x", b"$1", b"'$console'", b"'a b'", b'"a b"', b'"$console"',
             b'"x$console y"', b'"\\$console"', b"\\$console", b"\\", b"a\\", b"\\\\", b"a\\ b", b'"a', b"'a", b'"a\\"b"',
             b"'a\\'b'", b'"a"b"c"', b'""', b"''", b'"$console""$console"', b"$console" * 20, b"y" * 125,
             b"y" * 126, b"y" * 127, b'"' + b"y" * 120 + b'"', b'"$console' + b"y" * 118 + b'"', b'"\\\\$console"',
             b"${a b}", b"${con sole}", b"$a-b", b"$a.b", b"a'b$c'd", b"'$a'$a'$a'"]
    for nested in (0, 1):
        for env in envs if nested == 0 else envs[:2]:
            for line in lines:
                if env is not None and b"$" not in line:
                    continue
                m.fw.w32(ENV_VALUE, ENV_TEXT if env is not None else 0)
                if env is not None:
                    m.put(ENV_TEXT, env)
                m.fw.w32(ENV_SLOT, 0)
                m.put(LINE, line)
                r = m.run(EXPAND, (LINE, nested))
                name = m.cstr_at(word(m.fw, ENV_SLOT))
                if m.failed is not None:
                    res = "err " + hx(m.failed)
                else:
                    res = "ok " + hx(m.cstr_at(r))
                print("expand %d %s %s => %s %s" % (nested, hx(env) if env is not None else "none", hx(line), res, hx(name)))


def word_records(m):
    lines = [b"", b"a", b"a b", b"  a   b  ", b"'a b' c", b'"a b"c', b'a"b c"d', b'a"b', b"'", b'"', b'""', b"''", b'"" a',
             b"a ''", b"'a'b'c'", b"\\a", b"a\\ b", b"x" * 125, b"x" * 126, b"x" * 127, b'"' + b"x" * 125, b"'" + b"x" * 126,
             b"'" + b"x" * 124 + b"'y", b"a\tb", b"a\x0bb", b"   ", b"a   ", b"  'b'  "]
    for line in lines:
        m.put(LINE, line)
        m.fw.w32(CELL, LINE)
        toks = []
        status = "ok"
        while True:
            if m.fw.cstr(word(m.fw, CELL)) == b"" and toks != [] or (toks == [] and line == b""):
                break
            r = m.run(NEXT_WORD, (CELL,))
            if m.failed is not None:
                status = "err " + hx(m.failed)
                break
            if r == 0:
                status = "empty"
                break
            toks.append(m.fw.cstr(r))
            if rd(m.fw, word(m.fw, CELL), 1) == b"\0":
                break
        print("words %s => %s %s" % (hx(line), ",".join(hx(t) for t in toks) or "-", status))


def number_records(m):
    texts = [b"0", b"10", b"10k", b"10K", b"10m", b"10M", b"3p", b"3P", b"0x10", b"0x1ffk", b"12q", b"k", b"-1", b"7 ",
             b"0b101", b"010", b"4194304K", b"4095M", b"0x7fffffff", b"1P"]
    for t in texts:
        m.put(LINE, t)
        m.fw.w32(OUT, 0xDEADBEEF)
        r = m.run(SCALE32, (LINE, OUT))
        print("scale32 %s => %08x %d" % (hx(t), word(m.fw, OUT), r - LINE))
    for t in texts + [b"0x123456789", b"0xffffffffffk", b"0x100000000M"]:
        m.put(LINE, t)
        m.fw.w32(OUT, 0xDEAD0001)
        m.fw.w32(OUT + 4, 0xBEEF0002)
        r = m.run(SCALE64, (LINE, OUT))
        print("scale64 %s => %08x%08x %d" % (hx(t), word(m.fw, OUT), word(m.fw, OUT + 4), r - LINE))
    ranges = [b"0", b"100", b"101", b"0x1000", b"100#4", b"100#0", b"100#4k", b"100:200", b"100:100", b"100:90", b"100:", b"100#",
              b"1k:2k", b"0x2003:0x2010", b"100x", b"#5", b":5", b"7:3", b"100:1M", b"100#2m"]
    for size in (1, 2, 4, 8, 4096):
        for t in ranges:
            m.put(LINE, t)
            for i in range(3):
                m.fw.w32(OUT + 4 * i, 0xA0A0A000 + i)
            r = m.run(RANGE, (LINE, size, OUT))
            print("range %s %d => %d %08x %08x %08x" % (hx(t), size, r, word(m.fw, OUT), word(m.fw, OUT + 4), word(m.fw, OUT + 8)))


def find_records(m):
    names = []
    p = TABLE
    while word(m.fw, p):
        names.append(m.fw.cstr(word(m.fw, p)))
        p += 12
    print("table %s" % ",".join(hx(n) for n in names))
    probes = names + [n.lstrip(b".") for n in names] + [b"", b".", b"..", b"?", b"Help", b"he", b"helpx", b"version ", b".checksum2", b"zzz"]
    for n in probes:
        m.put(LINE, n)
        r = m.run(FIND, (TABLE, LINE))
        print("find %s => %d" % (hx(n), -1 if r == 0 else (r - TABLE) // 12))


def table_records(m):
    """The command table as stock built it: name, handler address and usage text of every entry, then its end."""
    for i in range(29):
        a = TABLE + 12 * i
        name, handler, usage = word(m.fw, a), word(m.fw, a + 4), word(m.fw, a + 8)
        print("cmd %d %s %08x %s" % (i, hx(m.cstr_at(name)), handler, hx(m.cstr_at(usage))))


def range_status_records(m):
    """0x81039980 over scripted descriptor lists. The routine that hands out descriptors is replaced by
    one that returns HEAD for 0 and the next pointer (offset 16) otherwise."""
    for i, w in enumerate((0x3C018071, 0x14800003, 0, 0x03E00008, 0x8C220000, 0x03E00008, 0x8C820010)):
        m.fw.w32(GET_DESCRIPTOR + 4 * i, w)
    lists = [[], [(1, 0, 0x100)], [(3, 0, 0x100), (1, 0x100, 0x100)], [(1, 0x10, 0x10), (2, 0x30, 0x10)],
             [(2, 0x7FFF0, 0x20)], [(1, 0x10, 0)]]
    addrs = [0x7FFFFFFF, 0x80000000, 0x80000FFF, 0x80010000, 0x80100000, 0x800FFFFF, 0x80300000, 0x9FFFFFFF, 0xA0000000,
             0xA0011000, 0xBFFFFFFF, 0xC0000000, 0x00010000, 0x80100FFF, 0x80030000, 0x800FFF00, 0x1FFFFFFF]
    lens = [0, 1, 0x1000, 0x10000, 0x100000, 0xFFFFF000, 0xFFFFFFFF]
    for n, nodes in enumerate(lists):
        for k, (typ, base, count) in enumerate(nodes):
            a = NODES + 0x20 * k
            m.fw.w32(a, typ)
            m.fw.w32(a + 4, base)
            m.fw.w32(a + 8, count)
            m.fw.w32(a + 16, a + 0x20 if k + 1 < len(nodes) else 0)
        m.fw.w32(HEAD, NODES if nodes else 0)
        print("nodes %d %s" % (n, ",".join("%d:%d:%d" % x for x in nodes) or "-"))
        for addr in addrs:
            for length in lens:
                print("rangestatus %d %08x %08x => %08x" % (n, addr, length, m.run(RANGE_STATUS, (addr, length))))


def errno_records(m):
    for code in list(range(-3, 42)) + [0x7FFFFFFF, 0x80000000]:
        r = m.run(ERRNO, (code & 0xFFFFFFFF,))
        print("errno %d => %s" % (code, hx(m.cstr_at(r))))


def endian_records(m):
    for base, parity in ((BUF, 0), (BUF + 1, 1)):
        for data in (b"", b"\x01", b"\x01\x02", b"\x01\x02\x03", b"\xff\xff\xff\xff\xff\xff", b"\x45\x00\x00\x1c\xff\xff\xff\xff\x7f",
                     bytes(range(1, 40)), b"\xff" * 33, b"\x80\x00\x80\x00\x80\x00\x80\x00"):
            for seed in (0, 0x1234, 0xFFFF, 0xFFFFFFF0, 0x80000000):
                m.fw.wb(base, data + b"\0\0")
                r = m.run(CKSUM, (base, len(data), seed))
                print("cksum %d %s %08x => %08x" % (parity, hx(data), seed, r))
    for v in (0, 1, 0x12, 0x1234, 0x12345, 0xAABBCCDD, 0xFFFFFFFF, 0x8000, 0xFF00FF00):
        print("swap16 %08x => %08x" % (v, m.run(SWAP16, (v,))))
        print("swap32 %08x => %08x" % (v, m.run(SWAP32, (v,))))
    arr = bytes(range(0x11, 0x11 + 24))
    for n in (0, 1, 2, 5):
        m.fw.wb(BUF, arr)
        m.run(SWAP32_ARRAY, (BUF, n))
        print("swap32array %d => %s" % (n, hx(rd(m.fw, BUF, 24))))
        m.fw.wb(BUF, arr)
        m.run(SWAP16_ARRAY, (BUF, n))
        print("swap16array %d => %s" % (n, hx(rd(m.fw, BUF, 24))))


def path_records(m):
    for cls in range(0, 9):
        names = []
        for typ in range(0, 0x2B):
            m.fw.w32(NODE, cls)
            m.fw.w32(NODE + 4, typ)
            r = m.run(PATH_NAME, (NODE,))
            names.append(hx(m.cstr_at(r)))
        print("pathname %d => %s" % (cls, ",".join(names)))


def main():
    m = Machine()
    expand_records(m)
    m = Machine()
    word_records(m)
    m = Machine()
    number_records(m)
    find_records(m)
    errno_records(m)
    endian_records(m)
    path_records(m)
    table_records(m)
    m = Machine()
    range_status_records(m)


main()
