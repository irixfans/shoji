"""Package ip35-decompress-h2 of the IP35 PROM rebuild: six leftover routines, five of them overflow code (a jump from SGI's
address to a hole), in ip35/prom/src/{time,decompress,cache,memory,cpu}.rs.

The overflow jump and its delay slot retire two instructions SGI's routines do not, and the scenarios stub every callee that is
not the code under test, so none of them requires SGI's instruction count.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

WINDOW = 0xC000_0000_1FC0_0000
POP = 0x3D28C
DEV = BUF + 0x3000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def slots(*pairs):
    return [(GP + off, dword(WINDOW + target)) for off, target in pairs]


# ---- 0x1e58c: seconds text to microseconds, the number and byte search routines running as SGI's code
for i, text in enumerate((b"12", b"12.5", b"3.", b"0.000001", b"7.123456789", b"-4.25", b"5.0x", b".5", b"100", b"2.9999999999999",
                          b"0.1.2", b"1.00", b"", b"2147483647.9")):
    add(Scenario(name="time.parse_micros.%d" % i, function=0x1E58C, args=(BUF,), ram=RAM, init=[(BUF, text + b"\0")],
                 real=(0x67518, 0x57264),
                 note="whole part times a million, then each digit after the first point worth a tenth of the last; a point with nothing after it adds nothing"))

# ---- 0x2f648: the block loop, with the block reader and the flush stubbed
STATE = 0x1686A8


def blocks(codes, lasts):
    def ret(m, a):
        i = m.state.get("block", 0)
        m.state["block"] = i + 1
        i = min(i, len(codes) - 1)
        m.model.write(a[0], word(lasts[i]))
        return codes[i]
    return Stub(ret=ret, args=1, view=lambda m, a: ())


for i, (codes, lasts) in enumerate([([0], [1]), ([0, 0, 0], [0, 0, 5]), ([-2], [0]), ([0, 7], [0, 1]), ([M64 - 4], [1]), ([0, 0, 1 << 40], [0, 0, 0])]):
    add(Scenario(name="decompress.inflate_blocks.%d" % i, function=0x2F648, ram=RAM,
                 patch=[(STATE + 23396, word(0xAAAA5555) + word(13))],
                 stubs={0x2F4B0: blocks(codes, lasts), 0x2F420: Stub(ret=0, args=0)},
                 note="blocks are read until one fails (its result is returned, without the flush) or the last-block word is set (flush, 0)"))

# ---- 0x3856c and 0x387d4: the secondary and primary cache printers of the monitor
for off, fn, (way_slot, way_fn), (all_slot, all_fn) in ((0x3856C, "print_scache_popped_set", (-31096, 0x38464), (-31072, 0x384DC)),
                                                         (0x387D4, "cache.print_dcache_command", (-31080, 0x3868C), (-31064, 0x38744))):
    name = fn if "." in fn else "cache." + fn
    init = slots((-31280, POP), (way_slot, way_fn), (all_slot, all_fn))
    for i, (flag, popped) in enumerate([(0, 0), (1, 0x1000), (1, 0x80000000), (1, 0xFFFFFFFF), (1, 0x123456789ABCDEF1), (1, M64), (5, 0)]):
        add(Scenario(name="%s.%d" % (name, i), function=off, args=(DEV, flag), ram=RAM, regs={"gp": GP}, init=init, ret_bits=0,
                     stubs={POP: Stub(ret=popped, args=1, view=lambda m, a: (a[0],)),
                            way_fn: Stub(ret=0, args=3, view=lambda m, a: a[:3]),
                            all_fn: Stub(ret=0, args=1, view=lambda m, a: a[:1])},
                     note="without the flag the whole cache is printed with data; with it the popped index, sign-extended from 32 bits, is printed for way 0 then way 1"))

# ---- 0x3a4c0: the warning about an access to cached memory
GET_F0, PRINT = 0x3A20, 0x680CC  # the print routine is called with the text only: SGI leaves its own address in $a1
CHECK = slots((-30800, GET_F0), (-31392, PRINT)) + [(GP - 31400, dword(WINDOW + 0x6EFA8))]
REC, WORD = BUF + 0x100, BUF + 0x200
CACHED = 0xA800_0000_0000_1000
for i, (address, word_value, f0) in enumerate([(CACHED, 0, 0), (CACHED, 0, 0x40000), (CACHED, 1, 0), (CACHED + (1 << 56), 0, 0), (0x9800_0000_0000_1000, 0, 0),
                                                (CACHED, 0, 0xFFFBFFFF), (CACHED, 0, 0x3FFFF), (0xA700_0000_0000_0000, 0, 0), (CACHED | 0xFFFFFFFFFFFFF, 0, 0x1234)]):
    add(Scenario(name="memory.warn_cached_access.%d" % i, function=0x3A4C0, args=(REC, address), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=CHECK + [(REC + 8, dword(WORD)), (WORD, word(word_value))],
                 stubs={GET_F0: Stub(ret=f0, args=0), PRINT: Stub(ret=0, args=1, view=lambda m, a: a[:1])},
                 note="only the cached window, a zero word and bit 18 of $f0 clear give the warning"))

# ---- 0x3b53c: the set-floating-point-register command
SET_FP = 0x3FB8
FP = slots((-31280, POP), (-30576, SET_FP), (-31392, PRINT)) + [(GP - 31400, dword(WINDOW + 0x6EFA8))]
for i, (reg, pops) in enumerate([(5, [0x1111]), (0, [0x2222]), (31, [0x3333]), (32, [0x4444]), (M64, [0x5555, 7]), (M64, [0x6666, 31]),
                                 (M64, [0x7777, 32]), (0xFFFFFFFF, [0x8888]), (100, [0x9999]), (M64, [0xAAAA, M64])]):
    add(Scenario(name="cpu.set_fp_register_command.%d" % i, function=0x3B53C, args=(DEV, reg), ram=RAM, regs={"gp": GP}, ret_bits=0, init=FP,
                 stubs={POP: Stub(ret=pops, args=1, view=lambda m, a: (a[0],)),
                        SET_FP: Stub(ret=0, args=2, view=lambda m, a: a[:2]), PRINT: Stub(ret=0, args=1, view=lambda m, a: a[:1])},
                 note="the value is popped first; -1 pops the register number too; a number from 32 up prints the range message"))
