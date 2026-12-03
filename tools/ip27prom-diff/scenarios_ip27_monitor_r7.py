"""Seeded scenarios for five monitor routines of the CPU PROM: the command error report (0x34440), the code label formatter (0x36db4), the symbol lookup (0x36e8c),
the register block selector (0x36ffc) and the command line runner (0x37e54). Every callee is stubbed."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios_ip27_unknown_r3 import answers

P = "printf"
WIN = 0xC00000001FC00000


def be32(v):
    return struct.pack(">I", v & 0xFFFFFFFF)


def be64(v):
    return struct.pack(">Q", v & M64)


# ---- 0x34440: a token that names a record, or spaces under it and a message ----
SCAN = FZ + 0x100
CTX = FZ + 0x400
REC = FZ + 0x600
MSG = FZ + 0x700


def err_case(tag, rec, width, cur, end, flag):
    fuzz("ip27_monitor_r7.fn_34440.report_command_error." + tag, 0x34440, 1, lambda r: (MSG, SCAN, CTX),
         {0x33078: ("call", 1, lambda m, a: rec), 0x32D00: (1, "z"), 0x57844: P}, ret_bits=0,
         init=lambda r, a: [(SCAN + 8, be64(cur)), (SCAN + 16, be64(end)), (SCAN + 28, bytes([flag])), (CTX + 0x4B4, be32(width)),
                            (REC + 16, be64(FZ + 0x800)), (MSG, b"too long\0")],
         note="a named token prints its record's text; else the prompt width and the token span in spaces, then the message or the flagged text")


err_case("named", REC, 4, FZ + 0x900, FZ + 0x904, 0)
err_case("plain", 0, 3, FZ + 0x900, FZ + 0x905, 0)
err_case("flag", 0, 2, FZ + 0x900, FZ + 0x902, 1)
err_case("no_width", 0, 0, FZ + 0x900, FZ + 0x900, 0)
err_case("negative_width", 0, 0x80000001, FZ + 0x910, FZ + 0x908, 1)
err_case("span_backwards", 0, 1, FZ + 0x910, FZ + 0x90F, 0)

# ---- 0x36db4: the label of a code ----
BUF = FZ + 0x400
for k, code in enumerate((0xFD, 0xF1, 0, 5, 42, 123, 999, 0x1_0000_0007, 0x80000000, M64, 0x7FFFFFFF, 1000)):
    fuzz("ip27_monitor_r7.fn_36db4.format_code_label.case%d" % k, 0x36DB4, 1, lambda r, c=code: (c, BUF), {}, ret_bits=0, out=[(BUF, 0x60)],
         init=lambda r, a: [(BUF, bytes(0x60))],
         note="0xfd and 0xf1 give an empty string; any other code is the prefix text and three digits (negative codes give the divide's remainders)")

# ---- 0x36e8c: the symbol lookup of the node's table, or the PROM's own ----
PAGE = lambda n: (0x9600_0000_0000_0000 + (n << 32)) | 0x2000
BLOCK = FZ + 0x1000


def sym_case(tag, f0, blk, start, ans):
    fuzz("ip27_monitor_r7.fn_36e8c.look_up_symbol." + tag, 0x36E8C, 1, lambda r: (FZ + 0x40,),
         {0x3F80: (0, "z") if f0 == 0 else ("call", 0, lambda m, a: f0), 0x5AC1C: ("call", 0, lambda m, a: 3),
          0x33070: ("callrng", 4, answers(lambda r: list(ans)))},
         dev=lambda r, a: {PAGE(3) + 0xD0: blk},
         init=lambda r, a: [(BLOCK + 0x30, be64(start)), (BLOCK + 0x38, be64(FZ + 0x30)), (BLOCK + 0x2C, be32(0xFFFFFFF0))],
         note="bit 13 clear, no block, no table start, the node's table accepted or answered -1 and the PROM's table used")


sym_case("no_bit", 0xDFFF, BLOCK, FZ + 0x10, (5,))
sym_case("no_block", 0x2000, 0, FZ + 0x10, (5,))
sym_case("no_start", 0x2000, BLOCK, 0, (5,))
sym_case("accepted", 0x2000, BLOCK, FZ + 0x10, (7,))
sym_case("minus_one", 0x2000, BLOCK, FZ + 0x10, (M64, 9))
sym_case("minus_one_again", 0x6000, BLOCK, FZ + 0x20, (M64, M64))

# ---- 0x36ffc: the register block of a processor, or of the local node's slot ----
RECB = FZ + 0x200
for k, sel in enumerate((0, 1, 5, 0x7F, 0x80, 0x1234, M64, 0x100000001)):
    for f0 in (0, 0x4000):
        fuzz("ip27_monitor_r7.fn_36ffc.use_alternate_register_set.sel%d_f%x" % (k, f0), 0x36FFC, 1, lambda r, s=sel: (s, RECB),
             {0x57844: P, 0x3F80: ("call", 0, lambda m, a, v=f0: v | 0x11), 0x3F74: (1, "z"), 0x5AC1C: ("call", 0, lambda m, a: 6)}, ret_bits=0,
             out=[(RECB, 0x30)], note="a processor number below 0x80 names node and slot; any other uses the local node and its slot; the address prints, lands at +0x20 and bit 14 is set")

# ---- 0x37e54: parse a command line, then report a full list or run it ----
CT = FZ + 0x400
TEXT = FZ + 0x2000


def run_case(tag, width, parsed, count):
    def parse(m, a):
        m.model.write(a[1] + 0x420, be32(count))
        return parsed

    fuzz("ip27_monitor_r7.fn_37e54.parse_and_run_command." + tag, 0x37E54, 1, lambda r: (CT, TEXT, width),
         {0x36D98: ("call", 2, lambda m, a: 0), 0x34520: ("call", 3, parse), 0x34440: (3, "z"), 0x3402C: (2, "s")}, ret_bits=0,
         init=lambda r, a: [(CT + 0x10, bytes(range(1, 17))), (CT + 0x420, be32(0x1234)), (CT + 0x4B0, be32(9)), (TEXT, b"list\0")], out=[(CT, 0x4C0)],
         note="the list is cleared and the width set; a failed parse stops; a full list reports an error; anything else runs the list from its start")


run_case("parse_fails", 7, 1, 3)
run_case("parse_fails_full", 7, M64, 0x40)
run_case("full", 5, 0, 0x40)
run_case("runs", 5, 0, 3)
run_case("runs_empty", 0x80000001, 0, 0)
run_case("runs_63", 9, 0, 0x3F)
