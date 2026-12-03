"""Package ip35-error_report-h3 of the IP35 PROM rebuild: the memory error register report (0x8ca0) and the CRB table dump
(0x28050), in ip35/prom/src/error_report.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. The
print routine, the string copy and the formatter are stubs. SGI's code leaves stale values in the argument registers a
text does not take, so the views log only the arguments a text takes; a pointer into the stack is logged as the text it
holds, and the dump's four buffer pointers also as their distances from the first, which the frames' layouts do not change.
The dump's printed lines have up to 14 arguments: the first eight are registers, the rest are read from the stack at the call.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword
from scenarios_ip35_error_report_r7 import shown

TEXTS = 0xC000_0000_1FC7_EFA8
FIXED = 0xC000_0000_1FC7_6FA8
PRINT = 0xAC34
SAY = 0xC000_0000_1FC0_0000 + PRINT
HUB = 0x9200_0000_01C0_0000
rnd = random.Random(0x28050)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x8ca0: the memory error registers
REC = BUF + 0x1000
TAKES = {13472: 1, 13512: 2, 13576: 1, 13616: 1, 13656: 1, 14032: 1, 14072: 2, 14120: 1, 14160: 1, 14208: 1, 14256: 1, 14360: 1,
         14528: 2, 14576: 1, 14632: 1, 14664: 2, 14704: 1, 14736: 1, 14776: 1, 14808: 2, 14888: 1, 14928: 1, 14976: 2, 15024: 1,
         15072: 1, 15120: 1, 15152: 1, 15192: 2}


def printed(m, a):
    """The level, the text and the values the text takes."""
    return a[:2] + tuple(shown(m, x) for x in a[2:2 + TAKES.get(a[1] - TEXTS, 0)])


def memory_case(label, d=0, mem=0, proto=0, misc0=0, misc1=0):
    init = [(REC + 8, dword(d)), (REC + 24, dword(mem)), (REC + 40, dword(proto)), (REC + 56, dword(misc0)), (REC + 64, dword(misc1))]
    return add(Scenario(name="error_report.report_memory_error_register.%s" % label, function=0x8CA0, args=(REC,), ram=RAM,
                        ret_bits=0, init=init,
                        stubs={PRINT: Stub(ret=0, args=5, view=printed), 0x7474: Stub(ret=0, args=1)},
                        note="each register's heading and fields: the directory error kind, the memory sources, the protocol request"))


B = 1 << 63
# directory word: the kind is the highest of bits 63 to 60; bits 59 to 56 pair with them for the multiple-error lines
memory_case("dir_unc_dir_multiple", d=B | 1 << 59 | 1 << 60 | 1 << 56 | 0x55 << 40 | 0x1234 << 3)
memory_case("dir_unc_prot", d=1 << 62 | 1 << 58 | 0xA << 48 | 5 << 52 | 0x77 << 40)
memory_case("dir_corr_dir", d=1 << 61 | 1 << 57 | 0x7F << 40 | 0x3FFF_FFFF << 3)
memory_case("dir_corr_prot", d=1 << 60 | 1 << 56 | 3 << 48 | 7 << 52)
memory_case("dir_none", d=0x1234 | 0x7FFF << 40)
memory_case("dir_all_bits", d=M64)
memory_case("dir_multiple_unpaired", d=1 << 61 | 1 << 56 | 1 << 58 | 1 << 59)
# memory word: sources by bits 53:52 (corrected read), 57:56 (uncorrected write), 61:60 (uncorrected read), bit 63
memory_case("mem_all", mem=B | 3 << 60 | 2 << 56 | 1 << 52 | 0xAB << 40 | 0x2468 << 3)
memory_case("mem_read_only", mem=1 << 60 | 0x11 << 40)
memory_case("mem_write_only", mem=3 << 56 | 0x22)
memory_case("mem_corrected_only", mem=2 << 52 | B)
memory_case("mem_bit63_alone", mem=B | 0x1234 << 3 | 0xF << 48)
# protocol word, valid in bit 63: directory format 0, 1, 2 and 3, states, flags, requestor
memory_case("proto_format0", proto=B | 1 | 0x3FFF_FFFF << 3 | 5 << 34 | 0 << 37 | 3 << 39 | 1 << 42 | 1 << 43 | 0xA5 << 44 | 0x5A << 55 | 6 << 52)
memory_case("proto_format1", proto=B | 2 | 0x1234 << 3 | 7 << 34 | 1 << 37 | 5 << 39 | 0x80 << 44 | 3 << 52)
memory_case("proto_format2", proto=B | 0x456 << 3 | 1 << 37 | 3 << 38 | 6 << 39 | 1 << 43 | 7 << 52 | 0xFF << 55)
memory_case("proto_format3", proto=B | 3 << 37 | 2 << 39)
memory_case("proto_invalid", proto=M64 >> 1)
# the miscellaneous words print when any of their top 16 bits is set, whatever the rest holds
memory_case("misc0_top_bit", misc0=B | 0x7F | 0xAB << 8 | 0x7FF << 20 | 2 << 32 | 1 << 36)
memory_case("misc0_lowest_bit", misc0=1 << 48 | 0x12345)
memory_case("misc0_quiet", misc0=0xFFFF_FFFF_FFFF)
memory_case("misc1_bit51", misc1=1 << 51 | 0x7FFF_FFFF_FFFF)
memory_case("misc1_bit62", misc1=1 << 62 | 0x3FF_FFFF << 3)
memory_case("misc1_quiet", misc1=0xFFFF_FFFF_FFFF)
memory_case("everything", d=B | 1 << 59 | 1 << 62, mem=B | 1 << 52, proto=B | 3 << 37, misc0=B, misc1=1 << 55)

# ---- 0x28050: the CRB table dump
OUT = {27376: 2, 27392: 1, 27528: 1, 27664: 1, 27800: 1, 27936: 1, 28072: 1, 28208: 1, 28696: 14, 28752: 10, 28784: 9, 28816: 13}
FORMAT_TAKES = {28416: 1, 28504: 3, 28640: 1, 28688: 1}


def dump_say(m, a):
    n = OUT[a[0] - TEXTS]
    sp = m.r(29)
    a = a + tuple(int.from_bytes(m.model.read(sp + 8 * k, 8), "big") for k in range(max(0, n - 8)))
    t = tuple(shown(m, x) for x in a[:n])
    if a[0] - TEXTS == 28752:
        t += tuple(a[k] - a[6] for k in (7, 8, 9))
    return t


def copied(m, a):
    s = bytes(m.model.read(a[1], 64)).split(b"\0")[0]
    m.model.write(a[0], s + b"\0")
    return a[0]


def formatted(m, a):
    m.model.write(a[0], b"<%x>\0" % (a[2] & 0xFFF))
    return 0


def crb_entry(kind, low, i):
    """A second word: the request kind, the name's low byte, the code and part fields by entry number."""
    return kind << 41 | low << 33 | (i & 0x1F) << 25 | (i & 7) << 30 | rnd.getrandbits(8) << 43 | (rnd.getrandbits(2) & 3) << 55 | rnd.getrandbits(7)


def dump_case(label, node, words):
    base = (node << 33) + HUB + 0x400
    dev = {}
    for i, w in enumerate(words):
        for k, v in enumerate(w):
            dev[(base + 32 * i + 8 * k) & M64] = v
    slots = {-31488: TEXTS, -32432: HUB, -31496: FIXED, -31504: 0xC000_0000_1FC6_CAF8, -31480: 0xC000_0000_1FC8_A958}
    return add(Scenario(name="error_report.dump_crb_table.%s" % label, function=0x28050, args=(node, SAY), ram=RAM, ret_bits=0,
                        regs={"gp": GP}, init=[(GP + o, dword(v)) for o, v in slots.items()], dev=dev, dev_default=lambda m, a, w: 0,
                        stubs={PRINT: Stub(ret=0, args=8, view=dump_say), 0x675C8: Stub(ret=copied, args=2, view=lambda m, a: a[1:2]),
                               0x675F4: Stub(ret=formatted, args=5, view=lambda m, a: a[1:2] + a[2:2 + FORMAT_TAKES.get(a[1] - TEXTS, 0)])},
                        note="the heading and titles, then 15 entries: the four names by request kind, code and part, and four lines of fields"))


def entries(kind, lows):
    out = []
    for i in range(15):
        low = lows[i % len(lows)]
        out.append((rnd.getrandbits(64), crb_entry(kind, low, i), rnd.getrandbits(64), rnd.getrandbits(64)))
    return out


dump_case("kind0", 0, entries(0, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0x20, 0x21, 0x22, 0x23, 0x80]))
dump_case("kind0_high", 3, entries(0, [0x81, 0x82, 0x83, 0xA0, 0xA2, 0xAF, 0xFF, 0x40, 0x42, 0x10, 0x0A, 0x06, 0x86, 0x28, 0x2A]))
dump_case("kind1", 1, entries(1, [0, 1, 2, 3, 4, 5, 8, 16, 32, 64, 65, 128, 0xFF, 9, 0x7F]))
dump_case("kind2", 2, entries(2, [0, 1, 0x80, 0x81, 0x7F, 0xFF, 5, 0x40, 0x88, 0x10, 2, 0xC0, 0x3F, 0x90, 0x20]))
dump_case("kind3", 0x7F, entries(3, [0, 1, 2, 3, 4, 5, 8, 9, 16, 0xFF, 6, 7, 0x80, 0x0C, 0x40]))
dump_case("zero", 0, [(0, 0, 0, 0)] * 15)
dump_case("ones", 5, [(M64, M64, M64, M64)] * 15)
