"""Record SGI's network loaders (bootp, tftp and tape-directory reading, 0x81029ca0 to 0x8102bfa8) on scripted scenarios.

    tools/re-run --workspace DIR python3 rec/net_boot.py

Writes DIR/net_boot_stock.txt, the fixture of the Rust host test. DIR/rec holds this script, net_boot_scenarios.py,
uc.py and fw418.flat (the 4.18 firmware segment at its run-time addresses, load 0x81000000). The routines the code
calls that have side effects (the heap, the console, the clock and timeout, the signal table, the device the loaders
send through, the filesystem registry) are replaced by stand-ins that log in the words the Rust model uses. The pure
library routines and the network stack's `format_mac` and `free_socket` run as SGI wrote them.
"""
import re
import struct
import sys
import zlib

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_INTR
from uc import Fw, SENTINEL, STACK, se

HEAP = 0x81400000
DMA_HEAP = 0x81500000
INET_NTOA_BUFFER = 0x81072D80
DRIVER = 0x80710130

ENV_DEBUG, ENV_VERBOSE, ENV_UDPCKSUM = 0x810720D0, 0x810720D4, 0x810720D8

# Stock entry -> the name the fixtures use.
FUNCS = {
    "tftp_init": 0x81029CA0, "tftp_dispatch": 0x81029CD8, "tftp_helper": 0x81029DE4, "bootpopen": 0x81029E30,
    "bootpread": 0x8102A988, "bootpclose": 0x8102AC80, "bootp_build": 0x8102AD34, "wait_timeout": 0x8102ADFC,
    "bootp_exchange": 0x8102AE24, "bootp_accept": 0x8102AFBC, "tftp_open": 0x8102B0D4, "tftpread": 0x8102B374,
    "tftp_wait": 0x8102B48C, "tftprecv": 0x8102B630, "tftpack": 0x8102B930, "tftpabort": 0x8102B9FC,
    "get_rand": 0x8102BA80, "read_status": 0x8102BB54, "file_information": 0x8102BBC0, "tpd_valid": 0x8102BCC0,
    "tpd_find": 0x8102BD60, "tpd_list": 0x8102BED8, "tpd_swap": 0x8102BF48,
}
HANDLER_NAMES = {0x8102ADFC: "wait_timeout", 0x81029CD8: "tftp_dispatch"}

# Scalars the Rust code keeps in Rust statics: name -> (stock address, bytes).
STATES = {"TRANSACTION": (0x8106F780, 4)}


def stack(text):
    """Addresses on the stack differ between SGI's frames and ours; the fixtures name them alike."""
    return re.sub(r"0x807f[0-9a-f]{4}", "0xSTACK", text)


def escape(s):
    return s.replace("\\", "\\\\").replace("\n", "\\n").replace("\t", "\\t")


def num(s):
    return int(s, 0)


class Sim:
    def __init__(self):
        self.fw = Fw(0x81000000, open("/work/rec/fw418.flat", "rb").read())
        self.mu = self.fw.mu
        self.log = []
        self.heap, self.dma = HEAP, DMA_HEAP
        self.env = {}
        self.handlers = {}
        self.armed = 0
        self.time = 0
        self.idle = []
        self.driver_rc = {}
        self.driver_reads = []
        self.watch = []
        self.known = {name: 0 for name in STATES}
        self.stubs = {}
        self.trampoline = {}
        self.install()
        self.mu.hook_add(UC_HOOK_INTR, self.intr)

    # -- memory
    def r(self, a, n):
        return bytes(self.mu.mem_read(a & 0x1FFFFFFF, n))

    def r32(self, a):
        return struct.unpack(">I", self.r(a, 4))[0]

    def r16(self, a):
        return struct.unpack(">H", self.r(a, 2))[0]

    def r8(self, a):
        return self.r(a, 1)[0]

    def w(self, a, data):
        self.mu.mem_write(a & 0x1FFFFFFF, bytes(data))

    def w32(self, a, v):
        self.w(a, struct.pack(">I", v & 0xFFFFFFFF))

    def w16(self, a, v):
        self.w(a, struct.pack(">H", v & 0xFFFF))

    def w8(self, a, v):
        self.w(a, bytes([v & 0xFF]))

    def cstr(self, a):
        out = b""
        while True:
            c = self.r(a + len(out), 1)
            if c == b"\0":
                return out
            out += c

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def setreg(self, n, v):
        self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % n), se(v & 0xFFFFFFFF))

    # -- stubs
    def stub(self, addr, fn):
        self.w32(addr, 0x0000000C)
        self.w32(addr + 4, 0x03E00008)
        self.w32(addr + 8, 0)
        self.stubs[addr] = fn

    def install(self):
        s = self.stub
        s(0x8103B484, lambda: self.log.append("free %#x" % self.reg(4)))
        s(0x8103B75C, lambda: self.log.append("free_dma %#x" % self.reg(4)))
        s(0x8103B1E4, self.st_malloc)
        s(0x8103B734, self.st_malloc_dma)
        s(0x810442DC, self.st_printf)
        s(0x81044634, self.st_sprintf)
        s(0x8103A76C, self.st_panic)
        s(0x81040850, self.st_getenv)
        s(0x81023E9C, self.st_timeout_arm)
        s(0x8100E2A0, self.st_signal_set_handler)
        s(0x81042CF0, self.st_inet_ntoa)
        s(0x8103A868, self.st_time)
        s(0x8100FF1C, self.st_register_device_name)
        s(0x8100F530, lambda: self.log.append("setenv %s %s" % (self.cstr(self.reg(4)).decode(), self.cstr(self.reg(5)).decode())))
        s(0x8103AA94, lambda: self.log.append("strtab_set %s %s" % (self.cstr(self.reg(4)).decode(), self.cstr(self.reg(5)).decode())))
        s(0x81043620, lambda: self.log.append("spinner start %d" % self.reg(4)))
        s(0x8104365C, lambda: self.log.append("spinner tick"))
        s(0x810436EC, lambda: self.log.append("spinner clear"))
        s(DRIVER, self.st_driver)
        # idle_poll: ask for an event, then call what it names.
        t = 0x81016FE0
        for i, word in enumerate([0x27BDFFE0, 0xAFBF001C, 0x0000000C, 0x10400003, 0, 0x0040F809, 0, 0x8FBF001C, 0x27BD0020, 0x03E00008, 0]):
            self.w32(t + 4 * i, word)
        self.stubs[t + 8] = self.st_idle

    def intr(self, mu, intno, user):
        pc = (self.mu.reg_read(mc.UC_MIPS_REG_PC) - 4) & 0xFFFFFFFF
        self.stubs[pc]()

    def ret(self, v):
        self.setreg(2, v)

    def args(self, n):
        sp = self.reg(29)
        out = []
        for i in range(n):
            out.append(self.reg(4 + i) if i < 4 else self.r32(sp + 0x10 + 4 * (i - 4)))
        return out

    def render(self, fmt, args):
        out, i, k = "", 0, 0
        while i < len(fmt):
            c = fmt[i:i + 1]
            if c == b"%":
                v = args[k]
                k += 1
                t = fmt[i + 1:i + 2]
                if t == b"d":
                    out += str(struct.unpack(">i", struct.pack(">I", v))[0])
                elif t == b"u":
                    out += str(v)
                elif t == b"x":
                    out += "%x" % v
                elif t == b"s":
                    out += "(null)" if v == 0 else self.cstr(v).decode("latin-1")
                else:
                    raise Exception("conversion %" + t.decode())
                i += 2
            else:
                out += c.decode("latin-1")
                i += 1
        return out

    def st_printf(self):
        fmt = self.cstr(self.reg(4))
        n = fmt.count(b"%")
        self.log.append('printf "%s"' % escape(self.render(fmt, self.args(1 + n)[1:])))
        self.ret(0)

    def st_sprintf(self):
        fmt = self.cstr(self.reg(5))
        n = fmt.count(b"%")
        s = self.render(fmt, self.args(2 + n)[2:])
        self.w(self.reg(4), s.encode("latin-1") + b"\0")
        self.ret(len(s))

    def st_panic(self):
        fmt = self.cstr(self.reg(4))
        self.log.append('panic "%s"' % escape(self.render(fmt, [])))

    def st_malloc(self):
        n = self.reg(4)
        a = self.heap
        self.heap += (n + 7) & ~7
        self.log.append("malloc %d -> %#x" % (n, a))
        self.ret(a)

    def st_malloc_dma(self):
        n = self.reg(4)
        a = self.dma
        self.dma += (n + 7) & ~7
        self.log.append("malloc_dma %d -> %#x" % (n, a))
        self.ret(a)

    def st_getenv(self):
        name = self.cstr(self.reg(4)).decode()
        a = self.env.get(name, 0)
        self.log.append("getenv %s -> %#x" % (name, a))
        self.ret(a)

    def st_timeout_arm(self):
        n = self.reg(4)
        prev, self.armed = self.armed, n
        self.log.append("timeout_arm %d -> %d" % (n, prev))
        self.ret(prev)

    def handler_text(self, h):
        return HANDLER_NAMES.get(h, "%#x" % h)

    def st_signal_set_handler(self):
        sig, h = self.reg(4), self.reg(5)
        old = self.handlers.get(sig, 0x1000)
        self.handlers[sig] = h
        self.log.append("signal_set_handler %d %s -> %s" % (sig, self.handler_text(h), self.handler_text(old)))
        self.ret(old)

    def st_inet_ntoa(self):
        ip = self.reg(4)
        self.log.append("inet_ntoa %#x" % ip)
        self.w(INET_NTOA_BUFFER, ("%d.%d.%d.%d" % (ip >> 24, (ip >> 16) & 255, (ip >> 8) & 255, ip & 255)).encode() + b"\0")
        self.ret(INET_NTOA_BUFFER)

    def st_time(self):
        self.log.append("time_to_seconds -> %#x" % self.time)
        self.ret(self.time)

    def st_register_device_name(self):
        routine, name, mask = self.reg(4), self.reg(5), self.reg(6)
        self.log.append("register_device_name %s %#x %s" % (self.cstr(name).decode(), mask, self.handler_text(routine)))
        self.ret(0)

    def st_driver(self):
        entry = self.reg(5)
        op = self.r32(entry)
        rc = self.driver_rc.get(op, 0)
        if op == 0x10:
            cmd, arg = self.r32(entry + 0xC), self.r32(entry + 0x10)
            extra = " ip=%#x" % self.r32(arg) if cmd == 0x6E03 else ""
            self.log.append("drv ctl cmd=%#x arg=%#x%s -> %d" % (cmd, arg, extra, struct.unpack(">i", struct.pack(">I", rc))[0]))
        elif op == 4:
            buf, n = self.r32(entry + 0xC), self.r32(entry + 0x10)
            data = self.r(buf, n)
            # SGI sends four bytes past a read request and two past an acknowledgement or error packet: stack contents.
            if data[:2] == b"\0\1":
                data = data[:-4]
            elif n == 6 and data[:2] in (b"\0\4", b"\0\5"):
                data = data[:4]
            self.log.append("drv write count=%d data=%s crc=%08x" % (n, data[:48].hex(), zlib.crc32(data)))
        elif op == 3:
            count = self.r32(entry + 0x10)
            if rc == 0:
                pkt, port, ip = self.driver_reads.pop(0)
                n = min(len(pkt), count)
                self.w(self.r32(entry + 0xC), pkt[:n])
                self.w32(entry + 0x10, n)
                private = self.r32(entry + 0x28)
                self.w16(private + 0x104, 2)
                self.w16(private + 0x106, port)
                self.w32(private + 0x108, ip)
                self.log.append("drv read count=%d -> %d from %#x:%d" % (count, n, ip, port))
            else:
                self.log.append("drv read count=%d -> error" % count)
        else:
            self.log.append("drv op %d" % op)
        self.ret(rc)

    def st_idle(self):
        self.log.append("idle_poll")
        if not self.idle:
            raise Exception("idle_poll with nothing scripted")
        ev = self.idle.pop(0)
        if ev[0] == "none":
            self.ret(0)
        elif ev[0] == "timeout":
            self.ret(self.handlers[14])
        else:
            self.ret(FUNCS[ev[1]])
            for i, a in enumerate(ev[2]):
                self.setreg(4 + i, a)

    # -- fixture operations
    def apply(self, line):
        f = line.split()
        op = f[0]
        if op == "W8":
            self.w8(num(f[1]), num(f[2]))
        elif op == "W16":
            self.w16(num(f[1]), num(f[2]))
        elif op == "W32":
            self.w32(num(f[1]), num(f[2]))
        elif op == "STR":
            self.w(num(f[1]), bytes.fromhex(f[2] if len(f) > 2 else "") + b"\0")
        elif op == "BYTES":
            self.w(num(f[1]), bytes.fromhex(f[2]))
        elif op == "ENV":
            self.w32({"debug": ENV_DEBUG, "verbose": ENV_VERBOSE, "udpcksum": ENV_UDPCKSUM}[f[1]], num(f[2]))
        elif op == "GETENV":
            self.env[f[1]] = num(f[2])
        elif op == "TIME":
            self.time = num(f[1])
        elif op == "SET":
            a, n = STATES[f[1]]
            (self.w32 if n == 4 else self.w16)(a, num(f[2]))
            self.known[f[1]] = num(f[2])
        elif op == "IFACEREC":
            pass                # the Rust model keeps the record the stack's open fills in; the loaders do not read it
        elif op == "DRVRC":
            self.driver_rc[num(f[1])] = num(f[2]) & 0xFFFFFFFF
        elif op == "DRVREAD":
            self.driver_reads.append((bytes.fromhex(f[1]), num(f[2]), num(f[3])))
        elif op == "IDLE":
            if f[1] == "call":
                self.idle.append(("call", f[2], [num(x) for x in f[3:]]))
            else:
                self.idle.append((f[1],))
        elif op == "WATCH":
            self.watch.append((num(f[1]), num(f[2])))
        else:
            raise Exception("operation " + line)

    def snapshot(self):
        return [(a, self.r(a, n)) for a, n in self.watch]

    def call(self, name, args):
        before = self.snapshot()
        self.log = []
        fw = self.fw
        for i, a in enumerate(args[:4]):
            self.setreg(4 + i, a)
        if len(args) > 4:
            for i, a in enumerate(args[4:]):
                self.w32(STACK - 0x100 + 0x10 + 4 * i, a)
        self.w(STACK - 0x4000, bytes(0x4000))      # SGI's frames hold what they leave unset; ours are zero
        for i, a in enumerate(args[4:]):
            self.w32(STACK - 0x100 + 0x10 + 4 * i, a)
        self.setreg(29, STACK - 0x100)
        self.setreg(31, SENTINEL)
        self.mu.emu_start(se(FUNCS[name]), se(SENTINEL), count=2000000)
        ret = self.reg(2)
        out = ["RET %s" % stack("%#x" % ret)]
        out += ["LOG " + stack(l) for l in self.log]
        for (a, old), (_, new) in zip(before, self.snapshot()):
            for i in range(0, len(old), 4):
                if old[i:i + 4] != new[i:i + 4]:
                    out.append("MEM %#x %s" % (a + i, stack("%#x" % struct.unpack(">I", new[i:i + 4])[0])))
        for name_, (a, n) in STATES.items():
            v = self.r32(a) if n == 4 else self.r16(a)
            if v != self.known[name_]:
                self.known[name_] = v
                out.append("STATE %s %#x" % (name_, v))
        return out


def run(scenarios, path):
    out = []
    for name, ops in scenarios:
        sim = Sim()
        out.append("SCENARIO " + name)
        for line in ops:
            if line.startswith("CALL ") or line.startswith("CALLV "):
                f = line.split()
                out.append(line)
                res = sim.call(f[1], [num(x) for x in f[2:]])
                out += res[1:] if line.startswith("CALLV ") else res
            else:
                sim.apply(line)
                out.append(line)
        out.append("END")
    open(path, "w").write("\n".join(out) + "\n")
    print(path, len(scenarios), "scenarios")


exec(open("/work/rec/net_boot_scenarios.py").read())
run(BOOT_SCENARIOS, "/work/net_boot_stock.txt")
