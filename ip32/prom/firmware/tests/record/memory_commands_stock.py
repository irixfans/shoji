"""Record SGI's monitor memory commands (get, put, dump, fill, checksum, and the routines and the mem()
device under them) under Unicorn. Writes tests/memory_commands_stock.txt, which the memory_commands tests
replay against the Rust.

    python3 -I flat.py firmware.bin ip32prom.image.prom.json > fw418.flat
    uv run --no-project --with unicorn==2.1.4 python3 -I memory_commands_stock.py fw418.flat > memory_commands_stock.txt

or, in sgi-retools' container, `tools/re-run --workspace DIR python3 rec/memory_commands_stock.py /work/rec/fw418.flat`,
with DIR/rec holding uc.py, this script and fw418.flat, which flat.py builds from the unpacked segment (the run-time
addresses differ from the segment's file offsets, so the raw segment cannot be used).

Each scenario starts from the segment as shipped. Setup lines put bytes into memory; a `call` line runs one
routine (a command takes its argument words) and is followed by what the routine did that a caller could see:
loads and stores of the test windows, cache writebacks, bus syncs, allocations, console text, and the result.
SGI's parsers, number formatter and library routines run as they are. Only what leaves the module is replaced by
a `jr ra` stub that records the call: the console write, the cache and bus routines and the allocator.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import STACK, SENTINEL, load_flat, se

JR_RA = 0x03E00008
HEAP = 0x80600000
NODES = 0x80340000

# Test windows: loads and stores inside them are recorded (and nothing else is).
WINDOWS = [(0x80300000, 0x80500000), (0xA0300000, 0xA0500000), (0xBFC00000, 0xBFC80000)]
FLASH = 0x1FC00000

# SGI's routines under test: name -> address
ROUTINES = dict(
    set_memory=0x8100A2A0, fill_command=0x8100A34C, get_memory=0x8100B530, dump_command=0x8100B5B8,
    signed_value=0x8100B9C0, digit_count=0x8100B9F4, print_number=0x8100BB3C, log2_floor=0x8100BE10,
    print_error=0x8100BE40, open_region=0x81015E80, transfer=0x81015F50, copy_with_width=0x81016014,
    memory_driver=0x81016230, memory_keyword=0x810162CC,
    flash_range_hit=0x81023CA0, get_command=0x81024FA0, put_command=0x810250C0, checksum_command=0x8103DD10,
)
# Commands take their argument words; the rest take register arguments.
COMMANDS = {"fill_command", "dump_command", "get_command", "put_command", "checksum_command"}
# Routines that leave the module: the console's character, string, printf and control-character output, cache
# writeback, flush all, bus sync, allocate, free, zero.
STUBS = dict(putchar=0x810439D4, puts=0x8104417C, printf=0x810442DC, control=0x810452C4, flush=0x81004B2C,
             flush_all=0x81004D18, sync=0x81004DAC, malloc=0x8103B1E4, free=0x8103B484, zero=0x81040D28)

# SGI's monitor parsers run as they are, and each call the routines under test make to one is recorded with
# its answer: name -> address. The Rust tests answer those calls from the recording.
PARSERS = dict(range=0x8103E4C8, num64=0x81046EB8, ulong=0x8103E948, keys=0x8100F640)
TRAP = 0x80700100

LOADS = {0x20: 1, 0x21: 2, 0x23: 4, 0x24: 1, 0x25: 2, 0x27: 4, 0x37: 8}
STORES = {0x28: 1, 0x29: 2, 0x2B: 4, 0x3F: 8}
UNALIGNED = {0x22, 0x26, 0x2A, 0x2E, 0x1A, 0x1B, 0x2C, 0x2D}

SCENARIOS = []


def scenario(name, *lines):
    SCENARIOS.append((name, [l for group in lines for l in (group if isinstance(group, list) else [group])]))


def num(s):
    return int(s, 0)


def in_window(a):
    return any(lo <= a < hi for lo, hi in WINDOWS)


def esc(data):
    out = ""
    for b in data:
        if b == 0x5C:
            out += "\\\\"
        elif 0x20 <= b < 0x7F:
            out += chr(b)
        else:
            out += "\\x%02x" % b
    return out


class World:
    def __init__(self, flat):
        self.image = open(flat, "rb").read()
        self.fw = load_flat(flat)
        self.mu = self.fw.mu
        self.mu.mem_map(FLASH, 0x80000)
        self.events = []
        self.heap = HEAP
        self.nodes = NODES
        for name, addr in STUBS.items():
            self.fw.w32(addr, JR_RA)
            self.fw.w32(addr + 4, 0)
        self.fw.w32(TRAP, 0x03400008)   # jr $k0
        self.fw.w32(TRAP + 4, 0)
        self.pending = []
        self.annul = None
        self.mu.hook_add(UC_HOOK_CODE, self.step)

    # ---- memory the scenario sets up

    def phys(self, a):
        a &= 0xFFFFFFFF
        return a & 0x1FFFFFFF

    def put(self, addr, data):
        self.mu.mem_write(self.phys(addr), bytes(data))

    def get(self, addr, n):
        return bytes(self.mu.mem_read(self.phys(addr), n))

    def alloc(self, data):
        a = (self.heap + 7) & ~7
        self.put(a, data)
        self.heap = a + len(data)
        return a

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def setreg(self, n, v):
        self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % n), se(v & 0xFFFFFFFF))

    # ---- events

    def event(self, text):
        if text.startswith("C ") and self.events and self.events[-1].startswith("C "):
            self.events[-1] += text[1:]     # a run of characters is one line
        else:
            self.events.append(text)

    def signed(self, n):
        v = self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) if n else 0
        return v - (1 << 64) if v >> 63 else v

    def annuls(self, w):
        """Whether the branch-likely instruction `w` is not taken, so its delay slot does not run. Unicorn
        still calls the code hook for such a slot, and a load or store there did not happen."""
        op, rs, rt = w >> 26, (w >> 21) & 31, (w >> 16) & 31
        if op in (0x14, 0x15):
            return (self.signed(rs) == self.signed(rt)) != (op == 0x14)
        if op in (0x16, 0x17):
            return (self.signed(rs) <= 0) != (op == 0x16)
        if op == 1 and rt in (2, 3, 0x12, 0x13):
            return (self.signed(rs) < 0) != (rt in (2, 0x12))
        return False

    def step(self, uc, addr, size, user):
        pc = addr & 0xFFFFFFFF
        skip = self.annul == pc
        self.annul = None
        if skip:
            return
        if 0x81000000 <= pc < 0x81000000 + len(self.image):
            w = struct.unpack(">I", self.image[pc - 0x81000000:pc - 0x81000000 + 4])[0]
        else:
            w = struct.unpack(">I", self.get(pc, 4))[0]
        op = w >> 26
        if self.annuls(w):
            self.annul = pc + 4
        if op in LOADS or op in STORES or op in UNALIGNED:
            ea = (self.reg((w >> 21) & 31) + struct.unpack(">h", struct.pack(">H", w & 0xFFFF))[0]) & 0xFFFFFFFF
            if in_window(ea):
                if op in UNALIGNED:
                    raise SystemExit("unaligned access at %08x" % pc)
                if op in LOADS:
                    self.event("L%d %08x" % (LOADS[op], ea))
                else:
                    n = STORES[op]
                    rt = self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % ((w >> 16) & 31))) if (w >> 16) & 31 else 0
                    self.event("S%d %08x %x" % (n, ea, rt & ((1 << 8 * n) - 1)))
        for name, a in STUBS.items():
            if pc == a:
                getattr(self, "stub_" + name)()
                return
        if pc == TRAP:
            self.parser_return()
            return
        for name, a in PARSERS.items():
            if pc == a:
                self.parser_call(name)
                return

    def parser_call(self, name):
        """Entry of one of SGI's parsers: note its arguments and make it return through the trap. Only the
        outermost call is recorded, as the routines under test never see the parsers' own calls."""
        outer = not self.pending
        a0, a1, a2 = self.reg(4), self.reg(5), self.reg(6)
        out = {"range": a2, "num64": a1, "ulong": a1, "keys": a2}[name]
        for i in range(3 if name in ("range", "keys") else 2 if name == "num64" else 1):
            self.put(out + 4 * i, bytes(4))
        self.pending.append((name, outer, a0, a1, out, self.reg(31)))
        self.setreg(26, 0)
        self.setreg(31, TRAP)

    def parser_return(self):
        name, outer, text, a1, out, ra = self.pending.pop()
        v0 = self.reg(2)
        self.setreg(26, ra)
        if not outer:
            return
        words = lambda n: " ".join("%x" % struct.unpack(">I", self.get(out + 4 * i, 4))[0] for i in range(n))
        head = 'A %s "%s"' % (name, esc(self.cstr(text)))
        if name == "range":
            self.event("%s %x -> %x%s" % (head, a1, v0, " " + words(3) if v0 else ""))
        elif name == "keys":
            self.event("%s %x -> %s%s" % (head, a1, "-" if not v0 else "%x" % (v0 - text), " " + words(3)))
        else:
            self.event("%s -> %s %s" % (head, "-" if not v0 else "%x" % (v0 - text), words(2 if name == "num64" else 1)))

    def cstr(self, a):
        out = b""
        while True:
            c = self.get(a + len(out), 1)
            if c == b"\0":
                return out
            out += c

    def stub_putchar(self):
        self.event("C %02x" % (self.reg(4) & 0xFF))

    def stub_puts(self):
        self.event("U " + esc(self.cstr(self.reg(4))))

    def stub_control(self):
        self.event("K %02x" % (self.reg(4) & 0xFF))

    def stub_printf(self):
        """Decode the o32 variadic arguments by the conversions in the format: the first word argument is
        in $a1, a doubleword starts on an even word, and what does not fit the registers is at 0x10($sp)."""
        fmt = self.cstr(self.reg(4))
        sp = self.reg(29)
        slot = 1    # the argument words are counted from $a0, the format itself

        def word(i):
            return self.reg(4 + i) if i < 4 else struct.unpack(">I", self.get(sp + 0x10 + 4 * (i - 4), 4))[0]

        shown = []
        i = 0
        while i < len(fmt):
            if fmt[i:i + 1] != b"%":
                i += 1
                continue
            i += 1
            while fmt[i:i + 1] in b"-+ #0123456789.":
                i += 1
            wide = fmt[i:i + 1] == b"L"
            i += wide
            conv = fmt[i:i + 1]
            i += 1
            if conv == b"%":
                continue
            if wide:
                slot += slot & 1
                shown.append("%08x%08x" % (word(slot), word(slot + 1)))
                slot += 2
            elif conv == b"s":
                shown.append('"%s"' % esc(self.cstr(word(slot))))
                slot += 1
            else:
                shown.append("%x" % word(slot))
                slot += 1
        self.event(" ".join(['P "%s"' % esc(fmt)] + shown))

    def stub_flush(self):
        self.event("F %x %x" % (self.reg(4), self.reg(5)))

    def stub_flush_all(self):
        self.event("X")

    def stub_sync(self):
        self.event("Y")

    def stub_malloc(self):
        size = self.reg(4)
        a = self.nodes
        self.nodes += (size + 7) & ~7
        self.event("M %x %08x" % (size, a))
        self.setreg(2, a)

    def stub_free(self):
        self.event("R %08x" % self.reg(4))
        self.setreg(2, 0)

    def stub_zero(self):
        self.event("Z %08x %x" % (self.reg(4), self.reg(5)))
        self.put(self.reg(4), bytes(self.reg(5)))

    # ---- calls

    def argv(self, words):
        ptrs = [self.alloc(w.encode() + b"\0") for w in words]
        return len(words), self.alloc(b"".join(struct.pack(">I", p) for p in ptrs + [0]))

    def run(self, addr, args, stack_args=()):
        self.events = []
        sp = STACK - 0x100
        for i, a in enumerate(stack_args):
            self.fw.w32(sp + 0x10 + 4 * i, a)
        for i, a in enumerate(args[:4]):
            self.setreg(4 + i, a)
        self.setreg(29, sp)
        self.setreg(31, SENTINEL)
        try:
            self.mu.emu_start(se(addr), se(SENTINEL), count=5_000_000)
        except Exception as e:
            pc = self.mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF
            raise SystemExit("fault %s at pc %08x ra %08x, events so far %s" % (e, pc, self.reg(31), self.events[-3:]))
        return self.reg(2), self.reg(3)


def do_call(world, line):
    f = line.split()
    name, args = f[1], f[2:]
    addr = ROUTINES[name]
    if name in COMMANDS:
        argc, argv = world.argv(args)
        v0, v1 = world.run(addr, [argc, argv, 0, 0])
        ret = "%08x" % v0
    elif name == "set_memory":
        v0, v1 = world.run(addr, [num(x) for x in args])
        ret = "-"
    elif name == "print_number":
        a = [num(x) for x in args]
        v0, v1 = world.run(addr, a[:4], [a[4]])
        ret = "-"
    elif name == "print_error":
        text = world.alloc(args[0].encode() + b"\0")
        v0, v1 = world.run(addr, [text])
        ret = "-"
    elif name == "get_memory":
        v0, v1 = world.run(addr, [num(x) for x in args])
        ret = "%08x%08x" % (v0, v1)
    else:
        v0, v1 = world.run(addr, [num(x) for x in args])
        ret = "%08x" % v0
    return ["  " + e for e in world.events] + ["  ret " + ret]


def record(flat):
    out = []
    for name, lines in SCENARIOS:
        out.append("scenario " + name)
        world = World(flat)
        for line in lines:
            f = line.split()
            if f[0] == "call":
                out.append(line)
                try:
                    out += do_call(world, line)
                except SystemExit as e:
                    raise SystemExit("%s: %s: %s" % (name, line, e))
                continue
            out.append(line)
            if f[0] == "bytes":
                world.put(num(f[1]), bytes(num(x) for x in f[2:]))
            elif f[0] == "word":
                world.put(num(f[1]), struct.pack(">I", num(f[2])))
            elif f[0] == "str":
                world.put(num(f[1]), f[2].encode() + b"\0")
            else:
                raise SystemExit("bad setup line " + line)
        out.append("end")
    return out


# ---- scenarios

DATA = 0x80300000
ALL = "bytes 0x%x %s" % (DATA, " ".join("0x%x" % i for i in range(256)))
# 0x80300100: words that sign-extend, a repeated line for `dump`'s SAME, and letters
MORE = ["bytes 0x80300100 " + " ".join("0x%x" % b for b in
                                        [0x80, 0, 0, 0, 0x7f, 0xff, 0xff, 0xff, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0]),
        "bytes 0x80300110 " + " ".join(["0x55"] * 96),
        "bytes 0x80300180 " + " ".join("0x%x" % ord(c) for c in "Hello, world\n\t\\ ~!"),
        "bytes 0x803001a0 " + " ".join("0x%x" % b for b in [0xff] * 8 + [0x80, 0x00, 0x7f, 0xff]),
        "word 0x803001c0 0xdeadbeef", "word 0x803001c4 0x00ff00ff",
        "bytes 0xbfc00000 " + " ".join("0x%x" % (0xa0 + i) for i in range(32))]
BASE = [ALL] + MORE


def calls(name, rows):
    return ["call %s %s" % (name, row) for row in rows]


scenario("flash_range", *calls("flash_range_hit", [
    "0xbfbffffc 0xbfc00000", "0xbfbffffb 0xbfbfffff", "0xbfc00000 0xbfc00000", "0xbfc00000 0xbfc00004",
    "0xbfc6ffff 0xbfc70003", "0xbfc70000 0xbfc70004", "0xbfc70001 0xbfc70005", "0xbfc70002 0xbfc70006",
    "0x80000000 0x80000004", "0xa0000000 0xa0000004", "0xffffffff 0x3", "0 0", "0xbfc00001 0xbfc00001",
    "0xbfc80000 0xbfc80004", "0xdfc00000 0xdfc00004"]))

scenario("set_memory", BASE,
         *calls("set_memory", ["0x80300200 %d 0x12345678" % w for w in (1, 2, 4, 8, 3, 0, 5, 16)]),
         *calls("set_memory", ["0x80300220 %d %s" % (w, v) for w in (1, 2, 4, 8) for v in ("0x80000000", "0xffffffff", "0x7fffffff", "0")]),
         *calls("set_memory", ["0xa0300240 4 0xcafef00d", "0x80300250 8 -1", "0x80300260 8 0x7fffffff", "0x80300270 8 0x80000001"]),
         *calls("set_memory", ["0xbfc00000 4 0x11111111", "0xbfc6fffc 4 0x22222222", "0xbfc70000 2 0x3333", "0xbfc70004 4 0x44444444",
                               "0xbfc70002 1 0x55", "0xbfc70001 1 0x66", "0xbfbffffc 4 0x77777777", "0xbfc70010 4 0x88888888",
                               "0xbfc00000 3 0x99", "0xbfc00000 0 0x99", "0xbfc7fffc 4 0xaaaaaaaa"]))

scenario("get_memory", BASE,
         *calls("get_memory", ["0x80300%03x %d" % (a, w) for w in (1, 2, 4, 8) for a in (0, 8, 0x100, 0x118, 0x1a0)]),
         *calls("get_memory", ["0x80300000 %d" % w for w in (3, 0, 5, 16, 0xffffffff)]),
         *calls("get_memory", ["0xa0300100 4", "0xbfc00000 1", "0xbfc00002 2", "0xbfc00008 4", "0xbfc00010 8"]))

scenario("print_error", *calls("print_error", ["bc", "fill", "x", "a longer name"]))

scenario("sizes",
         *calls("digit_count", ["%d %d" % (f, w) for f in range(-12, 19) for w in (1, 2, 4, 8)]),
         *calls("digit_count", ["%d %d" % (f, w) for f in (16, -10, 10, 8, 1, 2) for w in (3, 0, 5, 16)]),
         *calls("signed_value", ["%s %d" % (v, w) for v in ("0x12345678", "0x89abcdef", "0xffff8000", "0x7fff", "0x80", "0xff", "0xffffff80", "0")
                                 for w in (1, 2, 4, 8, 3, 0)]),
         *calls("log2_floor", ["0x%x" % v for v in (0, 1, 2, 3, 4, 5, 7, 8, 9, 0x10, 0x11, 0x44, 0x7fff, 0x10000, 0x7fffffff, 0x80000000, 0xffffffff)]))

NUMBERS = ["0 0", "0 1", "0 9", "0 0xa", "0 0xf", "0 0x10", "0 0x7fffffff", "0 0x80000000", "0 0xffffffff", "1 0", "1 0x23456789", "0x7fffffff 0xffffffff",
           "0x80000000 0", "0x80000000 1", "0xffffffff 0", "0xffffffff 0xffffffff", "0x12345678 0x9abcdef0", "0 0x41424344", "0x45464748 0x494a4b4c"]
scenario("print_number_radix", *calls("print_number", [
    "%s %d %d %d" % (n, f, w, z) for f in (16, 10, 8, 2, -10, 3, 15)
    for n in NUMBERS for w, z in ((0, 0), (12, 1))]))
scenario("print_number_pad", *calls("print_number", [
    "%s %d %d %d" % (n, f, w, z) for f in (16, -10, 10) for n in ("0 0", "0 0x1234", "0xffffffff 0xffffffff", "0x80000000 0")
    for w in (-3, -1, 0, 1, 2, 4, 5, 8, 12, 21, 22, 30) for z in (0, 1)]))
scenario("print_number_chars", *calls("print_number", ["0 0x%x 1 %d %d" % (v, w, z) for v in (0x41424344, 0x00000000, 0xffffff7f, 0x5c0a0920) for w in (4, 5, 8, 12, 16) for z in (0, 1)]),
         *calls("print_number", ["0x%x 0x%x 1 32 0" % (hi, lo) for hi, lo in ((0x01020304, 0x05060708), (0x7e7f8081, 0x2021227f), (0x0b0c0d0e, 0x08090a0f))]),
         *calls("print_number", ["0 0x%x 1 4 0" % (c * 0x01010101) for c in range(256)]),
         *calls("print_number", ["0 0x%x 1 4 0" % c for c in range(256)]),
         *calls("print_number", ["0x%x 0 -10 12 0" % h for h in (0x80000000, 0x80000001, 0xffffffff, 0xfffffffe, 1)]),
         *calls("print_number", ["0x%x 0x%x -10 12 0" % (h, l) for h in (0x80000000, 0xffffffff, 0, 0x7fffffff) for l in (0, 1, 0x80000000, 0xffffffff)]),
         *calls("print_number", ["0x%x 0x%x -1 12 0" % (h, l) for h, l in ((0, 5), (0xffffffff, 0xfffffff0), (0x80000000, 0))]))

scenario("get_command", BASE, *calls("get_command", [
    "get 0x80300000", "get -b 0x80300001", "get -h 0x80300002", "get -w 0x80300000", "get -d 0x80300000", "get -x 0x80300000", "get",
    "get 0x80300000 0x80300004", "get -b", "get zz", "get 0x80300000x", "get -b zz", "get -b -b 0x80300000", "get -d 0x80300108",
    "get -h 0x80300100", "get -b 0x80300100", "get -b 0x803001a0", "get -d 0x803001a0", "get -b 0x80300180", "get -b 0x80300189", "get -b 0x8030018a",
    "get -b 0x8030018b", "get -b 0x8030018c", "get -b 0x8030018d", "get 0x803001c0", "get -w 0xa03001c4", "get -b 0xbfc00001", "get -d 0xbfc00008",
    "get 0x80300000.", "get -b 0x80300008", "get -b 0x80300009", "get -b 0x8030000a", "get -b 0x8030000d",
    "get -b 0x80300020", "get -b 0x8030005c", "get -b 0x8030007f", "get -b 0x80300080", "get -b 0x803000ff", "get 0x80300000 -b", "get -bd 0x80300000", "get -B 0x80300000"]))

scenario("put_command", BASE, *calls("put_command", [
    "put 0x80300300 0x11223344", "put -b 0x80300301 0xaa", "put -h 0x80300302 0xbeef", "put -w 0x80300300 0x55667788", "put -d 0x80300308 0x12345678",
    "put -d 0x80300310 -1", "put -b 0x80300320 300", "put -h 0x80300322 0x12345", "put", "put 0x80300300", "put -z 0x80300300 1", "put 0x80300300 1 2",
    "put 0x80300300 zz", "put zz 1", "put 0xbfc00000 0x55", "put -b 0xbfc70000 0x55", "put -b 0xbfc70001 0x55", "put -b 0xbfc70002 0x55", "put -w 0xbfc70004 0x55",
    "put -h 0x80300300 0x1x", "put -d 0x80300318 0x7fffffff", "put -d 0x80300320 0x80000000", "put -b", "put -b 0x80300300", "put -b -b 0x80300300 1", "put 0xa0300300 7",
    "put -w 0x80300300 1K", "put -w 0x80300300 1M", "put -b 0x80300300 0", "put -d 0x80300330 0x1ffffffff", "put -d 0x80300330 -2", "put -h 0x80300300 -1"]))

scenario("checksum_command", BASE, *calls("checksum_command", [
    "checksum 0x80300000#8", "checksum 0x80300000#1", "checksum 0x80300000", "checksum 0x80300000:0x80300010", "checksum 0x80300001#7",
    "checksum 0x80300000#0x100", "checksum 0x80300000#0", "checksum 0x80300100#0x20", "checksum 0x80300110#0x60", "checksum 0x80300180#0x10",
    "checksum", "checksum zz", "checksum 0x80300000#zz", "checksum 0x80300010:0x80300000", "checksum 0x80300000#2 0x80300008#2",
    "checksum 0x80300000#3", "checksum 0x80300000#5", "checksum 0x80300000#6", "checksum 0x80300000#7", "checksum 0x80300000#9", "checksum 0x80300000#10",
    "checksum 0x80300000#11", "checksum 0x80300000#12", "checksum 0x80300000#13", "checksum 0x80300000#0x2a", "checksum 0xa0300100#0x10",
    "checksum 0xbfc00000#0x20", "checksum 0x803001a0#0xc"]))

scenario("fill_command", BASE, *calls("fill_command", [
    "fill 0x80300400#4", "fill -b -v 0x5a 0x80300410#3", "fill -h -v 0x1234 0x80300420#3", "fill -w -v 0xcafef00d 0x80300430#3", "fill -d -v 0x11223344 0x80300440#3",
    "fill 0x80300450#0", "fill -b -v 7 0x80300458#1", "fill -b -v 7 0x80300460:0x80300468", "fill -v 9 0x80300470#2", "fill 0x80300480#2 -v 3", "fill -b 0x80300490#2 -v 3",
    "fill", "fill -b", "fill -v", "fill -v 5", "fill -v zz 0x80300500#1", "fill -x 0x80300500#1", "fill -b -v 5 0x80300500#1 0x80300510#2", "fill zz",
    "fill -b -v 0x1ff 0x80300520#2", "fill -h -v 0x1ffff 0x80300530#1", "fill -w -v 0xffffffff 0x80300540#2", "fill -h -w -v 0x7 0x80300550#2",
    "fill -d 0x80300560#1", "fill -v 0 0xa0300570#2", "fill -b -v 0x41 0x80300581#3", "fill -h -v 0x4142 0x80300593#2", "fill -w -v 1 0x803005a2#1",
    "fill -b -v 1 0xbfc70004#2", "fill -b -v 1 0xbfc00000#2", "fill -b -v 1 0x80300600#0x40", "fill -b -v 1 -b", "fill -c 0x80300500#1",
    "fill -b -v 0x5K 0x80300600#1", "fill -w -v 1 0x80300610#0x10"]))

DUMP_FIRST = ["dump -b 0x80300000#9", "dump", "dump", "dump -w 0x80300000#6"]
scenario("dump_formats", BASE, *calls("dump_command", [
    "dump -b 0x80300000#20", "dump -h 0x80300000#20", "dump -w 0x80300000#20", "dump -d 0x80300000#20",
    "dump -b -x 0x80300000#20", "dump -b -o 0x80300000#20", "dump -h -o 0x80300000#20", "dump -w -o 0x80300000#8", "dump -d -o 0x80300000#8",
    "dump -b -u 0x80300000#20", "dump -h -u 0x80300000#12", "dump -w -u 0x80300100#8", "dump -d -u 0x80300100#4", "dump -b -t 0x80300078#12",
    "dump -h -t 0x80300100#8", "dump -w -t 0x80300100#8", "dump -d -t 0x80300100#4", "dump -b -B 0x80300000#6", "dump -h -B 0x80300000#6",
    "dump -w -B 0x80300000#4", "dump -d -B 0x80300000#2", "dump -b -c 0x80300000#40", "dump -h -c 0x80300000#16", "dump -w -c 0x80300180#8",
    "dump -d -c 0x80300180#4", "dump -c -b 0x80300180#24", "dump -x -w 0x80300100#9"]))
scenario("dump_state", BASE, *calls("dump_command", DUMP_FIRST + [
    "dump", "dump -h", "dump -c", "dump -d -x", "dump", "dump 0x80300100", "dump 0x80300100#1", "dump 0x80300100#", "dump", "dump -b 0x80300180#0x20", "dump"]))
scenario("dump_same", BASE, *calls("dump_command", [
    "dump -b 0x80300110#0x60", "dump -b 0x80300110#0x61", "dump -b 0x80300110#0x30", "dump -b 0x80300108#0x68", "dump -w 0x80300110#0x18",
    "dump -w 0x80300110#0x19", "dump -b 0x80300111#0x50", "dump -b 0x80300100#0x80", "dump -h 0x80300110#0x30", "dump -d 0x80300110#0x10",
    "dump -b 0x80300110#1", "dump -b 0x80300110#2", "dump -b 0x80300110#0x11", "dump -b 0x80300110#0x10", "dump -b 0x80300110#0xf"]))
scenario("dump_errors", BASE, *calls("dump_command", [
    "dump -z", "dump -", "dump -A", "dump -B", "dump -b -z", "dump -b 0x80300000#4", "dump zz", "dump 0x80300000#zz", "dump 0x80300000#0",
    "dump 0x80300000#-1", "dump 0x80300000:0x80300000", "dump 0x80300010:0x80300000", "dump -a", "dump -e", "dump -y", "dump -D", "dump -v",
    "dump -b 0x80300000 0x80300010", "dump -b 0x80300000#2 -w", "dump", "dump 0x80300008#3", "dump 0x80300009#3", "dump -h 0x80300009#3",
    "dump -d 0x80300009#3"]))
scenario("dump_big", BASE, *calls("dump_command", ["dump -b 0x80300000#0x80", "dump -c -b 0x80300000#0x80"]))

ENTRY = 0x80320000
COMP = 0x80330000
TEXT = 0x80610000


def entry(op=0, key=0, part=0, buf=0, count=0, unit=0, region=0):
    return ["word 0x%x 0x%x" % (ENTRY + o, v) for o, v in ((0, op), (4, key), (8, part), (0xc, buf), (0x10, count), (0x20, 0), (0x24, unit), (0x28, region))]


scenario("open_region", BASE,
         *[l for key in (0, 4, 1, 2, 3, 8) for part in (0, 1, 5) for l in entry(1, key, part, unit=0x80300000) + ["call open_region 0x%x" % ENTRY]],
         *[l for unit in (0, 0xffffffff, 0x80300000) for l in entry(1, 0, 0, unit=unit) + ["call open_region 0x%x" % ENTRY]])
scenario("transfer", BASE,
         *[l for op, count, unit in ((1, 4, 0x80300000), (1, 16, 0x80300001), (1, 0, 0x80300000), (2, 4, 0x80300400), (2, 16, 0x80300403), (2, 0, 0x80300400),
                                     (3, 4, 0x80300000), (0, 4, 0x80300000), (1, 1, 0x80300000), (2, 1, 0x80300401), (1, 7, 0x80300002), (2, 9, 0x80300404))
           for width in (1, 2, 4)
           for l in entry(0, width, 0, buf=0x80300800, count=count, unit=unit, region=0x81058790) + ["call transfer 0x%x %d" % (ENTRY, op)]],
         *[l for count in (0,) for l in entry(0, 4, 0, buf=0x80300800, count=count, unit=0xffffffff, region=0x81058790) + ["call transfer 0x%x 1" % ENTRY]])
COPY = [(0x80300000, 0x80300800, n, w) for w in (1, 2, 4, 3, 0, 8) for n in (0, 1, 2, 3, 4, 5, 7, 8, 9, 13, 16, 17)] + \
       [(s, d, n, w) for w in (2, 4) for s in (0x80300001, 0x80300002, 0x80300003) for d in (0x80300801, 0x80300802, 0x80300803, 0x80300804) for n in (1, 3, 6, 11)] + \
       [(0x80300000, 0xa0300800, 32, 4), (0xa0300000, 0x80300800, 32, 2), (0xbfc00000, 0x80300800, 20, 4)]
scenario("copy_with_width", BASE, *calls("copy_with_width", ["0x%x 0x%x %d %d" % c for c in COPY]))
scenario("memory_driver", BASE,
         *[l for op, key in ((0, 0), (1, 4), (2, 4), (3, 4), (4, 4), (5, 4), (6, 4), (0xffffffff, 4)) for l in
           entry(op, key, 0, buf=0x80300800, count=8, unit=0x80300000, region=0x81058790) + ["call memory_driver 0x80340000 0x%x" % ENTRY]])
scenario("memory_keyword", BASE, *[l for text in ("(0)", "(1,2,3)", "(0,4,0)", "(0x10,2,0)", "(5,6)", "(", "()", "(1,2,3,4)", "(1,2", "(a)", "(1)x", "x", "") for l in
                                   ["str 0x%x %s" % (TEXT, text) if text else "str 0x%x x" % TEXT, "call memory_keyword 0x%x 0x%x 0x%x" % (COMP, ENTRY, TEXT)]],
         "call memory_keyword 0x%x 0x%x 0x%x" % (COMP, ENTRY, TEXT))

if __name__ == "__main__":
    print("\n".join(record(sys.argv[1] if len(sys.argv) > 1 else "/work/rec/fw418.flat")))
