"""Record SGI's network stack (0x81020450 to 0x810217f0, 0x810251d0 to 0x810253e4, 0x81026830 to
0x8102714c) on scripted scenarios under Unicorn and write net_stack_stock.txt for the Rust host test.

    tools/re-run --workspace DIR python3 rec/net_stack_stock.py

DIR/rec holds this script, uc.py and fw418.flat (the 4.18 firmware segment at its run-time addresses,
load 0x81000000); the container sees DIR as /work (WORK overrides it). The routines the stack calls
that have side effects (heap, console, timeout, signal table, the Ethernet driver) are replaced by
stand-ins that log in the words net_model_tests.rs uses; the pure library routines run as SGI wrote
them. Each scenario is the setup lines, then CALL lines whose return value, log, changed words and
changed state follow (CALLV omits the return value).
"""
import os
import re
import struct
import sys

WORK = os.environ.get("WORK", "/work")
sys.path.insert(0, WORK + "/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_INTR
from uc import Fw, SENTINEL, STACK, se

HEAP = 0x81400000
DMA_HEAP = 0x81500000
INET_NTOA_BUFFER = 0x81072D80
STUB_BASE = 0x80710000
TRANSMIT, IFACE_IOCTL, IFACE_POLL = STUB_BASE + 0x100, STUB_BASE + 0x110, STUB_BASE + 0x120

ENV_DEBUG, ENV_VERBOSE, ENV_UDPCKSUM = 0x810720D0, 0x810720D4, 0x810720D8
DRIVER_TABLE = 0x81054310

# Stock entry -> the name the fixture uses.
FUNCS = {
    "net_init": 0x81020450, "find_free_interface": 0x810204D8, "probe_interfaces": 0x81020518, "net_open": 0x81020608,
    "net_poll": 0x8102072C, "ifstrategy": 0x8102078C, "net_read_status": 0x810209BC, "net_ioctl": 0x81020A0C,
    "net_close": 0x81020B54, "format_mac": 0x81020BF0, "net_driver_dispatch": 0x81020C9C, "net_clear_state": 0x81020D60,
    "socket_bind": 0x81020D88, "socket_find": 0x81020E08, "free_socket": 0x81020E6C, "socket_enqueue": 0x81020F1C,
    "socket_dequeue": 0x81020FD4, "ip_input": 0x81020FF0, "ip_output": 0x81021200, "udp_input": 0x81021350,
    "udp_output": 0x81021520, "in_cksum": 0x810216F0, "drop_reason": 0x810217BC, "mbuf_init": 0x810251D0,
    "mbuf_alloc": 0x810251EC, "mbuf_free": 0x81025314, "arp_init": 0x81026830, "arp_flush": 0x8102685C,
    "arp_timeout": 0x810268C8, "arp_whohas": 0x810268F0, "arp_resolve": 0x81026BA8, "arp_input": 0x81026E50,
    "arp_cache_clear": 0x8102714C, "arp_cache_alloc": 0x81027154,
}
HANDLER_NAMES = {0x810268C8: "arp_timeout"}

# Scalars the Rust code keeps in Rust statics: name -> (stock address, bytes).
STATES = {
    "MBUFS_IN_USE": (0x810629E0, 4), "MBUF_FREE_HEAD": (0x810629E4, 4), "MBUF_FREE_COUNT": (0x810629E8, 4),
    "MBUF_REJECTS": (0x810629EC, 4), "IP_ID": (0x810623C0, 2), "ARP_LAST": (0x8106EE84, 4),
    "ARP_EVICT": (0x8106EEF0, 4),
}
IFACES = 0x81062340


def stack(text):
    """Addresses on the stack differ between SGI's frames and ours; the fixture names them alike."""
    return re.sub(r"0x807f[0-9a-f]{4}", "0xSTACK", text)


def escape(s):
    return s.replace("\\", "\\\\").replace("\n", "\\n").replace("\t", "\\t")


def num(s):
    return int(s, 0)


class Sim:
    def __init__(self):
        self.fw = Fw(0x81000000, open(WORK + "/rec/fw418.flat", "rb").read())
        self.mu = self.fw.mu
        self.log = []
        self.heap, self.dma = HEAP, DMA_HEAP
        self.handlers = {}
        self.armed = 0
        self.probes = []
        self.open_rc = 0
        self.iface_record = 0
        self.idle = []
        self.watch = []
        self.known = {name: 0 for name in STATES}
        self.stubs = {}
        self.install()
        self.mu.hook_add(UC_HOOK_INTR, self.intr)

    # -- memory
    def r(self, a, n):
        return bytes(self.mu.mem_read(a & 0x1FFFFFFF, n))

    def r32(self, a):
        return struct.unpack(">I", self.r(a, 4))[0]

    def r16(self, a):
        return struct.unpack(">H", self.r(a, 2))[0]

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

    # -- stand-ins: each is a `syscall; jr ra; nop` at the routine's entry that runs a Python function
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
        s(0x81023E9C, self.st_timeout_arm)
        s(0x8100E2A0, self.st_signal_set_handler)
        s(0x81042CF0, self.st_inet_ntoa)
        s(0x81008FAC, lambda: self.log.append("driver_init"))
        s(0x81009010, self.st_probe)
        s(0x81008D4C, self.st_open)
        s(0x81008EA0, lambda: self.log.append("driver_close %#x" % self.reg(4)))
        s(TRANSMIT, self.st_transmit)
        s(IFACE_IOCTL, self.st_iface_ioctl)
        s(IFACE_POLL, lambda: self.log.append("iface_poll %#x" % self.reg(4)))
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

    def st_probe(self):
        unit = self.reg(4)
        r = self.probes[unit] if unit < len(self.probes) else -1
        self.log.append("driver_probe %d -> %d" % (unit, r))
        self.ret(r & 0xFFFFFFFF)

    def st_open(self):
        entry = self.reg(4)
        self.log.append("driver_open %#x -> %d" % (entry, self.open_rc))
        if self.open_rc == 0:
            private = self.r32(entry + 0x28)
            self.w16(private + 0x102, 0xFFFF)
            self.w32(private + 0x134, self.iface_record)
        self.ret(self.open_rc)

    def st_transmit(self):
        iface, m, to = self.reg(4), self.reg(5), self.reg(6)
        n = self.r16(m)
        off = self.r32(m + 0x14)
        data = self.r(m + 0x18 + off, n)
        self.log.append("transmit %#x m=%#x len=%d to=%s data=%s" % (iface, m, n, self.r(to, 16).hex(), data.hex()))
        self.ret(0)

    def st_iface_ioctl(self):
        entry = self.reg(4)
        self.log.append("iface_ioctl %#x cmd=%#x arg=%#x" % (entry, self.r32(entry + 0xC), self.r32(entry + 0x10)))
        self.ret(0x77)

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
        elif op == "BYTES":
            self.w(num(f[1]), bytes.fromhex(f[2]))
        elif op == "ENV":
            self.w32({"debug": ENV_DEBUG, "verbose": ENV_VERBOSE, "udpcksum": ENV_UDPCKSUM}[f[1]], num(f[2]))
        elif op == "SET":
            a, n = STATES[f[1]]
            (self.w32 if n == 4 else self.w16)(a, num(f[2]))
            self.known[f[1]] = num(f[2])
        elif op == "IFACE":
            slot, idx, unit = num(f[1]), num(f[2]), num(f[3])
            self.w32(IFACES + 8 * slot, DRIVER_TABLE + 0x18 * idx)
            self.w32(IFACES + 8 * slot + 4, unit)
        elif op == "PROBE":
            self.probes = [num(x) for x in f[1:]]
        elif op == "OPENRC":
            self.open_rc = num(f[1]) & 0xFFFFFFFF
        elif op == "IFACEREC":
            self.iface_record = num(f[1])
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

    def norm(self, a, data):
        """The interface table holds a pointer to a driver entry in stock and its index plus one here."""
        if a == IFACES:
            words = list(struct.unpack(">%dI" % (len(data) // 4), data))
            for i in range(0, len(words), 2):
                if words[i]:
                    words[i] = (words[i] - DRIVER_TABLE) // 0x18 + 1
            return struct.pack(">%dI" % len(words), *words)
        return data

    def call(self, name, args):
        before = [(a, self.norm(a, d)) for a, d in self.snapshot()]
        self.log = []
        for i, a in enumerate(args[:4]):
            self.setreg(4 + i, a)
        self.w(STACK - 0x4000, bytes(0x4000))      # SGI's frames hold what they leave unset; ours are zero
        for i, a in enumerate(args[4:]):
            self.w32(STACK - 0x100 + 0x10 + 4 * i, a)
        self.setreg(29, STACK - 0x100)
        self.setreg(31, SENTINEL)
        self.mu.emu_start(se(FUNCS[name]), se(SENTINEL), count=2000000)
        ret = self.reg(2)
        out = ["RET %s" % stack("%#x" % ret)]
        out += ["LOG " + stack(l) for l in self.log]
        for (a, old), (_, new) in zip(before, [(a, self.norm(a, d)) for a, d in self.snapshot()]):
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


# ---- scenario helpers and the scenarios
ENTRY = 0x80610000
PRIV = 0x80611000
IFREC = 0x80612000
FSOP = 0x80614000
BUF = 0x80630000
SADDR = 0x80640000     # a socket address (16 bytes)
IPW = 0x80641000       # words holding IP addresses
MACW = 0x80642000      # Ethernet addresses
MBUF = 0x81500000      # where mbuf_alloc starts
OUR_IP = 0xC0A80105
OUR_MAC = bytes.fromhex("080069000001")
PEER_IP = 0xC0A80109
PEER_MAC = bytes.fromhex("08006900aa09")
IFACES, SOCKETS, MAC_TEXT, UDP_FROM, ARP_CACHE, RECORDS = 0x81062340, 0x81062380, 0x81062360, 0x810623C8, 0x8106EA10, 0x8106F788


def flat(*ops):
    out = []
    for o in ops:
        if isinstance(o, (list, tuple)):
            out += flat(*o)
        else:
            out.append(o)
    return out


def mbuf_addresses():
    """The mbufs mbuf_alloc hands out in turn: 0x660 apart, those that would cross a 4 KiB boundary skipped."""
    out, a = [], MBUF
    while len(out) < 300:
        if ((a + 0x65C) >> 12) == (a >> 12):
            out.append(a)
        a += 0x660
    return out


MB = mbuf_addresses()


def watch():
    return [
        "WATCH %#x 0x20" % IFACES, "WATCH %#x 0x20" % MAC_TEXT, "WATCH %#x 0x3c" % SOCKETS, "WATCH %#x 0x10" % UDP_FROM,
        "WATCH %#x 0x474" % ARP_CACHE, "WATCH %#x 0xc0" % RECORDS,
        "WATCH %#x 0x140" % ENTRY, "WATCH %#x 0x140" % PRIV, "WATCH %#x 0x100" % IFREC, "WATCH %#x 0x100" % FSOP,
        "WATCH %#x 0x400" % BUF, "WATCH %#x 0x6000" % MBUF, "WATCH %#x 0x40" % IPW, "WATCH %#x 0x40" % MACW,
    ]


def checksum(data):
    if len(data) % 2:
        data += b"\0"
    s = sum(struct.unpack(">%dH" % (len(data) // 2), data))
    while s >> 16:
        s = (s & 0xFFFF) + (s >> 16)
    return (~s) & 0xFFFF


def ip_packet(src, dst, proto, payload, ident=1, frag=0, ihl=5, ttl=64, good=True, total=None):
    options = b"\0" * (4 * (ihl - 5))
    length = total if total is not None else 4 * ihl + len(payload)
    head = struct.pack(">BBHHHBBHII", 0x40 | ihl, 0, length, ident, frag, ttl, proto, 0, src, dst) + options
    ck = checksum(head)
    if not good:
        ck ^= 0x1111
    return head[:10] + struct.pack(">H", ck) + head[12:] + payload


def udp_packet(src, dst, sport, dport, data, cksum=True, bad=False, length=None):
    n = 8 + len(data) if length is None else length
    seg = struct.pack(">HHHH", sport, dport, n, 0) + data
    if cksum:
        pseudo = struct.pack(">IIBBH", src, dst, 0, 17, n)
        ck = checksum(pseudo + seg) or 0xFFFF
        if bad:
            ck ^= 0x0101
        seg = seg[:6] + struct.pack(">H", ck) + seg[8:]
    return seg


def arp_packet(op, smac, sip, tmac, tip, htype=1, ptype=0x800):
    return struct.pack(">HHBBH", htype, ptype, 6, 4, op) + smac + struct.pack(">I", sip) + tmac + struct.pack(">I", tip)


def mbuf(addr, off, data, held=None, in_use=1):
    return [
        "W16 %#x %d" % (addr, len(data) if held is None else held), "W16 %#x %d" % (addr + 2, in_use), "W32 %#x %#x" % (addr + 0x14, off),
        "BYTES %#x %s" % (addr + 0x18 + off, data.hex()),
    ]


def alloc(n):
    return ["CALL mbuf_alloc" for _ in range(n)]


def iface(mtu=1500, flags=0x43):
    return [
        "IFACEREC %#x" % IFREC, "W16 %#x %d" % (IFREC + 2, mtu), "W16 %#x %#x" % (IFREC + 4, flags), "W32 %#x %#x" % (IFREC + 0xC, OUR_IP),
        "BYTES %#x %s" % (IFREC + 0x48, OUR_MAC.hex()), "W32 %#x %#x" % (IFREC + 0x28, TRANSMIT),
        "W32 %#x %#x" % (IFREC + 0x2C, IFACE_IOCTL), "W32 %#x %#x" % (IFREC + 0x30, IFACE_POLL),
    ]


def entry(unit=0, mode=0, priv=PRIV, key=0):
    return ["W32 %#x %#x" % (ENTRY + 0x28, priv), "W32 %#x %d" % (ENTRY + 0x24, unit), "W32 %#x %#x" % (ENTRY + 4, key), "W32 %#x %#x" % (ENTRY + 0x2C, mode)]


def priv(sock=-1, dest_ip=PEER_IP, dest_port=0x1234, local_port=0x4000):
    return [
        "W32 %#x %#x" % (PRIV + 0x134, IFREC), "W16 %#x %d" % (PRIV + 0x102, sock & 0xFFFF), "W16 %#x %#x" % (PRIV + 0x100, local_port),
        "W16 %#x 2" % (PRIV + 0x124), "W16 %#x %#x" % (PRIV + 0x126, dest_port), "W32 %#x %#x" % (PRIV + 0x128, dest_ip),
        "W32 %#x %#x" % (PRIV + 0x118, dest_ip),
    ]


def socket_table(*entries):
    ops = []
    for i, (count, port, head) in enumerate(entries):
        ops += ["W32 %#x %d" % (SOCKETS + 12 * i, count), "W16 %#x %#x" % (SOCKETS + 12 * i + 4, port), "W32 %#x %#x" % (SOCKETS + 12 * i + 8, head)]
    return ops


def sock(i):
    return SOCKETS + 12 * i


def saddr(port=0x1111, ip=0xC0A80101):
    return "BYTES %#x %s" % (SADDR, (struct.pack(">HHI", 2, port, ip) + bytes(8)).hex())


def bucket(ip):
    return (((ip >> 16) ^ ip) & 0x7FFF) % 19


def arp_entry(ip, mac, state):
    b = bucket(ip)
    base = ARP_CACHE + b * 60
    return base, ["W32 %#x %#x" % (base, ip), "BYTES %#x %s" % (base + 4, mac.hex()), "W8 %#x %d" % (base + 10, state)]


STACK_SCENARIOS = []


def S(name, *ops):
    STACK_SCENARIOS.append((name, flat(watch(), *ops)))


# ---- init, probe, open, close, poll and dispatch
S("init", "W32 %#x 0x81054310" % IFACES, "W32 %#x 0x77" % (ARP_CACHE + 8), "W32 %#x 0x77" % (ARP_CACHE + 0x20), "SET ARP_LAST %#x" % (ARP_CACHE + 8), "CALL net_init")
S("find_free_interface", "IFACE 0 0 0", "IFACE 1 0 1", "CALL find_free_interface", "IFACE 2 0 2", "IFACE 3 0 3", "CALL find_free_interface")
S("probe_four_of_six", "PROBE 1 1 0 1 1 1", "CALLV probe_interfaces")
S("probe_stops_at_negative", "PROBE 1 0 1 -1 1", "CALLV probe_interfaces")
S("probe_table_full", "IFACE 0 0 0", "IFACE 1 0 1", "IFACE 2 0 2", "IFACE 3 0 3", "PROBE 1", "CALLV probe_interfaces")
S("open", iface(), entry(), "IFACE 0 0 0", "CALL net_open %#x" % ENTRY)
S("open_second_controller", iface(), entry(unit=1), "IFACE 0 0 0", "IFACE 1 0 7", "CALL net_open %#x" % ENTRY)
S("open_probes_first", iface(), entry(), "PROBE 1 1", "CALL net_open %#x" % ENTRY)
S("open_unit_too_high", iface(), entry(unit=4), "IFACE 0 0 0", "CALL net_open %#x" % ENTRY)
S("open_key_not_zero", iface(), entry(key=2), "IFACE 0 0 0", "CALL net_open %#x" % ENTRY)
S("open_no_such_controller", iface(), entry(unit=1), "IFACE 0 0 0", "CALL net_open %#x" % ENTRY)
S("open_driver_refuses", iface(), entry(), "IFACE 0 0 0", "OPENRC 5", "W32 %#x 9" % (ENTRY + 0x20), "CALL net_open %#x" % ENTRY)
S("open_existing_block", iface(), entry(), priv(), "IFACE 0 0 0", "CALL net_open %#x" % ENTRY)
S("close_bound", iface(), entry(mode=0x1c), priv(sock=1), socket_table((0, 0, 0), (2, 0x4000, 0)), "IFACE 0 0 0", "CALL net_close %#x" % ENTRY)
S("close_unbound", iface(), entry(), priv(), "IFACE 0 0 0", "CALL net_close %#x" % ENTRY)
S("poll_runs_the_driver", iface(), entry(), priv(), "W16 %#x 0" % (PRIV + 0x138), "W32 %#x 9" % (ENTRY + 0x20), "CALLV net_poll %#x" % ENTRY)
S("poll_not_reentered", iface(), entry(), priv(), "W16 %#x 1" % (PRIV + 0x138), "W32 %#x 9" % (ENTRY + 0x20), "CALLV net_poll %#x" % ENTRY)
S("dispatch_operations", iface(), entry(), priv(), socket_table((1, 0x4000, 0)), "IFACE 0 0 0",
  "W32 %#x 7" % ENTRY, "CALL net_driver_dispatch 0 %#x" % ENTRY,
  "W32 %#x 6" % ENTRY, "CALL net_driver_dispatch 0 %#x" % ENTRY,
  "W32 %#x 5" % ENTRY, "CALL net_driver_dispatch 0 %#x" % ENTRY,
  "W32 %#x 0x11" % ENTRY, "CALL net_driver_dispatch 0 %#x" % ENTRY,
  "W32 %#x 0x10" % ENTRY, "W32 %#x 0x1234" % (ENTRY + 0xC), "CALL net_driver_dispatch 0 %#x" % ENTRY,
  "W32 %#x 0" % ENTRY, "CALL net_driver_dispatch 0 %#x" % ENTRY)

# ---- sockets
S("clear_state", socket_table((1, 0x4000, 0x81500000), (2, 0x4001, 0)), "CALLV net_clear_state")
S("socket_bind_new_and_existing", "CALL socket_bind 0x4000", "CALL socket_bind 0x4001", "CALL socket_bind 0x14000", "CALL socket_find 0x4001", "CALL socket_find 0x4002")
S("socket_bind_exhausted", socket_table((1, 1, 0), (1, 2, 0), (1, 3, 0), (1, 4, 0), (1, 5, 0)), "CALL socket_bind 9", "CALL socket_find 3", "CALL socket_find 9")
S("socket_bind_reuses_a_dead_slot", socket_table((1, 1, 0), (0, 2, 0x55), (1, 3, 0)), "CALL socket_bind 7")
S("free_socket_counts", socket_table((2, 1, 0), (1, 2, 0)), "CALLV free_socket 0", "CALLV free_socket 1", "CALLV free_socket 1", "CALLV free_socket 5")
S("free_socket_frees_the_queue", alloc(3), "W32 %#x %#x" % (MB[0] + 0x658, MB[1]), "W32 %#x %#x" % (MB[1] + 0x658, MB[2]),
  socket_table((1, 1, MB[0])), "CALLV free_socket 0")
S("socket_enqueue_nine", alloc(10), saddr(), socket_table((1, 5, 0)),
  ["CALL socket_enqueue %#x %#x %#x" % (sock(0), SADDR, MB[i]) for i in range(9)],
  "CALL socket_dequeue %#x" % sock(0), "CALL socket_dequeue %#x" % sock(0), "CALL socket_dequeue %#x" % sock(1))

# ---- mbufs
S("mbuf_init_and_alloc", "SET MBUFS_IN_USE 5", "SET MBUF_FREE_HEAD 0x77", "SET MBUF_FREE_COUNT 3", "CALLV mbuf_init", "CALL mbuf_alloc", "CALL mbuf_alloc")
S("mbuf_pages_and_reuse", alloc(5), "CALLV mbuf_free %#x" % MB[1], "CALLV mbuf_free %#x" % MB[1], "CALL mbuf_alloc", "CALL mbuf_alloc")
S("mbuf_free_to_the_heap", alloc(6), "SET MBUF_FREE_COUNT 0x26", [["CALLV mbuf_free %#x" % MB[i]] for i in range(5)], "CALL mbuf_alloc")
S("mbuf_count_warning", "ENV debug 1", "SET MBUFS_IN_USE 0xfe", alloc(4))
S("mbuf_count_warning_verbose", "ENV verbose 1", "SET MBUFS_IN_USE 0xff", alloc(2))
S("mbuf_count_negative", alloc(1), "CALLV mbuf_free %#x" % MB[0], "SET MBUFS_IN_USE 0", "W16 %#x 1" % (MB[0] + 2), "CALLV mbuf_free %#x" % MB[0])

# ---- the Internet checksum
IPPKT = ip_packet(0xC0A80101, OUR_IP, 17, udp_packet(0xC0A80101, OUR_IP, 0x1111, 0x4000, b"abcd", cksum=False))
S("in_cksum_even", alloc(1), mbuf(MB[0], 0x20, IPPKT), "CALL in_cksum %#x 20" % MB[0], "CALL in_cksum %#x 28" % MB[0])
S("in_cksum_odd_start", alloc(1), mbuf(MB[0], 0x21, IPPKT), "CALL in_cksum %#x 20" % MB[0], "CALL in_cksum %#x 27" % MB[0])
S("in_cksum_short_packet", alloc(1), mbuf(MB[0], 0x20, IPPKT, held=12), "CALL in_cksum %#x 20" % MB[0], "CALL in_cksum %#x 0" % MB[0])

# ---- IP and UDP input
def ip_case(name, pkt, held=None, flags=0x43, debug=1, udpck=0, sockets=((1, 0x4000, 0),), extra=()):
    S(name, "ENV debug %d" % debug, "ENV udpcksum %d" % udpck, iface(flags=flags), socket_table(*sockets), alloc(1), mbuf(MB[0], 0x20, pkt, held=held),
      extra, "CALLV ip_input %#x %#x" % (IFREC, MB[0]))


UDP_OK = udp_packet(0xC0A80101, OUR_IP, 0x1111, 0x4000, b"abcd", cksum=False)
ip_case("ip_input_udp", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK))
ip_case("ip_input_udp_checksummed", ip_packet(0xC0A80101, OUR_IP, 17, udp_packet(0xC0A80101, OUR_IP, 0x1111, 0x4000, b"abcde")), udpck=1)
ip_case("ip_input_udp_bad_checksum", ip_packet(0xC0A80101, OUR_IP, 17, udp_packet(0xC0A80101, OUR_IP, 0x1111, 0x4000, b"abcd", bad=True)), udpck=1)
ip_case("ip_input_udp_no_checksum_in_packet", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK), udpck=1)
ip_case("ip_input_udp_checksum_off", ip_packet(0xC0A80101, OUR_IP, 17, udp_packet(0xC0A80101, OUR_IP, 0x1111, 0x4000, b"abcd", bad=True)), udpck=0)
ip_case("ip_input_udp_no_debug", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK, ), debug=0, sockets=())
ip_case("ip_input_short_header", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK), held=10)
ip_case("ip_input_header_longer_than_packet", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK, ihl=15)[:24], held=24)
ip_case("ip_input_bad_checksum", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK, good=False))
ip_case("ip_input_length_below_header", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK, total=10))
ip_case("ip_input_packet_shorter_than_length", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK), held=24)
ip_case("ip_input_options", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK, ihl=6))
ip_case("ip_input_more_fragments", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK, frag=0x2000))
ip_case("ip_input_fragment_offset", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK, frag=0x0010))
ip_case("ip_input_dont_fragment_counts", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK, frag=0x4000))
ip_case("ip_input_for_someone_else", ip_packet(0xC0A80101, 0xC0A80177, 17, UDP_OK))
ip_case("ip_input_for_someone_else_but_promiscuous", ip_packet(0xC0A80101, 0xC0A80177, 17, UDP_OK), flags=0x143)
ip_case("ip_input_not_udp", ip_packet(0xC0A80101, OUR_IP, 6, UDP_OK))
ip_case("ip_input_udp_too_short", ip_packet(0xC0A80101, OUR_IP, 17, b"abcd"))
ip_case("ip_input_udp_length_over_packet", ip_packet(0xC0A80101, OUR_IP, 17, udp_packet(0xC0A80101, OUR_IP, 0x1111, 0x4000, b"abcd", cksum=False, length=100)))
ip_case("ip_input_udp_port_not_bound", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK), sockets=((1, 0x4001, 0),))
ip_case("ip_input_udp_queue_full", ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK), sockets=((1, 0x4000, MB[1]),),
        extra=[alloc(9), [["W32 %#x %#x" % (MB[i] + 0x658, MB[i + 1] if i < 8 else 0)] for i in range(1, 9)]])

# ---- UDP and IP output, through a write to the device
def write_case(name, count=8, debug=0, udpck=0, mtu=1500, sock_index=0, sockets=((1, 0x4000, 0),), op=2):
    S(name, "ENV debug %d" % debug, "ENV udpcksum %d" % udpck, iface(mtu=mtu), entry(), priv(sock=sock_index), socket_table(*sockets),
      "BYTES %#x %s" % (BUF, (bytes(range(1, 0x41)) * 8).hex()), "W32 %#x %#x" % (ENTRY + 0xC, BUF), "W32 %#x %d" % (ENTRY + 0x10, count),
      "CALL ifstrategy %#x %d" % (ENTRY, op))


write_case("write_datagram")
write_case("write_datagram_checksummed", count=9, udpck=1)
write_case("write_datagram_odd_length", count=7, udpck=1)
write_case("write_empty_datagram")
write_case("write_largest_datagram", count=0x5DC)
write_case("write_datagram_too_large", count=0x5DD)
write_case("write_exceeds_the_interface_size", count=100, mtu=60, debug=1)
write_case("write_unbound", sock_index=-1)
write_case("write_dead_socket", sockets=((0, 0x4000, 0),))
write_case("write_bad_function", op=9)
S("ip_output_fills_the_header", iface(), alloc(1),
  mbuf(MB[0], 0x40, ip_packet(0, 0xC0A80101, 17, bytes(8))[:20] + bytes(8), held=28), "W16 %#x 0x4000" % (MB[0] + 0x18 + 0x40 + 6),
  "BYTES %#x %s" % (SADDR, bytes(16).hex()), "CALL ip_output %#x %#x %#x" % (IFREC, MB[0], SADDR))
S("ip_output_keeps_a_sender_address", iface(), alloc(1),
  mbuf(MB[0], 0x40, ip_packet(0xC0A80177, 0xC0A80101, 17, bytes(8)), held=28), "BYTES %#x %s" % (SADDR, bytes(16).hex()), "CALL ip_output %#x %#x %#x" % (IFREC, MB[0], SADDR))

# ---- reading, status and device control
S("read_waits_for_a_datagram", iface(), entry(mode=0), priv(sock=0), socket_table((1, 0x4000, 0)), alloc(1),
  mbuf(MB[0], 0x20, ip_packet(0xC0A80101, OUR_IP, 17, UDP_OK)), "W32 %#x %#x" % (ENTRY + 0xC, BUF), "W32 %#x 100" % (ENTRY + 0x10),
  "IDLE none", "IDLE none", "IDLE call ip_input %#x %#x" % (IFREC, MB[0]), "CALL ifstrategy %#x 1" % ENTRY)
S("read_shorter_than_the_datagram", iface(), entry(), priv(sock=0), alloc(1), mbuf(MB[0], 0x1C, b"0123456789abcdef", held=16),
  "W32 %#x %#x" % (MB[0] + 4, 0x00020777), "W32 %#x 0xc0a80101" % (MB[0] + 8),
  socket_table((1, 0x4000, MB[0])), "W32 %#x %#x" % (ENTRY + 0xC, BUF), "W32 %#x 5" % (ENTRY + 0x10), "CALL ifstrategy %#x 1" % ENTRY)
S("read_no_wait_and_empty", iface(), entry(mode=4), priv(sock=0), socket_table((1, 0x4000, 0)), "W32 %#x %#x" % (ENTRY + 0xC, BUF), "W32 %#x 100" % (ENTRY + 0x10),
  "CALL ifstrategy %#x 1" % ENTRY)
S("read_unbound", iface(), entry(), priv(sock=-1), "CALL ifstrategy %#x 1" % ENTRY)
S("read_status", iface(), entry(), priv(sock=0), socket_table((1, 0x4000, 0)), alloc(1), mbuf(MB[0], 0x20, b"0123456789"), "W32 %#x 9" % (ENTRY + 0x10),
  "CALL net_read_status %#x" % ENTRY, socket_table((1, 0x4000, MB[0])), "CALL net_read_status %#x" % ENTRY)
S("ioctl_bind_port", iface(), entry(), priv(), "W32 %#x 0x6e01" % (ENTRY + 0xC), "W32 %#x 0x4321" % (ENTRY + 0x10), "CALL net_ioctl %#x" % ENTRY, "CALL net_ioctl %#x" % ENTRY)
S("ioctl_bind_port_none_left", iface(), entry(), priv(), socket_table((1, 1, 0), (1, 2, 0), (1, 3, 0), (1, 4, 0), (1, 5, 0)), "W32 %#x 0x6e01" % (ENTRY + 0xC),
  "W32 %#x 0x4321" % (ENTRY + 0x10), "CALL net_ioctl %#x" % ENTRY)
S("ioctl_set_address", iface(), entry(), priv(), "W32 %#x 0x6e03" % (ENTRY + 0xC), "W32 %#x %#x" % (ENTRY + 0x10, IPW), "W32 %#x 0xc0a80142" % IPW,
  "W16 %#x 0x43" % (IFREC + 4), "CALL net_ioctl %#x" % ENTRY)
S("ioctl_driver_request", iface(), entry(), priv(), "W32 %#x 0x6e02" % (ENTRY + 0xC), "W32 %#x 7" % (ENTRY + 0x10), "CALL net_ioctl %#x" % ENTRY)
S("format_mac", "BYTES %#x 080069ab0c0d" % MACW, "CALL format_mac %#x" % MACW)

# ---- ARP
def same_bucket(n, start=0xC0A80000):
    out, ip = [], start
    while len(out) < n:
        if bucket(ip) == 3:
            out.append(ip)
        ip += 1
    return out


S("arp_init", "W32 %#x 0x1234" % (ARP_CACHE + 0x40), "SET ARP_LAST 0x77", "CALLV arp_init")
S("arp_cache_alloc_and_evict", ["W32 %#x %#x" % (IPW + 4 * i, ip) for i, ip in enumerate(same_bucket(8))],
  [["CALL arp_cache_alloc %#x" % (IPW + 4 * i)] for i in range(8)])
S("arp_flush", [arp_entry(0xC0A80A01, PEER_MAC, 3)[1], arp_entry(0xC0A80A02, PEER_MAC, 1)[1]], "SET ARP_LAST 0x77", "CALLV arp_flush")
S("arp_cache_clear", arp_entry(0xC0A80A01, PEER_MAC, 3)[1], "CALLV arp_cache_clear %#x" % arp_entry(0xC0A80A01, PEER_MAC, 3)[0])


def arp_case(name, pkt, ours=True, debug=0, alloc_n=1, entries=(), extra=()):
    S(name, "ENV debug %d" % debug, iface(), alloc(alloc_n), mbuf(MB[0], 0x40, pkt), [e[1] for e in entries], extra, "CALLV arp_input %#x %#x" % (IFREC, MB[0]))


REQ = arp_packet(1, PEER_MAC, PEER_IP, bytes(6), OUR_IP)
arp_case("arp_request_for_us", REQ)
arp_case("arp_request_learns_the_sender", REQ, entries=[arp_entry(PEER_IP, bytes(6), 1)])
arp_case("arp_reply_fills_the_entry", arp_packet(2, PEER_MAC, PEER_IP, OUR_MAC, OUR_IP), entries=[arp_entry(PEER_IP, bytes(6), 1)])
arp_case("arp_reply_unknown_sender", arp_packet(2, PEER_MAC, PEER_IP, OUR_MAC, OUR_IP))
arp_case("arp_request_for_someone_else", arp_packet(1, PEER_MAC, PEER_IP, bytes(6), 0xC0A80177), entries=[arp_entry(PEER_IP, bytes(6), 1)])
arp_case("arp_duplicate_address_request", arp_packet(1, PEER_MAC, OUR_IP, bytes(6), 0xC0A80177))
arp_case("arp_duplicate_address_reply", arp_packet(2, PEER_MAC, OUR_IP, OUR_MAC, OUR_IP))
arp_case("arp_from_ourselves", arp_packet(1, OUR_MAC, OUR_IP, bytes(6), PEER_IP))
arp_case("arp_wrong_protocol", arp_packet(1, PEER_MAC, PEER_IP, bytes(6), OUR_IP, ptype=0x86DD))
S("arp_too_short", iface(), alloc(1), mbuf(MB[0], 0x40, REQ, held=20), "CALLV arp_input %#x %#x" % (IFREC, MB[0]))
S("arp_whohas_ourselves", iface(), "W32 %#x %#x" % (IPW, OUR_IP), "CALLV arp_whohas %#x %#x" % (IFREC, IPW))
S("arp_whohas_gets_a_reply", iface(), "W32 %#x %#x" % (IPW, PEER_IP), arp_entry(PEER_IP, bytes(6), 1)[1], alloc(1), mbuf(MB[0], 0x40, arp_packet(2, PEER_MAC, PEER_IP, OUR_MAC, OUR_IP)),
  "IDLE none", "IDLE call arp_input %#x %#x" % (IFREC, MB[0]), "CALLV arp_whohas %#x %#x" % (IFREC, IPW))
S("arp_whohas_times_out_three_times", iface(), "W32 %#x %#x" % (IPW, PEER_IP), arp_entry(PEER_IP, bytes(6), 1)[1],
  "IDLE none", "IDLE timeout", "IDLE timeout", "IDLE timeout", "CALLV arp_whohas %#x %#x" % (IFREC, IPW))
S("arp_whohas_second_try_works", iface(), "W32 %#x %#x" % (IPW, PEER_IP), arp_entry(PEER_IP, bytes(6), 1)[1], alloc(1),
  mbuf(MB[0], 0x40, arp_packet(2, PEER_MAC, PEER_IP, OUR_MAC, OUR_IP)), "IDLE timeout", "IDLE call arp_input %#x %#x" % (IFREC, MB[0]), "CALLV arp_whohas %#x %#x" % (IFREC, IPW))
S("arp_resolve_uses_the_last_entry", iface(), "W32 %#x %#x" % (IPW, PEER_IP), arp_entry(PEER_IP, PEER_MAC, 3)[1], "SET ARP_LAST %#x" % arp_entry(PEER_IP, PEER_MAC, 3)[0],
  "CALLV arp_resolve %#x %#x %#x" % (IFREC, IPW, MACW))
S("arp_resolve_cached", "ENV debug 1", iface(), "W32 %#x %#x" % (IPW, PEER_IP), arp_entry(PEER_IP, PEER_MAC, 3)[1], "CALLV arp_resolve %#x %#x %#x" % (IFREC, IPW, MACW),
  "CALLV arp_resolve %#x %#x %#x" % (IFREC, IPW, MACW))
S("arp_resolve_broadcast", "ENV debug 1", iface(), "W32 %#x 0xc0a801ff" % IPW, "CALLV arp_resolve %#x %#x %#x" % (IFREC, IPW, MACW),
  "W32 %#x 0xffffffff" % IPW, "CALLV arp_resolve %#x %#x %#x" % (IFREC, IPW, MACW))
S("arp_resolve_ourselves", "ENV debug 1", iface(), "W32 %#x %#x" % (IPW, OUR_IP), "CALLV arp_resolve %#x %#x %#x" % (IFREC, IPW, MACW))
S("arp_resolve_asks_the_network", "ENV debug 1", iface(), "W32 %#x %#x" % (IPW, PEER_IP), alloc(1), mbuf(MB[0], 0x40, arp_packet(2, PEER_MAC, PEER_IP, OUR_MAC, OUR_IP)),
  "IDLE call arp_input %#x %#x" % (IFREC, MB[0]), "CALLV arp_resolve %#x %#x %#x" % (IFREC, IPW, MACW))
S("arp_resolve_gives_up", iface(), "W32 %#x %#x" % (IPW, PEER_IP), "IDLE timeout", "IDLE timeout", "IDLE timeout", "CALLV arp_resolve %#x %#x %#x" % (IFREC, IPW, MACW))



run(STACK_SCENARIOS, WORK + "/net_stack_stock.txt")
