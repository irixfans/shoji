"""Package ip35-error_report-h4 of the IP35 PROM rebuild: the memory ECC error report (0x313dc).

The Rust shares the three printing blocks SGI's code repeats, so these scenarios do not require the same count. Callees are
stubs; the printer's view logs the arguments each text takes, and the text formatters write a string from their arguments
into the buffer, so the two frames' layouts do not matter.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword
from scenarios_ip35_error_report_h2 import FIXED, PRINT, add, text, zero

REPORT = 0x313DC
MODE = 0x9200_0000_017C_0000
SYNDROME, DIMM, PAIR, BIT = 0xFE70, 0x1013C, 0x101B0, 0x3AB28
ONE = (14424, 14464, 14496, 14520, 14544, 14600, 14632, 14672, 14728, 14768, 14800, 14840, 14880, 14912, 14952, 14992, 15032,
       15072, 15112, 15152, 15192, 15232, 15272, 15312, 15376, 15432, 15472, 15512, 15576, 15696, 15736, 15776, 15816, 15856,
       15896, 15936, 15976)
TAKES = {FIXED + o: 1 for o in ONE}


def view(m, a):
    return (a[0],) + tuple(text(m, x) for x in a[1:1 + TAKES.get(a[0], 0)])


def fill(tag, regs):
    """A formatter stub: writes `tag` and the arguments after the buffer as text, returns a value derived from the last."""
    def stub(m, a):
        m.model.write(a[0], ("%s:%x:%x\0" % (tag, a[1] & M64, a[2] & M64 if regs > 2 else 0)).encode())
        return (a[regs - 1] * 3 + 5) & M64
    return stub


def window(node):
    return 0x9200_0000_0000_0000 + (node << 33)


STUBS = {PRINT: Stub(ret=0, args=3, view=view),
         SYNDROME: Stub(ret=fill("S", 3), args=3, view=lambda m, a: a[1:3]),
         DIMM: Stub(ret=fill("D", 2), args=2, view=lambda m, a: a[1:2]),
         PAIR: Stub(ret=fill("P", 3), args=3, view=lambda m, a: a[1:3]),
         BIT: Stub(ret=fill("B", 3), args=3, view=lambda m, a: a[1:3])}


def scenario(label, args, dev=None, init=(), note=""):
    return Scenario(name="error_report.report_memory_ecc_errors.%s" % label, function=REPORT, args=args, ram=RAM, init=list(init),
                    dev=dev or {}, dev_default=zero, stubs=dict(STUBS), note=note)


def hub(label, node, words, mode=0, note=""):
    """The registers path: rec is 0, the words come from the node's hub registers."""
    dir_, mem, proto, misc0, misc1 = words
    w = window(node)
    dev = {MODE: mode, w + 0x1FC_0010: dir_, w + 0x1FE_0010: mem, w + 0x1FC_0020: proto, w + 0x1F8_0040: misc0, w + 0x1F8_0048: misc1}
    add(scenario("hub.%s" % label, (node, 0), dev=dev, note=note))


def rec(label, words, mode=0, note=""):
    """The record path: the five words come from the record's +8, +24, +40, +56 and +64."""
    dir_, mem, proto, misc0, misc1 = words
    init = [(BUF + 8, dword(dir_)), (BUF + 24, dword(mem)), (BUF + 40, dword(proto)), (BUF + 56, dword(misc0)), (BUF + 64, dword(misc1))]
    add(scenario("rec.%s" % label, (3, BUF), dev={MODE: mode}, init=init, note=note))


ADDR = 0x2_3456_7ABC
rec("quiet", (0, 0, 0, 0, 0), note="no error word has a flag: nothing printed, 0 returned")
hub("quiet", 7, (0, 0, 0, 0, 0))
hub("directory_uncorrectable", 5, (1 << 63 | 1 << 59 | ADDR << 3 | 0x55 << 40, 0, 0, 0, 0), mode=0,
    note="the directory error with the unpaired module name; the paired name when the mode bit is set")
rec("directory_uncorrectable_paired", (1 << 63 | ADDR << 3 | 0x7F << 40, 0, 0, 0, 0), mode=1)
hub("directory_protection", 0x7F, (1 << 62 | 1 << 58 | ADDR << 3 | 0xA << 48, 1 << 61 | 0xFF << 40 | ADDR << 3, 1 << 63 | M64 >> 1, 0, 0),
    note="the protection error prints its protection bits instead of a syndrome; a memory read error and a protocol error follow")
rec("directory_correctable_paired", (1 << 61 | 1 << 57 | ADDR << 3 | 0x40 << 40, 1 << 57 | 1 << 56 | 0x80 << 40 | ADDR << 3, 0, 0, 0), mode=1,
    note="the corrected error prints a syndrome and the paired module; the memory write error names bit 57")
rec("protection_correctable", (1 << 60 | 1 << 56 | ADDR << 3 | 0x3F << 40, 1 << 53 | 1 << 52 | 0x12 << 40 | ADDR << 3, 1 << 63 | 1, 0, 0),
    note="the corrected protection error prints a syndrome; the corrected memory read; the protocol word with bit 0 set")
for i, m0 in enumerate([1 << 62, 1 << 63 | 1 << 62, 1 << 60, 3 << 58 | 1 << 59, 1 << 57 | 1 << 56, 1 << 55 | 1 << 54, 1 << 53 | 1 << 52,
                        0xF << 48, M64, 0x1234_5678_9ABC_DEF0]):
    rec("misc.%d" % i, (0, 0, 0, m0, 0xFEDC_BA98_7654_3210), note="each message error bit prints its title, and any of them the register dump")
hub("everything", 1, (M64, M64, M64, M64, M64), mode=1)
hub("memory_write", 2, (0, 1 << 58 | 1 << 57 | 0xFF << 40 | ADDR << 3, 0, 1 << 36 | 1 << 33 | 0x7FF << 8 | 0x7F, 0xFFFF_FFFF_FFFF_FFFF))
rec("memory_priority", (0, 1 << 60 | 1 << 56 | 1 << 52 | 1 << 61 | ADDR << 3, 0, 0, 0), note="a read error wins over a write and a corrected error in one word")
rec("memory_write_then_corrected", (0, 1 << 56 | 1 << 52 | 1 << 53 | ADDR << 3, 0, 0, 0))
