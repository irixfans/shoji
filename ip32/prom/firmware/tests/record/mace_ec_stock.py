"""Record SGI's MACE Ethernet driver routines under Unicorn: each routine runs on the stock segment with
scripted chip registers, ring memory and library results. Writes tests/mace_ec_stock.txt, which the mace_ec
unit tests replay against the Rust.

    tools/re-run --workspace DIR python3 rec/mace_ec_stock.py > mace_ec_stock.txt

DIR/rec holds uc.py, fw418.flat (the 4.18 firmware segment at its run-time addresses) and this script.
The routines that reach outside the driver (delay, time, printf, getenv, tile pool, mbuf and ARP/IP entry
points, AddChild, the ID chip, the assertion routine) are replaced by logging stubs; memmove, memset,
sprintf and strlen run as SGI wrote them. Device registers at 0xbf280000 are an MMIO window that logs every
access and answers reads from the scripted queues (the last value of a queue repeats).
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import load_flat, se, SENTINEL, STACK

DEV = 0xBF280000
DEV_PHYS = 0x1F280000
EI = 0x81060100
EI_PTR = 0x810601E8
PHY_ADDR = 0x810551E0
IN_POLL = 0x810551E4
CTRL = 0x810551E8
PERIPH = 0x8105520C
PHY_REV = 0x810601EC
MAC_REV = 0x810601ED
PHY_ID = 0x810601F0
DEBUG = 0x810720D0
VERBOSE = 0x810720D4
SCRATCH = 0x80600000     # strings the stubs hand back
MBUF = 0x80500000
DONE = 1 << 63

F = dict(
    reset=0x810074F0, mdio_read=0x81007518, mdio_write=0x810075B4, mdio_update=0x81007650, probe=0x810076A0,
    set_up=0x81007834, up=0x81007C2C, tx_reap=0x8100803C, tx_queue=0x810083A8, output=0x81008658,
    control=0x810087D0, deliver=0x81008838, rx_reap=0x810088EC, poll=0x81008CD4, open=0x81008D4C,
    close=0x81008EA0, init=0x81008FAC, unit=0x81009010, helper_a=0x81009028, helper_b=0x81009074,
    name=0x810090A4, build=0x81009198, install=0x81009248, t1=0x81009328, selftest=0x81009330, t4=0x810094C0,
    test=0x810094C8,
)
EI_FIELDS = [(0, 2), (2, 2), (4, 2), (0x28, 4), (0x2C, 4), (0x30, 4), (0x48, 6), (0x50, 1), (0x51, 1), (0x52, 2),
             (0x54, 2), (0x56, 2)] + [(0x58 + 4 * i, 4) for i in range(16)] + [(0x98, 4)] + \
            [(0x9C + 4 * i, 4) for i in range(16)] + [(0xDC, 4), (0xE0, 4), (0xE4, 4)]


def esc(b):
    return b.decode("latin1").replace("\\", "\\\\").replace("\n", "\\n").replace(" ", "\\x20")


class Run:
    def __init__(self, case):
        self.c = case
        self.fw = load_flat("/work/rec/fw418.flat")
        self.mu = self.fw.mu
        self.ev = []
        self.q = {}
        for a, vals in case.get("rd", {}).items():
            self.q[a] = list(vals)
        self.time = list(case.get("time", [0]))
        self.tile = list(case.get("tile", [0]))
        self.alloc = list(case.get("alloc", [0]))
        self.addchild = list(case.get("addchild", [0]))
        self.mu.mmio_map(DEV_PHYS, 0x1000, self.dev_read, None, self.dev_write, None)
        stubs = {
            0x81006FD0: self.s_delay, 0x81003360: self.s_time, 0x81002BAC: self.s_tile, 0x810442DC: self.s_printf,
            0x81040850: self.s_getenv, 0x81003F5C: self.s_assert, 0x81025314: self.s_free, 0x810251EC: self.s_alloc,
            0x81020FF0: self.s_ip, 0x81026E50: self.s_arp_in, 0x81026BA8: self.s_arp_res, 0x81004DAC: self.s_sync,
            0x81002D08: self.s_eaddr, 0x8100C030: self.s_addchild, 0x8100BF24: self.s_setkey,
        }
        self.stubs = stubs
        for a in stubs:
            self.fw.w32(a, 0x03E00008)      # jr ra
            self.fw.w32(a + 4, 0)           # nop
            self.mu.hook_add(UC_HOOK_CODE, self.code_hook, begin=se(a), end=se(a))

    # ---- state access
    def rd(self, a, n):
        return int.from_bytes(bytes(self.mu.mem_read(a & 0x1FFFFFFF, n)), "big")

    def wr(self, a, v, n):
        self.mu.mem_write(a & 0x1FFFFFFF, (v & ((1 << (8 * n)) - 1)).to_bytes(n, "big"))

    def cstr(self, a):
        return self.fw.cstr(a)

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    # ---- device window
    def dev_read(self, uc, off, size, user):
        a = DEV + off
        q = self.q.get(a, [0])
        v = q[0] if len(q) == 1 else q.pop(0)
        v &= (1 << (8 * size)) - 1
        self.ev.append("rd 0x%x %d 0x%x" % (a, size, v))
        return v

    def dev_write(self, uc, off, size, value, user):
        self.ev.append("wr 0x%x %d 0x%x" % (DEV + off, size, value & ((1 << (8 * size)) - 1)))

    # ---- stubs
    def code_hook(self, uc, address, size, user):
        ret = self.stubs[address & 0xFFFFFFFF]()
        if ret is not None:
            uc.reg_write(mc.UC_MIPS_REG_2, se(ret & 0xFFFFFFFF))

    def pop(self, q, name):
        v = q[0] if len(q) == 1 else q.pop(0)
        self.ev.append("%s 0x%x" % (name, v))
        return v

    def s_delay(self):
        self.ev.append("delay %d" % self.reg(4))

    def s_time(self):
        return self.pop(self.time, "time")

    def s_tile(self):
        return self.pop(self.tile, "tile")

    def s_alloc(self):
        return self.pop(self.alloc, "alloc")

    def s_printf(self):
        fmt = self.cstr(self.reg(4))
        regs = [self.reg(5), self.reg(6), self.reg(7)]
        idx, out, i = 0, [], 0
        while i < len(fmt):
            if fmt[i:i + 1] == b"%":
                j = i + 1
                while fmt[j:j + 1] not in b"dxXs":
                    j += 1
                if b"ll" in fmt[i:j]:
                    idx += (idx + 1) & 1
                    out.append("0x%x" % (regs[idx] << 32 | regs[idx + 1]))
                    idx += 2
                else:
                    out.append("0x%x" % regs[idx])
                    idx += 1
                i = j
            i += 1
        assert idx <= 3
        self.ev.append(("printf %s %s" % (esc(fmt), " ".join(out))).rstrip())

    def s_getenv(self):
        name = self.cstr(self.reg(4))
        self.ev.append("getenv %s" % name.decode())
        v = self.c.get("getenv")
        if v is None:
            return 0
        self.mu.mem_write(SCRATCH & 0x1FFFFFFF, v + b"\0\0\0\0\0")
        return SCRATCH

    def s_assert(self):
        self.ev.append("assert %s 0x%x" % (esc(self.cstr(self.reg(4))), self.reg(6)))

    def s_free(self):
        self.ev.append("free 0x%x" % self.reg(4))

    def s_ip(self):
        self.ev.append("ip 0x%x 0x%x" % (self.reg(4), self.reg(5)))

    def s_arp_in(self):
        self.ev.append("arp_in 0x%x 0x%x" % (self.reg(4), self.reg(5)))

    def s_arp_res(self):
        ip = bytes(self.mu.mem_read(self.reg(5) & 0x1FFFFFFF, 4))
        self.ev.append("arp_res 0x%x %s" % (self.reg(4), ip.hex()))
        self.mu.mem_write(self.reg(6) & 0x1FFFFFFF, self.c["arp"])

    def s_sync(self):
        self.ev.append("io_sync")

    def s_eaddr(self):
        self.ev.append("eaddr")
        self.mu.mem_write(self.reg(4) & 0x1FFFFFFF, self.c.get("eaddr", bytes(6)))

    def s_setkey(self):
        self.ev.append("setkey 0x%x" % self.reg(4))

    def s_addchild(self):
        parent, comp, data = self.reg(4), self.reg(5), self.reg(6)
        w = struct.unpack(">IIIHHIIIII", bytes(self.mu.mem_read(comp & 0x1FFFFFFF, 36)))
        ident = self.cstr(w[9]).decode() if w[9] else "-"
        text = "addchild 0x%x class=%d type=%d flags=0x%x ver=%d rev=%d key=%d aff=%d cfg=0x%x idlen=%d id=%s" % (
            parent, w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7], w[8], ident)
        if data:
            raw = bytes(self.mu.mem_read(data & 0x1FFFFFFF, 0x4C))
            words = struct.unpack(">3I", raw[4:16])
            strs = ",".join(self.cstr(x).decode() for x in words)
            text += " data=%s|%s|%s" % (raw[:4].hex(), strs, raw[16:].hex())
        self.ev.append(text)
        return self.pop(self.addchild, "addchild_result")

    # ---- run
    def setup(self):
        c = self.c
        ei = bytearray(0xE8)
        for off, val in c.get("ei", {}).items():
            n = dict(EI_FIELDS)[off]
            ei[off:off + n] = val.to_bytes(n, "big") if isinstance(val, int) else val
        self.mu.mem_write(EI & 0x1FFFFFFF, bytes(ei))
        self.wr(EI_PTR, EI, 4)
        st = dict(phy_addr=0xFF, phy_id=0, phy_rev=0, mac_rev=0, in_poll=0, debug=0, verbose=0)
        st.update(c.get("st", {}))
        self.wr(PHY_ADDR, st["phy_addr"], 1)
        self.wr(PHY_ID, st["phy_id"], 4)
        self.wr(PHY_REV, st["phy_rev"], 1)
        self.wr(MAC_REV, st["mac_rev"], 1)
        self.wr(IN_POLL, st["in_poll"], 4)
        self.wr(DEBUG, st["debug"], 4)
        self.wr(VERBOSE, st["verbose"], 4)
        for a, n, v in c.get("mem", []):
            self.wr(a, v, n)
        for a, b in c.get("bytes", []):
            self.mu.mem_write(a & 0x1FFFFFFF, b)
        self.st0 = st

    def run(self):
        self.setup()
        c = self.c
        for i, a in enumerate(c.get("args", [])):
            self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(a & 0xFFFFFFFF))
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        try:
            self.mu.emu_start(se(F[c["fn"]]), se(SENTINEL), count=3000000)
        except Exception:
            sys.stderr.write("case %s pc=%x ra=%x\n" % (c["name"], self.reg(mc.UC_MIPS_REG_PC) if False else self.mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, self.reg(31)))
            sys.stderr.write("\n".join(self.ev[-8:]) + "\n")
            raise
        assert self.mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF == SENTINEL, c["name"]
        v0 = self.reg(2)
        self.ev = merge_doublewords(self.ev)
        return v0

    def ei_hex(self):
        raw = bytes(self.mu.mem_read(EI & 0x1FFFFFFF, 0xE8))
        out = bytearray(0xE8)
        for off, n in EI_FIELDS:
            out[off:off + n] = raw[off:off + n]
        return out.hex()


def merge_doublewords(events):
    """Unicorn splits a doubleword store to the device into two word stores; the device sees one.
    This module only ever stores whole words at odd word offsets, so an aligned pair is one `sd`."""
    out = []
    for e in events:
        f = e.split()
        if out and f[0] == "wr" and f[2] == "4":
            g = out[-1].split()
            if g[0] == "wr" and g[2] == "4" and int(g[1], 16) % 8 == 0 and int(f[1], 16) == int(g[1], 16) + 4:
                out[-1] = "wr %s 8 0x%x" % (g[1], int(g[3], 16) << 32 | int(f[3], 16))
                continue
        out.append(e)
    return out


def mg(*ds):
    r = {}
    for d in ds:
        r.update(d)
    return r


def rdq(addr_values):
    return {DEV + k: v for k, v in addr_values.items()}


def build_cases():
    cases = []

    def add(name, fn, args=(), **kw):
        cases.append(dict(name=name, fn=fn, args=list(args), **kw))

    DATA, MACC, DMA = 0x64, 0x04, 0x14
    ei_up = {0xDC: DEV, 0x98: 0xA1100000, 0xE0: 0xA1110000}
    # -- chip reset, MDIO
    add("reset", "reset", ei=dict([(0xDC, DEV)]))
    add("mdio_read_idle", "mdio_read", [DEV, 2], st=dict(phy_addr=0xFF), rd=rdq({DATA: [0x1234]}), ret=1)
    add("mdio_read_busy", "mdio_read", [DEV, 0x1F], st=dict(phy_addr=5), rd=rdq({DATA: [0x10001, 0x10002, 0x4321]}), ret=1)
    add("mdio_write", "mdio_write", [DEV, 0, 0x2100], st=dict(phy_addr=3), rd=rdq({DATA: [0x10000, 0x2100]}), ret=1)
    add("mdio_update", "mdio_update", [DEV, 0x17, 0x20, 0x20], st=dict(phy_addr=2), rd=rdq({DATA: [0x4, 0x24]}), ret=1)
    # -- PHY probe and names
    ids = dict(ics1889=(0x15, 0xF412), ics1890=(0x15, 0xF421), ics1892=(0x15, 0xF430), qs6612=(0x181, 0x4403))
    add("probe_cached", "probe", [DEV], st=dict(phy_addr=3, phy_id=0x181440, phy_rev=2), ret=1)
    for n, (p2, p3) in ids.items():
        pre = [0xFFFF, 0xFFFF] * (1 if n == "ics1890" else 0)
        add("probe_" + n, "probe", [DEV], st=dict(debug=3), rd=rdq({DATA: pre + [p2, p3]}), ret=1, periph=1)
    add("probe_dp83840", "probe", [DEV], rd=rdq({DATA: [0x2000, 0x5C01, 0x0001, 0x0021]}), ret=1, periph=1)
    add("probe_none", "probe", [DEV], st=dict(debug=3), rd=rdq({DATA: [0x0123, 0x4565]}), ret=1)
    add("name_unknown", "name", [0x1234567], st=dict(phy_id=0x1234567, phy_rev=5), periph=1)
    add("name_qs", "name", [0x181440], st=dict(phy_id=0x181440, phy_rev=0xA), periph=1)
    add("helper_a", "helper_a", [], rd=rdq({MACC: [0x60000001]}), st=dict(), ctrl=1)
    add("helper_b", "helper_b", [], rd=rdq({DATA: [0x15, 0xF412]}), ret=1, periph=1)

    # -- PHY set-up
    def setup(name, rd, getenv=None, **st):
        add(name, "set_up", [DEV], st=dict(phy_addr=0, **st), rd=rdq({DATA: rd}), getenv=getenv, ret=1)

    # sequence: write0 poll, read1, (loop...), read6, vendor reads, tail read1
    setup("set_up_mode_t100", [0, 0], getenv=b"t100", debug=1, phy_id=0x15F41)
    setup("set_up_mode_f", [0, 0], getenv=b"F", phy_id=0x15F41)
    setup("set_up_mode_100", [0, 0], getenv=b"100", debug=1, phy_id=0x15F41)
    setup("set_up_mode_f10", [0, 0], getenv=b"f10", phy_id=0x15F41)
    setup("set_up_mode_x", [0, 0], getenv=b"x", phy_id=0x15F41)
    setup("set_up_rev0", [0, 0], debug=1, phy_id=0x15F41, mac_rev=0)
    setup("set_up_ics_no_partner", [0, 0x20, 0, 0xC000, 0], debug=1, phy_id=0x15F42, mac_rev=1)
    setup("set_up_ics_half", [0, 0x20, 0, 0x4000, 0], phy_id=0x15F43, mac_rev=1)
    setup("set_up_qs", [0, 0x20, 0, 0x18, 0], phy_id=0x181440, mac_rev=2)
    setup("set_up_qs_10", [0, 0x20, 0, 0x0, 0], phy_id=0x181440, mac_rev=2)
    setup("set_up_dp_fast", [0, 0x20, 0, 0x0, 0], phy_id=0x20005C0, mac_rev=1)
    setup("set_up_dp_slow", [0, 0x20, 0, 0x40, 0], phy_id=0x20005C0, mac_rev=1)
    setup("set_up_unknown", [0, 0x20, 0, 0x1E1, 0x140, 0], debug=1, phy_id=0x1234, mac_rev=1)
    for tag, ab in (("t4", 0x200), ("full", 0x100), ("half", 0x80), ("10full", 0x40), ("none", 0x1)):
        setup("set_up_partner_" + tag, [0, 0x20, 1, 0x3FF, ab, 0], debug=1, phy_id=0x15F41, mac_rev=1)
    setup("set_up_slow_negotiation", [0], phy_id=0x181440, mac_rev=1)

    # -- bring-up
    link = [0x15, 0xF412, 0x0, 0x0, 0x4]
    mac = {MACC: [0x20000001], DMA: [0x1]}
    base = dict(debug=1)
    add("up_ok", "up", [], ei=dict([(0xDC, DEV)]), st=base, tile=[0xA1100000, 0xA1110000], eaddr=bytes.fromhex("080069112233"),
        rd=rdq(mg(mac, {DATA: link})), ret=1, watch=[(0xA1100000, 0x20), (0xA1110000, 0x20)])
    add("up_ok_reuse", "up", [], ei=ei_up, st=dict(phy_addr=0, phy_id=0x15F41, debug=1), eaddr=bytes.fromhex("080069112233"),
        rd=rdq(mg(mac, {DATA: [0, 0, 4]})), ret=1)
    add("up_no_phy", "up", [], ei=dict([(0xDC, DEV)]), st=base, rd=rdq(mg(mac, {DATA: [0xFFFF]})), ret=1)
    add("up_no_carrier", "up", [], ei=dict([(0xDC, DEV)]), st=base, rd=rdq(mg(mac, {DATA: [0x15, 0xF412, 0, 0, 0]})), ret=1)
    add("up_no_tx_tile", "up", [], ei=dict([(0xDC, DEV)]), st=base, tile=[0], rd=rdq(mg(mac, {DATA: link})), ret=1)
    add("up_no_pool_tile", "up", [], ei=dict([(0xDC, DEV), (0x98, 0xA1100000)]), st=base, tile=[0], eaddr=bytes.fromhex("080069112233"),
        rd=rdq(mg(mac, {DATA: link})), ret=1)
    add("up_bad_address", "up", [], ei=dict([(0xDC, DEV)]), st=base, tile=[0xA1100000], eaddr=bytes.fromhex("090069112233"),
        rd=rdq(mg(mac, {DATA: link})), ret=1)

    # -- transmit
    txi = dict([(0xDC, DEV), (0x98, 0xA1100000)] + [(0x58 + 4 * i, 0xA1110800 + 0x1000 * i) for i in range(16)])
    entry = lambda n: 0xA1100000 + 128 * n
    upenv = mg(mac, {DATA: [0, 0, 4]})
    add("tx_idle", "tx_reap", [], ei=dict(txi), rd=rdq({0x34: [5], 0x36: [5]}), ret=1)
    add("tx_idle_reset", "tx_reap", [], ei=mg(txi, {0x98: 0xA1100000, 0xE0: 0xA1110000}), st=dict(phy_addr=0, phy_id=0x15F41),
        eaddr=bytes.fromhex("080069112233"), rd=rdq(mg(upenv, {0x34: [5], 0x36: [6]})), ret=1)
    add("tx_waiting", "tx_reap", [], ei=mg(txi, {0x54: 1, 0x56: 1, 0xE4: 100}), time=[103], ret=1)
    add("tx_waiting_at_five", "tx_reap", [], ei=mg(txi, {0x54: 1, 0x56: 1, 0xE4: 100}), time=[105], ret=1)
    add("tx_stuck", "tx_reap", [], ei=mg(txi, {0x54: 1, 0x56: 1, 0xE4: 100, 0xE0: 0xA1110000}), time=[106],
        st=dict(phy_addr=0, phy_id=0x15F41), eaddr=bytes.fromhex("080069112233"), rd=rdq(upenv), ret=1)
    for tag, status, st in (("ok", DONE | 0x00800000 | 60, dict(debug=2)), ("quiet_err", DONE | 0x1F000000 | 0x5A, dict()),
                            ("err_verbose", DONE | 0x1F000000 | 0x5A, dict(verbose=1)),
                            ("late", DONE | 0x10000000 | 0x20, dict(verbose=1)),
                            ("giant", DONE | 0x01000000 | 0x20, dict(verbose=1))):
        add("tx_done_" + tag, "tx_reap", [], ei=mg(txi, {0x52: 62, 0x54: 1, 0x56: 1, 0xE4: 100}), st=st, time=[200],
            mem=[(entry(62) + i, 1, (status >> (8 * (7 - i))) & 0xFF) for i in range(8)], ret=1, watch=[(entry(62), 8)])
    add("tx_done_negative", "tx_reap", [], ei=mg(txi, {0x52: 63, 0x54: 0, 0x56: 0}), time=[7],
        mem=[(entry(63) + i, 1, (DONE >> (8 * (7 - i))) & 0xFF) for i in range(8)], ret=1)

    def mbuf(length, offset, fill=0x41):
        data = bytes((fill + i) & 0xFF for i in range(0x200))
        return [(MBUF, 2, length), (MBUF + 0x14, 4, offset)], [(MBUF + 0x18 + offset, data[:max(length, 0)] if length > 0 else b"")]

    for tag, length, put, pending, extra in (("short", 42, 3, 2, {}), ("mid", 100, 63, 15, {}), ("long", 200, 5, 0, {0xE4: 1}),
                                             ("full", 60, 5, 16, {}), ("pad_edge", 0x3C, 4, 1, {}), ("edge_long", 0x78, 4, 1, {})):
        m, b = mbuf(length, 0x20)
        add("txq_" + tag, "tx_queue", [MBUF], ei=mg(txi, {0x54: put, 0x56: pending}, extra), mem=m, bytes=b, time=[300],
            rd=rdq({0x36: [0xFFFF, put, put, (put + 1) & 63, (put + 1) & 63]}), ret=1,
            watch=[(entry(put), 0x80), (MBUF, 0x20), (0xA1110800 + 0x1000 * (put % 16), 0x20)])
    m, b = mbuf(60, 0x20)
    add("txq_bad_pending", "tx_queue", [MBUF], ei=mg(txi, {0x54: 2, 0x56: 0xFFFF}), mem=m, bytes=b, time=[1], rd=rdq({0x36: [3]}),
        ret=1, st=dict(debug=2))

    # -- output and ioctl
    def sockaddr(family, payload):
        return [(MBUF + 0x300, 2, family)], [(MBUF + 0x302, payload)]

    macdst = bytes.fromhex("0a1b2c3d4e5f")
    for tag, fam, payload, off in (("raw", 0, macdst + bytes(6) + b"\x08\x06", 0x20), ("inet", 2, bytes.fromhex("0000c0a80102"), 0x20),
                                   ("other", 9, bytes(8), 0x20), ("no_room", 2, bytes.fromhex("0000c0a80102"), 4),
                                   ("exact_room", 0, macdst + bytes(6) + b"\x08\x00", 14)):
        m, b = mbuf(46, off)
        m2, b2 = sockaddr(fam, payload)
        add("output_" + tag, "output", [EI, MBUF, MBUF + 0x300], ei=mg(txi, {0x48: bytes.fromhex("080069112233")}),
            mem=m + m2, bytes=b + b2, arp=macdst, time=[50], rd=rdq({0x36: [1]}), ret=1,
            watch=[(MBUF, 0x40)])
    add("control_reset", "control", [MBUF], ei=dict([(0xDC, DEV)]), st=dict(debug=1), mem=[(MBUF + 0xC, 4, 0x6E02)], ret=1,
        watch=[(MBUF + 0x20, 4)])
    add("control_other", "control", [MBUF], ei=dict([(0xDC, DEV)]), st=dict(debug=1), mem=[(MBUF + 0xC, 4, 0x1234)], ret=1,
        watch=[(MBUF + 0x20, 4)])

    # -- receive
    rxi = dict([(0xDC, DEV)] + [(0x9C + 4 * i, 0xA1110000 + 0x1000 * i) for i in range(16)])
    rbuf = lambda n: 0xA1110000 + 0x1000 * n

    def rx_status(n, status, length_bytes=128):
        return [(rbuf(n) + i, 1, (status >> (8 * (7 - i))) & 0xFF) for i in range(8)], \
               [(rbuf(n) + 8, bytes((i * 3) & 0xFF for i in range(length_bytes)))]

    add("rx_none", "rx_reap", [], ei=dict(rxi), ret=1)
    for tag, status, st, m_alloc in (("good", DONE | 104, dict(debug=2), MBUF), ("good_small", DONE | 10, dict(), MBUF),
                                     ("good_big", DONE | 0x7000, dict(), MBUF), ("no_mbuf", DONE | 104, dict(), 0),
                                     ("err_quiet", DONE | 0x00800000 | 0x5E, dict(), MBUF),
                                     ("err_all", DONE | 0x00800000 | 0x7F0000 | 0x70, dict(verbose=1), MBUF),
                                     ("err_crc", DONE | 0x00840000 | 0x70, dict(verbose=1), MBUF),
                                     ("err_carrier", DONE | 0x01800000 | 0x70, dict(verbose=1), MBUF)):
        mm, bb = rx_status(5, status)
        ethertype = 0x800
        hdr = bytes(12) + ethertype.to_bytes(2, "big")
        add("rx_" + tag, "rx_reap", [], ei=mg(rxi, {0x51: 5}), st=st, mem=mm + [(MBUF, 2, 0), (MBUF + 0x14, 4, 0)], alloc=[m_alloc],
            bytes=bb + [(MBUF + 0x1A, bytes(range(200, 255)) * 2), (MBUF + 0x18, b"\x00\x00")], ret=1,
            watch=[(rbuf(5), 0x10), (MBUF, 0x20)])
    mm, bb = rx_status(5, DONE | 0x01810000 | 0x70)
    add("rx_err_symbol_carrier", "rx_reap", [], ei=mg(rxi, {0x51: 5}), st=dict(verbose=1), mem=mm, bytes=bb, ret=1)
    add("rx_wrap_index", "rx_reap", [], ei=mg(rxi, {0x51: 0x1F}), ret=1)
    for tag, et in (("ip", 0x800), ("arp", 0x806), ("other", 0x1234)):
        hdr = bytes(12) + et.to_bytes(2, "big")
        add("deliver_" + tag, "deliver", [MBUF], ei=dict(rxi), mem=[(MBUF, 2, 100), (MBUF + 0x14, 4, 2)], bytes=[(MBUF + 0x1A, hdr)],
            watch=[(MBUF, 0x20)])

    # -- poll
    add("poll_idle", "poll", [0], ei=mg(txi, {0xDC: DEV}), rd=rdq({0x34: [3], 0x36: [3]}), ret=0)
    add("poll_busy", "poll", [0], st=dict(in_poll=1), ret=0)
    mm, bb = rx_status(0, DONE | 0x54)
    add("poll_rx", "poll", [0], ei=mg(mg(txi, rxi), {0xDC: DEV}), rd=rdq({0x34: [3], 0x36: [3]}), alloc=[MBUF], mem=mm + [(MBUF, 2, 0)],
        bytes=bb, watch=[(rbuf(0), 8)])

    mm, bb = rx_status(0, DONE | 0x54)
    ent = [(entry(0) + i, 1, (DONE | 0x00800000 | 60) >> (8 * (7 - i)) & 0xFF) for i in range(8)]
    add("poll_tx_then_rx", "poll", [0], ei=mg(txi, rxi, {0xDC: DEV, 0x54: 1, 0x56: 1, 0xE4: 5}), rd=rdq({0x34: [3], 0x36: [3]}), alloc=[MBUF],
        time=[9], mem=ent + mm + [(MBUF, 2, 0)], bytes=bb, watch=[(entry(0), 8), (rbuf(0), 8)])

    # -- open and close
    private = MBUF + 0x400
    iob = [(MBUF + 0x28, 4, private)]
    add("open_first", "open", [MBUF], ei=mg(rxi, {0x98: 0xA1100000, 0xE0: 0xA1110000}), st=dict(phy_addr=0, phy_id=0x15F41, debug=1),
        eaddr=bytes.fromhex("080069112233"), rd=rdq(dict(upenv)), mem=iob, ret=1, watch=[(private, 0x140), (MBUF + 0x20, 4)])
    add("open_again", "open", [MBUF], ei=mg(rxi, {4: 0x43, 0x50: 1}), mem=iob, ret=1, watch=[(private, 0x140)])
    add("open_fail", "open", [MBUF], ei=mg(rxi, {0x98: 0xA1100000, 0xE0: 0xA1110000}), st=dict(phy_addr=0, phy_id=0x15F41),
        eaddr=bytes.fromhex("080069112233"), rd=rdq(mg(mac, {DATA: [0]})), mem=iob, ret=1, watch=[(MBUF + 0x20, 4)])
    add("open_bad_address", "open", [MBUF], ei=mg(rxi, {0x98: 0xA1100000, 0xE0: 0xA1110000}), st=dict(phy_addr=0, phy_id=0x15F41),
        eaddr=bytes.fromhex("0a0069112233"), rd=rdq(dict(upenv)), mem=iob, ret=1)
    add("close_not_last", "close", [], ei=mg(rxi, {0x50: 2}), time=[10])
    add("close_drained", "close", [], ei=mg(rxi, {0x50: 1, 0x52: 4, 4: 0x43}), st=dict(debug=1), time=[10],
        rd=rdq({DMA: [0x9002], 0x36: [4]}))
    add("close_drains_then_resets", "close", [], ei=mg(mg(txi, rxi), {0x50: 1, 0x52: 4, 4: 0x43}), time=[10, 11, 12],
        rd=rdq({DMA: [0x9002], 0x36: [6, 6, 4], 0x34: [4]}))
    add("close_polls_until_six", "close", [], ei=mg(rxi, {0x50: 1, 0x52: 4, 0x54: 4}), time=[10, 11, 15, 16, 17],
        rd=rdq({DMA: [0x9002], 0x36: [6], 0x34: [6]}))
    add("close_times_out", "close", [], ei=mg(mg(txi, rxi), {0x50: 1, 0x52: 4}), time=[10, 12, 16, 17],
        rd=rdq({DMA: [0x9002], 0x36: [6], 0x34: [4]}))

    # -- init, install, self-test
    add("init", "init", [], ei=dict([(0x50, 3), (0x98, 0x1234), (0x28, 0x5555)]), st=dict(debug=1), ret=1)
    add("unit0", "unit", [0], ret=1)
    add("unit1", "unit", [1], ret=1)
    add("build", "build", [MBUF], eaddr=bytes.fromhex("080069abcdef"), watch=[(MBUF, 0x4C)])
    add("install_ok", "install", [0x80400000], st=dict(debug=1), rd=rdq({DATA: [0x15, 0xF412], MACC: [0x40000001]}),
        eaddr=bytes.fromhex("080069112233"), addchild=[0x80410000, 0x80420000], ctrl=1, periph=1)
    add("install_no_phy", "install", [0x80400000], rd=rdq({DATA: [0xFFFF], MACC: [0x0]}),
        eaddr=bytes.fromhex("080069112233"), addchild=[0x80410000], ctrl=1)
    add("install_addchild_fails", "install", [0x80400000], rd=rdq({DATA: [0x181, 0x4403], MACC: [0x0]}),
        eaddr=bytes.fromhex("080069112233"), addchild=[0, 0], ctrl=1, periph=1)
    word = lambda i: ((i ^ 0x55555) << 12) & 0xFFFFFFFF
    fifo = [word(0x17 * i) for i in range(16)]
    good = {0x45: list(range(1, 17)), 0x46: list(range(0, 17)), 0x104: [word(0x2F * i) for i in range(16)]}
    add("selftest_pass", "selftest", [], rd=rdq(good), ret=1)
    add("selftest_bad_count", "selftest", [], rd=rdq(mg(good, {0x45: [1, 2, 3, 5]})), ret=1)
    add("selftest_bad_level", "selftest", [], rd=rdq(mg(good, {0x46: [0, 1, 2, 4]})), ret=1)
    add("selftest_bad_word", "selftest", [], rd=rdq(mg(good, {0x104: good[0x104][:9] + [0]})), ret=1)
    add("selftest_bad_last", "selftest", [], rd=rdq(mg(good, {0x46: list(range(16)) + [15]})), ret=1)
    for j in (0, 1, 2, 3):
        lv = list(range(17))
        lv[j] += 9
        add("selftest_bad_level_%d" % j, "selftest", [], rd=rdq(mg(good, {0x46: lv})), ret=1)
    for j in (0, 1, 2, 3, 4, 5, 6):
        words = list(good[0x104])
        words[j] ^= 0x1000
        add("selftest_bad_word_%d" % j, "selftest", [], rd=rdq(mg(good, {0x104: words})), ret=1)
    add("selftest_bad_first_count", "selftest", [], rd=rdq(mg(good, {0x45: [9]})), ret=1)
    add("test_probe_fails", "test", [], rd=rdq(mg(good, {DATA: [0x0123, 0x4565]})), ret=1)
    add("test_pass", "test", [], st=dict(debug=1, phy_addr=1, phy_id=0x15F41), rd=rdq(good), ret=1)
    add("test_selftest_fails", "test", [], st=dict(phy_addr=1, phy_id=0x15F41), rd=rdq(mg(good, {0x45: [9]})), ret=1)
    add("t1", "t1", [], ret=1)
    add("t4", "t4", [], ret=1)
    return cases


def record(case):
    r = Run(case)
    v0 = r.run()
    out = ["case %s" % case["name"], "fn %s %s" % (case["fn"], " ".join("0x%x" % a for a in case.get("args", [])))]
    st = r.st0
    out.append("st " + " ".join("%s=0x%x" % kv for kv in sorted(st.items())))
    out.append("ei " + Run.ei_hex_of(case))
    for a, q in sorted(case.get("rd", {}).items()):
        out.append("rd 0x%x %s" % (a, " ".join("0x%x" % v for v in q)))
    for key in ("time", "tile", "alloc", "addchild"):
        if key in case:
            out.append("%s %s" % (key, " ".join("0x%x" % v for v in case[key])))
    if "getenv" in case and case["getenv"] is not None:
        out.append("getenv %s" % case["getenv"].decode())
    if "eaddr" in case:
        out.append("eaddr %s" % case["eaddr"].hex())
    if "arp" in case:
        out.append("arp %s" % case["arp"].hex())
    for a, n, v in case.get("mem", []):
        out.append("mem 0x%x %d 0x%x" % (a, n, v))
    for a, b in case.get("bytes", []):
        if b:
            out.append("bytes 0x%x %s" % (a, b.hex()))
    for a, n in case.get("watch", []):
        out.append("watch 0x%x %d" % (a, n))
    out.append("=")
    for e in r.ev:
        out.append("ev " + e)
    if case.get("ret"):
        out.append("ret 0x%x" % v0)
    out.append("ei " + r.ei_hex())
    out.append("sts phy_addr=0x%x phy_id=0x%x phy_rev=0x%x mac_rev=0x%x in_poll=0x%x" % (
        r.rd(PHY_ADDR, 1), r.rd(PHY_ID, 4), r.rd(PHY_REV, 1), r.rd(MAC_REV, 1), r.rd(IN_POLL, 4)))
    if case.get("periph"):
        ident = r.cstr(r.rd(PERIPH + 0x20, 4)).decode() if r.rd(PERIPH + 0x20, 4) else "-"
        out.append("periph idlen=%d id=%s" % (r.rd(PERIPH + 0x1C, 4), ident))
    if case.get("ctrl"):
        out.append("ctrl %s" % r.cstr(r.rd(CTRL + 0x20, 4)).decode())
    for a, n in case.get("watch", []):
        out.append("dump 0x%x %d %s" % (a, n, bytes(r.mu.mem_read(a & 0x1FFFFFFF, n)).hex()))
    out.append("end")
    return out


def ei_hex_of(case):
    ei = bytearray(0xE8)
    for off, val in case.get("ei", {}).items():
        n = dict(EI_FIELDS)[off]
        ei[off:off + n] = val.to_bytes(n, "big") if isinstance(val, int) else val
    return ei.hex()


Run.ei_hex_of = staticmethod(ei_hex_of)


def main():
    print("# MACE Ethernet driver routines run on the stock 4.18 segment under Unicorn with scripted chip registers,")
    print("# ring memory and library results; see tests/record/mace_ec_stock.py. The mace_ec unit test replays each case.")
    for c in build_cases():
        print("\n".join(record(c)))


main()
