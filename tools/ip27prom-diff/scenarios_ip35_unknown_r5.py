"""Package ip35-unknown-r5 of the IP35 PROM rebuild: sixteen routines of no common family, now in their subsystems: a halt,
the endianness and performance counter reads and the cache walk's status tail (ip35/prom/src/cpu.rs, cache.rs), a
memory block fill and the memory bank base and size (memory.rs), a symbol table search (monitor.rs), the IOC3 keyboard and
mouse exchange and self-tests (ioc3.rs) and a board model name reader (klconfig.rs).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees
are stubs; locals live at different stack addresses on the two sides, so a stack address is logged as "stk".
"""
import struct

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def norm(m, a):
    return tuple("stk" if STACK_TOP - STACK_SIZE <= x <= STACK_TOP else x for x in a)


def view(n):
    return lambda m, a: norm(m, a[:n])


def u32(m, a):
    return struct.unpack(">I", bytes(m.model.read(a, 4)))[0]


def u64(m, a):
    return struct.unpack(">Q", bytes(m.model.read(a, 8)))[0]


def sx32(v):
    v &= 0xFFFFFFFF
    return v | 0xFFFFFFFF00000000 if v >> 31 else v


# 0x40f0, the halt loop, has no scenario: the harness ends a run that does not return as a failure on both sides.

# ---- 0x4104: Config bit 15
for i, v in enumerate((0, 0x8000, 0x7FFF, 0xFFFF8000, 0x80008000, 0x1_0000_8000, 0x35)):
    add(Scenario(name="cpu.is_little_endian.%d" % i, function=0x4104, cp0={(16, 0): v}, note="1 when Config bit 15 is clear, else 0"))

# ---- 0x4388: the performance counters by number
for i, n in enumerate((0, 1, 2, 3, 4, M64, 1 << 32, 0x100)):
    add(Scenario(name="cpu.read_perf_counter.%d" % i, function=0x4388, args=(n,), note="mfpc 0 to 3 by number, 0 for any other"))

# ---- 0x4e80: the cache walk's status tail, entered with its status word in $v0
for i, v in enumerate((0, 4, 0x15, M64, 8, 0x123456780)):
    add(Scenario(name="cache.set_walk_status_bit.%d" % i, function=0x4E80, regs={"v0": v}, fout=(6,), ret_bits=0,
                 note="bit 3 of $v0 set and written to $f6"))

# ---- 0x5850: the block fill
FILL = BUF + 0x2000
for i, (n, a, b, c) in enumerate([(0, 1, 2, 3), (1, 0x1111111111111111, 0x2222222222222222, 0x3333333333333333), (2048, 5, 6, 7),
                                  (2049, 0xAAAAAAAAAAAAAAAA, 0x5555555555555555, M64), (4096, 0, 0, 0), (-8 & M64, 9, 8, 7)]):
    add(Scenario(name="memory.fill_pattern_blocks.%d" % i, function=0x5850, args=(FILL, (FILL + n) & M64, a, b, c), ram=RAM, ret_bits=0,
                 init=[(FILL, bytes(range(256)) * 24)], out=[(FILL, 6144)],
                 note="whole 2048-byte blocks from the start while a block starts below the end; the doublewords the middle runs skip stay as they were"))

# ---- 0x62c8: the symbol table search
TABLE = BUF + 0x1000
REC = BUF + 0x2000
BASE_ARG = 0x1234000


def table(addrs):
    return b"".join(dword(a) + word(0x100 + i) + word(0x200 + i) for i, a in enumerate(addrs))


for i, (addrs, key) in enumerate([
        ([0x1000], 0x1000), ([0x1000], 0x1000 + 8192), ([0x1000], 0x1000 + 8193), ([0x1000], 0xFFF), ([0x1000, 0x2000], 0x2000),
        ([0x1000, 0x2000], 0x1800), ([0x1000, 0x2000, 0x3000], 0x2FFF), ([0x1000, 0x2000, 0x3000], 0x3000 + 8192),
        ([0x1000, 0x2000, 0x3000, 0x4000, 0x5000], 0x4000), ([0x1000, 0x2000, 0x3000, 0x4000, 0x5000], 0x1000),
        ([0x1000, 0x2000, 0x3000, 0x4000, 0x5000], 0x5000 + 100), ([0x1000, 0x2000, 0x3000, 0x4000, 0x5000], 0x500),
        ([0x100 * k for k in range(1, 9)], 0x500), ([0x100 * k for k in range(1, 9)], 0x7FF), ([0x100 * k for k in range(1, 10)], 0x850),
        ([0x100 * k for k in range(1, 18)], 0x1000), ([0x2000 * k for k in range(1, 18)], 0x2000 * 11 + 4),
        ([], 0x1000)]):
    add(Scenario(name="monitor.find_symbol_entry.%d" % i, function=0x62C8, args=(REC, TABLE, BASE_ARG, len(addrs)), ram=RAM,
                 init=[(TABLE, table(addrs)), (REC, dword(0x77) + dword(key) + word(0x55)), (TABLE - 16, dword(0) * 2)],
                 out=[(REC, 24)],
                 stubs={0x3D65C: Stub(ret=lambda m, a: u64(m, a[1] + 16 * a[0]), args=2),
                        0x3D648: Stub(ret=lambda m, a: (u32(m, a[2] + 16 * a[0] + 8) + a[1]) & M64, args=3),
                        0x3D66C: Stub(ret=lambda m, a: u32(m, a[1] + 16 * a[0] + 12), args=2)},
                 note="the last entry at or below the key by bisection, -1 when more than 8192 past it, the record filled from the three accessors"))

# ---- 0x76c4 and 0x7968: memory bank base and size
CONFIGS = (0, 0x1, 0x3_0000_0000, 0x0000_0000_0000_00F1, 0x0000_0000_5555_55F3, 0x0000_0002_0000_F0F3, 0xFFFF_FFFF_FFFF_FFFF,
           0x1234_5678_9ABC_DEF1, 0x0000_0001_1F11_1F13)
OUTB = BUF + 0x3000
for ci, cfg in enumerate(CONFIGS):
    for bank in range(8):
        nasid = (ci * 3 + bank) % 5
        reg = 0x9200_0000_01F8_0008 + (nasid << 33)
        for pi, (b, s) in enumerate(((OUTB, OUTB + 8), (0, OUTB + 8), (OUTB, 0), (0, 0))):
            if pi and bank % 3:
                continue
            add(Scenario(name="memory.bank_base_and_size.%d.%d.%d" % (ci, bank, pi), function=0x76C4, args=(nasid, bank, b, s), ram=RAM, dev={reg: cfg},
                         out=[(OUTB, 16)], ret_bits=0, note="base from the node window, bank number and configuration bits 33:32, size from the byte of the pair"))
add(Scenario(name="memory.bank_base_and_size.neg", function=0x76C4, args=(2, M64 - 1, OUTB, OUTB + 8), ram=RAM, dev={0x9200_0000_01F8_0008 + (2 << 33): 0x0000_0001_0F0F_0F0F},
             out=[(OUTB, 16)], ret_bits=0, note="a negative bank number: the pair index and the base xor use the sign-extended value"))


def bank_stub(base, size):
    def f(m, a):
        m.model.write(a[2], dword(base))
        m.model.write(a[3], dword(size))
        return 0
    return f


for i, (base, size, addr) in enumerate([
        (0x1000, 0x2000, 0x1000), (0x1000, 0x2000, 0x1001), (0x1000, 0x2000, 0x2FFF), (0x1000, 0x2000, 0x3000), (0x1000, 0x2000, 0xFFF),
        (0, 0, 5), (0x4000_0000, 0x200_0000, 0x4000_0100), (M64 - 5, 0x10, M64 - 2), (M64 - 5, 0x10, M64 - 5), (0x2_0000_0000, 0x1000, 0x2_0000_0800),
        (0x4000_0000, 0x2000, (3 << 33) | (5 << 30) | 0x4000_0100)]):
    add(Scenario(name="memory.address_in_bank.%d" % i, function=0x7968, args=(addr,), ram=RAM,
                 stubs={0x76C4: Stub(ret=bank_stub(base, size), args=4, view=view(2))},
                 note="1 only strictly above the base and below base plus size; the node and bank bits passed on"))

# ---- the IOC3 keyboard and mouse port
IOC3 = 0x9200_0000_0080_0000
CSR, KRD, MRD, KWD, MWD = IOC3 + 156, IOC3 + 160, IOC3 + 164, IOC3 + 168, IOC3 + 172
DELAY = {0x6B79C: Stub(ret=0, args=1)}

for i, (mouse, st) in enumerate([(0, [0]), (1, [0]), (0, [1, 0]), (1, [2, 2, 0]), (0, [2]), (1, [1]), (0, [1] * 30), (1, [2] * 30), (1, [3] * 18 + [0]),
                                 (0, [1] * 19 + [0]), (0, [1] * 20 + [0]), (5, [2, 0]), (M64, [1, 1, 0])]):
    add(Scenario(name="ioc3.wait_write_ready.%d" % i, function=0x677C, args=(IOC3, mouse), dev={CSR: st}, stubs=dict(DELAY), ret_bits=0,
                 note="twenty reads of the control word at most, 10 ms apart, until the device's write-pending bit clears"))

READS = [0, 0x80000041, 0x1FFFFFFF, 0xE0000000, 0x20000001, 0x40000000, 0xFFFFFFFF, 1 << 31, 0xA000_00FC]
for i, v in enumerate(READS):
    for mouse in (0, 1, 7):
        add(Scenario(name="ioc3.read_data.%d.%d" % (i, mouse), function=0x695C, args=(IOC3, mouse), dev={KRD: v, MRD: v ^ 0x1234}, note="the keyboard or mouse read word, sign-extended"))

for i, (mouse, val, reads) in enumerate([
        (0, 0xED, [0x80000000]), (1, 0xFA, [0x20000000]), (0, 0x12345678, [0, 0, 0xE0000000]), (1, 0xFFFFFFFF, [0] * 19 + [0x40000000]),
        (0, 5, [0] * 25), (1, 6, [1, 2, 4, 8, 0x10000000, 0x80000000]), (0, 0x1_0000_0001, [0xFFFFFFFF]), (3, 7, [0x20000000])]):
    add(Scenario(name="ioc3.send_byte.%d" % i, function=0x6978, args=(IOC3, mouse, val), dev={KRD: reads, MRD: reads}, stubs={**DELAY, 0x677C: Stub(ret=0, args=2)},
                 note="waits for the port, writes the byte to the device's write word, polls its read word for a valid bit up to twenty times"))

word_cases = []
for byte in (0xFA, 0xFC, 0xAA, 0, 0x11):
    for sh, vbit, ebit in ((16, 0x80000000, 0x04000000), (8, 0x40000000, 0x02000000), (0, 0x20000000, 0x01000000)):
        word_cases += [(byte, sx32(vbit | (byte << sh))), (byte, sx32(vbit | ebit | (byte << sh))), (byte, sx32(byte << sh)), (byte, sx32(vbit | ((byte ^ 1) << sh)))]
word_cases += [(0xFA, 0), (0xFA, M64), (0xFA, 0x80FA0000), (0xFC, 0xE0FC0000 | 0xAA), (0xAA, sx32(0xA0AA00AA)), (0xAA, sx32(0xA1AA00AA)), (0x100, 0x80000000), (0xFA | (1 << 32), 0x80FA0000)]
for i, (code, w) in enumerate(word_cases):
    add(Scenario(name="ioc3.byte_matches.%d" % i, function=0x68C8, args=(code, w), note="the table of three byte positions: valid bit set, error bit clear, field equal"))

# 0x67e0: the LED test: 0xed then 2, 4, 1 and 0, five times, each acknowledged
for i, fail in enumerate([None, 0, 1, 2, 4, 5, 6, 12, 24, 25, 100]):
    acks = [1] * 25 if fail is None else [1] * fail + [0]
    for mouse in (0, 1):
        add(Scenario(name="ioc3.test_leds.%d.%d" % (i, mouse), function=0x67E0, args=(IOC3, mouse),
                     stubs={0x6978: Stub(ret=lambda m, a: 0x80000000 | a[2], args=3), 0x68C8: Stub(ret=acks, args=2), **DELAY},
                     note="the command byte and four data bytes five times, ending at the first one not acknowledged"))


def judge(fail, ok):
    """0x68c8: 1 for 0xfc when the word is in `fail`, for 0xaa when it is in `ok`."""
    def f(m, a):
        return 1 if (a[0] == 252 and a[1] in fail) or (a[0] == 170 and a[1] in ok) else 0
    return f


# The texts have no conversions: the registers after the format are leftovers, so only the format is logged.
PRINT = {0x680CC: Stub(ret=0, args=1), 0xC2B4: Stub(ret=0, args=2), 0xC2D0: Stub(ret=0, args=3), **DELAY}
SELF_TESTS = [
    ("pass_first", [0xAA], 0), ("fail_first", [0xFC], 0), ("wait_then_pass", [0x11] * 5 + [0xAA], 0), ("wait_then_fail", [0x11] * 7 + [0xFC], 0),
    ("timeout_on_last", [0x11] * 20 + [0xAA], 0), ("never_answers", [0x11], 0), ("never_answers_negative", [sx32(0x80000011)], 0),
    ("pass_twentieth", [0x11] * 19 + [0xAA], 0), ("fail_twentieth", [0x11] * 20 + [0xFC], 0), ("fail_twenty_first", [0x11] * 21 + [0xFC], 0)]
for pi, (tag, reads, _) in enumerate(SELF_TESTS):
    for verbose in (0, 1, 2, 3):
        for mouse in (0, 1):
            add(Scenario(name="ioc3.test_mouse.%s.%d.%d" % (tag, verbose, mouse), function=0xBDD4, args=(IOC3, mouse, verbose),
                         stubs={0x695C: Stub(ret=reads, args=2), 0x68C8: Stub(ret=judge({0xFC}, {0xAA}), args=2), **PRINT},
                         note="flush, reset, then up to 21 reads until fail or pass; the timeout text only when the counter reads zero"))
            for led in (0, 1):
                add(Scenario(name="ioc3.test_keyboard.%s.%d.%d.%d" % (tag, verbose, mouse, led), function=0xBF10, args=(IOC3, mouse, verbose),
                             stubs={0x695C: Stub(ret=reads, args=2), 0x68C8: Stub(ret=judge({0xFC}, {0xAA}), args=2), 0x67E0: Stub(ret=led, args=2), **PRINT},
                             note="as the mouse's, then the LED test when the self-test passes"))

# ---- 0xa28c: the board model name
REC2 = BUF + 0x4000
BUF2 = BUF + 0x5000
SUB = BUF + 0x6000
SUBV = dict(zip((80, 92, 136, 144), (0x11111111, 0x92929292, 0x88888888, 0x80000090)))
SUB_INIT = b"".join(word(SUBV.get(o, 0)) if o in SUBV else b"\0\0\0\0" for o in range(0, 160, 4))


def sub_stub(has):
    return lambda m, a: SUB if has else 0


def reply(seq):
    return Stub(ret=seq, args=4, view=lambda m, a: norm(m, (a[0], a[1], a[2], a[3])))


for i, (kind, has, seq) in enumerate([
        (0x10, 1, [0]), (0x10, 1, [1, 0]), (0x10, 1, [1, 1, 0]), (0x10, 1, [1, 1, 1, 0]), (0x10, 1, [1, 1, 1, 1, 0]), (0x10, 1, [1, 1, 1, 1, 1, 0]),
        (0x10, 1, [1, 1, 1, 1, 1, 1]), (0x10, 0, [0]), (0x20, 1, [0]), (0x20, 1, [1]), (0x20, 0, [0]), (0x30, 1, [0]), (0x30, 1, [1]), (0x30, 0, [0]),
        (0x50, 1, [0]), (0x50, 1, [1]), (0x50, 0, [0]), (0x00, 1, [0]), (0x40, 1, [0]), (0x60, 1, [1]), (0x15, 1, [1, 0]), (0x2F, 1, [0]), (0xF0, 1, [0])]):
    add(Scenario(name="klconfig.read_board_model_name.%d" % i, function=0xA28C, args=(REC2, BUF2), ram=RAM,
                 init=[(REC2, b"\0" * 5 + bytes([kind | (i & 3)])), (BUF2, b"xyz\0"), (SUB, SUB_INIT)], out=[(BUF2, 8)],
                 stubs={0x675C8: Stub(ret=0, args=2), 0x5F778: Stub(ret=sub_stub(has), args=2), 0x6DAC: reply(seq)},
                 note="the buffer emptied, the sub-record for the kind and the name looked up: six names for a node board, the text itself for the others"))
for i, (r, b) in enumerate(((0, BUF2), (REC2, 0), (0, 0))):
    add(Scenario(name="klconfig.read_board_model_name.null.%d" % i, function=0xA28C, args=(r, b), ram=RAM,
                 stubs={0x675C8: Stub(ret=0, args=2), 0x5F778: Stub(ret=SUB, args=2), 0x6DAC: Stub(ret=0, args=4)}, note="a null record or buffer is 1 with nothing called"))
