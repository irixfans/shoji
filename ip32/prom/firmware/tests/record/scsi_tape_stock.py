"""Record SGI's SCSI tape routines under Unicorn: the driver entry (open, read, write, close, read
status), the drive table lookup, and the sense decoders on a matrix of sense data. Writes
tests/scsi_tape_stock.txt, which the scsi_tape tests replay.

    tools/re-run --workspace DIR python3 rec/scsi_tape_stock.py > scsi_tape_stock.txt

DIR/rec holds uc.py, fw418.flat (the 4.18 firmware segment at its run-time addresses) and this script.
The SCSI adapter driver, the sub-channel allocator, the delay, the cache flush, the message
printer and the heap are replaced by hooks that log their arguments and answer from a script
(`RESP op aerr status residue data` lines: the adapter's answers to commands with code `op`, in order).
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_INTR
from uc import load_flat, se

EXTERNALS = {
    0x81019750: "doscsi", 0x810194E4: "alloc_sub", 0x8101963C: "free_sub", 0x81019914: "sub_flag",
    0x81022B00: "done", 0x81017DE0: "delay", 0x81039268: "flush", 0x81045D80: "msg", 0x8103B1E4: "malloc",
    0x8103B484: "free", 0x8103B5F0: "calloc", 0x8103B734: "malloc_aligned",
}
CALLS = {"drv": 0x81035D6C, "f035838": 0x81035838, "f035e1c": 0x81035E1C, "f035f3c": 0x81035F3C,
         "f038c78": 0x81038C78, "f039020": 0x81039020, "f037da8": 0x81037DA8, "f0384b4": 0x810384B4,
         "f03699c": 0x8103699C, "f0365f8": 0x810365F8, "f0363f0": 0x810363F0, "f038cc0": 0x81038CC0,
         "f03636c": 0x8103636C}
RETURNS = ("f035e1c", "f035838", "f035f3c", "drv", "f039020", "f0384b4", "f038c78", "f038cc0", "f03636c")
GLOBALS = {"ERR": 0x81061780, "POS": 0x81072050, "MAXADAPTER": 0x8106F884}
UNIT_TABLE = 0x810718D0
IOREQ = 0x81072058
HEAP = 0x80900000
SUB_BASE = 0x80A00000
ENTRY = 0x80600000
INQ = 0x80610000


def m(a):
    return a & 0x1FFFFFFF


class Case:
    def __init__(self, name):
        self.name = name
        self.lines = ["CASE " + name]
        self.fw = load_flat("/work/rec/fw418.flat")
        self.mu = self.fw.mu
        self.log = []
        self.responses = {}
        self.subs = []
        self.subs_made = 0
        self.heap = HEAP
        self.watches = []
        for a in EXTERNALS:
            for i, c in enumerate([0x0000000C, 0x03E00008, 0]):
                self.fw.w32(a + 4 * i, c)
        self.mu.hook_add(UC_HOOK_INTR, self.intr)

    # memory helpers
    def r32(self, a):
        return struct.unpack(">I", bytes(self.mu.mem_read(m(a), 4)))[0]

    def r8(self, a):
        return bytes(self.mu.mem_read(m(a), 1))[0]

    def w32(self, a, v):
        self.mu.mem_write(m(a), struct.pack(">I", v & 0xFFFFFFFF))

    def w8(self, a, v):
        self.mu.mem_write(m(a), bytes([v & 0xFF]))

    def cstr(self, a):
        out = b""
        while self.r8(a + len(out)):
            out += bytes([self.r8(a + len(out))])
        return out.decode("latin1")

    # script lines
    def mem(self, a, data):
        self.mu.mem_write(m(a), bytes(data))
        self.lines.append("MEM 0x%x %s" % (a, bytes(data).hex()))

    def setmem(self, a, data):
        """Write only what differs from what memory holds now."""
        data = bytes(data)
        if bytes(self.mu.mem_read(m(a), len(data))) != data:
            self.mem(a, data)

    def glob(self, name, v):
        self.w32(GLOBALS[name], v)
        self.lines.append("GLOBAL %s 0x%x" % (name, v))

    def resp(self, op, aerr=0, status=0, residue=None, data=None):
        self.responses.setdefault(op, []).append((aerr, status, residue, data))
        self.lines.append("RESP 0x%x 0x%x 0x%x %s %s" % (op, aerr, status, "-" if residue is None else "0x%x" % residue,
                                                          "-" if not data else bytes(data).hex()))

    def sub(self, a):
        self.subs.append(a)
        self.lines.append("SUB 0x%x" % a)

    def watch(self, *w):
        self.watches.append(w)
        self.lines.append("WATCH " + " ".join("0x%x" % x if isinstance(x, int) and x > 9 else str(x) for x in w))

    # hooks
    def intr(self, uc, no, ud):
        name = EXTERNALS[(uc.reg_read(mc.UC_MIPS_REG_PC) - 4) & 0xFFFFFFFF]
        a = [uc.reg_read(r) & 0xFFFFFFFF for r in (mc.UC_MIPS_REG_4, mc.UC_MIPS_REG_5, mc.UC_MIPS_REG_6, mc.UC_MIPS_REG_7)]
        ret = getattr(self, "h_" + name)(*a)
        uc.reg_write(mc.UC_MIPS_REG_2, se((ret or 0) & 0xFFFFFFFF))

    def h_doscsi(self, sub, *_):
        req = self.r32(sub + 8)
        unit = self.r32(sub)
        cdb = "".join("%02x" % self.r8(unit + i) for i in range(12))
        self.log.append("doscsi cdb=%s cmdlen=%d len=%x flags=%x timeout=%x"
                        % (cdb, self.r32(sub + 4), self.r32(req + 0x24), self.r32(req + 8), self.r32(sub + 0x10)))
        q = self.responses.get(self.r8(unit), [])
        aerr, status, residue, data = q.pop(0) if q else (0, 0, None, None)
        self.w32(sub + 0x18, aerr)
        self.w8(sub + 0x1C, status)
        for i, b in enumerate(data or b""):
            self.w8(self.r32(req + 0x28) + i, b)
        if residue is not None:
            self.w32(req + 0x30, residue)

    def h_alloc_sub(self, adapter, target, *_):
        self.log.append("alloc_sub %d %d" % (adapter, target))
        self.subs_made += 1
        return self.subs.pop(0) if self.subs else SUB_BASE + 0x100 * self.subs_made

    def h_free_sub(self, sub, *_):
        self.log.append("free_sub %x" % sub)

    def h_sub_flag(self, sub, on, *_):
        self.log.append("sub_flag %x %d" % (sub, on))

    def h_done(self, req, *_):
        flags = self.r32(req + 8)
        self.log.append("done %s flags=%x status=%x" % ("IOREQ" if req == IOREQ else "%x" % req, flags, self.r8(req + 0x20)))
        if flags & 4:
            st = self.r8(req + 0x20)
            self.w32(GLOBALS["ERR"], st if st else 8)
        self.w32(req + 8, flags | 2)

    def h_delay(self, ms, *_):
        self.log.append("delay %d" % ms)

    def h_flush(self, buf, n, *_):
        self.log.append("flush %x %x" % (buf, n))

    def alloc(self, kind, n):
        a = self.heap
        self.heap += (n + 7) & ~7
        self.log.append("%s %x -> %x" % (kind, n, a))
        return a

    def h_malloc(self, n, *_):
        return self.alloc("malloc", n)

    def h_calloc(self, count, size, *_):
        return self.alloc("calloc", count * size)

    def h_malloc_aligned(self, n, *_):
        return self.alloc("malloc_aligned", n)

    def h_free(self, a, *_):
        self.log.append("free %x" % a)

    def h_msg(self, level, fmt, a2, a3):
        text = self.cstr(fmt)
        if text.startswith("NOTICE: SCSI tape"):
            self.log.append("msg NOTICE %d %d" % (a2, a3))
        else:
            shown = " ".join("%x" % self.r32(a2 + 4 * i) for i in range(text.count("%")))
            self.log.append("msg %s [%s]" % (text.replace("\n", "\\n"), shown))

    # calls
    def call(self, name, *args):
        self.lines.append("CALL %s %s" % (name, " ".join("0x%x" % x for x in args)))
        args = (0,) + args if name == "drv" else args
        self.log = []
        self.fw.call(CALLS[name], args)
        ret = self.fw.mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF
        if name not in RETURNS:
            ret = 0
        out = ["RET %x" % ret] + ["LOG " + l for l in self.log]
        unit = args[0]
        if name == "f03699c":
            out.append("LOG status=%x flags=%x resid=%x len=%x" % (self.r8(unit + 0x20), self.r32(unit + 8), self.r32(unit + 0x30), self.r32(unit + 0x24)))
        if name in ("f0363f0", "f0365f8"):
            out.append("LOG err=%x" % self.r32(GLOBALS["ERR"]))
        if name == "f037da8":
            out.append("LOG state=%x recovered=%x" % (self.r32(unit + 0x68), self.r32(unit + 0x70)))
        if name == "f0384b4":
            req = self.r32(unit + 0x60)
            out.append("LOG state=%x recovered=%x status=%x flags=%x resid=%x"
                       % (self.r32(unit + 0x68), self.r32(unit + 0x70), self.r8(req + 0x20), self.r32(req + 8), self.r32(req + 0x30)))
        self.expect = getattr(self, "expect", []) + out

    def words(self, at, n):
        return " ".join("IOREQ" if self.r32(at + 4 * i) == IOREQ else "%x" % self.r32(at + 4 * i) for i in range(n // 4))

    def unit_at(self, adapter, target):
        return self.r32(UNIT_TABLE + adapter * 0x40 + target * 4)

    def finish(self):
        out = getattr(self, "expect", [])
        for w in self.watches:
            if w[0] == "unit":
                u = self.unit_at(w[1], w[2])
                if u == 0:
                    text = "none"
                else:
                    text = " | ".join([self.words(u, 0xC0), self.words(self.r32(u + 0x60), 0x58), self.words(self.r32(u + 0x64), 0x58),
                                       self.words(self.r32(u + 0xAC), 0x28), self.words(self.r32(u + 0x18), 0x20)])
                out.append("DUMP unit %d %d %s" % (w[1], w[2], text))
            elif w[0] == "mem":
                out.append("DUMP mem 0x%x 0x%x %s" % (w[1], w[2], self.words(w[1], w[2])))
            else:
                out.append("DUMP ioreq " + self.words(IOREQ, 0x58))
        out.append("GLOB ERR %x" % self.r32(GLOBALS["ERR"]))
        out.append("GLOB POS %x" % self.r32(GLOBALS["POS"]))
        return "\n".join(self.lines + out + ["END"]) + "\n"


def entry(case, op, target, adapter, partition=0, buffer=0, count=0, block=0, mode=1, at=ENTRY):
    words = [op, target, partition, buffer, count, 0, 0, block, 0, adapter, 0, mode] + [0] * 14
    case.mem(at, b"".join(struct.pack(">I", w) for w in words))
    return at


def inquiry(vendor, product, kind=1, removable=0x80, ansi=2, flag=2, extra=0x1F):
    d = bytearray(0x28)
    d[0], d[1], d[2], d[3], d[4] = kind, removable, ansi, flag, extra
    d[8:8 + len(vendor)] = vendor
    d[16:16 + len(product)] = product
    return bytes(d)


DRIVES = {
    "cipher": (b"CIPHER", b"540S"), "tandberg": (b"TANDBERG", b" TDC 3660"), "viper150": (b"ARCHIVE", b"VIPER 150"),
    "viper60": (b"ARCHIVE", b"VIPER 60"), "python": (b"ARCHIVE", b"Python"), "exb8200": (b"EXABYTE", b"EXB-8200"),
    "exb8500": (b"EXABYTE", b"EXB-8500"), "kennedy": (b"KENNEDY", b"96X2 TAPE"), "other": (b"ACME", b"TAPE 1"),
}
LIMITS = bytes([0, 0, 0x20, 0, 0, 1])


def opened(name, drive="exb8500", partition=0, extra=None, adapter=0, target=3, mode=1, inq=None):
    c = Case(name)
    c.glob("MAXADAPTER", 10)
    v, p = DRIVES[drive]
    if extra:
        extra(c)
    c.resp(0x12, data=inq if inq is not None else inquiry(v, p))
    c.resp(0x05, data=LIMITS)
    e = entry(c, 1, target, adapter, partition=partition, mode=mode)
    c.call("drv", e)  # op 1: open
    return c, e


def main():
    cases = []

    c = Case("init-clears-the-units")
    c.glob("POS", 5)
    c.call("drv", entry(c, 0, 0, 0))
    c.watch("ioreq")
    cases.append(c)

    for drive in DRIVES:
        c, e = opened("open-" + drive, drive)
        c.watch("unit", 0, 3)
        c.watch("ioreq")
        c.watch("mem", e, 0x64)
        cases.append(c)

    c, e = opened("open-zero-additional-length", "other", inq=inquiry(b"ACME", b"TAPE", extra=0))
    c.watch("unit", 0, 3)
    cases.append(c)
    c, e = opened("open-not-a-tape", "cipher", inq=inquiry(b"CIPHER", b"540S", kind=5))
    c.watch("unit", 0, 3)
    cases.append(c)
    c, e = opened("open-fixed-ansi-1", "exb8500", inq=inquiry(b"EXABYTE", b"EXB-8500", ansi=1, flag=1))
    c.watch("unit", 0, 3)
    cases.append(c)
    c, e = opened("open-no-subchannel", "exb8500", extra=lambda c: c.sub(0))
    c.watch("unit", 0, 3)
    cases.append(c)
    c, e = opened("open-partition-2", "exb8500", partition=2)
    c.watch("unit", 0, 3)
    cases.append(c)
    c, e = opened("open-inquiry-busy", "exb8500", extra=lambda c: [c.resp(0x12, 0, 8), c.resp(0x12, 0, 8)])
    c.watch("ioreq")
    c.watch("unit", 0, 3)
    cases.append(c)
    c, e = opened("open-adapter-error", "exb8500", extra=lambda c: c.resp(0x12, 5, 0))
    c.watch("unit", 0, 3)
    cases.append(c)
    c = Case("open-adapter-out-of-range")
    c.glob("MAXADAPTER", 10)
    c.call("drv", entry(c, 1, 3, 12))
    c.call("drv", entry(c, 1, 17, 0))
    c.watch("unit", 0, 3)
    cases.append(c)
    c, e = opened("open-twice", "exb8500")
    c.call("drv", e)
    c.watch("unit", 0, 3)
    cases.append(c)

    # reads, writes, close, read status on an open unit
    def with_open(name, drive="exb8500", **kw):
        c, e = opened(name, drive, **kw)
        return c, e

    for drive in ("exb8500", "cipher", "tandberg"):
        c, e = with_open("read-" + drive, drive)
        c.mem(INQ, bytes(0x300))
        e = entry(c, 3, 3, 0, buffer=0x80700000, count=0x200, block=0)
        c.resp(0x08, 0, 0, 0)
        c.call("drv", e)
        e = entry(c, 3, 3, 0, buffer=0x80700000, count=0x400, block=2)
        c.resp(0x08, 0, 0, 0x200)
        c.call("drv", e)
        c.watch("unit", 0, 3)
        c.watch("ioreq")
        c.watch("mem", e, 0x64)
        cases.append(c)

    c, e = with_open("read-hits-a-filemark")
    sense = bytearray(26)
    sense[0], sense[2], sense[7] = 0xF0, 0x80, 0x12
    sense[3:7] = struct.pack(">I", 0x200)
    c.resp(0x08, 0, 2, 0)
    c.resp(0x03, 0, 0, None, bytes(sense))
    c.call("drv", entry(c, 3, 3, 0, buffer=0x80700000, count=0x200, block=0))
    c.watch("unit", 0, 3)
    c.watch("ioreq")
    cases.append(c)

    c, e = with_open("read-short-block-ili")
    sense = bytearray(26)
    sense[0], sense[2], sense[7] = 0xF0, 0x20, 0x12
    sense[3:7] = struct.pack(">I", 0x100)
    c.resp(0x08, 0, 2, 0)
    c.resp(0x03, 0, 0, None, bytes(sense))
    c.call("drv", entry(c, 3, 3, 0, buffer=0x80700000, count=0x200, block=0))
    c.watch("unit", 0, 3)
    c.watch("ioreq")
    cases.append(c)

    c, e = with_open("read-busy-then-ok")
    c.resp(0x08, 0, 8)
    c.resp(0x08, 0, 0, 0)
    c.call("drv", entry(c, 3, 3, 0, buffer=0x80700000, count=0x200, block=0))
    c.watch("unit", 0, 3)
    c.watch("ioreq")
    cases.append(c)

    c, e = with_open("write-and-close")
    c.mem(INQ, bytes(0x300))
    c.call("drv", entry(c, 4, 3, 0, buffer=0x80700000, count=0x200, block=0, mode=2))
    c.call("drv", entry(c, 4, 3, 0, buffer=0x80700000, count=0x400, block=1, mode=2))
    c.call("drv", entry(c, 2, 3, 0, mode=2))
    c.watch("unit", 0, 3)
    c.watch("ioreq")
    cases.append(c)

    c, e = with_open("write-opened-for-write", mode=2)
    c.call("drv", entry(c, 4, 3, 0, buffer=0x80700000, count=0x200, block=0, mode=2))
    c.call("drv", entry(c, 3, 3, 0, buffer=0x80700000, count=0x200, block=1, mode=2))
    c.call("drv", entry(c, 2, 3, 0, mode=2))
    c.watch("unit", 0, 3)
    cases.append(c)

    c, e = with_open("close-after-read-with-recovered-errors")
    c.mem(c.unit_at(0, 3) + 0x70, struct.pack(">I", 3))
    c.call("drv", entry(c, 2, 3, 0))
    c.watch("unit", 0, 3)
    cases.append(c)

    c, e = with_open("read-status")
    c.call("drv", entry(c, 6, 3, 0))
    c.watch("unit", 0, 3)
    cases.append(c)

    c, e = with_open("seek")
    u = c.unit_at(0, 3)
    for blk in (5, 5, 2, 9):
        c.call("f035838", u, blk)
    c.watch("unit", 0, 3)
    cases.append(c)

    c, e = with_open("unknown-operation")
    c.call("drv", entry(c, 5, 3, 0))
    c.call("drv", entry(c, 9, 3, 0))
    cases.append(c)

    # the drive table lookup against inquiry answers
    c = Case("drive-table-lookup")
    for i, (v, p) in enumerate(list(DRIVES.values()) + [(b"EXABYTE", b"EXB-85"), (b"EXABYT", b"EXB-8500")]):
        c.mem(INQ + 0x100 * i, inquiry(v, p))
        c.call("f035e1c", INQ + 0x100 * i, 0x80620000 + 0x100 * i)
        c.watch("mem", 0x80620000 + 0x100 * i, 0x44)
    c.mem(INQ + 0xA00, inquiry(b"ZZZ", b"ZZZ", extra=0))
    c.call("f035e1c", INQ + 0xA00, 0)
    cases.append(c)

    c = Case("id-words")
    for v in (0x0, 0x1, 0x3, 0x7, 0x1ff5, 0x2a1, 0x40, 0xFFFFFFE5):
        c.call("f038c78", v)
    cases.append(c)

    transfer_cases(cases)
    retry_cases(cases)
    # sense decoders on a matrix of sense data
    sense_cases(cases)

    sys.stdout.write("# Recorded from the 4.18 firmware routines under an emulator; see tests/record/scsi_tape_stock.py\n")
    for c in cases:
        sys.stdout.write(c.finish())


def transfer_cases(cases):
    # The transfer routine called directly with ids that ask for fixed blocks, over unit states.
    REQ = 0x80620000
    states = [0x240, 0x640, 0xA40, 0x244, 0x2C0, 0x1000240, 0x8640, 0x8440, 0x140240, 0x100640, 0x200640, 0x240 | 0x10, 0x201, 0x4640]
    for drive in ("exb8500", "cipher"):
        for raw in (0x65, 0x61):
            c, e = opened("transfer-%s-id%x" % (drive, raw), drive)
            u = c.unit_at(0, 3)
            c.mem(u + 0x7C, struct.pack(">II", 0x200, 0x8000))
            n = 0
            for st in states:
                for read in (1, 0):
                    for length in (0x200, 0x400, 0x180, 0x9000):
                        n += 1
                        if n % 3:
                            continue
                        c.setmem(u + 0x68, struct.pack(">I", st))
                        c.setmem(REQ, bytes(0x58))
                        c.mem(REQ + 8, struct.pack(">I", read))
                        c.mem(REQ + 0x1C, struct.pack(">I", raw))
                        c.mem(REQ + 0x24, struct.pack(">II", length, 0x80700000))
                        c.resp(read and 8 or 0xA, 0, 0, 0x40 if length == 0x400 else 0)
                        c.call("f03699c", REQ)
            c.watch("unit", 0, 3)
            cases.append(c)
    c, e = opened("transfer-block-size-zero", "exb8500")
    u = c.unit_at(0, 3)
    c.mem(u + 0x74, bytes(4))
    c.mem(REQ := 0x80620000, bytes(0x58))
    c.mem(REQ + 8, struct.pack(">I", 1))
    c.mem(REQ + 0x1C, struct.pack(">I", 0x61))
    c.mem(REQ + 0x24, struct.pack(">II", 0x200, 0x80700000))
    c.call("f03699c", REQ)
    cases.append(c)

    # Close and open called directly with the id words the driver builds, over drives and states.
    for drive in ("exb8500", "kennedy", "python", "cipher", "tandberg"):
        c, e = opened("close-%s" % drive, drive)
        u = c.unit_at(0, 3)
        for st in (0x240, 0x840 | 0x200, 0x1840 | 0x200, 0x8200, 0x240 | 0x40000, 0x20, 0x40 | 0x200 | 0x20):
            for idw in (0x61, 0x60, 0x65 | 0x10, 0x4):
                c.setmem(u + 0x68, struct.pack(">I", st))
                c.setmem(u + 0x70, struct.pack(">I", st & 3))
                c.call("f0365f8", idw | 0x60, 1)
        c.watch("unit", 0, 3)
        cases.append(c)
    for drive in ("exb8500", "python", "cipher"):
        c, e = opened("open-direct-%s" % drive, drive)
        u = c.unit_at(0, 3)
        for st in (0x0, 0x40, 0x240, 0x1000):
            for idw in (0x61, 0x65, 0x4261):
                c.setmem(u + 0x68, struct.pack(">I", st))
                c.setmem(u + 0x20 - 0x20 + 0xB, bytes([1]))
                c.resp(0x1b, 0, 0)
                c.call("f0363f0", idw, 1)
                if idw != 0x4261:
                    c.call("f0365f8", idw, 1)
        c.watch("unit", 0, 3)
        cases.append(c)


def retry_cases(cases):
    def blob(key, **kw):
        return sense_blob(key, **kw)

    scripts = {
        "unit-attention-then-ok": [(2, blob(6, asc=0x28)), (2, blob(6, asc=0x28))],
        "unit-attention-forever": [(2, blob(6, asc=0x28))] * 4,
        "recovered-error": [(2, blob(1, b0=0xF1))],
        "recovered-error-no-valid": [(2, blob(1, b0=0x70))],
        "not-ready": [(2, blob(2, asc=4))],
        "hardware-error": [(2, blob(4))],
        "blank-check": [(2, blob(8, flags=0x40, info=0x100))],
        "no-sense-eom": [(2, blob(0, flags=0x40, info=0x100))],
        "other-status": [(4, blob(0))],
        "busy-forever": [(8, None)] * 5,
    }
    for name, seq in scripts.items():
        for op, kind in ((0x08, "read"), (0x0A, "write")):
            c, e = opened("retry-%s-%s" % (name, kind), "exb8500")
            n = 3 if op == 0x08 else 4
            for status, sense in seq:
                c.resp(op, 0, status)
                if sense:
                    c.resp(0x03, 0, 0, None, sense)
            c.call("drv", entry(c, n, 3, 0, buffer=0x80700000, count=0x200, block=0, mode=1 if op == 8 else 2))
            c.watch("unit", 0, 3)
            c.watch("ioreq")
            cases.append(c)
    c, e = opened("request-sense-fails", "exb8500")
    u = c.unit_at(0, 3)
    sub = c.r32(u + 0x18)
    req = c.r32(u + 0x60)
    c.mem(sub + 8, struct.pack(">I", req))
    for aerr, status in ((5, 0), (0, 2), (0, 0)):
        c.resp(0x03, aerr, status, None, bytes(26))
        c.call("f0384b4", u)
    cases.append(c)
    for drive in ("exb8500", "cipher"):
        c, e = opened("block-size-probe-" + drive, drive)
        u = c.unit_at(0, 3)
        for st in (0x242, 0x240, 0x8242, 0x40242, 0x4809 | 0x40):
            for second in (b"\0\0\0\1", b"\0\0\0\4", b"\0\0\0\0"):
                for rid, rstat in ((0x61, 0), (0x65, 0), (0x65, 2)):
                    c.setmem(u + 0x68, struct.pack(">I", st))
                    c.setmem(u + 0xB, bytes([1]))
                    c.setmem(c.r32(u + 0x60) + 0x1C, struct.pack(">I", rid))
                    c.resp(0x08, 0, rstat)
                    if rstat:
                        c.resp(0x03, 0, 0, None, sense_blob(0, flags=0x20, b0=0xF0, info=1))
                    c.setmem(c.r32(u + 0xAC), second)
                    c.call("f038cc0", u, 0x61)
        c.watch("unit", 0, 3)
        cases.append(c)


def sense_blob(key, b0=0xF0, flags=0, info=0, asc=0, ascq=0, b7=0x12, b14=0, b19=0):
    s = bytearray(0x1A)
    s[0] = b0
    s[2] = (key & 0xF) | flags
    s[3:7] = struct.pack(">I", info)
    s[7] = b7
    s[0xC], s[0xD] = asc, ascq
    s[0xE] = b14
    s[0xF] = 0x55
    s[0x10:0x14] = bytes([0x01, 0x02, 0x03, 0x01])
    s[0x14] = 0x03
    s[0x15] = 0
    s[8:0xC] = bytes([0x17, 0x01, 0x02, 0x03]) if asc == 0 else s[8:0xC]
    return bytes(s)


ASCS = [(0, 0), (0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (0x03, 2), (0x11, 1), (0x27, 0), (0x2E, 0), (0x30, 1), (0x30, 3),
        (0x31, 0), (0x3A, 0), (0x40, 5), (0x17, 0), (0x34, 0)]


def sense_cases(cases):
    # Decoders: the drive's style and kind bytes are set directly on a unit made by an open.
    pairs = [(0, 1), (1, 1), (1, 6), (2, 2), (3, 3), (4, 3), (5, 6), (6, 7)]
    for style, kind in pairs:
        c, e = opened("sense-decode-style%d-kind%d" % (style, kind), "cipher")
        u = c.unit_at(0, 3)
        c.mem(u + 0x1C, bytes([kind, style]))
        for ansi in (1, 2):
            c.mem(u + 0xD, bytes([ansi]))
            for asc, ascq in ASCS:
                for b14 in (0xC0, 0x30):
                    blob = bytearray(sense_blob(3, asc=asc, ascq=ascq, b14=b14))
                    if b14 == 0x30:
                        blob[0x13], blob[0x14], blob[0x15] = 0x13, 0x27, 0x01
                    c.setmem(u + 0x68, struct.pack(">I", 0x248) + bytes(8))
                    c.setmem(u + 0x90, bytes(blob))
                    c.call("f037da8", u)
        cases.append(c)

    # The sense-key handler, for commands and styles
    for style, kind in ((1, 1), (2, 2), (6, 7)):
        c, e = opened("sense-key-style%d-kind%d" % (style, kind), "exb8500")
        u = c.unit_at(0, 3)
        sub = c.r32(u + 0x18)
        req = c.r32(u + 0x60)
        c.mem(sub + 8, struct.pack(">I", req))
        c.mem(u + 0x1C, bytes([kind, style]))
        for cmd in (0x08, 0x0A, 0x11):
            for key in (range(16) if cmd != 0x11 else (0, 2, 6, 8, 13)):
                for flags in (0x00, 0xA0):
                    for info, count, flagsword in ((0, 0, 0x240), (0x200, 0xFFFFFF, 0x8240)):
                        blob = sense_blob(key, flags=flags, info=info, asc=0 if key != 6 else 0x28)
                        c.setmem(u, bytes([cmd, 0x03, 0x80 if count == 0xFFFFFF else 0, (count >> 8) & 0xFF, count & 0xFF]))
                        c.setmem(u + 0x0A, bytes([cmd]))
                        c.setmem(u + 0x68, struct.pack(">I", flagsword) + bytes(8))
                        c.setmem(req + 0x20, bytes([0]))
                        c.setmem(req + 8, struct.pack(">I", 1 if cmd == 8 else 0))
                        c.setmem(req + 0x24, struct.pack(">I", 0x200))
                        c.setmem(req + 0x30, bytes(4))
                        c.resp(0x03, 0, 0, None, blob)
                        c.call("f0384b4", u)
        cases.append(c)


main()
