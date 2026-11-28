"""Record SGI's PCI routines (0x810118a0 to 0x810123e4, 0x81023e30) under Unicorn: the configuration
accesses, the driver registry, the helpers and the start-up scan. Writes tests/pci_stock.txt, which the
pci unit tests replay.

    tools/re-run --workspace DIR python3 rec/pci_stock.py > pci_stock.txt

DIR/rec holds uc.py, fw418.flat (the 4.18 firmware segment at its run-time addresses) and this script.
The bridge registers are a model (devices behind it answer from a table); malloc, free, printf, the
log routine and the drivers' routines are replaced by `jr ra` stubs whose entry is hooked to record
the call. AddChild and the string and memory routines are SGI's own.
"""
import struct
import sys
import zlib

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import load_flat, se

ROUTINES = dict(
    register=0x810118A0, unreg=0x81011974, ids=0x81011A74, find=0x81011AC8, lane=0x81011BB4,
    size=0x81011C14, window=0x81011C4C, get=0x81011C74, put=0x81011D88, startup=0x81011F28,
    release=0x8101221C, addtag=0x810122E4, rmtag=0x81012344, ctrlinit=0x81023E30,
)
MALLOC, FREE, PRINTF, LOG = 0x8103B1E4, 0x8103B484, 0x810442DC, 0x81045D80
STATICS = dict(debug=0x81055880, drivers=0x81055884, devices=0x81055888, bridge=0x8105588C, limit=0x8106F884)
HEAP = 0x81400000
DRIVER_STUBS = range(0x81500000, 0x81500100, 0x10)
DUMPS = [(0x81400000, 0x81402000), (0x81420000, 0x81420200), (0x81430000, 0x81431000)]
BUS = 0x1F080000
JR_RA = 0x03E00008

# Scenario lines: setup (dev, mem, memh, str, static, ret) then calls. A device is "dev SELECT VENDOR
# DEVICE REVISION BAR..." with each BAR io:SIZE, mem:SIZE or -.
O2_SLOT = "dev 0x80000800 0x9004 0x8078 0x01 io:0x100 mem:0x1000 - - - -"
PARENT = ["str 0x81420100 root", "mem 0x81420020 0x81420100"]
REC_A = ["mem 0x81430000 0x81500000", "mem 0x81430004 0x81500010", "mem 0x8143000c 0x9004", "mem 0x81430010 0x8078",
         "mem 0x81430014 0xffffffff"]
REC_B = ["mem 0x81430100 0x81500020", "mem 0x81430104 0x81500030", "mem 0x8143010c 0x9004", "mem 0x81430110 0x8078",
         "mem 0x81430114 0x2"]
REC_C = ["mem 0x81430200 0x81500040", "mem 0x81430204 0x81500050", "mem 0x8143020c 0x1011", "mem 0x81430210 0x19",
         "mem 0x81430214 0xffffffff", "memh 0x81430218 0x80"]
# A registry of two nodes (record C then record A) and two devices, bound to A and to C. Devices carry
# their context at 0x20 and binding at 0x24; the first has a tag list.
REGISTRY = ["mem 0x81430300 0x81430310", "mem 0x81430304 0x81430200", "mem 0x81430314 0x81430000",
            "static drivers 0x81430300"]
BOUND = ["mem 0x81430400 0x81430440", "mem 0x8143041c 0x81430600", "mem 0x81430420 0x81430500",
         "mem 0x81430424 0x81430540", "mem 0x81430544 0x81430000",
         "mem 0x81430444 0x81430999", "mem 0x81430460 0x81430520", "mem 0x81430464 0x81430560",
         "mem 0x81430564 0x81430200",
         "mem 0x81430600 0x81430610", "mem 0x81430604 0x1111", "mem 0x81430614 0x81430200",
         "static devices 0x81430400"]

SCENARIOS = []


def scenario(name, *lines):
    SCENARIOS.append((name, [l for group in lines for l in (group if isinstance(group, list) else [group])]))


scenario("helpers",
         *["call lane 0x%x" % v for v in (0, 1, 2, 3, 4, 0x12345677, 0xfffffffe)],
         *["call size 0x%x" % v for v in (0xfffffff0, 0xfffffff1, 0xffff0000, 0xfffff000, 0xff000000, 0xfff00000,
                                           0xffe00000, 0x80000000, 0x10, 0xfffffc00, 0x12340)],
         *["call window 1 0x%x" % v for v in (0, 1, 0x1000, 0x1001, 0x2000, 0x2fff, 0x100000, 0xffffffff)],
         "mem 0x81430000 0x9004", "mem 0x81430004 0x8078", "mem 0x81430008 0x3", "mem 0x81430010 0x9004",
         "mem 0x81430014 0x8078", "mem 0x81430018 0x3", "mem 0x81430020 0x9004", "mem 0x81430024 0x8078",
         "mem 0x81430028 0xffffffff", "mem 0x81430030 0x9004", "mem 0x81430034 0x8078", "mem 0x81430038 0x1",
         "mem 0x81430040 0x9005", "mem 0x81430044 0x8078", "mem 0x81430048 0x3", "mem 0x81430050 0x9004",
         "mem 0x81430054 0x8079", "mem 0x81430058 0x3", "mem 0x81430060 0x9004", "mem 0x81430064 0x8078",
         "mem 0x81430068 0xffffffff",
         "call ids 0x81430000 0x81430010", "call ids 0x81430000 0x81430030", "call ids 0x81430000 0x81430020",
         "call ids 0x81430020 0x81430030", "call ids 0x81430000 0x81430040", "call ids 0x81430000 0x81430050",
         "call ids 0x81430060 0x81430030", "call ids 0x81430030 0x81430060")

scenario("cfg_read", O2_SLOT, "dev 0x80001000 0x1011 0x19 0x20 mem:0x100 - - - - -",
         "word 0x80000800 0x8 0x0604a105", "word 0x80000800 0xc 0x12345678", "word 0x80000800 0x2c 0xdeadbeef",
         "word 0x80000800 0x3c 0x0000010b",
         *["call get 0x80000800 0x%x" % r for r in range(0, 0x48)],
         "call get 0x80001000 0x0", "call get 0x80000800 0x0", "call get 0x80001000 0x8", "call get 0x80001800 0x0",
         "call get 0x80000800 0x2", "call get 0xdeadf800 0x4")

scenario("cfg_write", O2_SLOT,
         *["call put 0x80000800 0x%x 0xa5c3f00f" % r for r in range(0, 0x48)],
         "call get 0x80000800 0x4", "call get 0x80000800 0xc", "call get 0x80000800 0x10", "call get 0x80000800 0x14",
         "call put 0x80000800 0x4 0xffffffff", "call put 0x80000800 0x6 0xffff1234", "call put 0x80000800 0xf 0x77",
         "call put 0x80000800 0x10 0xffffffff", "call get 0x80000800 0x10",
         "call put 0x80000800 0x14 0xffffffff", "call get 0x80000800 0x14", "call put 0x80000800 0x14 0x80001000",
         "call get 0x80000800 0x14", "call put 0x80001000 0x4 0x7")

scenario("ctrl", "static debug 0", "call ctrlinit", "call ctrlinit")

scenario("register", "ret 0x81500000 0",
         "mem 0x81430000 0", "mem 0x81430004 0x81500010", "call register 0x81430000",
         "mem 0x81430000 0x81500000", "mem 0x81430004 0", "call register 0x81430000",
         REC_A, "call register 0x81430000", REC_B, "call register 0x81430100", "call register 0x81430000",
         "static debug 1", REC_C, "call register 0x81430200")

scenario("find", REC_A, REC_B, REC_C, "call register 0x81430200", "call register 0x81430100", "call register 0x81430000",
         "mem 0x81430600 0x9004", "mem 0x81430604 0x8078", "mem 0x81430608 0x2",
         "mem 0x81430610 0x1011", "mem 0x81430614 0x19", "mem 0x81430618 0x1",
         "mem 0x81430620 0x9004", "mem 0x81430624 0x8078", "mem 0x81430628 0xffffffff",
         "mem 0x81430630 0x1234", "mem 0x81430634 0x5678", "mem 0x81430638 0x1",
         "call find 0x81430600", "call find 0x81430610", "call find 0x81430620", "call find 0x81430630",
         "static debug 1", "call find 0x81430600", "call find 0x81430610", "call find 0x81430630")

scenario("unregister", REC_A, REC_C, REGISTRY, BOUND, "call unreg 0x81430000 0", "call unreg 0x81430200 0",
         "call unreg 0x81430200 1", "call unreg 0x81430200 1", "call unreg 0x81430000 0x11", "call unreg 0x81430900 0")

scenario("release", REC_A, REC_C, REGISTRY, BOUND, "call release 0x81430999 1", "call release 0 0x5",
         "call release 0x81430999 1")

scenario("tags", BOUND, "call addtag 0x81430500 0x1234", "call addtag 0x81430999 5", "call rmtag 0x81430500 0x81430200",
         "call rmtag 0x81430500 0x81430200", "call rmtag 0x81430999 0x81430200", "call rmtag 0x81430500 0x1111")

SLOT2 = "dev 0x80001000 0x1011 0x19 0x20 mem:0x20000 mem:0x100 io:0x10 mem:0x400000 - -"
SLOT3 = "dev 0x80001800 0x1014 0x22 0x00 mem:0x100 - - - - -"
scenario("startup_o2", PARENT, O2_SLOT, "call startup 0x81420000")
scenario("startup_attach", PARENT, O2_SLOT, SLOT2, SLOT3, REC_A, REC_B, REC_C, "call register 0x81430000",
         "call register 0x81430200", "ret 0x81500000 0", "call startup 0x81420000")
scenario("startup_debug", PARENT, "static debug 1", O2_SLOT, SLOT2, SLOT3, REC_A, REC_C, "call register 0x81430000",
         "call register 0x81430200", "call startup 0x81420000")
scenario("startup_empty", PARENT, "call startup 0x81420000", "dev 0x80000800 0 0x1 0x1 - - - - - -",
         "call startup 0x81420000")


def num(s):
    return int(s, 0)


class Bus:
    """The bridge's registers and the devices behind them, as the Rust test models them."""

    def __init__(self):
        self.addr = self.flags = self.control = 0
        self.devices = {}
        self.events = None

    def device(self, select, vendor, device, rev, bars):
        words = [0] * 64
        words[0] = device << 16 | vendor
        words[2] = rev
        self.devices[select] = dict(words=words, bars=[None if b == "-" else (b.split(":")[0] == "io", num(b.split(":")[1])) for b in bars])

    def read(self, uc, off, size, user):
        if off == 0x4:
            v = self.flags
        elif off == 0x8:
            v = self.control
        elif off == 0xCF8:
            v = self.addr
        elif off == 0xCFC:
            dev = self.devices.get(self.addr & 0xFFFFF800)
            if dev is None:
                self.flags |= 0x80000000
                v = 0xFFFFFFFF
            else:
                v = dev["words"][(self.addr & 0xFC) >> 2]
        else:
            raise SystemExit("unexpected bridge read %#x" % off)
        self.events.append("bus r %#x %#x" % (off, v))
        return v

    def write(self, uc, off, size, value, user):
        self.events.append("bus w %#x %#x" % (off, value))
        if off == 0x4:
            self.flags = value
        elif off == 0x8:
            self.control = value
        elif off == 0xCF8:
            self.addr = value
        elif off == 0xCFC:
            dev = self.devices.get(self.addr & 0xFFFFF800)
            if dev is not None:
                i = (self.addr & 0xFC) >> 2
                if 4 <= i <= 9:
                    bar = dev["bars"][i - 4]
                    if bar is None:
                        value = 0
                    else:
                        io, size = bar
                        value = value & ~(size - 1) & (0xFFFFFFFC if io else 0xFFFFFFF0) | int(io)
                dev["words"][i] = value
        else:
            raise SystemExit("unexpected bridge write %#x" % off)


class World:
    def __init__(self):
        self.fw = load_flat("/work/rec/fw418.flat")
        self.mu = self.fw.mu
        self.bus = Bus()
        self.events = []
        self.bus.events = self.events
        self.heap = HEAP
        self.rets = {}
        self.mu.mmio_map(BUS, 0x1000, self.bus.read, None, self.bus.write, None)
        for name, addr in (("malloc", MALLOC), ("free", FREE), ("printf", PRINTF), ("log", LOG)):
            self.stub(addr, getattr(self, "hook_" + name))
        for addr in DRIVER_STUBS:
            self.stub(addr, self.hook_driver)

    def stub(self, addr, fn):
        self.fw.w32(addr, JR_RA)
        self.fw.w32(addr + 4, 0)
        self.mu.hook_add(UC_HOOK_CODE, fn, None, se(addr), se(addr))

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def word(self, a):
        return struct.unpack(">I", bytes(self.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]

    def text(self, fmt, args):
        out, i, k = b"", 0, 0
        while fmt[i]:
            c = fmt[i]
            if c == 0x25:
                v = args[k]
                k += 1
                conv = chr(fmt[i + 1])
                out += {"d": lambda: str(v - (1 << 32) if v & 0x80000000 else v).encode(), "x": lambda: b"%x" % v,
                        "X": lambda: b"%X" % v, "s": lambda: self.fw.cstr(v)}[conv]()
                i += 2
            else:
                out += bytes([c])
                i += 1
        return out

    def format_call(self, first):
        """Format the call whose format string is the argument at register `first` (4 or 5)."""
        fmt = self.fw.cstr(self.reg(first))
        n = fmt.count(b"%")
        sp = self.reg(29)
        args = [self.reg(first + 1 + k) if first + 1 + k <= 7 else self.word(sp + 16 + 4 * (first + 1 + k - 8))
                for k in range(n)]
        return self.text(fmt + b"\0", args)

    def hook_malloc(self, uc, addr, size, user):
        n = self.reg(4)
        a = self.heap
        self.heap += (n + 7) & ~7
        self.events.append("malloc %#x -> %#x" % (n, a))
        uc.reg_write(mc.UC_MIPS_REG_2, se(a))

    def hook_free(self, uc, addr, size, user):
        self.events.append("free %#x" % self.reg(4))

    def hook_printf(self, uc, addr, size, user):
        self.events.append("printf " + self.format_call(4).hex())

    def hook_log(self, uc, addr, size, user):
        self.events.append("log %d %s" % (self.reg(4), self.format_call(5).hex()))

    def hook_driver(self, uc, addr, size, user):
        self.events.append("call %#x %#x %#x %#x" % (addr & 0xFFFFFFFF, self.reg(4), self.reg(5), self.reg(6)))
        uc.reg_write(mc.UC_MIPS_REG_2, se(self.rets.get(addr & 0xFFFFFFFF, 0)))

    def put_half(self, a, v):
        self.fw.wb(a, struct.pack(">H", v))

    def run(self, line):
        """Execute one scenario line; returns the output lines of a call, [] for setup."""
        f = line.split()
        if f[0] == "dev":
            self.bus.device(num(f[1]), num(f[2]), num(f[3]), num(f[4]), f[5:])
        elif f[0] == "word":
            self.bus.devices[num(f[1])]["words"][num(f[2]) >> 2] = num(f[3])
        elif f[0] == "mem":
            self.fw.w32(num(f[1]), num(f[2]))
        elif f[0] == "memh":
            self.put_half(num(f[1]), num(f[2]))
        elif f[0] == "str":
            self.fw.wb(num(f[1]), f[2].encode() + b"\0")
        elif f[0] == "static":
            self.fw.w32(STATICS[f[1]], num(f[2]))
        elif f[0] == "ret":
            self.rets[num(f[1])] = num(f[2])
        elif f[0] == "call":
            self.events.clear()
            self.fw.call(ROUTINES[f[1]], [num(x) for x in f[2:]])
            out = ["  " + e for e in self.events]
            if f[1] not in ("startup", "ctrlinit"):
                out.append("  ret %#x" % self.reg(2))
            return out
        else:
            raise SystemExit("bad line " + line)
        return []

    def finish(self):
        out = []
        for lo, hi in DUMPS:
            for a in range(lo, hi, 4):
                v = self.word(a)
                if v:
                    out.append("  mem %#x %#x" % (a, v))
        for name, a in STATICS.items():
            out.append("  static %s %#x" % (name, self.word(a)))
        for select, dev in sorted(self.bus.devices.items()):
            out.append("  words %#x %s" % (select, " ".join("%x" % w for w in dev["words"][:10])))
        return out


def main():
    print("# SGI's PCI routines run under Unicorn (tests/record/pci_stock.py): per scenario the setup lines and calls, then the")
    print("# bridge accesses, allocations, console text, driver calls and return value of each call, and the memory afterwards.")
    for name, lines in SCENARIOS:
        print("scenario " + name)
        w = World()
        for line in lines:
            print(line)
            for out in w.run(line):
                print(out)
        print("end")
        for out in w.finish():
            print(out)


main()
