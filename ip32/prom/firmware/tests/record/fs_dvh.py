"""Record SGI's volume header filesystem (0x8102e310 to 0x8102ef24 and 0x81048000 to 0x8104815c) under
Unicorn with a scripted disk driver and write fs_dvh_stock.txt for the Rust host test.

    tools/re-run --workspace DIR python3 rec/fs_dvh.py

DIR/rec holds this script, uc.py and fw418.flat; the container sees DIR as /work. The driver and the stand-ins
for the allocator, the I/O buffer routines, printf and the name registration log the way fs_dvh/sim.rs does, so
both runs compare line by line. The string and memory routines and the byte swaps run as they are in the segment.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, SENTINEL, se

IMG = open("/work/rec/fw418.flat", "rb").read()
OUT = "/work/fs_dvh_stock.txt"

CALLS = dict(init=0x8102E310, entry=0x8102E340, probe=0x8102E42C, open=0x8102E4E0, dir=0x8102E73C, read=0x8102E8B0,
             write=0x8102EB98, status=0x8102EE10, close=0x8102EE4C, info=0x8102EE80, checksum=0x81048000,
             swap=0x81048030, valid=0x810480E8)
FN = dict(malloc=0x8103B1E4, free=0x8103B484, alloc_io=0x81016E64, free_io=0x81016E9C, printf=0x810442DC,
          register=0x8100FF1C)
DEBUG = 0x810720D0
# The stack the routines get. Read and write keep their retry word 0x20 bytes below the caller's stack pointer, and the
# model puts the Rust's one at 0x81a20000, so a stack address the code prints or stores is the same in both.
STACK = 0x81A20000
SP = STACK + 0x20
DRIVER = 0x81900000
ENTRY, COMP, PATH, NODE, XFER = 0x81A60000, 0x81A60200, 0x81A60300, 0x81A60400, 0x81A61000
PROBE_HDR, OPEN_HDR = 0x8106F950, 0x8106FB50
BUF, HEAP = 0x81A70000, 0x81400000
FS = ENTRY + 0x38
ENTRY_ADDR = 0x8102E340

# entry words
E_OP, E_PARTITION, E_BUFFER, E_COUNT, E_POS_HI, E_POS_LO, E_BLOCK, E_ERROR, E_UNIT, E_MODE = (
    0x00, 0x08, 0x0C, 0x10, 0x14, 0x18, 0x1C, 0x20, 0x24, 0x2C)
MODE_DIRECTORY = 0x400
NOBLK = 0xFFFFFFFF


def u(a):
    return a & 0xFFFFFFFF


def hexs(b):
    return bytes(b).hex()


def render(fmt, arg, first):
    """The text of a format with `%d` and `%x`; arg(slot) is a word of the o32 argument slots."""
    out, slot, i = b"", first, 0
    while fmt[i]:
        if fmt[i] != 0x25:
            out += bytes([fmt[i]])
            i += 1
            continue
        c = chr(fmt[i + 1])
        v = arg(slot)
        if c == "d":
            out += str(v - (1 << 32) if v & 0x80000000 else v).encode()
        elif c == "x":
            out += ("%x" % v).encode()
        else:
            raise SystemExit("format %r" % fmt)
        slot += 1
        i += 2
    return out


class Run:
    """One scenario: the firmware image with the stand-ins in place and the disk the driver answers from."""

    def __init__(self, cfg):
        self.fw = Fw(0x81000000, IMG)
        self.mu = self.fw.mu
        self.cfg = cfg
        self.log = []
        self.heap = HEAP
        self.allocs = 0
        self.fail_after = cfg.get("malloc_after")
        self.counts = {"hdr": 0, "retry": 0, "xfer": 0}
        self.disk = bytearray(cfg.get("disk", b""))
        for name, addr in list(FN.items()) + [("driver", DRIVER)]:
            self.fw.w32(addr, 0x03E00008)          # jr ra
            self.fw.w32(addr + 4, 0)               # nop
            self.mu.hook_add(UC_HOOK_CODE, getattr(self, "h_" + name), begin=se(addr), end=se(addr))
        self.fw.w32(DEBUG, cfg.get("debug", 0))

    # memory and registers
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

    def arg(self, slot):
        return self.reg(4 + slot) if slot < 4 else self.rw(self.reg(29) + 4 * slot)

    def say(self, s):
        self.log.append(s)

    def fails(self, kind):
        self.counts[kind] += 1
        for k, n, rc, err in self.cfg.get("fail", []):
            if k == kind and n == self.counts[kind]:
                return rc, err
        return None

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

    def h_alloc_io(self, uc, addr, size, user):
        self.allocs += 1
        a = self.heap
        if self.fail_after is not None and self.allocs > self.fail_after:
            raise SystemExit("allocation failure of the I/O buffer is not recorded")
        self.heap += (0x400 + 7) & ~7
        self.say("malloc 0x400 -> 0x%x" % a)
        self.ret(a)

    def h_free(self, uc, addr, size, user):
        self.say("free 0x%x" % self.reg(4))

    def h_free_io(self, uc, addr, size, user):
        self.say("free_dma 0x%x" % self.reg(4))

    def h_printf(self, uc, addr, size, user):
        fmt = self.cstr(self.reg(4))
        arg = self.arg
        if fmt.startswith(b"dvhwrite: DEVWRITE"):
            # The block number is a stack word stock never set; the Rust prints 0.
            arg = lambda slot: 0 if slot == 1 else self.arg(slot)
        self.say("printf " + hexs(render(fmt + b"\0", arg, 1)))

    def h_register(self, uc, addr, size, user):
        routine, name, mask = self.reg(4), self.cstr(self.reg(5)), self.reg(6)
        self.say("register entry=%d mask=%d name=%s" % (routine == ENTRY_ADDR, mask, hexs(name)))
        self.ret(0)

    def h_driver(self, uc, addr, size, user):
        entry = self.reg(5)
        op, request, count, block = self.rw(entry), self.rw(entry + E_BUFFER), self.rw(entry + E_COUNT), self.rw(entry + E_BLOCK)
        done = None
        if op == 0x10 and request == 0x6406:
            f = self.fails("hdr")
            if f is None:
                self.fw.wb(count, self.cfg.get("header", bytes(0x200)))
            rc, err = f or (0, 0)
            line = "ioctl 0x6406 0x%x -> %d %d" % (count, rc, err)
        elif op == 0x10 and request == 0x641D:
            rc, err = self.fails("retry") or (0, 0)
            line = "ioctl 0x641d 0x%x -> %d %d" % (self.rw(count), rc, err)
        elif op in (3, 4):
            n = self.counts["xfer"] + 1
            f = self.fails("xfer")
            rc, err = f or (0, 0)
            done = count
            if f is None:
                for k, short in self.cfg.get("short", []):
                    if k == n:
                        done = short
                at = block * 512
                if len(self.disk) < at + count:
                    self.disk.extend(bytes(at + count - len(self.disk)))
                if op == 3:
                    self.fw.wb(request, bytes(self.disk[at:at + count]))
                else:
                    self.disk[at:at + count] = self.rd(request, count)
            data = self.rd(request, count)
            line = "%s 0x%x 0x%x 0x%x sum 0x%x head %s -> %d %d 0x%x" % (
                "read" if op == 3 else "write", block, request, count, sum(data), hexs(data[:4]), rc, err, done)
            if rc != 0:
                done = None
        else:
            raise SystemExit("driver operation %#x request %#x" % (op, request))
        if rc != 0 or err != 0:
            self.fw.w32(entry + E_ERROR, err)
        if done is not None:
            self.fw.w32(entry + E_COUNT, done)
        self.say(line)
        self.ret(rc)

    # one call
    def call(self, name, arg, watch):
        self.log = []
        self.fw.wb(STACK - 0x1000, bytes(0x1100))
        self.mu.reg_write(mc.UC_MIPS_REG_4, se(arg))
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(SP))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        self.mu.emu_start(se(CALLS[name]), se(SENTINEL), count=5000000)
        # The swap and the init have no result; the register holds what the last instruction left.
        out = ["RET 0x%x" % (0 if name in ("swap", "init") else self.reg(2))] + ["LOG " + l for l in self.log]
        for kind, addr, n in watch:
            if kind == "MEM":
                out.append("MEM 0x%x %s" % (addr, hexs(self.rd(addr, n))))
            else:
                words = []
                for i in range(n):
                    w = self.rw(addr + 4 * i)
                    words.append("S" if STACK <= w < STACK + 0x1000 else "%x" % w)
                out.append("MEMW 0x%x %s" % (addr, " ".join(words)))
        return out


# volume headers

def volume_header(files=(), partitions=((0, 0, 1),), swapped=False, magic=0x0BE5A941, good_sum=True):
    """0x200 bytes: files are (name, block, bytes); partitions (blocks, first, type) from index 0."""
    h = bytearray(0x200)
    struct.pack_into(">I", h, 0, magic)
    struct.pack_into(">HH", h, 4, 0x1234, 0x5678)
    struct.pack_into(">8H", h, 0x1C, *range(0x11, 0x19))
    struct.pack_into(">4I", h, 0x2C, 0x01020304, 0x05060708, 0x090A0B0C, 0x0D0E0F10)
    struct.pack_into(">6H", h, 0x3C, *range(0x21, 0x27))
    for i in range(15):
        name, block, size = files[i] if i < len(files) else (b"", NOBLK, 0)
        h[0x48 + 16 * i:0x48 + 16 * i + 8] = name.ljust(8, b"\0")[:8]
        struct.pack_into(">II", h, 0x50 + 16 * i, block, size)
    for i in range(16):
        part = partitions[i] if i < len(partitions) else (0, 0, 0)
        struct.pack_into(">iiI", h, 0x138 + 12 * i, *part)
    if swapped:
        swap_fields(h)
    struct.pack_into(">I", h, 0x1F8, 0)
    total = sum(struct.unpack(">128I", bytes(h))) & 0xFFFFFFFF
    struct.pack_into(">I", h, 0x1F8, u(-total) if good_sum else u(-total + 5))
    return bytes(h)


def swap_fields(h):
    """The inverse the swap routine applies: each field group turned around."""
    def halves(at, n):
        for i in range(n):
            h[at + 2 * i:at + 2 * i + 2] = h[at + 2 * i:at + 2 * i + 2][::-1]

    def words(at, n):
        for i in range(n):
            h[at + 4 * i:at + 4 * i + 4] = h[at + 4 * i:at + 4 * i + 4][::-1]
    halves(0x1C, 8), words(0x2C, 4), halves(0x3C, 6), words(0, 1), halves(4, 2), words(0x138, 0x30)
    for i in range(15):
        words(0x50 + 16 * i, 2)


def disk(sectors):
    return bytes((i * 31 + (i >> 9) * 7 + 5) & 0xFF for i in range(sectors * 512))


# scenarios: a list of steps, each ("W", addr, value), ("B", addr, bytes), ("C", routine, argument)

FILES = [(b"sash", 3, 0x1200), (b"unix", 10, 0x600), (b"tiny", 20, 5), (b"empty", 30, 0), (b"gone", NOBLK, 0x400),
         (b"exactly8", 40, 0x800), (b"", 50, 0x200)]
HEADER = volume_header(FILES, partitions=((0x1000, 0, 0), (0x2000, 0x1000, 3)))


def fs_setup(op=0, mode=0, partition=0, node=None, path=None, buffer=XFER, driver=DRIVER, position=0):
    steps = [("W", FS, op), ("W", FS + 4, COMP), ("W", FS + 8, driver), ("W", FS + 0xC, ENTRY),
             ("W", FS + 0x10, PATH if path is not None else 0), ("W", FS + 0x14, buffer), ("W", FS + 0x1C, NODE),
             ("W", ENTRY + E_MODE, mode), ("W", ENTRY + E_PARTITION, partition), ("W", ENTRY + E_UNIT, 7),
             ("W", ENTRY + E_POS_HI, 0), ("W", ENTRY + E_POS_LO, position), ("W", ENTRY + E_ERROR, 0),
             ("W", ENTRY + E_BLOCK, NOBLK), ("W", COMP + 4, 0x77)]
    if path is not None:
        steps.append(("B", PATH, path + b"\0"))
    if node is not None:
        name, block, size = node
        steps += [("B", NODE, name.ljust(8, b"\0")), ("W", NODE + 8, block), ("W", NODE + 0xC, size)]
    return steps


def xfer(buffer, count, position=None):
    steps = [("W", ENTRY + E_BUFFER, buffer), ("W", ENTRY + E_COUNT, count)]
    if position is not None:
        steps.append(("W", ENTRY + E_POS_LO, position))
    return steps


ENTRY_WATCH = ("MEMW", ENTRY, 25)


def scen(name, steps, watch=(), **cfg):
    return dict(name=name, steps=steps, watch=[ENTRY_WATCH] + list(watch), cfg=cfg)


def build():
    S = []
    vh = dict(header=HEADER, disk=disk(64))
    sec = lambda n: ("MEM", BUF + 0x100 * n, 0x80)  # noqa: E731
    node_watch = ("MEM", NODE, 0x10)

    S.append(scen("init", [("C", "init", 0)]))

    # the entry point
    for op, label in [(0, "probe"), (1, "open"), (2, "close"), (3, "read"), (4, "write"), (5, "dir"), (6, "status"),
                      (7, "info"), (8, "unknown"), (0xFFFFFFFF, "unknown_high")]:
        steps = fs_setup(op=op, path=b"sash", node=(b"sash", 3, 0x1200), position=0x40) + xfer(BUF, 0x200, 0x40)
        if op == 3:
            steps += xfer(BUF, 0x80, 0x40)
        if op == 4:
            steps += xfer(BUF, 0x200, 0x200)
        steps.append(("C", "entry", FS))
        S.append(scen("entry_" + label, steps, [("MEM", BUF, 0x80), node_watch], debug=0, **vh))
    steps = fs_setup(op=3, path=b"sash", node=(b"sash", 3, 0x1200)) + [("W", ENTRY + E_POS_HI, 1), ("C", "entry", FS)]
    S.append(scen("entry_position_over_4g", steps, **vh))

    # probe
    for label, part, index in [("volume_header", (0x1000, 0, 0), 0), ("empty_partition", (0, 0, 0), 0),
                               ("negative_blocks", (-5, 0, 0), 0), ("negative_first", (5, -1, 0), 0),
                               ("other_type", (5, 0, 3), 0), ("last_partition", (9, 4, 0), 15)]:
        parts = [(0, 0, 3)] * 15 + [part] if index == 15 else [part]
        h = volume_header(FILES, partitions=parts)
        steps = fs_setup(op=0, partition=index) + [("C", "probe", FS)]
        S.append(scen("probe_" + label, steps, [("MEM", PROBE_HDR + 0x138, 0x30)], header=h))
    steps = fs_setup(op=0) + [("C", "probe", FS)]
    S.append(scen("probe_driver_fails", steps, fail=[("hdr", 1, 5, 5)], header=HEADER))
    S.append(scen("probe_error_without_failure", steps, fail=[("hdr", 1, 0, 9)], header=HEADER))
    S.append(scen("probe_failure_without_error", steps, fail=[("hdr", 1, 3, 0)], header=HEADER))
    S.append(scen("probe_twice", fs_setup(op=0) + [("C", "probe", FS), ("W", ENTRY + E_PARTITION, 1), ("C", "probe", FS)],
                  header=HEADER))

    # open
    def opened(name, path, mode=0, close=False, **cfg):
        steps = fs_setup(op=1, path=path, mode=mode) + [("C", "open", FS)]
        if close:
            steps += [("W", FS, 2), ("C", "close", FS)]
        S.append(scen(name, steps, [("MEM", PATH, 0x48), node_watch, ("MEM", FS + 0x14, 0x10)], **{**vh, **cfg}))
    opened("open_file", b"sash")
    opened("open_slash_file", b"/unix")
    opened("open_bracketed", b"(tiny)")
    opened("open_bracketed_slash", b"(/sash)")
    opened("open_bracket_tail", b"(sash)junk")
    opened("open_bracket_unclosed", b"(unix")
    opened("open_empty_file", b"empty")
    opened("open_free_slot", b"gone")
    opened("open_missing", b"nothere")
    opened("open_eight_chars", b"exactly8")
    opened("open_longer_prefix_matches", b"exactly8plus")
    opened("open_empty_name", b"")
    opened("open_slash_only", b"/")
    opened("open_double_slash", b"//sash")
    opened("open_longest_name", b"a" * 0x3E)
    opened("open_name_too_long", b"a" * 0x3F)
    opened("open_bracketed_too_long", b"(" + b"a" * 0x3E + b")")
    opened("open_directory", b"/", mode=MODE_DIRECTORY)
    opened("open_directory_bracketed", b"(/)", mode=MODE_DIRECTORY)
    opened("open_directory_bad_name", b"/sash", mode=MODE_DIRECTORY)
    opened("open_directory_empty_name", b"", mode=MODE_DIRECTORY)
    opened("open_header_read_fails", b"sash", fail=[("hdr", 1, 5, 5)])
    opened("open_no_node", b"sash", malloc_after=0)
    opened("open_no_node_directory", b"/", mode=MODE_DIRECTORY, malloc_after=0)
    opened("open_then_close", b"unix", close=True)
    opened("open_directory_then_close", b"/", mode=MODE_DIRECTORY, close=True)
    opened("open_missing_then_close_again", b"x", close=True)

    # directory entries
    lst = ("MEM", BUF, 0x1F0)

    def listing(name, counts, **cfg):
        steps = fs_setup(op=5, path=b"/", mode=MODE_DIRECTORY, node=(b"/", NOBLK, 0))
        for c in counts:
            steps += [("W", ENTRY + E_BUFFER, BUF), ("W", ENTRY + E_COUNT, c), ("C", "dir", FS)]
        S.append(scen(name, steps, [lst, ("MEM", XFER + 0x48, 0xF0)], **{**vh, **cfg}))
    listing("dir_all", [20])
    listing("dir_one_at_a_time", [1, 1, 1, 1, 1, 1, 1, 1])
    listing("dir_two_then_rest", [2, 20])
    listing("dir_past_the_end", [20, 20])
    listing("dir_zero_count", [0])
    listing("dir_header_read_fails", [4], fail=[("hdr", 1, 5, 5)])
    h = volume_header([(b"a", 1, 1), (b"b", 2, 0), (b"c", NOBLK, 5), (b"d", 4, 0x80000000), (b"e", 5, 7)])
    listing("dir_skips_empty_and_free", [20], header=h)
    listing("dir_no_files", [20], header=volume_header([]))
    h = volume_header([(bytes([65 + i]) * 8, i + 1, 10) for i in range(15)])
    listing("dir_full_header_one_by_one", [5, 5, 5, 1], header=h)

    # read
    def reading(name, steps, watch=(), **cfg):
        S.append(scen(name, steps, [("MEM", BUF, 0x60), node_watch, ("MEM", XFER, 0x20)] + list(watch), **{**vh, **cfg}))
    node = (b"unix", 10, 0x1800)  # a file of 6 KiB at block 10

    def rd(buffer, count, position, node=node, **kw):
        return fs_setup(op=3, node=node, position=position, **kw) + xfer(buffer, count, position)
    for label, count, pos in [("small", 0x20, 0), ("mid_sector", 0x40, 0x30), ("across_boundary", 0x100, 0x180),
                              ("whole_sector", 0x200, 0), ("sector_plus_one", 0x201, 0), ("two_sectors", 0x400, 0),
                              ("aligned_many", 0x800, 0), ("aligned_many_plus", 0x9F0, 0), ("start_unaligned", 0x800, 0x20),
                              ("to_the_end", 0x200, 0x1600), ("past_the_end", 0x200, 0x1700), ("at_the_end", 0x100, 0x1800),
                              ("beyond_the_end", 0x100, 0x1900), ("zero_count", 0, 0x10), ("one_byte", 1, 0x1FF),
                              ("four_sectors", 0x800, 0x200)]:
        reading("read_" + label, rd(BUF, count, pos) + [("C", "read", FS)], [("MEM", BUF + count - 4 if count > 4 else BUF, 8)])
    reading("read_unaligned_destination", rd(BUF + 2, 0x800, 0) + [("C", "read", FS)], [("MEM", BUF + 0x7F0, 0x20)])
    reading("read_destination_word_aligned_only", rd(BUF + 4, 0x800, 0) + [("C", "read", FS)], [("MEM", BUF + 0x7F0, 0x20)])
    reading("read_debug", rd(BUF, 0x300, 0x100) + [("C", "read", FS)], debug=1)
    reading("read_debug_direct", rd(BUF, 0x800, 0) + [("C", "read", FS)], debug=1)
    reading("read_sequential_same_sector", rd(BUF, 0x40, 0x10) + [("C", "read", FS), ("W", ENTRY + E_BUFFER, BUF + 0x100),
            ("W", ENTRY + E_COUNT, 0x40), ("C", "read", FS)], [("MEM", BUF + 0x100, 0x40)])
    reading("read_sequential_same_sector_debug", rd(BUF, 0x40, 0x10) + [("C", "read", FS), ("W", ENTRY + E_BUFFER, BUF + 0x100),
            ("W", ENTRY + E_COUNT, 0x40), ("C", "read", FS)], [("MEM", BUF + 0x100, 0x40)], debug=1)
    reading("read_after_direct_read", rd(BUF, 0x400, 0) + [("C", "read", FS), ("W", ENTRY + E_BUFFER, BUF + 0x400),
            ("W", ENTRY + E_COUNT, 0x40), ("W", ENTRY + E_POS_LO, 0), ("C", "read", FS)], [("MEM", BUF + 0x400, 0x40)])
    reading("read_driver_fails_twice", rd(BUF, 0x40, 0) + [("C", "read", FS)], fail=[("xfer", 1, 5, 5), ("xfer", 2, 5, 6)])
    reading("read_driver_fails_once", rd(BUF, 0x40, 0) + [("C", "read", FS)], [("MEM", BUF, 0x40)], fail=[("xfer", 1, 5, 5)])
    reading("read_driver_fails_once_debug", rd(BUF, 0x40, 0) + [("C", "read", FS)], fail=[("xfer", 1, 5, 5)], debug=1)
    reading("read_driver_fails_once_direct", rd(BUF, 0x400, 0) + [("C", "read", FS)], [("MEM", BUF, 0x40)],
            fail=[("xfer", 1, 5, 5)])
    reading("read_short_once", rd(BUF, 0x40, 0) + [("C", "read", FS)], [("MEM", BUF, 0x40)], short=[(1, 0x100)])
    reading("read_short_twice", rd(BUF, 0x40, 0) + [("C", "read", FS)], short=[(1, 0x100), (2, 0x80)])
    reading("read_short_direct", rd(BUF, 0x400, 0) + [("C", "read", FS)], [("MEM", BUF, 0x40)], short=[(1, 0x200)])
    reading("read_retry_request_fails", rd(BUF, 0x40, 0) + [("C", "read", FS)], fail=[("xfer", 1, 5, 5), ("retry", 1, 5, 7)])
    reading("read_second_request_fails_after_retry", rd(BUF, 0x800, 0) + [("C", "read", FS)],
            fail=[("xfer", 1, 5, 5), ("xfer", 2, 5, 6)])
    reading("read_second_chunk_fails", rd(BUF + 2, 0x400, 0) + [("C", "read", FS)], fail=[("xfer", 2, 5, 5)])
    reading("read_retry_after_first_chunk", rd(BUF + 2, 0x400, 0) + [("C", "read", FS)], [("MEM", BUF, 0x40)],
            fail=[("xfer", 2, 5, 5)])
    reading("read_file_at_block_zero", rd(BUF, 0x200, 0, node=(b"x", 0, 0x400)) + [("C", "read", FS)])
    reading("read_block_number_wraps", rd(BUF, 0x200, 0xFFFFFE00, node=(b"x", 0xFF800001, 0xFFFFFFF8)) + [("C", "read", FS)])

    # write
    def wr(buffer, count, position, node=node, **kw):
        return fs_setup(op=4, node=node, position=position, **kw) + xfer(buffer, count, position) + [
            ("B", buffer, bytes((i * 3 + 1) & 0xFF for i in range(0x1000)))]
    for label, count, pos in [("one_sector", 0x200, 0), ("two_sectors", 0x400, 0x200), ("many_sectors", 0xC00, 0),
                              ("unaligned_count", 0x100, 0), ("unaligned_position", 0x200, 0x80), ("zero_count", 0, 0),
                              ("clipped_to_the_end", 0x400, 0x1600), ("clipped_unaligned", 0x300, 0x1700),
                              ("at_the_end", 0x200, 0x1800), ("beyond_the_end", 0x200, 0x1A00), ("odd_count", 0x201, 0)]:
        reading("write_" + label, wr(BUF, count, pos) + [("C", "write", FS)])
    reading("write_debug", wr(BUF, 0x400, 0) + [("C", "write", FS)], debug=1)
    reading("write_debug_refused", wr(BUF, 0x100, 0) + [("C", "write", FS)], debug=1)
    reading("write_then_read_back", wr(BUF, 0x400, 0x200) + [("C", "write", FS), ("W", FS, 3), ("W", ENTRY + E_BUFFER, BUF + 0x800),
            ("W", ENTRY + E_COUNT, 0x400), ("W", ENTRY + E_POS_LO, 0x200), ("C", "read", FS)], [("MEM", BUF + 0x800, 0x40)])
    reading("write_driver_fails_twice", wr(BUF, 0x200, 0) + [("C", "write", FS)], fail=[("xfer", 1, 5, 5), ("xfer", 2, 5, 6)])
    reading("write_driver_fails_once", wr(BUF, 0x200, 0) + [("C", "write", FS)], fail=[("xfer", 1, 5, 5)])
    reading("write_driver_fails_once_debug", wr(BUF, 0x200, 0) + [("C", "write", FS)], fail=[("xfer", 1, 5, 5)], debug=1)
    reading("write_short_once", wr(BUF, 0x200, 0) + [("C", "write", FS)], short=[(1, 0x100)])
    reading("write_retry_request_fails", wr(BUF, 0x200, 0) + [("C", "write", FS)], fail=[("xfer", 1, 5, 5), ("retry", 1, 5, 7)])
    reading("write_second_chunk_fails", wr(BUF, 0x400, 0) + [("C", "write", FS)], fail=[("xfer", 1, 0, 0), ("xfer", 2, 5, 5)])

    # status, close, information
    for label, pos in [("start", 0), ("middle", 0x300), ("last_byte", 0x17FF), ("at_the_end", 0x1800), ("beyond", 0x2000)]:
        S.append(scen("status_" + label, fs_setup(op=6, node=node, position=pos) + [("W", ENTRY + E_COUNT, 0x1234),
                      ("C", "status", FS)]))
    S.append(scen("close_after_open", fs_setup(op=1, path=b"unix") + [("C", "open", FS), ("C", "close", FS)], **vh))
    infos = [("file", 0, node), ("directory", MODE_DIRECTORY, (b"/", NOBLK, 0)), ("long_name", 0, (b"x" * 8, 5, 0x20))]
    for label, mode, nd in infos:
        S.append(scen("info_" + label, fs_setup(op=7, node=nd, mode=mode, position=0x123) + xfer(BUF, 0x44) + [("C", "info", FS)],
                      [("MEM", BUF, 0x48)]))
    long_node = (b"", 5, 0x20)
    S.append(scen("info_node_name_fills", fs_setup(op=7, node=long_node, position=0x123) + xfer(BUF, 0x44) + [
        ("B", NODE, b"abcdefghijklmnopqrstuvwxyz012345"), ("C", "info", FS)], [("MEM", BUF, 0x48)]))

    # checksum, swap, valid
    wh = ("MEM", PROBE_HDR, 0x200)
    good = volume_header(FILES)
    for label, data in [("good", good), ("bad_sum", volume_header(FILES, good_sum=False)), ("zeros", bytes(0x200)),
                        ("ones", b"\xff" * 0x200), ("bad_magic", volume_header(FILES, magic=0x12345678)),
                        ("swapped", volume_header(FILES, swapped=True)),
                        ("swapped_bad_magic", volume_header(FILES, swapped=True, magic=0x12345678)),
                        ("swapped_bad_sum", volume_header(FILES, swapped=True, good_sum=False))]:
        for routine in ("checksum", "valid", "swap"):
            S.append(scen("vh_%s_%s" % (routine, label), [("B", PROBE_HDR, data), ("C", routine, PROBE_HDR)], [wh]))
    return S


def main():
    out = ["# Recorded from the 4.18 firmware's volume header filesystem under Unicorn: tools/re-run python3 rec/fs_dvh.py.",
           "# SCENARIO, CFG, W and B lines set up; CALL runs a routine; RET, LOG, MEM and MEMW lines are what stock did."]
    scenarios = build()
    for sc in scenarios:
        cfg = sc["cfg"]
        run = Run(cfg)
        out.append("SCENARIO " + sc["name"])
        for key, val in cfg.items():
            if key in ("debug", "malloc_after"):
                out.append("CFG %s %d" % (key, val))
            elif key == "header":
                out.append("CFG header " + hexs(val))
            elif key == "disk":
                out.append("CFG disk %d" % (len(val) // 512))
            elif key == "fail":
                out.extend("CFG fail %s %d %d %d" % f for f in val)
            elif key == "short":
                out.extend("CFG short %d %d" % f for f in val)
            else:
                raise SystemExit("config " + key)
        for step in sc["steps"]:
            if step[0] == "W":
                run.fw.w32(step[1], step[2])
                out.append("W 0x%x 0x%x" % (step[1], step[2] & 0xFFFFFFFF))
            elif step[0] == "B":
                run.fw.wb(step[1], step[2])
                out.append("B 0x%x %s" % (step[1], hexs(step[2])))
            else:
                out.append("CALL %s 0x%x" % (step[1], step[2]))
                out.extend(run.call(step[1], step[2], sc["watch"]))
    open(OUT, "w").write("\n".join(out) + "\n")
    print(len(scenarios), "scenarios", len(out), "lines")


main()
