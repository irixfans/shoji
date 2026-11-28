"""Record SGI's tape directory filesystem (0x8102ef30 to 0x8102f8a0) on a scripted tape under Unicorn,
and write fs_tpd_stock.txt for the Rust host test.

    python3 fs_tpd.py        (in a container with unicorn; shoji's toolchain image has it)

This script's directory holds uc.py and fw418.flat (the 4.18 firmware segment at its run-time
addresses, load 0x81000000); the fixture goes to the directory above. The tape driver, the allocator,
the printf, the name registration and the two directory routines of the network boot module are
replaced by stand-ins that log the way fs_tpd/sim.rs does, so both runs compare line by line. The
libc routines, the I/O buffer allocation and the signed minimum run as they are in the segment.
"""
import hashlib
import pathlib
import random
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, SENTINEL, STACK, se

IMG = (HERE / "fw418.flat").read_bytes()
OUT = HERE.parent / "fs_tpd_stock.txt"

FN = dict(init=0x8102EF30, entry=0x8102EF60, new_context=0x8102F050, free_context=0x8102F0E0, probe=0x8102F118,
          open=0x8102F200, dir=0x8102F344, read=0x8102F4E4, status=0x8102F768, close=0x8102F7A8, info=0x8102F7E4)
VOID = ("init", "free_context")
STAND = dict(malloc=0x8103B1E4, free=0x8103B484, malloc_dma=0x8103B734, free_dma=0x8103B75C, register=0x8100FF1C,
             check=0x8102BCC0, find=0x8102BD60, printf=0x810442DC)
ENTRY, COMP, PATH, DEST, DRIVER = 0x81A70000, 0x81A71000, 0x81A72000, 0x81A80000, 0x81900000
FS = ENTRY + 0x38
HEAP = 0x81400000
E_OP, E_BUFFER, E_COUNT, E_POSITION, E_POSITION_LOW, E_BLOCK, E_ERROR, E_MODE = 0, 0x0C, 0x10, 0x14, 0x18, 0x1C, 0x20, 0x2C
F_OP, F_COMPONENT, F_DRIVER, F_ENTRY, F_PATH, F_BUFFER, F_CONTEXT = 0, 4, 8, 12, 16, 20, 28
MODE_WRITE, MODE_DIRECTORY = 2, 0x400


TAPES = {}


def u(a):
    return a & 0xFFFFFFFF


def hexs(b):
    return bytes(b).hex()


def fnv(b):
    h = 0xCBF29CE484222325
    for x in b:
        h = ((h ^ x) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return "%016x" % h


class Run:
    """The firmware image with the stand-ins in place, and the state they script."""

    def __init__(self):
        self.fw = Fw(0x81000000, IMG)
        self.mu = self.fw.mu
        self.log = []
        self.heap = HEAP
        self.allocs = 0
        self.fail_after = None
        self.tape = b""
        self.check = 0
        self.files = []
        self.read_fail = {}
        self.short = {}
        self.reads = 0
        for name, addr in list(STAND.items()) + [("driver", DRIVER)]:
            self.fw.w32(addr, 0x03E00008)          # jr ra
            self.fw.w32(addr + 4, 0)               # nop
            self.mu.hook_add(UC_HOOK_CODE, getattr(self, "h_" + name), begin=se(addr), end=se(addr))

    def rd(self, a, n):
        return bytes(self.mu.mem_read(a & 0x1FFFFFFF, n))

    def rw(self, a):
        return int.from_bytes(self.rd(a, 4), "big")

    def cstr(self, a):
        out = b""
        while self.rd(a + len(out), 1) != b"\0":
            out += self.rd(a + len(out), 1)
        return out

    def reg(self, n):
        return u(self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)))

    def ret(self, v):
        self.mu.reg_write(mc.UC_MIPS_REG_2, se(u(v)))

    def say(self, s):
        self.log.append(s)

    # stand-ins
    def h_malloc(self, uc, addr, size, user):
        n = self.reg(4)
        self.allocs += 1
        a = self.heap
        if self.fail_after is not None and self.allocs > self.fail_after:
            a = 0
        else:
            self.heap += (n + 7) & ~7
        self.say("malloc 0x%x -> 0x%x" % (n, a))
        self.ret(a)

    h_malloc_dma = h_malloc

    def h_free(self, uc, addr, size, user):
        self.say("free 0x%x" % self.reg(4))

    def h_free_dma(self, uc, addr, size, user):
        self.say("free_dma 0x%x" % self.reg(4))

    def h_register(self, uc, addr, size, user):
        assert self.reg(4) == FN["entry"]
        self.say("register %s %d" % (hexs(self.cstr(self.reg(5))), self.reg(6)))

    def h_printf(self, uc, addr, size, user):
        fmt = self.cstr(self.reg(4))
        assert b"%" not in fmt
        self.say("printf " + hexs(fmt))

    def h_check(self, uc, addr, size, user):
        self.say("check 0x%x -> %d" % (self.rw(self.reg(4)), self.check))
        self.ret(self.check)

    def h_find(self, uc, addr, size, user):
        name, info = self.cstr(self.reg(4)), self.reg(6)
        hit = next((f for f in self.files if f[0] == name), None)
        self.say("find %s -> %d" % (hexs(name), int(hit is not None)))
        if hit:
            self.fw.wb(info, (name[:16] + bytes(16))[:16] + hit[1].to_bytes(4, "big") + hit[2].to_bytes(4, "big"))
        self.ret(int(hit is not None))

    def h_driver(self, uc, addr, size, user):
        entry = self.reg(5)
        op, buf, count, block = (self.rw(entry + o) for o in (E_OP, E_BUFFER, E_COUNT, E_BLOCK))
        assert op == 3
        self.reads += 1
        if self.reads in self.read_fail:
            rc, error = self.read_fail[self.reads]
            if error:
                self.fw.w32(entry + E_ERROR, error)
            self.say("driver %d %d 0x%x 0x%x -> %d" % (op, block, count, buf, rc))
            self.ret(rc)
            return
        start = min(block * 512, len(self.tape))
        data = self.tape[start:start + count]
        if self.reads in self.short:
            data = data[:self.short[self.reads]]
        self.fw.wb(buf, data)
        self.fw.w32(entry + E_COUNT, len(data))
        self.say("driver %d %d 0x%x 0x%x -> 0 0x%x" % (op, block, count, buf, len(data)))
        self.ret(0)

    def call(self, name, args=()):
        self.log = []
        self.fw.wb(STACK - 0x4000, bytes(0x4000))
        for i, a in enumerate(args):
            self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(u(a)))
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        self.mu.emu_start(se(FN[name]), se(SENTINEL), count=5000000)
        return 0 if name in VOID else self.reg(2)


def in_heap(a):
    return HEAP <= a < HEAP + 0x100000


class Scn:
    """One scenario: the commands and what stock did for each."""

    def __init__(self, name, mode=1):
        self.out = ["SCENARIO " + name]
        self.run = Run()
        self.watch = []
        self.w32(COMP + 4, 16)
        self.w32(FS + F_COMPONENT, COMP)
        self.w32(FS + F_DRIVER, DRIVER)
        self.w32(FS + F_ENTRY, ENTRY)
        self.w32(FS + F_PATH, PATH)
        self.w32(ENTRY + E_MODE, mode)

    def cfg(self, key, *vals):
        r = self.run
        if key == "tape":
            r.tape = vals[0]
            tape_id = hashlib.sha1(vals[0]).hexdigest()[:10] if vals[0] else "-"
            TAPES[tape_id] = vals[0]
            vals = (tape_id,)
        elif key == "check":
            r.check = vals[0]
        elif key == "file":
            r.files.append((vals[0], vals[1], vals[2]))
            vals = (vals[0].hex(), "0x%x" % vals[1], "0x%x" % vals[2])
        elif key == "read_fail":
            r.read_fail[vals[0]] = (vals[1], vals[2])
        elif key == "short":
            r.short[vals[0]] = vals[1]
        elif key == "malloc_after":
            r.fail_after = r.allocs + vals[0]
        self.out.append("CFG %s %s" % (key, " ".join(str(v) for v in vals)))

    def w32(self, addr, val):
        self.run.fw.w32(addr, val)
        self.out.append("W32 0x%x 0x%x" % (addr, u(val)))

    def wb(self, addr, data):
        self.run.fw.wb(addr, data)
        self.out.append("WB 0x%x %s" % (addr, data.hex()))

    def fill(self, addr, n, byte):
        self.run.fw.wb(addr, bytes([byte]) * n)
        self.out.append("FILL 0x%x 0x%x 0x%x" % (addr, n, byte))

    def path(self, text):
        self.wb(PATH, text + b"\0")

    def entry(self, count=0, buf=DEST, pos=0, high=0, mode=None):
        self.w32(ENTRY + E_COUNT, count)
        self.w32(ENTRY + E_BUFFER, buf)
        self.w32(ENTRY + E_POSITION_LOW, pos)
        self.w32(ENTRY + E_POSITION, high)
        if mode is not None:
            self.w32(ENTRY + E_MODE, mode)

    def call(self, name, *args, watch=None):
        r = self.run
        args = args or ((FS,) if name not in ("init", "new_context") else ())
        self.out.append("CALL %s %s" % (name, " ".join("0x%x" % u(a) for a in args)))
        ret = r.call(name, args)
        self.out.append("RET 0x%x" % u(ret))
        self.out += ["LOG " + l for l in r.log]
        self.out.append("MEM 0x%x %s" % (ENTRY, hexs(r.rd(ENTRY, 0x64))))
        ctx = r.rw(FS + F_CONTEXT)
        if in_heap(ctx):
            self.out.append("MEM 0x%x %s" % (ctx, hexs(r.rd(ctx, 8))))
            info, sector = r.rw(ctx), r.rw(ctx + 4)
            if in_heap(info):
                self.out.append("MEM 0x%x %s" % (info, hexs(r.rd(info, 24))))
            if in_heap(sector):
                self.out.append("HASH 0x%x 0x200 %s" % (sector, fnv(r.rd(sector, 0x200))))
        iob = r.rw(FS + F_BUFFER)
        if in_heap(iob):
            self.out.append("HASH 0x%x 0x200 %s" % (iob, fnv(r.rd(iob, 0x200))))
        for addr, n in ([watch] if watch else []):
            data = r.rd(addr, n)
            self.out.append(("MEM 0x%x %s" % (addr, hexs(data))) if n <= 96 else ("HASH 0x%x 0x%x %s" % (addr, n, fnv(data))))
        return ret


# tapes

def pattern(n, k):
    return bytes((i * 13 + k * 7 + (i >> 8)) & 0xFF for i in range(n))


def dir_block(slots, magic=0xACED1234):
    """slots: up to 20 of (name, block, size) or None for an empty one."""
    b = bytearray(512)
    b[0:4] = magic.to_bytes(4, "big")
    for i, s in enumerate(slots):
        if s:
            o = 32 + 24 * i
            b[o:o + 16] = (s[0] + bytes(16))[:16]
            b[o + 16:o + 24] = s[1].to_bytes(4, "big") + s[2].to_bytes(4, "big")
    return bytes(b)


def make_tape(files, magic=0xACED1234):
    """files: (name, size); returns the tape and the (name, block, size) of each."""
    body, slots, nxt = b"", [], 1
    for k, (name, size) in enumerate(files):
        data = pattern(size, k + 1)
        slots.append((name, nxt, size))
        blocks = (size + 511) // 512
        body += data + bytes(blocks * 512 - size)
        nxt += blocks
    return dir_block(slots, magic) + body, slots


STD = [(b"sash", 1300), (b"unix", 3000), (b"tiny", 7), (b"empty", 0), (b"exact", 1024), (b"name16chars12345", 600)]


def tape_scn(name, files=STD, check=1, mode=1, **kw):
    s = Scn(name, mode)
    tape, slots = make_tape(files)
    s.cfg("tape", tape)
    s.cfg("check", check)
    for n, b, z in slots:
        s.cfg("file", n, b, z)
    s.cfg("file", b"/", 0xFFFFFFFF, 0)
    s.fill(DEST, 0x2100, 0xEE)
    return s


def opened(name, file=b"sash", files=STD, mode=1, **kw):
    """A scenario with the tape probed and `file` opened."""
    s = tape_scn(name, files, mode=mode, **kw)
    s.call("probe")
    s.path(file)
    assert s.call("open") == 0, (name, file)
    return s


def build():
    scns = []

    s = Scn("init")
    s.call("init")
    scns.append(s)

    # contexts
    s = Scn("context_ok")
    c = s.call("new_context")
    s.call("free_context", c)
    scns.append(s)
    for k in range(3):
        s = Scn("context_fail_%d" % k)
        s.cfg("malloc_after", k)
        s.call("new_context")
        scns.append(s)

    # probe
    s = tape_scn("probe_ok")
    s.call("probe")
    s.call("close")
    scns.append(s)
    for k in range(3):
        s = tape_scn("probe_alloc_fail_%d" % k)
        s.cfg("malloc_after", k)
        s.call("probe")
        scns.append(s)
    s = tape_scn("probe_driver_fail")
    s.cfg("read_fail", 1, 5, 0)
    s.call("probe")
    scns.append(s)
    s = tape_scn("probe_driver_fail_error_word")
    s.cfg("read_fail", 1, 1, 13)
    s.call("probe")
    scns.append(s)
    s = tape_scn("probe_short")
    s.cfg("short", 1, 100)
    s.call("probe")
    scns.append(s)
    s = tape_scn("probe_long")
    s.run.tape += bytes(512)
    s.cfg("tape", s.run.tape)
    s.call("probe")
    scns.append(s)
    s = Scn("probe_empty_tape")
    s.cfg("tape", b"")
    s.call("probe")
    scns.append(s)
    s = tape_scn("probe_not_directory", check=0)
    s.call("probe")
    scns.append(s)
    s = tape_scn("probe_twice")
    s.call("probe")
    s.call("probe")
    scns.append(s)

    # open
    for label, file in (("file", b"sash"), ("big", b"unix"), ("tiny", b"tiny"), ("empty", b"empty"), ("exact", b"exact"),
                        ("full_name", b"name16chars12345"), ("root", b"/")):
        for dirflag in (0, MODE_DIRECTORY):
            s = tape_scn("open_%s_%s" % (label, "dir" if dirflag else "file"))
            s.call("probe")
            s.path(file)
            s.w32(ENTRY + E_MODE, 1 | dirflag)
            s.call("open")
            scns.append(s)
    for mode in (2, 3, 0x402, 0x403):
        s = tape_scn("open_write_%x" % mode)
        s.call("probe")
        s.path(b"sash")
        s.w32(ENTRY + E_MODE, mode)
        s.call("open")
        scns.append(s)
    s = tape_scn("open_no_context")
    s.path(b"sash")
    s.call("open")
    scns.append(s)
    s = tape_scn("open_not_found")
    s.call("probe")
    s.path(b"missing")
    s.call("open")
    scns.append(s)
    for n in (62, 63, 64, 100):
        s = tape_scn("open_path_%d" % n)
        s.cfg("file", b"p" * n, 1, 100)
        s.call("probe")
        s.path(b"p" * n)
        s.call("open")
        scns.append(s)
    s = tape_scn("open_block_unset_with_size")
    s.cfg("file", b"odd", 0xFFFFFFFF, 50)
    s.call("probe")
    for d in (0, MODE_DIRECTORY):
        s.path(b"odd")
        s.w32(ENTRY + E_MODE, 1 | d)
        s.call("open")
    scns.append(s)
    s = tape_scn("open_twice")
    s.call("probe")
    s.path(b"sash")
    s.call("open")
    s.path(b"tiny")
    s.call("open")
    scns.append(s)

    # directory
    full = [(b"file%02d" % i, 1 + i, 100 + i) for i in range(20)]
    patterns = dict(
        full=full,
        sparse=[full[i] if i % 3 == 0 else None for i in range(20)],
        last=[None] * 19 + [full[19]],
        first=[full[0]],
        none=[],
        zero_sizes=[(b"z%d" % i, 1 + i, 0) for i in range(20)],
        names16=[(b"n" * 16, 1, 5), (b"m" * 15, 2, 5)],
    )
    for label, slots in patterns.items():
        for count in (1, 2, 3, 7, 20, 21, 30):
            s = Scn("dir_%s_%d" % (label, count), MODE_DIRECTORY | 1)
            s.cfg("tape", dir_block(slots) + bytes(512))
            s.cfg("check", 1)
            s.cfg("file", b"/", 0xFFFFFFFF, 0)
            s.fill(DEST, 0x2100, 0xEE)
            s.call("probe")
            s.path(b"/")
            s.call("open")
            for _ in range(3):
                s.entry(count=count, buf=DEST, pos=s.run.rw(ENTRY + E_POSITION_LOW))
                if s.call("dir", watch=(DEST, 40 * min(count, 21) + 8)) != 0:
                    break
            scns.append(s)
    for pos in (3, 19, 20, 25):
        s = Scn("dir_from_%d" % pos, MODE_DIRECTORY | 1)
        s.cfg("tape", dir_block(full) + bytes(512))
        s.cfg("check", 1)
        s.cfg("file", b"/", 0xFFFFFFFF, 0)
        s.fill(DEST, 0x2100, 0xEE)
        s.call("probe")
        s.path(b"/")
        s.call("open")
        s.entry(count=4, buf=DEST + 1, pos=pos)
        s.call("dir", watch=(DEST, 200))
        scns.append(s)
    for label in ("fail", "short"):
        s = Scn("dir_read_%s" % label, MODE_DIRECTORY | 1)
        s.cfg("tape", dir_block(full) + bytes(512))
        s.cfg("check", 1)
        s.cfg("file", b"/", 0xFFFFFFFF, 0)
        s.call("probe")
        s.path(b"/")
        s.call("open")
        if label == "fail":
            s.cfg("read_fail", 2, 5, 0)
        else:
            s.cfg("short", 2, 100)
        s.entry(count=4, buf=DEST, pos=0)
        s.call("dir", watch=(DEST, 200))
        scns.append(s)
    s = Scn("dir_count_zero", MODE_DIRECTORY | 1)
    s.cfg("tape", dir_block(full) + bytes(512))
    s.cfg("check", 1)
    s.cfg("file", b"/", 0xFFFFFFFF, 0)
    s.call("probe")
    s.path(b"/")
    s.call("open")
    s.entry(count=0, buf=DEST)
    s.call("dir")
    scns.append(s)

    # read, status, info, close
    for label, pos, count, dest in (("start", 0, 100, 0), ("block", 0, 512, 0), ("blocks", 0, 1024, 0),
                                    ("whole", 0, 1300, 0), ("unaligned_dest", 0, 1300, 1), ("mid", 100, 300, 0),
                                    ("cross", 400, 300, 0), ("cross_blocks", 400, 1000, 2), ("end", 1299, 10, 0),
                                    ("at_end", 1300, 10, 0), ("past_end", 1400, 10, 0), ("zero", 0, 0, 0),
                                    ("tail_blocks", 512, 788, 0), ("odd_dest", 512, 512, 3)):
        s = opened("read_" + label)
        s.entry(count=count, buf=DEST + dest, pos=pos)
        s.call("read", watch=(DEST, min(count, 0x1300) + 16))
        scns.append(s)
    for label, count, pos in (("huge", 0xFFFFFFFF, 0), ("wrap", 0xFFFFFFFF, 5), ("negative", 0x80000000, 0),
                              ("big", 0x7FFFFFFF, 100)):
        s = opened("read_" + label, b"unix")
        s.entry(count=count, buf=DEST, pos=pos)
        s.call("read", watch=(DEST, 0x1000))
        scns.append(s)
    s = opened("read_sequence", b"unix")
    for pos, count in ((0, 100), (100, 100), (200, 800), (1000, 24), (1024, 1500), (2524, 600)):
        s.entry(count=count, buf=DEST + 8, pos=pos)
        s.call("read", watch=(DEST + 4, count + 8))
    scns.append(s)
    for k in (1, 2, 3, 4):
        for label, what in (("fail", ("read_fail", 5, 0)), ("fail_error", ("read_fail", 1, 13)), ("short", ("short", 100))):
            s = opened("read_%s_%d" % (label, k), b"unix")
            s.cfg(what[0], s.run.reads + k, *what[1:])
            s.entry(count=3000 - 7, buf=DEST + 1, pos=7)
            s.call("read", watch=(DEST, 3000))
            scns.append(s)
    for label, pos in (("before", 1000), ("exact", 1300), ("after", 1301), ("zero", 0)):
        s = opened("status_" + label)
        s.entry(pos=pos)
        s.call("status")
        scns.append(s)
    for label, dirflag, file in (("file", 0, b"sash"), ("directory", MODE_DIRECTORY, b"sash"), ("name16", 0, b"name16chars12345"),
                                 ("tiny", 0, b"tiny")):
        s = tape_scn("info_" + label)
        s.call("probe")
        s.path(file)
        s.call("open")
        s.entry(count=0, buf=DEST, pos=123, mode=1 | dirflag)
        s.call("info", watch=(DEST, 0x4C))
        scns.append(s)
    s = opened("close")
    s.call("close")
    scns.append(s)
    s = opened("close_then_probe")
    s.call("close")
    s.call("probe")
    scns.append(s)

    # the entry point
    for op in list(range(0, 12)) + [0x10, 0xFFFFFFFF]:
        for high in (0, 1):
            s = opened("entry_op_%x_high_%d" % (op, high), b"unix")
            s.w32(FS + F_OP, op)
            s.entry(count=200, buf=DEST, pos=10, high=high)
            s.call("entry", watch=(DEST, 0x50))
            scns.append(s)
    s = tape_scn("entry_lifecycle")
    for op, extra in ((0, None), (1, b"unix"), (7, None), (6, None), (3, None), (3, None), (2, None)):
        s.w32(FS + F_OP, op)
        if extra:
            s.path(extra)
        s.entry(count=900, buf=DEST, pos=s.run.rw(ENTRY + E_POSITION_LOW), mode=1)
        s.call("entry", watch=(DEST, 0x4C))
    scns.append(s)

    # random reads
    rnd = random.Random(0x7A9D)
    sizes = [0, 1, 511, 512, 513, 1300, 2048, 3000]
    counts = [0, 1, 17, 511, 512, 513, 1000, 1024, 1025, 2047, 3000, 4096, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF]
    for n in range(150):
        size = rnd.choice(sizes)
        s = opened("random_%03d" % n, b"f", files=[(b"pad", rnd.choice([0, 100, 512])), (b"f", size)])
        for _ in range(3):
            pos = rnd.choice([0, 1, 100, 511, 512, 513, 1024, max(size - 1, 0), size, size + 5, rnd.randrange(0, 3100)])
            count = rnd.choice(counts)
            dest = rnd.choice([0, 0, 1, 2, 3, 4])
            if rnd.random() < 0.25:
                call_no = s.run.reads + rnd.choice([1, 2, 3])
                if rnd.random() < 0.5:
                    s.cfg("read_fail", call_no, 5, rnd.choice([0, 13]))
                else:
                    s.cfg("short", call_no, rnd.choice([0, 100, 511]))
            s.entry(count=count, buf=DEST + 4 + dest, pos=pos)
            s.call("read", watch=(DEST, min(count, 0x1300, size + 64) + 16))
        scns.append(s)
    return scns


def main():
    lines = ["# Recorded from the 4.18 firmware's tape directory filesystem under Unicorn: python3 rec/fs_tpd.py.",
             "# TAPE names a tape's bytes. SCENARIO, CFG, W32, WB and FILL lines set up; CALL runs a routine; RET, LOG, MEM",
             "# and HASH lines are what stock did."]
    scns = build()
    lines += ["TAPE %s %s" % (k, v.hex()) for k, v in sorted(TAPES.items()) if v]
    for s in scns:
        lines += s.out
    OUT.write_text("\n".join(lines) + "\n")
    print(len(scns), "scenarios,", len(lines), "lines")


main()
