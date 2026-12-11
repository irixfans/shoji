"""A scripted O2 board for the whole of post1 under promdiff (see the README's O2 section).

Memory keys: a physical address below 512 MiB is 0xFFFFFFFFA0000000 plus it (devices and the flash too), the stack page's own image
is 0xFFFFFFFF80000000 plus it, and bank memory is 0xFFFFFFFFC0000000 plus its offset from 0x40000000. The first 128 KiB of RAM is
also mapped in Unicorn, since post1 runs code from it.
"""
import collections

from harness import HarnessError

RAM_SIZE = 0x4000000
BANK_BASE, BANK_SPAN, NBANKS = 0x40000000, 0x8000000, 8
STACK_PAGE = 0x1010                 # bytes of the stack's physical page that the cache and RAM can disagree on
R, S, BANK = 0xFFFFFFFFA0000000, 0xFFFFFFFF80000000, 0xFFFFFFFFC0000000
ZERO, NOWHERE = 0xFFFFFFFFFFFFE000, 0xFFFFFFFFFFFFF000
CRIME, MTE = (0x14000000, 0x10000), (0x15000000, 0x10000)
LAMPS, UST = 0x1F310008, 0x1F340000
UART = (0x1F390000, 0x1F398000)
RTC_BYTES = tuple(0x1F3A0007 + 0x100 * n for n in range(11))
POST1 = 0xFFFFFFFFBFC04400
FIRMWARE = 0xFFFFFFFF81000000
FW_SEGMENT = 0xFFFFFFFFBFC09200     # a1: the firmware segment, as the loader passes it
RETURN_TO = 0xFFFFFFFFBFC00B08      # where the loader called from; a return to it is a failure result
VECTORS = (0xFFFFFFFFBFC00200, 0xFFFFFFFFBFC00280, 0xFFFFFFFFBFC00300, 0xFFFFFFFFBFC00380)
STACK_TOP = 0xFFFFFFFF80000FD8      # sp at entry
STATUS_ENTRY = 0x34410080

# What the loader leaves in the stack's cache lines: 8-byte words 0x7fffffff - address at 8..0xff0, then its own frames (4-byte words,
# in the order written).
STACK_WORDS = [
    (0xff8, 0x0), (0xffc, 0x1), (0xfec, 0xbfc00700), (0xfd4, 0xbfc00aa8), (0xfd0, 0x0), (0xfcc, 0x0),
    (0xfc8, 0x80000000), (0xfa4, 0xbfc01e70), (0xfac, 0xbfc01770), (0xfa8, 0xbfc01de0), (0xfa0, 0x80000000),
    (0xf80, 0xbfc01de0), (0xf7c, 0x80000000), (0xf84, 0xbfc016f4), (0xf80, 0xbfc01de0), (0xf7c, 0xbfc00000),
    (0xf84, 0xbfc0172c), (0xf80, 0xbfc01de0), (0xf7c, 0xbfc04000), (0xf84, 0xbfc0172c), (0xff4, 0xbfc04400),
    (0xfcc, 0x0), (0xfd4, 0xbfc00ac4), (0xfd0, 0x0), (0xfc8, 0x80000000), (0xfa8, 0xbfc01de8), (0xfa4, 0x80000000),
    (0xfac, 0xbfc016f4), (0xfa8, 0xbfc01de8), (0xfa4, 0xbfc00000), (0xfac, 0xbfc0172c), (0xfa8, 0xbfc01de8),
    (0xfa4, 0xbfc04000), (0xfac, 0xbfc0172c), (0xfa8, 0xbfc01de8), (0xfa4, 0xbfc04400), (0xfac, 0xbfc0172c),
]


def stack_image():
    img = bytearray(STACK_PAGE)
    for a in range(8, 0xFF8, 8):
        img[a:a + 8] = (0x7FFFFFFF - a).to_bytes(8, "big")
    for a, v in STACK_WORDS:
        img[a:a + 4] = v.to_bytes(4, "big")
    return bytes(img)


class Tlb:
    """The software-visible half of the TLB, mirrored from tlbwi, so a mapped address can be turned into a physical one."""

    def __init__(self):
        self.e = [None] * 64

    def write(self, cp0):
        g = lambda r: cp0.get((r, 0), 0)
        self.e[g(0) & 63] = (g(5) & 0x1FFE000, g(10), g(2) & 0x3FFFFFFF, g(3) & 0x3FFFFFFF)

    def read(self, cp0):
        e = self.e[cp0.get((0, 0), 0) & 63] or (0, 0, 0, 0)
        for r, v in zip((5, 10, 2, 3), e):
            cp0[(r, 0)] = v

    def pa(self, va):
        for mask, hi, lo0, lo1 in filter(None, self.e):
            pair = mask | 0x1FFF
            if (va ^ hi) & 0xC00000FFFFFFE000 & ~pair == 0:
                lo = lo1 if va & (pair + 1) >> 1 else lo0
                if lo & 2:
                    half = (pair + 1) >> 1
                    return ((lo >> 6 << 12) & ~(half - 1)) | (va & (half - 1))
        return None


class Uart:
    """A 16550 with one byte per register, on lane 7 of each 0x100. `echo` is what the transmit holding register does in loopback: "ok"
    returns the byte, "none" swallows it, "corrupt" flips bit 0. `scratch` "stuck" flips bit 0 of what the scratch register returns."""

    def __init__(self, echo="ok", scratch="ok"):
        self.echo, self.scratch = echo, scratch
        self.r = {1: 0, 3: 0, 4: 8, 7: 0}
        self.dl = [0, 0]
        self.fcr = 0
        self.rx = collections.deque()

    def read(self, reg):
        if reg == 0:
            return self.dl[0] if self.r[3] & 0x80 else (self.rx.popleft() if self.rx else 0)
        if reg == 1:
            return self.dl[1] if self.r[3] & 0x80 else self.r[1]
        if reg == 2:
            return 0xC1 if self.fcr & 1 else 1
        if reg == 5:
            return 0x60 | bool(self.rx)
        if reg == 6:
            m = self.r[4]
            return ((m & 2) << 3 | (m & 1) << 5 | (m & 4) << 4 | (m & 8) << 4) if m & 0x10 else 0xB0
        if reg == 7:
            return self.r[7] ^ (self.scratch == "stuck")
        return self.r.get(reg, 0)

    def write(self, reg, v):
        if reg == 0:
            if self.r[3] & 0x80:
                self.dl[0] = v
            elif self.r[4] & 0x10 and self.echo != "none":
                self.rx.append(v ^ (self.echo == "corrupt"))
        elif reg == 1 and self.r[3] & 0x80:
            self.dl[1] = v
        elif reg == 2:
            self.fcr = v
            if v & 2:
                self.rx.clear()
        elif reg in self.r:
            self.r[reg] = v


class Rule:
    """How post1's runs are compared (harness.stream_compare): the stores in `skip` are not compared, those in `novalue` by width and
    address only. `time` holds the registers that count with the clock: their reads are one request however many polls there were."""

    def __init__(self, skip, novalue=()):
        self.skip, self.novalue = list(skip), list(novalue)
        self.time = {R | a for a in (0x14000038, UST, *RTC_BYTES)}

    @staticmethod
    def pa(ea):
        """The physical address a memory key stands for."""
        v = ea & 0xFFFFFFFF
        return BANK_BASE + (v - 0xC0000000) if v >= 0xC0000000 else v & 0x1FFFFFFF


# Stores post1's compiled code makes that SGI's code does not: call frames below the loader's, the saved stack pointer, and the RAM copy of
# the diagnostic (our compiled code, not SGI's), and the copy of the firmware's own code and data to RAM. The fill below 0xc00 is compared.
POST1_SKIP = ((0xC00, 0x1100), (0x4000, 0x6150), (0x1000000, 0x1060000))


class Post1Board:
    """The machine under a post1 run. `faults` flips a bit in what a load of the stack's page reads while it holds the RAM image."""
    NOWHERE = NOWHERE
    code_ram = [(0, 0x20000), (0x1000000, 0x1000)]      # the second page is where the run ends: the firmware's first fetch
    windows = [(R, R + RAM_SIZE), (S, S + 0x2000), (BANK, BANK + 0x40000000), (ZERO, ZERO + 0x2000), (NOWHERE, NOWHERE + 0x1000)]

    def __init__(self, sc):
        self.sc = sc
        self.crime = {0x14000000: sc["crime_id"], 0x14000008: 0x100}
        self.mte_status = list(sc["mte"])
        self.mte = {}
        self.regs = {}
        self.ust = 0x1CA5
        self.uarts = [Uart(**u) for u in sc["uart"]]
        self.banks = list(sc["banks"])
        self.faults = sc.get("faults", [])
        self.lamps = []
        self.tlb = Tlb()
        self.split, self.cur = True, "S"
        self.end = None
        self.rule = Rule(sc.get("skip", POST1_SKIP))
        self.pending_unify = False

    # -- the run
    def start(self, m):
        m.model.write(S, stack_image())

    def result(self, m):
        """How the run ended and what the next stage reads then: the lamps written, and a0, a1, Config and Status where the firmware
        starts, v0 where the segment returns to its caller."""
        end = self.end or {FIRMWARE: "firmware", RETURN_TO: "return"}.get(m.halted, "exception" if m.halted in VECTORS else "budget")
        out = [end, tuple(self.lamps)]
        cp0 = m.model.cp0
        if end == "firmware":
            out += [m.r(4) & 0xFFFFFFFF, m.r(5) & 0xFFFFFFFF, cp0.get((16, 0)), cp0.get((12, 0))]
        elif end == "return":
            out.append(m.r(2) & 0xFFFFFFFF)
        return tuple(out)

    # -- the address space
    def xlate(self, m, ea, n, store):
        if ea >> 32 == 0xFFFFFFFF and (ea >> 29) & 7 in (4, 5):
            seg, pa = (ea >> 29) & 7, ea & 0x1FFFFFFF
        else:
            seg, pa = 0, self.tlb.pa(ea)
            if pa is None:
                raise HarnessError("no TLB entry maps %#x" % ea)
        if pa < RAM_SIZE:
            if pa >= STACK_PAGE:
                return R | pa
            if self.split:
                want = "S" if seg == 4 else "R" if seg == 5 else self.cur
                self.cur = want
                if store and seg == 5 and pa >> 3 == 0x201:
                    m.pend.append(lambda: self.unify(m))         # the stack is marked as copied out: one image from the next instruction
                if not store and self.cur == "R" and self.faults:
                    self.fault(m, pa, n)
                return (S if want == "S" else R) | pa
            return R | pa
        if pa >= BANK_BASE:
            key = self.bank_key(pa)
            return (None if store else ZERO) if key is None else key
        return R | pa

    def bank_key(self, pa):
        """The page of the model that physical bank memory `pa` is: a bank of 32 MiB wraps at its size; None for an absent bank."""
        b, off = divmod(pa - BANK_BASE, BANK_SPAN)
        if b >= NBANKS:
            raise HarnessError("physical %#x is past the eighth bank" % pa)
        kind = self.banks[b]
        if kind == 0:
            return None
        return BANK | (b * BANK_SPAN + (off % (kind << 20) if 0 < kind < 128 else off))

    def unify(self, m):
        """The stack has been copied out and the caches are about to be reset: one image again, the stack's where they overlap."""
        if not self.split:
            return
        m.model.write(R, bytes(m.model.read(S, 0x1008)))
        self.split = False
        self.cur = "S"

    def before_cache(self, m):
        self.unify(m)

    def fault(self, m, pa, width):
        cur = int.from_bytes(m.model.read(R | pa, width), "big")
        for f in self.faults:
            if f["addr"] == pa and f["width"] == width and f.get("value", cur) == cur:
                m.model.write(R | pa, (cur ^ f["xor"]).to_bytes(width, "big"))

    def after_store(self, m, ea, raw):
        pa = ea - R
        if 0 <= pa < self.code_ram[0][1]:
            m.mu.mem_write(pa, bytes(raw))

    def tlbwi(self, m):
        self.tlb.write(m.model.cp0)

    def tlbr(self, m):
        self.tlb.read(m.model.cp0)

    # -- the devices
    def read(self, m, ea, width):
        a = ea & 0x1FFFFFFF
        if CRIME[0] <= a < CRIME[0] + CRIME[1]:
            return self.crime.get(a, 0)
        if MTE[0] <= a < MTE[0] + MTE[1]:
            if a == 0x15004000:
                return self.mte_status.pop(0) if len(self.mte_status) > 1 else self.mte_status[0]
            return self.mte.get(a, 0)
        if a == UST:
            self.ust += 0x1000
            return self.ust
        for u, base in zip(self.uarts, UART):
            if base <= a < base + 0x800:
                return u.read((a - base) >> 8)
        return self.regs.get(a, 0)

    def write(self, m, ea, width, v):
        a = ea & 0x1FFFFFFF
        if CRIME[0] <= a < CRIME[0] + CRIME[1]:
            if a != 0x14000000:
                self.crime[a] = v
        elif MTE[0] <= a < MTE[0] + MTE[1]:
            self.mte[a] = v
            if a == 0x15003800 and v & 0x10:               # start: the engine clears dst..end
                dst, end = self.mte.get(0x15003030, 0), self.mte.get(0x15003038, 0)
                if dst <= end < dst + 0x100000:
                    at = dst
                    while at <= end:
                        n = min(0x1000 - (at & 0xFFF), end + 1 - at)
                        key = R | at if at < RAM_SIZE else self.bank_key(at) if at >= BANK_BASE else None
                        if key is not None:
                            m.model.write(key, bytes(n))
                            self.after_store(m, key, bytes(n))
                        at += n
        else:
            for u, base in zip(self.uarts, UART):
                if base <= a < base + 0x800:
                    u.write((a - base) >> 8, v)
                    return
            self.regs[a] = v
            if a == LAMPS:
                self.lamps.append(v)
                lim = self.sc.get("lamp_limit")
                if lim and len(self.lamps) >= lim:
                    self.end = "lamps"
                    m.stopped = m.done = True
                    m.mu.emu_stop()


def dev_read(m, ea, width):
    return m.board.read(m, ea, width)


def dev_write(m, ea, width, v):
    m.board.write(m, ea, width, v)
