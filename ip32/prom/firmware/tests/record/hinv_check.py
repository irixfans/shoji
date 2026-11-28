"""Run SGI's hinv routines and ours under Unicorn on the same synthetic trees and compare what they print.

    tools/re-run --workspace DIR python3 rec/hinv_check.py STOCK.flat OURS.bin OURS.nm [record OUT.txt]

DIR/rec holds uc.py, fw418_flat.py, this script and its inputs: STOCK.flat (fw418_flat.py's output) and
OURS.bin, OURS.nm from tools/hinv_keep_build.py, which links every routine the link would otherwise drop
until the monitor's command table calls hinv_command. Both builds run the real routines; only
printf_console, the heap, the CPU clock's measured rate and the free-memory list's head are stubbed, and the
stub for printf renders the text so the two builds compare as text. With `record OUT` it also writes the
stock cache lines, which hinv.rs's host tests read. Exits 1 if any record differs.
"""
import re
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN
from uc import Fw, RAM, SENTINEL, STACK, se
import fw418_flat

STOCK = dict(
    command=0x8103FB00, summary=0x810401B8, raw=0x8103FE44, data=0x8103FC50, path=0x810456E4, top_free=0x8103F830,
    fits=0x8103F8B4, listing=0x8103F954, printf=0x810442DC, malloc=0x8103B1E4, free=0x8103B484, mhz=0x81003208, root=0x81060A70,
    head=0x81061770, multi=0x81072420)

TREE = 0x80A00000
POOL = 0x80A80000
DESC = 0x80B00000
ARGS = 0x80B80000
HEAP = 0x80900000
NODE = 0x38
MAGIC = 0x4B45565E


class Fw5432(Fw):
    """uc.Fw on a MIPS IV core: our build uses movz and movn."""

    def __init__(self, base, image, bss_end=0x81080000):
        self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        self.mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
        self.mu.mem_map(0, RAM)
        self.mu.mem_write(base & 0x1FFFFFFF, bytes(image))
        self.mu.mem_write((base + len(image)) & 0x1FFFFFFF, bytes(bss_end - base - len(image)))
        self.mu.mem_write(SENTINEL & 0x1FFFFFFF, bytes(8))


def layout(path):
    seg = open(path, "rb").read()
    flat = bytearray(fw418_flat.SIZE)
    for addr, off, n in fw418_flat.CHUNKS:
        flat[addr - fw418_flat.BASE:addr - fw418_flat.BASE + n] = seg[off:off + n]
    return bytes(flat)


class Build:
    def __init__(self, flat, addrs):
        self.a = addrs
        self.fw = Fw5432(0x81000000, flat)
        self.mu = self.fw.mu
        self.text = ""
        self.pending = None
        self.heap = HEAP
        for name in ("printf", "malloc", "free", "mhz"):
            at = se(addrs[name])
            self.mu.hook_add(UC_HOOK_CODE, self.stub, user_data=name, begin=at, end=at)

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def stub(self, uc, address, size, name):
        sp, ra = self.reg(29), self.reg(31)
        v0 = 0
        if name == "printf":
            words = [self.reg(5), self.reg(6), self.reg(7)]
            words += [self.word(sp + 16 + 4 * i) for i in range(12)]
            self.text += self.render(self.reg(4), words)
        elif name == "malloc":
            v0 = self.heap
            self.heap += (self.reg(4) + 15) & ~7
        elif name == "mhz":
            v0 = 97_500_000
        self.pending = (ra, v0, sp)
        uc.emu_stop()

    def word(self, a):
        return struct.unpack(">I", bytes(self.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]

    def render(self, fmt_addr, words):
        fmt = self.fw.cstr(fmt_addr).decode("latin-1")
        out, it = "", iter(words)
        for m in re.finditer(r"%(?:([-0 ]*)(\*|\d+)?(?:\.(\d+))?(l?)([diuxXsc%]))|([^%]+)", fmt):
            if m.group(6) is not None:
                out += m.group(6)
                continue
            flags, width, _prec, _l, conv = m.groups()[:5]
            if conv == "%":
                out += "%"
                continue
            if width == "*":
                width = struct.unpack(">i", struct.pack(">I", next(it)))[0]
            width = int(width) if width else 0
            v = next(it)
            if conv == "s":
                s = self.fw.cstr(v).decode("latin-1") if v else "(null)"
            elif conv == "c":
                s = chr(v & 0xFF)
            else:
                if conv in "di" and v & 0x80000000:
                    v -= 1 << 32
                s = ("%x" if conv == "x" else "%X" if conv == "X" else "%d") % v
            left = "-" in (flags or "") or width < 0
            if left:
                s = s.ljust(abs(width))
            elif "0" in (flags or "") and conv not in "sc":
                s = s.zfill(width)
            else:
                s = s.rjust(width)
            out += s
        return out

    def call(self, fn, args=()):
        mu = self.mu
        for i, v in enumerate(args):
            mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(v & 0xFFFFFFFF))
        mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
        mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        pc = fn
        for _ in range(100000):
            self.pending = None
            mu.emu_start(se(pc), se(SENTINEL))
            if self.pending is None:
                return self.reg(2)
            pc, v0, sp = self.pending
            mu.reg_write(mc.UC_MIPS_REG_2, se(v0))
            mu.reg_write(mc.UC_MIPS_REG_29, se(sp))
        raise RuntimeError("runaway")


class Tree:
    def __init__(self, b):
        self.b = b
        self.n = 0
        self.pool = POOL
        self.nodes = []
        self.last_child = {}
        b.fw.wb(TREE, bytes(0x10000))

    def text(self, s):
        a = self.pool
        self.b.fw.wb(a, s.encode() + b"\0")
        self.pool += (len(s) + 8) & ~3
        return a

    def blob(self, data):
        a = self.pool
        self.b.fw.wb(a, data)
        self.pool += (len(data) + 8) & ~3
        return a

    def add(self, cls, typ, key=0, flags=0, ident=None, parent=0, data=None):
        a = TREE + NODE * self.n
        self.n += 1
        fw = self.b.fw
        fw.w32(a, cls)
        fw.w32(a + 4, typ)
        fw.w32(a + 8, flags)
        fw.w32(a + 0x10, key)
        if ident is not None:
            fw.w32(a + 0x1C, len(ident) + 1)
            fw.w32(a + 0x20, self.text(ident))
        fw.w32(a + 0x24, parent)
        if data is not None:
            fw.w32(a + 0x18, len(data))
            fw.w32(a + 0x34, self.blob(data))
        if parent:
            prev = self.last_child.get(parent)
            fw.w32(prev + 0x28 if prev else parent + 0x2C, a)
            self.last_child[parent] = a
        self.nodes.append(a)
        return a


def cfg(self_, strings, tail=b""):
    """Configuration data: a word, four string addresses, then `tail`."""
    ptrs = [self_.text(s) if s is not None else 0 for s in strings]
    return struct.pack(">5I", 0, *ptrs) + tail


def build_trees(b, which):
    t = Tree(b)
    if which == "full":
        system = t.add(0, 0, ident="SGI-IP32")
        cpu = t.add(1, 1, key=0, ident="MIPS-R10000", parent=system)
        t.add(1, 2, ident="MIPS-R10000FPC", parent=cpu)
        for typ, key in ((3, 0x01050007), (4, 0x01050007), (5, 0x02060008), (6, 0x02060008), (7, 0x01060009), (8, 0x0107000A)):
            t.add(2, typ, key=key, parent=cpu)
        t.add(3, 9, key=0x40000, parent=system)
        t.add(3, 10, key=0x11, parent=system)
        gfx = t.add(5, 0x15, flags=0x50, ident="SGI-CRM, Rev B", parent=system)
        t.add(6, 0x16, ident="monitor", parent=gfx)
        t.add(5, 0x19, key=0x3125, ident="HAL2", parent=system)
        t.add(5, 0x19, key=3, ident="Codec", parent=system)
        net = t.add(5, 0x14, key=2, flags=0x30, ident="MACE 110Base-TX", parent=system,
                    data=cfg(t, ["SGI", "MH", None, "r1"], b"Ethernet\0".ljust(16, b"\0")
                             + struct.pack(">II", 1500, 6) + bytes([8, 0, 0x69, 0xE1, 2, 0xA0])))
        t.add(5, 0x14, key=1, ident="Other net", parent=system)
        t.add(6, 0x14, key=0, flags=3, ident="ICS1890-3", parent=net)
        pci = t.add(4, 0xB, key=0, ident="MACE-PCI", parent=system)
        for ad in range(2):
            scsi = t.add(4, 0xC, key=ad, ident="ADP7880", parent=pci)
            for unit, (peri_typ, dev_cls, dev_typ, flags) in enumerate(
                    ((0x1A, 6, 0x1B, 0), (0x11, 6, 0x1B, 4), (0x1A, 6, 0x1D, 0), (0x1A, 6, 0x1C, 4), (0x1A, 5, 0x1A, 0))):
                p = t.add(5, peri_typ, key=unit, ident="SCSI", parent=scsi)
                t.add(dev_cls, dev_typ, key=unit + 1, flags=flags, ident="DISK", parent=p,
                      data=cfg(t, ["scsidisk" if unit == 0 else "other", "SEAGATE", "S1", "0001"],
                               struct.pack(">II", 0x200, 0x100000)).ljust(0x40, b"\0"))
        t.add(7, 3, ident="odd class", parent=system)
        t.add(1, 0x30, ident="odd type", parent=system)
    elif which == "smp":
        system = t.add(0, 0, ident="SGI-IP32")
        for i in range(2):
            cpu = t.add(1, 1, key=i, ident="MIPS-R10000", parent=system)
            t.add(1, 2, ident="MIPS-R10000FPC", parent=cpu)
            t.add(2, 3, key=0x01050007, parent=cpu)
            t.add(2, 7, key=0x01060009 + i, parent=cpu)
        t.add(3, 9, key=0x80000, parent=system)
    b.fw.w32(b.a["root"], t.nodes[0])
    return t


def descriptors(b, spec):
    prev = 0
    addrs = []
    for i, (typ, base, pages) in enumerate(spec):
        a = DESC + 32 * i
        b.fw.w32(a, typ)
        b.fw.w32(a + 4, base)
        b.fw.w32(a + 8, pages)
        b.fw.w32(a + 12, MAGIC)
        b.fw.w32(a + 16, 0)
        if prev:
            b.fw.w32(prev + 16, a)
        prev = a
        addrs.append(a)
    b.fw.w32(b.a["head"], addrs[0] if addrs else 0)
    return addrs


def argv(b, words):
    a = ARGS
    ptrs = []
    s = ARGS + 0x100
    for w in words:
        b.fw.wb(s, w.encode() + b"\0")
        ptrs.append(s)
        s += 16
    for i, p in enumerate(ptrs):
        b.fw.w32(a + 4 * i, p)
    return a


def scenario(b, name):
    """The transcript of one build over every scenario: lines of `label => result`."""
    lines = []

    def emit(label, text, ret=None):
        lines.append("%s => %s%s" % (label, "" if ret is None else "[%d] " % ret, text.replace("\n", "\\n")))

    cmds = [[], ["-v"], ["-t"], ["-t", "-p"], ["-t", "-v"], ["-t", "-v", "-p"], ["-p"], ["-v", "-t", "-p", "-v"],
            ["-b"], ["-x"], ["-t", "-x"], ["-tv"], ["foo"], ["-t", "-t", "-p", "-p"]]
    for which in ("full", "smp"):
        for words in cmds:
            t = build_trees(b, which)
            b.text = ""
            r = b.call(b.a["command"], (len(words) + 1, argv(b, ["hinv"] + words), 0, 0))
            emit("command %s %s" % (which, " ".join(words) or "-"), b.text, r)
    for which in ("full", "smp"):
        t = build_trees(b, which)
        for multi in (0, 1):
            b.fw.w32(b.a["multi"], multi)
            for flags in (0, 1):
                for i, n in enumerate(t.nodes):
                    b.text = ""
                    b.call(b.a["summary"], (n, flags))
                    emit("summary %s multi=%d flags=%d node=%d" % (which, multi, flags, i), b.text)
        b.fw.w32(b.a["multi"], 0)
        for flags in (0, 1, 2, 3, 4, 5, 7):
            for i, n in enumerate(t.nodes):
                b.text = ""
                b.heap = HEAP
                b.call(b.a["raw"], (n, i % 3, flags))
                emit("raw %s flags=%d node=%d" % (which, flags, i), b.text)
        for i, n in enumerate(t.nodes):
            b.text = ""
            b.heap = HEAP
            b.call(b.a["data"], (n, 2))
            emit("data %s node=%d" % (which, i), b.text)
            r = b.call(b.a["path"], (n,))
            emit("path %s node=%d" % (which, i), b.fw.cstr(r).decode("latin-1") if r else "(null)")
    lists = [[], [(3, 0x100, 16)], [(0, 0, 1), (1, 1, 1), (3, 0x10, 0x20), (4, 0x40, 0x10), (3, 0x100, 0x80), (3, 0x400, 0x80), (2, 0x800, 4)],
             [(3, 0x10, 0x7FFFF), (3, 0x80000, 5), (5, 0x90000, 0xFFFFFFFF), (3, 0xA0000, 0xFFFFF)],
             [(6, 0x1000, 2), (7, 0x2000, 3), (8, 0x3000, 1), (0xFF, 0x4000, 1)]]
    for li, spec in enumerate(lists):
        addrs = descriptors(b, spec)
        r = b.call(b.a["top_free"])
        emit("top_free %d" % li, "", addrs.index(r) if r else -1)
        b.text = ""
        b.call(b.a["listing"])
        emit("listing %d" % li, b.text)
        for address, length in ((0, 0), (0x100000, 0x1000), (0x100000, 0x80000), (0x1000000, 0x100000), (0x2000000, 1),
                                (0x90000000 & 0xFFFFFFFF, 0x1000), (0x400000, 0x7F000), (0x400000, 0x80000), (0x80000000, 0x10000000)):
            r = b.call(b.a["fits"], (address, length))
            emit("fits %d %08x %08x" % (li, address, length), "", addrs.index(r) if r else -1)
    return lines


def cache_lines(b, record):
    """The cache summary and detail lines of stock for the size codes 0 to 47 and 0xffff and a spread of keys."""
    for log2 in list(range(48)) + [0xFFFF]:
        t = Tree(b)
        n = t.add(2, 3, key=(1 << 24) | (6 << 16) | log2)
        b.fw.w32(b.a["multi"], 0)
        b.text = ""
        b.call(b.a["summary"], (n, 0))
        record.append("cachesize %d => %s" % (log2, b.text.strip().split(": ", 1)[1]))
    for key in (0x01050007, 0x01060009, 0x02050008, 0x08060010, 0x01FF0007, 0x0100001F, 0x00000000, 0x7F1F001F):
        t = Tree(b)
        n = t.add(2, 4, key=key)
        b.text = ""
        b.call(b.a["raw"], (n, 0, 0))
        record.append("cachedetail %08x => %s" % (key, b.text.strip().split("dcache ", 1)[1]))


# Our routines by the end of their mangled names.
OURS = dict(
    command="hinv6target12hinv_command", summary="18hinv_print_summary", raw="19print_component_raw",
    data="20print_component_data", path="14hinv_fn_0456e4", top_free="14hinv_fn_03f830", fits="14hinv_fn_03f8b4", listing="14hinv_fn_03f954",
    printf="7console14printf_console", malloc="11malloc_heap5alloc", free="11malloc_heap4free",
    mhz="9cpu_clock14cpu_hz_rounded", root="config_tree_core4ROOT.0", head="22MEMORY_DESCRIPTOR_HEAD", multi="9MULTI_CPU.0")


def ours_addresses(nm_text):
    syms = [l.split() for l in nm_text.splitlines() if len(l.split()) == 3]
    found = {}
    for key, tail in OURS.items():
        hits = [int(a, 16) for a, _t, n in syms if n.endswith(tail)]
        if len(hits) != 1:
            sys.exit("%s: %d symbols end in %s" % (key, len(hits), tail))
        found[key] = hits[0]
    return found


def main():
    stock_flat, ours_bin, nm = sys.argv[1:4]
    stock = Build(open(stock_flat, "rb").read(), STOCK)
    ours_addr = ours_addresses(open(nm).read())
    ours = Build(layout(ours_bin), ours_addr)
    a, o = scenario(stock, "stock"), scenario(ours, "ours")
    bad = [(x, y) for x, y in zip(a, o) if x != y]
    print("records %d, differing %d" % (len(a), len(bad)))
    for x, y in bad[:20]:
        print("stock: %s\nours:  %s" % (x, y))
    if len(sys.argv) > 5 and sys.argv[4] == "record":
        rec = []
        cache_lines(Build(open(stock_flat, "rb").read(), STOCK), rec)
        open(sys.argv[5], "x").write("\n".join(rec) + "\n")
    return 1 if bad or len(a) != len(o) else 0


sys.exit(main())
