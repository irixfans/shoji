"""Package ip35-error_report-r10 of the IP35 PROM rebuild: four more error report routines in ip35/prom/src/error_report.rs
(0x1755c, 0x2dc98, 0x31264, 0x41b7c).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. The printer
and the formatter are stubs; the printer's argument registers past a text's conversions hold stale values in SGI's code, so
the views log only the arguments a text takes, and a pointer into the stack as the text it holds.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word
from scenarios_ip35_error_report_r7 import shown

TEXTS = 0xC000_0000_1FC7_EFA8
NAMES = 0xC000_0000_1FC6_EFA8
PRINT = 0xAC34
PRINTF = 0x680CC
SPRINTF = 0x675F4
rnd = random.Random(0x1755C)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x1755c: the PCI-X error words
REGS = BUF + 0x1000
CFG = BUF + 0x3000
HEADING = 18576


def pcix_view(m, a):
    off = a[1] - TEXTS
    return (a[0], off) if off == HEADING else (a[0], off, a[2])


def pcix(label, status, f48=1, f52=1, second=0):
    base = REGS + (144 if second else 8)
    pattern = b"".join(dword(rnd.getrandbits(64)) for _ in range(40))
    init = [(REGS, pattern), (base + 40, dword(status)), (base + 48, word(f48)), (base + 52, word(f52)), (CFG + 12, word(second))]
    add(Scenario(name="error_report.report_pcix_errors.%s" % label, function=0x1755C, args=(REGS, CFG), ram=RAM, ret_bits=0, init=init,
                 stubs={PRINT: Stub(ret=0, args=3, view=pcix_view)},
                 note="the status word masked, the heading, the status and its low byte, then each set bit's name and fields"))


ALL_BITS = sum(1 << i for i in range(8, 45))
pcix("clear", 0)
pcix("low_byte_only", 0xFF)
pcix("bit31_only", 1 << 31)
pcix("bit31_masked_out_with_low", 0x8000_00FF)
pcix("bit_above_45", 1 << 50)
pcix("high_bits_short_list", ALL_BITS | (1 << 40), f48=0)
for f48, f52 in ((0, 0), (0, 1), (1, 0), (1, 1)):
    pcix("all_bits_%d%d" % (f48, f52), ALL_BITS | 0xFF | (1 << 31) | (3 << 45), f48, f52)
pcix("all_bits_second_set", ALL_BITS, 1, 1, second=1)
pcix("all_bits_second_set_short", ALL_BITS, 0, 1, second=1)
for bit in (8, 9, 16, 22, 23, 26, 29, 30, 31, 32, 39, 40, 41, 43, 44):
    pcix("bit%d" % bit, 1 << bit)
for bit in (16, 22, 23, 26, 28, 29):
    pcix("bit%d_clear" % bit, 1 << bit, f48=0)
for bit in (26, 28, 29):
    pcix("bit%d_f52_clear" % bit, 1 << bit, f48=1, f52=0)

# ---- 0x2dc98: the exception registers
CTX = BUF + 0x1000
WHO = BUF + 0x2000
EXC_TAKES = {10800: 1, 10824: 1, 10848: 1, 10864: 1, 10880: 1, 10904: 1, 10928: 1, 10944: 1, 10960: 2, 10984: 1, 11000: 2}


def exc_stubs(addr):
    def cause_text(m, a):
        m.model.write(a[1], b"C%x\0" % (a[0] & M64))
        return 0

    def byte_text(m, a):
        m.model.write(a[0], b"B%x\0" % (a[1] & M64))
        return 0
    return {PRINTF: Stub(ret=0, args=3, view=lambda m, a: (a[0] - NAMES,) + tuple(shown(m, x) for x in a[1:1 + EXC_TAKES[a[0] - NAMES]])),
            0x31264: Stub(ret=cause_text, args=2, view=lambda m, a: (a[0],)),
            0x2DBB8: Stub(ret=byte_text, args=2, view=lambda m, a: (a[1],)),
            0x2DBEC: Stub(ret=addr, args=1, view=lambda m, a: ())}


for i, (code, addr) in enumerate([(0, 0), (4, 0), (4, 0x1234), (5, 0xABCD_0000_0000), (7, 8), (7, 0), (1, 0x55), (6, 0x66), (31, 0x77), (3, 0x88),
                                  (8, 0x99), (9, 1)]):
    cause = (rnd.getrandbits(64) & ~0x7C & M64) | (code << 2)
    ctx = b"".join(dword(rnd.getrandbits(64)) for _ in range(40))
    add(Scenario(name="error_report.print_exception_registers.%d" % i, function=0x2DC98, args=(CTX, WHO), ram=RAM, ret_bits=0,
                 init=[(CTX, ctx), (CTX + 264, dword(cause)), (WHO + 4, word(rnd.getrandbits(32)))], stubs=exc_stubs(addr),
                 note="the eight registers, the Cause text, the trap address for codes 4, 5 and 7 when found, and the closing line"))

# ---- 0x31264: the Cause register as text
OUT = BUF + 0x100


def cause_stubs():
    def sprintf(m, a):
        m.model.write(a[0], b"<%x:%x>\0" % (a[1] - NAMES, a[2] & M64 if a[1] - NAMES != 10768 else 0))
        return 0
    return {SPRINTF: Stub(ret=sprintf, args=3, view=lambda m, a: (a[0] - OUT, a[1] - NAMES) + ((a[2],) if a[1] - NAMES != 10768 else ()))}


CAUSES = [0, 0x8000_0000, 0x1000_0000, 0x2000_0000, 0x3000_0000, 0xFFFF_FFFF, 0xFF00, 0x100, 0x8000, 0x5500, 0xAA00, 0x4, 0x14, 0x7C, 0x10,
          0x8000_0000_0000_0000 | 0x1000_0000 | 0x2200 | (9 << 2), 0xFFFF_FFFF_0000_0000, 0x1234_5678_9ABC_DEF0]
for i, cause in enumerate(CAUSES):
    add(Scenario(name="error_report.format_cause_bits.%d" % i, function=0x31264, args=(cause, OUT), ram=RAM, ret_bits=0,
                 init=[(OUT, b"\x55" * 128)], out=[(OUT, 128)], stubs=cause_stubs(), real=(0x675A0, 0x675C8),
                 note="the delay bit and coprocessor texts, the fixed text, each pending bit as its digit or a dash, and the exception name"))

# ---- 0x41b7c: a diagnostic code as text
TEXT_AT = BUF + 0x20000
SLOT = GP - 29056


def code_case(label, code, text=b"Diag ", out_init=b"\x55" * 32):
    add(Scenario(name="error_report.format_diagnostic_code.%s" % label, function=0x41B7C, args=(code, OUT), ram=RAM + [(TEXT_AT, TEXT_AT + 0x4000)],
                 regs={"gp": GP}, ret_bits=0, init=[(SLOT, dword(TEXT_AT)), (TEXT_AT + 12672, text + b"\0"), (OUT, out_init)], out=[(OUT, 32)],
                 note="the two codes that give an empty text, else the text and the code as three digits"))


for label, code in (("fd", 0xFD), ("f1", 0xF1), ("zero", 0), ("five", 5), ("ten", 10), ("ninety_nine", 99), ("hundred", 100), ("two_five_five", 255),
                    ("big", 1234), ("negative", M64), ("wide_fd", 0x1_0000_00FD), ("wide_f1", 0x1_0000_00F1), ("fe", 0xFE), ("f0", 0xF0)):
    code_case(label, code)
code_case("empty_text", 42, text=b"")
code_case("long_text", 7, text=b"A diagnostic code is ")
