"""Run an O2 PROM `post1` segment under Unicorn and log what it does to the machine.

    tools/re-run --workspace DIR python3 post1_scenarios.py ...     (see that file)

`Machine(flash, scenario).run()` starts the segment where the first-stage loader
leaves it (flash 0xbfc04400, the loader's cache-resident stack, CPU in 64-bit
mode) against a scripted board: CRIME, the memory transfer engine, MACE (the
lamps, the UST timer, two 16550 UARTs) and eight memory banks of 128 MB, 32 MB
(wraps) or none. It returns the ordered log of what the CPU asked of the board:

    ("io", "r", width, va, pa, value read)   ("io", "w", width, va, pa, value)
    ("cp0", "mtc0"|"dmtc0", reg, sel, value)   ("cp0", "tlbwi"|"tlbwr")
    ("cache", op, va)   ("sync",)   ("ram", width, pa, value)

`norm` turns a log into the stream the QEMU trace comparer uses (consecutive
reads of one register are one request) and `qemu_norm` does the same for the
post1 phase of a QEMU trace, so the two can be compared.

Three things are done here that Unicorn does not do. The loader's stack lives in
cache lines at KSEG0 0x80000000 while the first-page RAM test works on the same
physical page through KSEG1, so until the stack is copied out the page holds two
images and is swapped on each access that tells them apart. Banks that wrap are
aliased by mirroring stores. CP0 PRId and Config reads are answered from the
scenario. All of it, and the device accesses, is decoded in the per-instruction
hook: a Unicorn memory hook makes a branch whose delay slot stores run its target
twice.
"""
import collections
import json
import pathlib

from unicorn import (UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN,
                     UC_MODE_MIPS64, Uc, UcError)
import unicorn.mips_const as mc

FLASH_PHYS, FLASH_SIZE = 0x1FC00000, 0x80000
RAM_SIZE = 0x4000000
BANK_BASE, BANK_SPAN, NBANKS = 0x40000000, 0x8000000, 8
CRIME, MTE, MACE = (0x14000000, 0x10000), (0x15000000, 0x10000), (0x1F000000, 0x400000)
LAMPS, UST = 0x1F310008, 0x1F340000
UART = (0x1F390000, 0x1F398000)
POST1 = 0xFFFFFFFFBFC04400
FIRMWARE = 0xFFFFFFFF81000000
FW_SEGMENT = 0xBFC09200            # a1: the firmware segment, as the loader passes it
RETURN_TO = 0xFFFFFFFFBFC00B08     # where the loader called from; a return to it is a failure result
VECTORS = (0xFFFFFFFFBFC00200, 0xFFFFFFFFBFC00280, 0xFFFFFFFFBFC00300, 0xFFFFFFFFBFC00380)
STATUS_ENTRY = 0x34410080
STACK_TOP = 0xFFFFFFFF80000FD8     # sp at entry
STACK_PAGE = 0x1010                # bytes of the stack's physical page that cache and RAM can disagree on
M64 = (1 << 64) - 1

GPR_NAMES = ("zero at v0 v1 a0 a1 a2 a3 t0 t1 t2 t3 t4 t5 t6 t7 s0 s1 s2 s3 s4 s5 s6 s7 "
             "t8 t9 k0 k1 gp sp s8 ra").split()
GPR = {n: getattr(mc, "UC_MIPS_REG_%d" % i) for i, n in enumerate(GPR_NAMES)}
GPRN = [getattr(mc, "UC_MIPS_REG_%d" % i) for i in range(32)]

# What the loader leaves in the stack's cache lines: 8-byte words 0x7fffffff - address at 8..0xff0, then its
# own frames (4-byte words, in the order written).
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
    return img


# ---- instruction decode: only what the log, the stack split and the board need ----
LS, MTC0, DMTC0, TLBWI, TLBWR, CACHE, SYNC, MFC0, TLBR = range(9)
# opcode -> (is store, width); 0 width is a partial-word access, which the harness refuses to guess at
LOAD_STORE = {0x20: (0, 1), 0x24: (0, 1), 0x21: (0, 2), 0x25: (0, 2), 0x23: (0, 4), 0x27: (0, 4), 0x37: (0, 8),
              0x30: (0, 4), 0x34: (0, 8), 0x28: (1, 1), 0x29: (1, 2), 0x2B: (1, 4), 0x3F: (1, 8), 0x38: (1, 4),
              0x3C: (1, 8), 0x22: (0, 0), 0x26: (0, 0), 0x2A: (1, 0), 0x2E: (1, 0), 0x2C: (1, 0), 0x2D: (1, 0),
              0x1A: (0, 0), 0x1B: (0, 0)}


MFC0_REGS = (15, 16)    # PRId and Config reads are answered from the scenario


def decode(w):
    op = w >> 26
    if op in LOAD_STORE:
        off = w & 0xFFFF
        base, rt = GPRN[(w >> 21) & 31], GPRN[(w >> 16) & 31]
        return (LS, base, off - 0x10000 if off & 0x8000 else off, *LOAD_STORE[op], rt)
    if op == 0x10:
        rs, rt, rd, sel = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31, w & 7
        if rs in (4, 5):
            return (MTC0 if rs == 4 else DMTC0, rd, sel, GPRN[rt])
        if rs == 0 and rd in MFC0_REGS:
            return (MFC0, rd, GPRN[rt])
        if w & 0x02000000:
            return {1: (TLBR,), 2: (TLBWI,), 6: (TLBWR,)}.get(w & 0x3F)
    elif op == 0x2F:
        off = w & 0xFFFF
        return (CACHE, GPRN[(w >> 21) & 31], (w >> 16) & 31, off - 0x10000 if off & 0x8000 else off)
    elif w & 0xFC00003F == 0xF:
        return (SYNC, (w >> 6) & 31)
    return None


class Tlb:
    """The software-visible half of the TLB, mirrored from the CP0 writes, so that a KUSEG address
    can be turned into a physical one without asking Unicorn."""

    def __init__(self):
        self.e = [None] * 64
        self.reg = {0: 0, 2: 0, 3: 0, 5: 0, 10: 0}

    def write(self, reg, v):
        if reg in self.reg:
            self.reg[reg] = v

    def wi(self):
        r = self.reg
        self.e[r[0] & 63] = (r[5] & 0x1FFE000, r[10], r[2] & 0x3FFFFFFF, r[3] & 0x3FFFFFFF)

    def read(self):
        r = self.reg
        r[5], r[10], r[2], r[3] = self.e[r[0] & 63] or (0, 0, 0, 0)

    def pa(self, va):
        for mask, hi, lo0, lo1 in filter(None, self.e):
            pair = mask | 0x1FFF
            if (va ^ hi) & 0xC00000FFFFFFE000 & ~pair == 0:
                lo = lo1 if va & (pair + 1) >> 1 else lo0
                if lo & 2:
                    half = (pair + 1) >> 1
                    return ((lo >> 6 << 12) & ~(half - 1)) | (va & (half - 1))
        return None


# ---- the board ----
class Uart:
    """A 16550 with one byte per register, on lane 7 of each 0x100. `echo` is what the transmit
    holding register does in loopback: "ok" returns the byte, "none" swallows it, "corrupt" flips bit 0.
    `scratch` "stuck" flips bit 0 of what the scratch register returns."""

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


class Board:
    def __init__(self, sc):
        self.crime = {0x14000000: sc["crime_id"], 0x14000008: 0x100}
        self.mte_status = list(sc["mte"])
        self.mte = {}
        self.regs = {}
        self.ust = 0x1CA5
        self.uarts = [Uart(**u) for u in sc["uart"]]
        self.banks = list(sc["banks"])
        self.lamp_writes = 0

    def read(self, addr, size):
        if CRIME[0] <= addr < CRIME[0] + CRIME[1]:
            return self.crime.get(addr, 0)
        if MTE[0] <= addr < MTE[0] + MTE[1]:
            if addr == 0x15004000:
                return self.mte_status.pop(0) if len(self.mte_status) > 1 else self.mte_status[0]
            return self.mte.get(addr, 0)
        if addr == UST:
            self.ust += 0x1000
            return self.ust
        for u, base in zip(self.uarts, UART):
            if base <= addr < base + 0x800:
                return u.read((addr - base) >> 8)
        return self.regs.get(addr, 0)

    def write(self, addr, size, v, mem):
        if CRIME[0] <= addr < CRIME[0] + CRIME[1]:
            if addr != 0x14000000:
                self.crime[addr] = v
        elif MTE[0] <= addr < MTE[0] + MTE[1]:
            self.mte[addr] = v
            if addr == 0x15003800 and v & 0x10:   # start: the engine clears dst..end
                dst, end = self.mte.get(0x15003030, 0), self.mte.get(0x15003038, 0)
                if dst <= end < dst + 0x100000:
                    mem(dst, end - dst + 1)
        else:
            for u, base in zip(self.uarts, UART):
                if base <= addr < base + 0x800:
                    u.write((addr - base) >> 8, v)
                    return
            self.regs[addr] = v
            if addr == LAMPS:
                self.lamp_writes += 1


# ---- the machine ----
class Machine:
    def __init__(self, flash, sc):
        assert len(flash) == FLASH_SIZE
        self.sc = sc
        self.board = Board(sc)
        self.log = []
        self.pend = None          # a CP0 read's result, written once the instruction has finished
        self.config = sc["config"]
        mu = self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)    # a MIPS IV core: the rebuild uses movz and movn
        mu.mem_map(0, RAM_SIZE)
        mu.mem_map(FLASH_PHYS, FLASH_SIZE)
        mu.mem_write(FLASH_PHYS, bytes(flash))
        for base, size in (CRIME, MTE, MACE):
            mu.mem_map(base, size)
        mu.mem_map(BANK_BASE, BANK_SPAN * NBANKS)
        self.faults = sc.get("faults", [])
        self.tlb = Tlb()
        self.err = None
        self.ftab = {}
        for off in range(0, FLASH_SIZE, 4):
            e = decode(int.from_bytes(flash[off:off + 4], "big"))
            if e:
                self.ftab[FLASH_PHYS + off] = e
        self.memo = {}
        self.stops = {RETURN_TO, FIRMWARE, *VECTORS}
        self.mu.hook_add(UC_HOOK_CODE, self._code)
        # the stack page: `split` while the stack is in cache lines apart from RAM
        self.split, self.unify, self.cur, self.other = True, False, "R", bytes(STACK_PAGE)
        self._swap_to("S", stack_image())
        self.end = None
        self.pc = None

    # -- stack/RAM page images --
    def _swap_to(self, which, other_img=None):
        mu = self.mu
        was = bytes(mu.mem_read(0, STACK_PAGE))
        mu.mem_write(0, bytes(self.other if other_img is None else other_img))
        self.other, self.cur = was, which

    def _unify(self):
        """The stack has been copied out and the caches are about to be reset: one image again,
        the stack's where they overlap."""
        if self.cur == "R":
            keep = bytes(self.mu.mem_read(0x1008, STACK_PAGE - 0x1008))
            self._swap_to("S")
            self.mu.mem_write(0x1008, keep)
        else:
            self.mu.mem_write(0x1008, self.other[0x1008:])
        self.split = self.unify = False

    # -- the code hook does everything: a memory hook makes Unicorn run a delay-slot store's branch
    #    target twice, so memory accesses are decoded and handled here, before they execute --
    def _code(self, uc, pc, size, _):
        try:
            self._step(uc, pc)
        except Exception as ex:     # a hook's exception would otherwise be swallowed by Unicorn
            self.err = repr(ex)
            self.end, self.pc = "error", pc
            uc.emu_stop()

    def _step(self, uc, pc):
        if self.pend:
            uc.reg_write(*self.pend)
            self.pend = None
        if self.unify:
            self._unify()
        if pc in self.stops:
            self.end, self.pc = pc, pc
            uc.emu_stop()
            return
        p = pc & 0x1FFFFFFF
        if p >= FLASH_PHYS:
            e = self.ftab.get(p)
        else:
            w = int.from_bytes(uc.mem_read(p, 4), "big")
            e = self.memo[w] if w in self.memo else self.memo.setdefault(w, decode(w))
        if e is None:
            return
        k = e[0]
        if k == LS:
            self._access(uc, pc, e)
        elif k in (MTC0, DMTC0):
            v = uc.reg_read(e[3])
            if k == MTC0 and e[1] == 16:
                self.config = v & 0xFFFFFFFF
            self.tlb.write(e[1], v)
            self.log.append(("cp0", "mtc0" if k == MTC0 else "dmtc0", e[1], e[2], v))
        elif k == MFC0:
            v = self.config if e[1] == 16 else self.sc["prid"]
            self.pend = (e[2], v if v < 1 << 31 else (v | ~0xFFFFFFFF) & M64)
        elif k == TLBWI:
            self.tlb.wi()
            self.log.append(("cp0", "tlbwi"))
        elif k == TLBR:
            self.tlb.read()
        elif k == TLBWR:
            raise RuntimeError("tlbwr: the random index is not modelled")
        elif k == CACHE:
            if self.split:
                self._unify()
            self.log.append(("cache", e[2], (uc.reg_read(e[1]) + e[3]) & M64))
        else:
            self.log.append(("sync",))

    def _access(self, uc, pc, e):
        _, base, off, store, width, rt = e
        if not width:
            raise RuntimeError("partial-word access at %#x" % pc)
        va = (uc.reg_read(base) + off) & M64
        if va >> 32 == 0xFFFFFFFF and va >> 29 & 7 in (4, 5):      # KSEG0/KSEG1: unmapped
            seg, pa = va >> 29 & 7, va & 0x1FFFFFFF
        else:
            seg, pa = 0, self.tlb.pa(va)
            if pa is None:
                return                                   # Unicorn will raise the exception
        v = uc.reg_read(rt) & ((1 << 8 * width) - 1) if store else None
        if pa < RAM_SIZE:
            if pa < STACK_PAGE:
                if self.split:
                    want = "S" if seg == 4 else "R" if seg == 5 else self.cur
                    if want != self.cur:
                        self._swap_to(want)
                    if store and seg == 5 and pa >> 3 == 0x201:
                        self.unify = True     # the stack is marked as copied out: one image from here on
                if not store and self.faults and self.cur == "R":
                    self._fault(uc, pa, width)
            if store:
                self.log.append(("ram", width, pa, v))
        elif pa >= BANK_BASE:
            self._bank(uc, pa, width, store, v)
        elif store:
            self.log.append(("io", "w", width, va, pa, v))
            self.board.write(pa, width, v, lambda a, n: uc.mem_write(a, bytes(n)))
            if pa == LAMPS and self.sc.get("lamp_limit") and self.board.lamp_writes >= self.sc["lamp_limit"]:
                self.end, self.pc = "lamps", pc
                uc.emu_stop()
        elif not FLASH_PHYS <= pa < FLASH_PHYS + FLASH_SIZE:
            v = self.board.read(pa, width) & ((1 << 8 * width) - 1)
            uc.mem_write(pa, v.to_bytes(width, "big"))
            self.log.append(("io", "r", width, va, pa, v))

    def _bank(self, uc, pa, width, store, v):
        n, off = divmod(pa - BANK_BASE, BANK_SPAN)
        kind = self.board.banks[n]
        alias = BANK_BASE + n * BANK_SPAN + off % (kind << 20) if 0 < kind < 128 else pa
        if store:
            if kind:
                self.log.append(("ram", width, pa, v))
                if alias != pa:
                    uc.mem_write(alias, v.to_bytes(width, "big"))
        elif kind == 0:
            uc.mem_write(pa, bytes(width))
        elif alias != pa:
            uc.mem_write(pa, bytes(uc.mem_read(alias, width)))

    def _fault(self, uc, pa, width):
        cur = int.from_bytes(uc.mem_read(pa, width), "big")
        for f in self.faults:
            if f["addr"] == pa and f["width"] == width and f.get("value", cur) == cur:
                uc.mem_write(pa, (cur ^ f["xor"]).to_bytes(width, "big"))

    # -- run --
    def run(self, budget=30_000_000):
        mu = self.mu
        for r in GPRN:
            mu.reg_write(r, 0)
        mu.reg_write(GPR["a0"], 0)
        mu.reg_write(GPR["a1"], FW_SEGMENT | 0xFFFFFFFF00000000)
        mu.reg_write(GPR["a2"], 1)
        mu.reg_write(GPR["a3"], 0xFFFFFFFFBF310008)     # the loader's lamp pointer; post1's printf stub spills it
        mu.reg_write(GPR["sp"], STACK_TOP)
        mu.reg_write(GPR["s0"], 0xFFFFFFFF80000000)
        mu.reg_write(GPR["ra"], RETURN_TO)
        mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, STATUS_ENTRY)
        self.end = None
        err = None
        try:
            mu.emu_start(POST1, 0, count=budget)
        except UcError as e:
            err = str(e)
        if self.end is None:
            self.pc = mu.reg_read(mc.UC_MIPS_REG_PC)
            self.end = "error" if err else "budget"
        cfg = [e[4] & 0xFFFFFFFF for e in self.log if e[0] == "cp0" and e[2:4] == (16, 0)]
        sts = [e[4] & 0xFFFFFFFF for e in self.log if e[0] == "cp0" and e[2:4] == (12, 0)]
        names = {RETURN_TO: "return", FIRMWARE: "firmware"}
        out = {"end": names.get(self.end, self.end if isinstance(self.end, str) else "exception"),
               "pc": self.pc & M64, "error": err or self.err}
        for n in ("a0", "a1", "v0", "sp"):
            out[n] = mu.reg_read(GPR[n]) & 0xFFFFFFFF
        out["config"] = cfg[-1] if cfg else None
        out["status"] = sts[-1] if sts else None
        out["lamps"] = [e[5] for e in self.log if e[0] == "io" and e[1] == "w" and e[4] == LAMPS]
        return out


def run(flash, sc, **kw):
    """Run `flash` (512 KiB) through scenario `sc`; return (log, outcome)."""
    m = Machine(flash, sc)
    out = m.run(**kw)
    return m.log, out


# ---- normal form, for comparing runs with each other and with a QEMU trace ----
TIME = {0x14000038, UST} | {0x1F3A0007 + 0x100 * n for n in range(11)}   # CRIME timer, UST, RTC clock bytes


def key(e):
    """What makes two log entries the same: a read's value is only diagnostic."""
    return e[:5] if e[0] == "io" and e[1] == "r" else e


def norm(log, mask_mtc0=True):
    """The log as the comparer sees it. Reads of one register in a row are one request, and so are
    reads of a time register with only RAM stores between (the number of polls depends on the clock).
    An mtc0 value is its low 32 bits: QEMU records the whole register, whose upper half only shows
    sign extension."""
    out, last_req = [], None
    for e in log:
        if e[0] == "cp0" and e[1] == "mtc0" and mask_mtc0:
            e = (*e[:4], e[4] & 0xFFFFFFFF)
        if e[0] == "io" and e[1] == "r":
            prev = last_req if e[4] in TIME else out[-1] if out else None
            if prev is not None and key(prev) == key(e):
                continue
        out.append(e)
        if e[0] != "ram":
            last_req = e
    return out


def qemu_norm(path, mask_mtc0=True, start=0xBFC04400, stop=FIRMWARE & 0xFFFFFFFF):
    """The post1 phase of a QEMU prom-trace as the same normal form: from the first block at `start`
    (the loader's last request is just before it) to the first block at `stop`. Stores to the loader's
    stack, which QEMU serves from its staged cache lines, are RAM stores."""
    log, seen = [], False
    with open(path, encoding="utf-8") as f:
        f.readline()
        for line in f:
            if not seen:
                if '"k":"tb"' not in line or "bfc04400" not in line:
                    continue
                seen = True
            r = json.loads(line)
            k = r["k"]
            if k == "end":
                break
            if k == "tb":
                if int(r["va"], 16) & 0xFFFFFFFF == stop:
                    break
            elif k == "io":
                dev = r.get("dev")
                if dev == "r10k-staged-lines":
                    if r["d"] == "w":
                        log.append(("ram", r["w"], int(r["pa"], 16) & 0xFFFFFFFF, int(r["v"], 16)))
                elif r["d"] == "w":
                    log.append(("io", "w", r["w"], int(r["va"], 16), int(r["pa"], 16), int(r["v"], 16)))
                else:
                    log.append(("io", "r", r["w"], int(r["va"], 16), int(r["pa"], 16), int(r["v"], 16)))
            elif k == "ram":
                log.append(("ram", r["w"], int(r["pa"], 16) & 0xFFFFFFFF, int(r["v"], 16)))
            elif k == "cp0":
                if "reg" in r:
                    log.append(("cp0", r["op"], r["reg"], r.get("sel", 0), int(r["v"], 16)))
                else:
                    log.append(("cp0", r["op"]))
            elif k == "cache":
                log.append(("cache", r["op"], int(r["va"], 16)))
            elif k == "sync":
                log.append(("sync",))
    return norm(log, mask_mtc0)


def load_allow(path):
    """Divergence list, promtrace's `ram LO HI reason` lines (stores in that physical range are not
    compared) plus `ramv LO HI reason` (compared by width and address, not value)."""
    skip, novalue = [], []
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split("#")[0].split(None, 3)
        if f and f[0] in ("ram", "ramv"):
            (skip if f[0] == "ram" else novalue).append((int(f[1], 0), int(f[2], 0)))
    return skip, novalue


def fold_stores(stores):
    """Runs of three or more stores of one width at a constant address stride and value step become one
    record (width, address, stride, count, value, step), as in tools/compare/promtrace.py."""
    items = list(stores)
    i = 0
    while i < len(items):
        w, a, v = items[i]
        j = i + 1
        if j + 1 < len(items) and items[j][0] == w and items[j + 1][0] == w:
            stride, step = items[j][1] - a, items[j][2] - v
            if items[j + 1][1] - items[j][1] == stride and items[j + 1][2] - items[j][2] == step:
                j += 2
                while (j < len(items) and items[j][0] == w and items[j][1] - items[j - 1][1] == stride
                       and items[j][2] - items[j - 1][2] == step):
                    j += 1
                yield (w, a, stride, j - i, v, step)
                i = j
                continue
        yield (w, a, 0, 1, v, 0)
        i += 1


def fmt_run(run):
    w, a, stride, count, v, step = run
    if count == 1:
        return "%d-byte store %#x <- %#x" % (w, a, v)
    return "%d x %d-byte stores from %#x stride %d, value %#x step %d" % (count, w, a, stride, v, step)


def fmt(e):
    return " ".join("%#x" % x if isinstance(x, int) and x > 9 else str(x) for x in e)


def compare(a, b, allow=((), ()), label=("a", "b")):
    """Compare two normal-form logs: the ordered requests, then the RAM stores outside the allowed
    ranges. Returns (ok, report lines)."""
    skip, novalue = allow
    lines, ok = [], True
    ra = [e for e in a if e[0] != "ram"]
    rb = [e for e in b if e[0] != "ram"]
    i = next((i for i, (x, y) in enumerate(zip(ra, rb)) if key(x) != key(y)), None)
    if i is None and len(ra) != len(rb):
        i = min(len(ra), len(rb))
    if i is None:
        diag = sum(x[1] == "r" and x[4] not in TIME and x[5] != y[5] for x, y in zip(ra, rb) if x[0] == "io")
        lines.append("requests: identical, %d; %d reads returned another value (diagnostic)" % (len(ra), diag))
    else:
        ok = False
        lines.append("requests: first difference at %d (%s %d, %s %d)" % (i, label[0], len(ra), label[1], len(rb)))
        for t in ra[max(0, i - 3):i]:
            lines.append("    " + fmt(t))
        lines.append("  %s %s" % (label[0], fmt(ra[i]) if i < len(ra) else "(ends)"))
        lines.append("  %s %s" % (label[1], fmt(rb[i]) if i < len(rb) else "(ends)"))

    def stores(log):
        kept, ign = [], 0
        for _, w, pa, v in (e for e in log if e[0] == "ram"):
            if any(lo <= pa and pa + w <= hi for lo, hi in skip):
                ign += 1
            else:
                kept.append((w, pa, 0 if any(lo <= pa and pa + w <= hi for lo, hi in novalue) else v))
        return list(fold_stores(kept)), ign
    sa, ia = stores(a)
    sb, ib = stores(b)
    if sa == sb:
        lines.append("ram stores: identical, %d records (%d %s and %d %s stores in allowed ranges not compared)" % (
            len(sa), ia, label[0], ib, label[1]))
    else:
        ok = False
        i = next((i for i, (x, y) in enumerate(zip(sa, sb)) if x != y), min(len(sa), len(sb)))
        lines.append("ram stores: first difference at record %d (%s %d, %s %d)" % (
            i + 1, label[0], len(sa), label[1], len(sb)))
        for r in sa[max(0, i - 2):i + 3]:
            lines.append("  %s %s" % (label[0], fmt_run(r)))
        for r in sb[max(0, i - 2):i + 3]:
            lines.append("  %s %s" % (label[1], fmt_run(r)))
    return ok, lines
