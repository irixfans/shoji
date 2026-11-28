"""Record SGI's date command and RTC routines under Unicorn: the clock's register accesses, the console text,
the GetTime answer and the return values. Writes the fixture the date_time host tests replay:

    python3 date_time_stock.py FLAT > tests/date_time_stock.txt

FLAT is the 4.18 firmware segment at its run-time addresses (load 0x81000000): the bytes of the `firmware`
segment in ip32prom.image, from 0x9300 for 0x5fffc bytes. The clock is a model on the ISA window: register N
is one byte at 0x1f3a0007 + 0x100 * N, and a read of register A shows update-in-progress for the next `busy`
reads. printf is a stand-in that logs its format and arguments. Everything else the date code calls is SGI's.

Fixture lines, in order. `scenario NAME` starts from a cleared clock and cleared memory. Inputs: `clock Y M D h m s`
(the time-of-day and date registers in BCD, register A divider running, register B 24-hour, day of week 4),
`reg N V`, `busy N`, `text ADDR "s"`, `word ADDR V`, `bytes ADDR B...` and `time-in ADDR F...` (seven halfwords).
`call ADDR ARG...` runs a routine; `dump-time ADDR`, `dump-bytes ADDR N` and `regs` report what it left.
Indented lines are what the preceding item produced: `rd`/`wr` clock accesses, `out` console text, `ret`,
`time`, `bytes` and `reg`. Identical consecutive clock accesses are one line with `xN`.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import unicorn.mips_const as mc
from unicorn import UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_MIPS64, Uc

RAM = 0x02000000
SENTINEL = 0x80700000
STACK = 0x80800000
RTC_BASE = 0x1F3A0000
RTC_SIZE = 0x5000
PRINTF = 0x810442DC
JR_RA = struct.pack(">II", 0x03E00008, 0)
ARG_REGS = [mc.UC_MIPS_REG_4, mc.UC_MIPS_REG_5, mc.UC_MIPS_REG_6, mc.UC_MIPS_REG_7]
SP, RA, V0 = mc.UC_MIPS_REG_29, mc.UC_MIPS_REG_31, mc.UC_MIPS_REG_2
REG_A, REG_B = 0x0A, 0x0B
DUMP_REGS = (0x00, 0x02, 0x04, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x48)
BUF = 0x80400000
PHYS = lambda a: a & 0x1FFFFFFF
# The segment is one flat blob, but its three load-map chunks sit at run-time addresses with a gap after the
# text and after the read-only data: the file offset of a rodata address is 8 more, of a data address 0x10 more.
CHUNKS = [(0x81000000, 0x81048E70, 0), (0x81048E70, 0x81054100, 8), (0x81054100, 0x8105FFE0, 0x10)]


def se(a):
    return a | 0xFFFFFFFF00000000 if a & 0x80000000 else a


class Machine:
    def __init__(self, flat):
        self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        self.mu.mem_map(0, RAM)
        self.mu.mmio_map(RTC_BASE, RTC_SIZE, self._rtc_read, None, self._rtc_write, None)
        self.mu.hook_add(UC_HOOK_CODE, self._printf, begin=se(PRINTF), end=se(PRINTF))
        self.flat = flat
        self.reset()

    def reset(self):
        """Back to the stock image at reset: the segment's chunks at their run-time addresses, clear RAM the
        scenarios use, the clock cleared."""
        for start, end, shift in CHUNKS:
            off = start - 0x81000000 + shift
            self.mu.mem_write(PHYS(start), self.flat[off:off + end - start])
        self.mu.mem_write(PHYS(0x8105FFE0), bytes(0x81080000 - 0x8105FFE0))
        for start, end in ((BUF, BUF + 0x1000), (0x80700000, 0x80801000)):
            self.mu.mem_write(PHYS(start), bytes(end - start))
        self.mu.mem_write(PHYS(PRINTF), JR_RA)
        self.clear()

    def clear(self):
        self.regs = [0] * 256
        self.busy = 0
        self.events = []

    # The clock: one byte per register lane, the update-in-progress flag on register A.
    def _rtc_read(self, uc, off, size, user):
        if off & 0xFF != 7:
            self.events.append(("rd", None, off))
            return 0
        n = off >> 8
        v = self.regs[n]
        if n == REG_A and self.busy > 0:
            self.busy -= 1
            v |= 0x80
        self.events.append(("rd", n, v))
        return v

    def _rtc_write(self, uc, off, size, value, user):
        n = off >> 8
        self.events.append(("wr", n, value & 0xFF))
        # bit 7 of register A is the update flag, which the chip shows and does not keep
        self.regs[n] = value & (0x7F if n == REG_A else 0xFF)

    # printf's stand-in: the formats the date code uses (%s, %u, %d, with an optional 0 and width).
    def _printf(self, uc, addr, size, user):
        sp = uc.reg_read(SP)
        args = [uc.reg_read(r) & 0xFFFFFFFF for r in ARG_REGS]
        stack = [struct.unpack(">I", bytes(uc.mem_read(PHYS(sp + 16 + 4 * i), 4)))[0] for i in range(8)]
        rest = args[1:] + stack
        fmt = self.cstr(args[0])
        out, i, k = "", 0, 0
        while i < len(fmt):
            if fmt[i] != "%":
                out += fmt[i]
                i += 1
                continue
            j = i + 1
            while fmt[j] in "0123456789":
                j += 1
            spec, conv = fmt[i + 1:j], fmt[j]
            v = rest[k]
            k += 1
            if conv == "s":
                out += self.cstr(v)
            elif conv == "u":
                out += str(v).rjust(int(spec or 0), "0")
            elif conv == "d":
                out += str(v - (1 << 32) if v & 0x80000000 else v).rjust(int(spec or 0), "0")
            else:
                raise SystemExit("printf conversion %s" % conv)
            i = j + 1
        self.events.append(("out", out))
        self.mu.reg_write(V0, len(out))

    def cstr(self, a):
        s = b""
        while True:
            c = bytes(self.mu.mem_read(PHYS(a + len(s)), 1))
            if c == b"\0":
                return s.decode("latin-1")
            s += c

    def call(self, addr, args):
        for r, v in zip(ARG_REGS, args):
            self.mu.reg_write(r, se(v & 0xFFFFFFFF))
        self.mu.reg_write(SP, se(STACK - 0x100))
        self.mu.reg_write(RA, se(SENTINEL))
        self.events = []
        self.mu.emu_start(se(addr), se(SENTINEL), count=20_000_000)
        return self.mu.reg_read(V0) & 0xFFFFFFFF

    def halves(self, addr, n):
        return [struct.unpack(">H", bytes(self.mu.mem_read(PHYS(addr + 2 * i), 2)))[0] for i in range(n)]

    def bytes_at(self, addr, n):
        return bytes(self.mu.mem_read(PHYS(addr), n))


def event_lines(events):
    """One line per event; a run of identical clock accesses is one line with a repeat count."""
    lines, i = [], 0
    while i < len(events):
        e = events[i]
        j = i
        if e[0] in ("rd", "wr"):
            while j + 1 < len(events) and events[j + 1] == e:
                j += 1
        n = j - i + 1
        lines.append("  " + event_text(e) + (" x%d" % n if n > 1 else ""))
        i = j + 1
    return lines


def event_text(e):
    if e[0] == "out":
        return 'out "' + e[1].replace("\n", "\\n") + '"'
    if e[0] == "rd" and e[1] is None:
        return "rd other 0x%x" % e[2]
    if e[0] == "rd":
        return "rd 0x%02x 0x%02x" % (e[1], e[2])
    return "wr 0x%02x 0x%02x" % (e[1], e[2])


def main(flat_path):
    m = Machine(open(flat_path, "rb").read())
    print("# SGI's date command and RTC routines run under Unicorn (tests/record/date_time_stock.py).")
    print("# Regenerate with: python3 date_time_stock.py FLAT > tests/date_time_stock.txt")

    def scenario(name):
        m.reset()
        print("scenario " + name)

    def clock(y, mo, d, h, mi, s):
        bcd = lambda n: ((n // 10) << 4) | (n % 10)
        for idx, v in ((0, s), (2, mi), (4, h), (6, 4), (7, d), (8, mo), (9, y % 100), (0x48, y // 100)):
            m.regs[idx] = bcd(v)
        m.regs[REG_A], m.regs[REG_B] = 0x20, 0x02
        print("clock %d %d %d %d %d %d" % (y, mo, d, h, mi, s))

    def reg(n, v):
        m.regs[n] = v
        print("reg 0x%02x 0x%02x" % (n, v))

    def busy(n):
        m.busy = n
        print("busy %d" % n)

    def text(addr, s):
        m.mu.mem_write(PHYS(addr), s.encode() + b"\0")
        print('text 0x%x "%s"' % (addr, s))

    def word(addr, v):
        m.mu.mem_write(PHYS(addr), struct.pack(">I", v))
        print("word 0x%x 0x%x" % (addr, v))

    def data(addr, b):
        m.mu.mem_write(PHYS(addr), bytes(b))
        print("bytes 0x%x %s" % (addr, " ".join("0x%02x" % x for x in b)))

    def time_in(addr, fields):
        m.mu.mem_write(PHYS(addr), b"".join(struct.pack(">H", f) for f in fields))
        print("time-in 0x%x %s" % (addr, " ".join("0x%x" % f for f in fields)))

    def call(addr, args=(), ret=True):
        value = m.call(addr, args)
        print("call 0x%x%s" % (addr, "".join(" 0x%x" % (a & 0xFFFFFFFF) for a in args)))
        for line in event_lines(m.events):
            print(line)
        if ret:
            print("  ret 0x%x" % value)
        return value

    def dump_time(addr):
        print("dump-time 0x%x" % addr)
        print("  time " + " ".join("0x%x" % h for h in m.halves(addr, 7)))

    def dump_bytes(addr, n):
        print("dump-bytes 0x%x %d" % (addr, n))
        print("  bytes " + " ".join("0x%02x" % b for b in m.bytes_at(addr, n)))

    def dump_regs():
        print("regs " + " ".join("0x%02x" % i for i in DUMP_REGS))
        print("  reg " + " ".join("0x%02x" % m.regs[i] for i in DUMP_REGS))

    # bcd conversions
    scenario("bcd_to_binary")
    for b in range(256):
        call(0x81026610, [b])
    scenario("binary_to_bcd")
    for n in list(range(0, 101)) + [101, 199, 255, 256, 999, 1000, 0xFFFF, 0x10000, 0x7FFFFFFF]:
        call(0x81026630, [n])

    # the clock read: normal, update in progress, divider stopped, update never ending
    scenario("read_all")
    clock(2026, 1, 1, 0, 0, 0)
    call(0x81026670, [0, BUF])
    dump_bytes(BUF, 8)
    dump_regs()
    scenario("read_all_busy")
    clock(2026, 1, 1, 0, 0, 0)
    busy(3)
    call(0x81026670, [0, BUF])
    dump_bytes(BUF, 8)
    scenario("read_all_divider_stopped")
    clock(2026, 1, 1, 0, 0, 0)
    reg(REG_A, 0x00)
    call(0x81026670, [0, BUF])
    dump_regs()
    scenario("read_all_never_ends")
    clock(2026, 1, 1, 0, 0, 0)
    busy(10 ** 9)
    call(0x81026670, [0, BUF])
    scenario("write_all")
    data(BUF, [0x15, 0x30, 0x23, 0x31, 0x12, 0x99, 0x20, 0x06])
    call(0x81026670, [1, BUF])
    dump_regs()

    # reset to the epoch
    scenario("init_clock")
    reg(REG_B, 0x04)
    call(0x81026784, ret=False)
    dump_regs()

    # GetTime: the clock read into the structure
    scenario("get_time")
    clock(2026, 1, 1, 0, 0, 0)
    dump_time(call(0x8100F2FC))
    scenario("get_time_divider_stopped")
    clock(2026, 1, 1, 0, 0, 0)
    reg(REG_A, 0x00)
    dump_time(call(0x8100F2FC))
    dump_regs()
    scenario("get_time_invalid_month")
    clock(2026, 13, 1, 0, 0, 0)
    dump_time(call(0x8100F2FC))
    dump_regs()
    scenario("get_time_invalid_hour")
    clock(2026, 6, 15, 24, 0, 0)
    dump_time(call(0x8100F2FC))
    scenario("get_time_leap_day")
    clock(2028, 2, 29, 23, 59, 59)
    dump_time(call(0x8100F2FC))

    # the set path: a time structure to the clock
    scenario("set_time")
    clock(2026, 1, 1, 0, 0, 0)
    time_in(BUF, [2026, 2, 28, 23, 59, 59, 0])
    call(0x81026150, [BUF])
    dump_regs()
    scenario("set_time_2000")
    clock(2026, 1, 1, 0, 0, 0)
    time_in(BUF, [2000, 2, 29, 0, 0, 1, 0])
    call(0x81026150, [BUF])
    dump_regs()
    scenario("set_time_1999")
    clock(2026, 1, 1, 0, 0, 0)
    time_in(BUF, [1999, 12, 31, 12, 0, 0, 0])
    call(0x81026150, [BUF])
    dump_regs()
    scenario("set_time_epoch")
    clock(2026, 1, 1, 0, 0, 0)
    time_in(BUF, [1970, 1, 1, 0, 0, 5, 0])
    call(0x81026150, [BUF])
    dump_regs()
    scenario("set_time_bad_fields")
    clock(2026, 1, 1, 0, 0, 0)
    time_in(BUF, [2026, 13, 40, 25, 61, 62, 0])
    call(0x81026150, [BUF])
    dump_regs()

    # seconds bookkeeping
    scenario("seconds_since_epoch")
    for secs, y, mo in [(0, 1970, 1), (0, 1971, 1), (0, 2000, 1), (0, 2000, 3), (5, 2000, 2), (0, 2004, 13),
                        (86400, 1970, 12), (123456789, 2026, 11), (0, 2100, 3), (0, 1999, 0),
                        (0, 2000, 13)]:
        call(0x810263D8, [secs, y, mo])
    scenario("weekday")
    for s in [0, 86400, 86400 * 2, 86400 * 3, 86400 * 4, 86400 * 365, 86400 * 1000, 1 << 30, 0x7FFFFFFF]:
        call(0x8102650C, [s])
    scenario("time_to_seconds")
    for f in [(2026, 1, 1, 0, 0, 0), (2026, 12, 31, 23, 59, 59), (2000, 2, 29, 12, 0, 0), (1970, 1, 1, 0, 0, 0),
              (2026, 13, 1, 0, 0, 0), (2026, 0, 0, 0, 0, 0), (1999, 12, 31, 1, 2, 3)]:
        clock(*f)
        call(0x8103A868)
    scenario("scratch_read")
    clock(2026, 1, 1, 0, 0, 0)
    call(0x81026800)
    dump_regs()

    # date text parsing, the year taken from the clock when the text has none
    texts = ["0101000090", "0101000070", "0101000069", "1231235999", "0229120400", "0229120499",
             "0229120400.30", "0229120499.59", "01012359", "0101", "010100", "0101000090.", "0101000090.5",
             "0101000090.12x", "0a01000090", "1301000090", "0001000090", "0101240090", "0101006090",
             "01010000200000", "123", "0101000090x", "0101000090.12", "1231", "0231000090", ""]
    scenario("parse_text")
    clock(2026, 1, 1, 0, 0, 0)
    for t in texts:
        text(BUF + 0x100, t)
        call(0x8100E430, [BUF, BUF + 0x100])
        dump_time(BUF)
    scenario("parse_text_clock_year")
    clock(2031, 1, 1, 0, 0, 0)
    for t in ["0315", "031512", "03151234", "0315123456"]:
        text(BUF + 0x100, t)
        call(0x8100E430, [BUF, BUF + 0x100])
        dump_time(BUF)

    # the date command: shows the time, prints the fields for -d, sets from text, rejects bad text and extra args
    TEXT, ARGV = 0x80400300, BUF + 0x200
    scenario("date_show")
    clock(2026, 1, 1, 0, 0, 0)
    text(TEXT, "date")
    word(ARGV, TEXT)
    word(ARGV + 4, 0)
    call(0x8100E784, [1, ARGV, 0, 0])
    scenario("date_decimal")
    clock(2026, 3, 15, 12, 5, 9)
    text(TEXT, "-d")
    word(ARGV, TEXT)
    word(ARGV + 4, TEXT)
    call(0x8100E784, [2, ARGV, 0, 0])
    scenario("date_set")
    clock(2026, 1, 1, 0, 0, 0)
    text(TEXT + 0x40, "0315123059.30")
    word(ARGV, TEXT)
    word(ARGV + 4, TEXT + 0x40)
    call(0x8100E784, [2, ARGV, 0, 0])
    dump_regs()
    scenario("date_bad_text")
    clock(2026, 1, 1, 0, 0, 0)
    text(TEXT + 0x40, "0315")
    word(ARGV + 4, TEXT + 0x40)
    call(0x8100E784, [2, ARGV, 0, 0])
    dump_regs()
    scenario("date_too_many")
    call(0x8100E784, [3, ARGV, 0, 0])
    scenario("epoch_command")
    clock(2026, 1, 1, 0, 0, 0)
    call(0x8100E888)
    dump_regs()


if __name__ == "__main__":
    main(sys.argv[1])
