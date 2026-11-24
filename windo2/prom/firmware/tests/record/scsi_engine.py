"""Run SGI's SCSI disk routines under Unicorn with the Adaptec driver, the heap and the print routines
replaced by scripted stand-ins, and write what they did as a fixture the Rust host test replays.

The stand-ins are machine-code stubs patched over the stock routines; a code hook logs each call and
does the stand-in's memory writes (a hook must not write registers). The fixture format is
described by tests/scsi_stock_tests.rs.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
from unicorn import UC_HOOK_CODE
import unicorn.mips_const as mc
from uc import Fw, SENTINEL, STACK, se

IMAGE = "/work/rec/fw418.flat"
HEAP = 0x81400000
CELL = 0x80720000          # next heap address
CELL_ALLOC = CELL + 4      # what the sub-channel stand-in returns
CELL_VH = CELL + 8         # what the volume header stand-in returns
MANUAL = 0x81430000        # hand-built records
USER = 0x81a40000          # memory a user passes to device controls

WATCHED = [(0x81400000, 0x81440000), (0x8106EF00, 0x8106F770), (0x8106EA10, 0x8106EE88), (0x81a40000, 0x81a41000)]
STATICS = {"DISKERR": 0x81061780, "CTRLS": 0x8106F884, "LOCKS": 0x8106F778, "ARPNEXT": 0x8106EEF0, "DEBUG": 0x810720D0}

# Routines the stand-ins replace.
MALLOC, MALLOC_DMA, CALLOC, FREE, FREE_DMA = 0x8103B1E4, 0x8103B734, 0x8103B5F0, 0x8103B484, 0x8103B75C
PRINTF, PRINTF_BUF, LOGPRINT, SPRINTF = 0x810442DC, 0x81044454, 0x81045D80, 0x81044634
DELAY_MS = 0x81017DE0
DOSCSI, ALLOCSUB, FREESUB, ADP19914 = 0x81019750, 0x810194E4, 0x8101963C, 0x81019914
VHVALID = 0x810480E8

NAMES = {
    "fn_022a20": 0x81022A20, "fn_022a74": 0x81022A74, "fn_022a98": 0x81022A98, "fn_022abc": 0x81022ABC,
    "fn_022b00": 0x81022B00, "fn_022b3c": 0x81022B3C, "fn_022b5c": 0x81022B5C,
    "fn_02714c": 0x8102714C, "fn_027154": 0x81027154, "fn_027280": 0x81027280, "fn_027288": 0x81027288,
    "fn_0272c8": 0x810272C8, "fn_027380": 0x81027380, "fn_0273a4": 0x810273A4, "fn_027404": 0x81027404,
    "dkscstrategy": 0x81027450, "fn_027578": 0x81027578, "fn_0275c8": 0x810275C8, "fn_027664": 0x81027664,
    "fn_0276c8": 0x810276C8, "fn_0277ec": 0x810277EC, "fn_027840": 0x81027840, "fn_027884": 0x81027884,
    "fn_0278fc": 0x810278FC, "fn_027cb0": 0x81027CB0, "fn_027de4": 0x81027DE4, "fn_0283ac": 0x810283AC,
    "fn_028690": 0x81028690, "fn_028774": 0x81028774, "reqsense": 0x81028948, "fn_028adc": 0x81028ADC,
    "fn_028c0c": 0x81028C0C, "fn_028d58": 0x81028D58, "fn_028ed8": 0x81028ED8, "fn_02904c": 0x8102904C,
    "fn_029414": 0x81029414, "fn_0294c4": 0x810294C4, "fn_029550": 0x81029550, "fn_029704": 0x81029704,
    "fn_0297e8": 0x810297E8, "fn_02985c": 0x8102985C, "fn_02987c": 0x8102987C, "fn_02989c": 0x8102989C,
    "fn_02992c": 0x8102992C, "fn_0299b0": 0x810299B0, "fn_029b4c": 0x81029B4C,
}
# Routines whose answer in v0 is not a result.
VOID = {"fn_022abc", "fn_022b00", "fn_022b5c", "fn_02714c", "fn_027288", "fn_027664", "fn_0276c8", "fn_027840",
        "fn_027884", "fn_0278fc", "fn_027cb0", "fn_027de4", "fn_0283ac", "fn_028690", "fn_028774", "reqsense",
        "fn_028adc", "fn_029414", "fn_0294c4", "fn_0297e8", "fn_02985c", "fn_02987c", "fn_0299b0"}


def op(rs=0, rt=0, rd=0, sh=0, fn=0):
    return rs << 21 | rt << 16 | rd << 11 | sh << 6 | fn


def lui(rt, imm): return 0x3C000000 | rt << 16 | imm
def lw(rt, off, rs): return 0x8C000000 | rs << 21 | rt << 16 | off & 0xFFFF
def sw(rt, off, rs): return 0xAC000000 | rs << 21 | rt << 16 | off & 0xFFFF
def addiu(rt, rs, imm): return 0x24000000 | rs << 21 | rt << 16 | imm & 0xFFFF
def addu(rd, rs, rt): return op(rs, rt, rd, 0, 0x21)
def and_(rd, rs, rt): return op(rs, rt, rd, 0, 0x24)
def jr(rs): return op(rs, 0, 0, 0, 0x08)
def beq(rs, rt, off): return 0x10000000 | rs << 21 | rt << 16 | off & 0xFFFF
def mult(rs, rt): return op(rs, rt, 0, 0, 0x18)
def mflo(rd): return op(0, 0, rd, 0, 0x12)


NOP = 0
RET0 = [jr(31), NOP]
ZERO, V0, A0, A1, T0, T1, T2, T9, RA = 0, 2, 4, 5, 8, 9, 10, 25, 31
BUMP = [lui(T0, CELL >> 16), lw(V0, 0, T0), addiu(T1, A0, 7), addiu(T2, ZERO, -8), and_(T1, T1, T2),
        addu(T1, V0, T1), sw(T1, 0, T0), jr(RA), NOP]
CALLOC_CODE = [mult(A0, A1), mflo(A0)] + BUMP
CELL_STUB = lambda off: [lui(V0, CELL >> 16), lw(V0, off, V0), jr(RA), NOP]
DOSCSI_CODE = [lw(T9, 0xC, A0), beq(T9, ZERO, 3), NOP, jr(T9), NOP, jr(RA), NOP]


def fmt_text(fmt, args, cstr):
    """The conversions the SCSI messages use: %s, %d, %x."""
    out, i, k = b"", 0, 0
    while i < len(fmt):
        c = fmt[i:i + 1]
        if c == b"%":
            v = args[k]
            k += 1
            conv = fmt[i + 1:i + 2]
            if conv == b"d":
                out += str(v - (1 << 32) if v & 0x80000000 else v).encode()
            elif conv == b"x":
                out += b"%x" % v
            else:
                out += cstr(v)
            i += 2
        else:
            out += c
            i += 1
    return out


class Stock:
    def __init__(self):
        self.fw = fw = Fw(0x81000000, open(IMAGE, "rb").read())
        self.mu = fw.mu
        self.log = []
        self.script = {"scsi": [], "alloc": [], "vh": []}
        self.out = []
        self.stubs = {}
        for addr, code in [(MALLOC, BUMP), (MALLOC_DMA, BUMP), (CALLOC, CALLOC_CODE), (FREE, RET0), (FREE_DMA, RET0),
                           (PRINTF, RET0), (PRINTF_BUF, RET0), (LOGPRINT, RET0), (SPRINTF, RET0), (DELAY_MS, RET0),
                           (DOSCSI, DOSCSI_CODE), (ALLOCSUB, CELL_STUB(4)), (FREESUB, RET0), (ADP19914, RET0),
                           (VHVALID, CELL_STUB(8))]:
            for n, word in enumerate(code):
                fw.w32(addr + 4 * n, word)
        fw.w32(CELL, HEAP)
        self.hooks = {
            MALLOC: self.h_malloc, MALLOC_DMA: self.h_malloc, CALLOC: self.h_calloc, FREE: self.h_free,
            FREE_DMA: self.h_free_dma, PRINTF: self.h_printf, PRINTF_BUF: self.h_printf_buf, LOGPRINT: self.h_logprint,
            SPRINTF: self.h_sprintf, DELAY_MS: self.h_delay, DOSCSI: self.h_doscsi, ALLOCSUB: self.h_alloc,
            FREESUB: self.h_freesub, ADP19914: self.h_adp, VHVALID: self.h_vh,
        }
        self.mu.hook_add(UC_HOOK_CODE, self.hook)
        self.before = {}

    # ---- memory
    def rd(self, a, n):
        return bytes(self.mu.mem_read(a & 0x1FFFFFFF, n))

    def r32(self, a):
        return struct.unpack(">I", self.rd(a, 4))[0]

    def r8(self, a):
        return self.rd(a, 1)[0]

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def cstr(self, a):
        return self.fw.cstr(a)

    def wr(self, a, data):
        self.mu.mem_write(a & 0x1FFFFFFF, bytes(data))

    def w32(self, a, v):
        self.fw.w32(a, v)

    def stack_arg(self, n):
        return self.r32(self.reg(29) + 0x10 + 4 * n)

    def args_of(self, fmt, first_reg):
        n = fmt.count(b"%")
        regs = [self.reg(4 + first_reg + i) for i in range(4 - first_reg)]
        out = regs[:n]
        for k in range(len(out), n):
            out.append(self.stack_arg(k - len(regs)))
        return out

    def text(self, fmt, args):
        return fmt_text(fmt, args, self.cstr)

    # ---- stand-ins
    def alloc(self, n):
        a = self.r32(CELL)
        return a

    def h_malloc(self, n=None):
        n = self.reg(4)
        self.log.append("malloc %#x -> %#x" % (n, self.r32(CELL)))

    def h_calloc(self):
        n = self.reg(4) * self.reg(5) & 0xFFFFFFFF
        self.log.append("malloc %#x -> %#x" % (n, self.r32(CELL)))

    def h_free(self):
        self.log.append("free %#x" % self.reg(4))

    def h_free_dma(self):
        self.log.append("free_dma %#x" % self.reg(4))

    def h_printf(self):
        fmt = self.cstr(self.reg(4))
        args = self.args_of(fmt, 1)
        self.log.append("printf " + self.text(fmt, args).hex())

    def h_printf_buf(self):
        fmt = self.cstr(self.reg(4))
        ap = self.reg(5)
        args = [self.r32(ap + 4 * i) for i in range(fmt.count(b"%"))]
        self.log.append("printf " + self.text(fmt, args).hex())

    def h_logprint(self):
        assert self.reg(4) == 6
        fmt = self.cstr(self.reg(5))
        args = self.args_of(fmt, 2)
        self.log.append("printf " + self.text(fmt, args).hex())

    def h_sprintf(self):
        dst = self.reg(4)
        fmt = self.cstr(self.reg(5))
        args = self.args_of(fmt, 2)
        out = self.text(fmt, args)
        self.wr(dst, out + b"\0")
        self.log.append("sprintf " + out.hex())

    def h_delay(self):
        self.log.append("delay_ms %#x" % self.reg(4))

    def pop(self, kind):
        return self.script[kind].pop(0) if self.script[kind] else None

    def h_doscsi(self):
        sub = self.reg(4)
        n, cdbp, req, cb, timeout = self.r32(sub + 4), self.r32(sub), self.r32(sub + 8), self.r32(sub + 0xC), self.r32(sub + 0x10)
        self.log.append("doscsi sub=%#x cdb=%s timeout=%d cb=%d flags=%#x count=%#x buf=%#x" % (
            sub, self.rd(cdbp, n).hex(), timeout, 1 if cb else 0, self.r32(req + 8), self.r32(req + 0x24), self.r32(req + 0x28)))
        host, status, data = self.pop("scsi") or (0, 0, b"")
        self.w32(sub + 0x18, host)
        self.wr(sub + 0x1C, bytes([status]))
        if data:
            self.wr(self.r32(req + 0x28), data)

    def h_alloc(self):
        c, t, l = self.reg(4), self.reg(5), self.reg(6)
        ans = self.pop("alloc")
        if ans == 0:
            self.w32(CELL_ALLOC, 0)
            self.log.append("alloc_subchannel %d %d %d -> 0x0" % (c, t, l))
            return
        a = self.r32(CELL)
        self.w32(CELL, a + 0x50)
        self.wr(a + 0x1D, bytes([c, t, l]))
        self.w32(CELL_ALLOC, a)
        self.log.append("alloc_subchannel %d %d %d -> %#x" % (c, t, l, a))

    def h_freesub(self):
        self.log.append("free_subchannel %#x" % self.reg(4))

    def h_adp(self):
        self.log.append("adaptec_019914 %#x %#x" % (self.reg(4), self.reg(5)))

    def h_vh(self):
        v = self.pop("vh") or 0
        self.w32(CELL_VH, v)
        self.log.append("volume_header_valid %#x -> %d" % (self.reg(4), v))

    def hook(self, uc, addr, size, user):
        h = self.hooks.get(addr & 0xFFFFFFFF)
        if h:
            h()

    # ---- fixture
    def emit(self, line):
        self.out.append(line)

    def W32(self, a, v):
        self.w32(a, v)
        self.emit("W32 %#x %#x" % (a, v))

    def W16(self, a, v):
        self.wr(a, struct.pack(">H", v))
        self.emit("W16 %#x %#x" % (a, v))

    def W8(self, a, v):
        self.wr(a, bytes([v]))
        self.emit("W8 %#x %#x" % (a, v))

    def STR(self, a, data):
        self.wr(a, data)
        self.emit("STR %#x %s" % (a, data.hex()))

    def SET(self, name, v):
        self.w32(STATICS[name], v)
        self.emit("SET %s %#x" % (name, v))

    def SCSI(self, host=0, status=0, data=b""):
        """The next doscsi: the adapter's result word, the SCSI status byte and bytes for the data buffer."""
        self.script["scsi"].append((host, status, data))
        self.emit("SCRIPT scsi %d %d %s" % (host, status, data.hex() or "-"))

    def ALLOC(self, ok):
        self.script["alloc"].append(ok)
        self.emit("SCRIPT alloc %d" % ok)

    def VH(self, valid):
        self.script["vh"].append(valid)
        self.emit("SCRIPT vh %d" % valid)

    def snapshot(self):
        return {lo: self.rd(lo, hi - lo) for lo, hi in WATCHED}

    def CALL(self, name, *args):
        fw, mu = self.fw, self.mu
        before = self.snapshot()
        self.log = []
        self.emit("CALL %s %s" % (name, " ".join("%#x" % a for a in args)))
        sp = STACK - 0x200
        for i, a in enumerate(args):
            if i < 4:
                mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(a & 0xFFFFFFFF))
            else:
                self.w32(sp + 0x10 + 4 * (i - 4), a)
        mu.reg_write(mc.UC_MIPS_REG_29, se(sp))
        mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        mu.emu_start(se(NAMES[name]), se(SENTINEL), count=5_000_000)
        ret = self.reg(2)
        self.emit("RET %s" % ("-" if name in VOID else "%#x" % ret))
        for line in self.log:
            self.emit("LOG " + line)
        changed = []
        for lo, data in before.items():
            now = self.rd(lo, len(data))
            for i in range(0, len(data), 4):
                if now[i:i + 4] != data[i:i + 4]:
                    changed.append((lo + i, struct.unpack(">I", now[i:i + 4])[0]))
        for a, v in sorted(changed):
            self.emit("MEM %#x %#x" % (a, v))
        for n, a in STATICS.items():
            self.emit("STATIC %s %#x" % (n, self.r32(a)))
        if any(self.script.values()):
            print("note: %s left script unused: %r" % (name, self.script), file=sys.stderr)
        self.script = {"scsi": [], "alloc": [], "vh": []}
        return ret

    def done(self, name):
        assert not any(self.script.values()), "%s: script after the last call" % name
        return ["SCEN " + name] + self.out
