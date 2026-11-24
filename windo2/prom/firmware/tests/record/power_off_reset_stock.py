"""Record SGI's reset, power-off and off-command routines (0x81002e24 to 0x81002e7c, 0x81002f60 to 0x81003130,
0x81032c40 to 0x81032df4) under Unicorn. Writes tests/power_off_reset_stock.txt, which the unit tests replay.

    tools/re-run --workspace DIR python3 rec/power_off_reset_stock.py > power_off_reset_stock.txt

DIR/rec holds uc.py, fw418.flat (the 4.18 firmware segment at its run-time addresses) and this script.
The clock chip is a register model behind the ISA window (a read answers from the scripted list for that register,
then from what was last stored). The bus sync, delay, printf, panic, expander, date parser and reset-request routines are
replaced by `jr ra` stubs whose entry is hooked to record the call (the panic routine too); string-to-number conversion is SGI's own.
The power-off routine never returns, so a scenario stops at its `limit`th delay.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import load_flat, se

ROUTINES = dict(harreset=0x81002E24, softreset=0x81002E50, poweroff=0x81002F60, off=0x81032C40)
SYNC, DELAY, PRINTF, EXPANDER, PARSER = 0x81004DAC, 0x81006240, 0x810442DC, 0x8101120C, 0x8100E430
PANIC = 0x8103A76C
RESET_SOFT, RESET_HARD = 0x81004E34, 0x81004E50
PANEL_PRESENT, GBE_PTR = 0x810557C0, 0x81060A88
RTC = 0x1F3A0000
JR_RA = 0x03E00008
ARGV = 0x81430000
ARGV_TEXT = 0x81430100

SCENARIOS = []


def scenario(name, *lines):
    SCENARIOS.append((name, list(lines)))


scenario("resets", "call harreset", "call softreset")

# The power-off pass: the clock's register A as read (bit 7 sign-extends in SGI's code), the enables and the flags.
for a in (0x00, 0x10, 0x20, 0x40, 0x50, 0x80, 0xBF, 0xC5, 0xFF):
    scenario("poweroff_a_%02x" % a, "rtcmem 0x0a 0x%x" % a, "limit 3", "call poweroff 0")
for c in (0x00, 0x02, 0x5A, 0xFF):
    scenario("poweroff_wake_enables_%02x" % c, "rtcmem 0x4b 0x%x" % c, "limit 3", "call poweroff 0")
    scenario("poweroff_wake_set_enables_%02x" % c, "rtcmem 0x4b 0x%x" % c, "limit 3", "call poweroff 1")
for b in (0x00, 0x03, 0x09, 0xF4):
    scenario("poweroff_flags_%02x" % b, "rtcmem 0x4a 0x%x" % b, "rtc 0x4a 0x%x,0x%x,0x%x" % (b, b, 0), "limit 3", "call poweroff 0")
scenario("poweroff_flags_stay_set", "rtc 0x4a 3,3,3,3,1,1,1,1,2,2,0,0", "limit 8", "call poweroff 1")
scenario("poweroff_flags_clear_after_two_reads", "rtc 0x4a 0,0,0,0", "rtcmem 0x4a 0x01", "limit 3", "call poweroff 0")
scenario("poweroff_two_passes", "limit 6", "call poweroff 0")
scenario("poweroff_two_passes_wake", "limit 6", "call poweroff 1")
scenario("poweroff_arg_values", "limit 3", "call poweroff 2")
scenario("poweroff_arg_high", "limit 3", "call poweroff 0x80000000")
for present, gbe in ((0, 0xB6000000), (1, 0xB6000000), (1, 0), (5, 0x12345678)):
    scenario("poweroff_panel_%d_%x" % (present, gbe), "mem %#x %#x" % (PANEL_PRESENT, present),
             "mem %#x %#x" % (GBE_PTR, gbe), "limit 6", "call poweroff 0")

# The off command.
scenario("off_plain", "limit 4", "call off 1")
scenario("off_argc_0", "call off 0")
scenario("off_argc_3", "argv a b c", "call off 3")
scenario("off_argc_5", "argv a b c d e", "call off 5")
scenario("off_argc_high", "call off 0xffffffff")
scenario("off_time", "argv off 9611231530", "parse 0 1996 11 23 15 30 0", "limit 3", "call off 2")
scenario("off_time_small", "argv off 0101000000", "parse 0 0 1 1 0 0 0", "limit 3", "call off 2")
scenario("off_time_large", "argv off x", "parse 0 2099 12 31 123 99 59", "limit 3", "call off 2")
scenario("off_time_positive_answer", "argv off x", "parse 5 2000 6 7 8 9 10", "limit 3", "call off 2")
scenario("off_time_refused", "argv off x", "parse -1 2000 6 7 8 9 10", "call off 2")
scenario("off_time_refused_other", "argv off x", "parse -7 2000 6 7 8 9 10", "call off 2")
for args in (("12", "5", "30"), ("1", "2", "3"), ("0", "0", "0"), ("31", "23", "59"), ("99", "99", "99"),
             ("0x1f", "0x0a", "0x3b"), ("100", "200", "300"), ("-1", "-2", "-3"), ("7", "08", "9"),
             ("123456", "7", "1000000"), ("10", "20", "30")):
    scenario("off_args_" + "_".join(a.replace("-", "m") for a in args), "argv off " + " ".join(args), "limit 3",
             "call off 4")


def num(s):
    return int(s, 0)


class World:
    def __init__(self):
        self.fw = load_flat("/work/rec/fw418.flat")
        self.mu = self.fw.mu
        self.events = []
        self.stored = {}
        self.script = {}
        self.limit = None
        self.delays = 0
        self.stopped = False
        self.parse_answer = None
        self.mu.mmio_map(RTC, 0x10000, self.rtc_read, None, self.rtc_write, None)
        for addr, fn in ((SYNC, self.hook_sync), (DELAY, self.hook_delay), (PRINTF, self.hook_printf),
                         (EXPANDER, self.hook_expander), (PARSER, self.hook_parser),
                         (RESET_SOFT, self.hook_reset_soft), (RESET_HARD, self.hook_reset_hard), (PANIC, self.hook_panic)):
            self.stub(addr, fn)

    def stub(self, addr, fn):
        self.fw.w32(addr, JR_RA)
        self.fw.w32(addr + 4, 0)
        self.mu.hook_add(UC_HOOK_CODE, fn, None, se(addr), se(addr))

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def word(self, a):
        return struct.unpack(">I", bytes(self.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]

    def rtc_index(self, off):
        if off & 0xFF != 7:
            raise SystemExit("clock access at window offset %#x" % off)
        return off >> 8

    def rtc_read(self, uc, off, size, user):
        n = self.rtc_index(off)
        queue = self.script.get(n)
        v = queue.pop(0) if queue else self.stored.get(n, 0)
        self.events.append("r %02x %02x" % (n, v))
        return v

    def rtc_write(self, uc, off, size, value, user):
        n = self.rtc_index(off)
        self.stored[n] = value & 0xFF
        self.events.append("w %02x %02x" % (n, value & 0xFF))

    def hook_sync(self, uc, addr, size, user):
        self.events.append("sync")

    def hook_delay(self, uc, addr, size, user):
        self.events.append("delay %d" % self.reg(4))
        self.delays += 1
        if self.limit is not None and self.delays >= self.limit:
            self.stopped = True
            uc.emu_stop()

    def hook_printf(self, uc, addr, size, user):
        fmt = self.fw.cstr(self.reg(4))
        args = [self.reg(5), self.reg(6), self.reg(7)]
        out, i, k = b"", 0, 0
        while i < len(fmt):
            if fmt[i] == 0x25 and fmt[i + 1] == 0x64:
                v = args[k]
                k += 1
                out += str(v - (1 << 32) if v & 0x80000000 else v).encode()
                i += 2
            else:
                out += bytes([fmt[i]])
                i += 1
        self.events.append("printf " + out.decode().replace("\n", "\\n"))

    def hook_panic(self, uc, addr, size, user):
        self.events.append("panic " + self.fw.cstr(self.reg(4)).decode().replace("\n", "\\n"))

    def hook_expander(self, uc, addr, size, user):
        self.events.append("expander %#x" % self.reg(4))
        uc.reg_write(mc.UC_MIPS_REG_2, 1)

    def hook_parser(self, uc, addr, size, user):
        out, text = self.reg(4), self.fw.cstr(self.reg(5)).decode()
        self.events.append("parse " + text)
        ret, fields = self.parse_answer
        self.fw.wb(out, struct.pack(">7H", *fields, 0))
        uc.reg_write(mc.UC_MIPS_REG_2, se(ret & 0xFFFFFFFF))

    def hook_reset_soft(self, uc, addr, size, user):
        self.events.append("reset soft")

    def hook_reset_hard(self, uc, addr, size, user):
        self.events.append("reset hard")

    def run(self, line):
        f = line.split()
        if f[0] == "rtcmem":
            self.stored[num(f[1])] = num(f[2])
        elif f[0] == "rtc":
            self.script[num(f[1])] = [num(x) for x in f[2].split(",")]
        elif f[0] == "mem":
            self.fw.w32(num(f[1]), num(f[2]))
        elif f[0] == "limit":
            self.limit = num(f[1])
        elif f[0] == "argv":
            for i, text in enumerate(f[1:]):
                self.fw.w32(ARGV + 4 * i, ARGV_TEXT + 0x10 * i)
                self.fw.wb(ARGV_TEXT + 0x10 * i, text.encode() + b"\0")
        elif f[0] == "parse":
            self.parse_answer = (num(f[1]), [num(x) for x in f[2:8]])
        elif f[0] == "call":
            self.events.clear()
            self.stopped = False
            args = [num(x) for x in f[2:]]
            if f[1] == "off":
                args = [args[0], ARGV, 0, 0]
            self.start(ROUTINES[f[1]], args)
            out = ["  " + e for e in self.events]
            if f[1] == "off" and not self.stopped:
                out.append("  ret %#x" % self.reg(2))
            if f[1] == "poweroff" and not self.stopped:
                raise SystemExit("power-off returned")
            return out
        else:
            raise SystemExit("bad line " + line)
        return []

    def start(self, addr, args):
        for i, a in enumerate(args):
            self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(a & 0xFFFFFFFF))
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(0x80800000 - 0x100))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(0x80700000))
        self.mu.emu_start(se(addr), se(0x80700000), count=2_000_000)


def main():
    print("# SGI's reset, power-off and off-command routines run under Unicorn (tests/record/power_off_reset_stock.py): per")
    print("# scenario the setup lines and calls, then the clock accesses, bus syncs, delays, console text and calls of each call.")
    for name, lines in SCENARIOS:
        print("scenario " + name)
        w = World()
        for line in lines:
            print(line)
            for out in w.run(line):
                print(out)
        print("end")


main()
