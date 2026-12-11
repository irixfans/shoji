"""Package boot-1 of the IP35 PROM rebuild: the boot routines in ip35/prom/src/boot.rs.

The two TLB entry routines are SGI's instructions and retire the same count; the others are Rust and retire fewer.
Callees are stubs, except the copy that 0x1e034 hands the configuration record to.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

KSEG1 = 0xFFFFFFFFBFC00000
POOL = 0xC000_0000_1FC7_6FA8
POOL_LOW = 0xC000_0000_1FC6_EFA8


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def add_same(scn):
    scn.same_count = True
    ALL.append(scn)
    return scn


# ---- 0x5ce0, 0x5d5c: a TLB entry for the flash window, written from the uncached alias
for fn, tag in ((0x5CE0, "61"), (0x5D5C, "60")):
    add_same(Scenario(name="boot1.map_flash_tlb_entry_%s" % tag, function=fn, ret_bits=0, budget=1000, stubs={0x5B30: Stub(ret=0, args=5)},
                      note="a jump through the uncached alias, one TLB entry write with this entry's index and words, a return through the mapped alias"))

# ---- 0x144b8: wait for the console object to have a key
OBJ = BUF + 0x2000
CHECK = KSEG1 + 0x300000
READ = KSEG1 + 0x300010


def key_wait(name, timeout, times, checks, led_word=0x1F, read=0x61, note=""):
    add(Scenario(name="boot1.poll_object_until_ready." + name, function=0x144B8, args=(timeout,), ram=RAM,
                 init=[(OBJ + 8, dword(CHECK)), (OBJ + 16, dword(READ)), (OBJ + 56, word(led_word))],
                 stubs={0x3A38: Stub(ret=OBJ, args=0), 0x64F48: Stub(ret=0, args=0), 0x6B73C: Stub(ret=times, args=0), 0x6B54C: Stub(ret=0, args=1),
                        0x300000: Stub(ret=checks, args=0, name="check"), 0x300010: Stub(ret=read, args=0, name="read")},
                 note=note or "the check polled until it passes, the LED set to 128 and flipped every million ticks, 255 before the read"))


key_wait("ready_first", 0, [10, 10, 10], [1])
key_wait("ready_later", 0, [10, 10] + [20] * 6, [0, 0, 0, 5])
key_wait("wide_result", 0, [10, 10, 30], [1 << 32], read=1 << 40)
key_wait("negative_result", 0, [10, 10, 30], [M64], read=M64)
key_wait("led_flip", 0, [0, 0, 5, 999_999, 1_000_000, 1_000_001, 2_000_100, 2_000_101, 2_500_000, 3_000_200], [0] * 12 + [1], led_word=0x1F)
key_wait("led_flip_negative", 0, [0, 0, 1_000_000, 1_000_001, 2_000_001, 2_000_002, 3_000_005], [0, 0, 0, 0, 1], led_word=0x80000001)
key_wait("led_flip_high_half", 0, [0, 0, 1_500_000, 3_500_000, 3_500_001], [0, 1], led_word=0x1_0000_0003)
key_wait("timeout_first", 100, [0, 0, 100], [0], note="the deadline reached before the first check gives -1")
key_wait("timeout_after_checks", 1000, [5, 6, 7, 8, 900, 1005], [0, 0, 0, 0, 1], note="the check passes while the clock is inside the deadline")
key_wait("timeout_while_waiting", 50, [0, 0, 10, 20, 49, 50, 51], [0] * 8, note="the check polled until the clock reaches the deadline, then -1")
key_wait("timeout_with_flip", 5_000_000, [0, 0, 1_000_000, 1_000_001, 5_000_000, 6_000_000], [0, 0], note="a flip due as the deadline passes: the deadline wins")
key_wait("timeout_vs_flip", 1_200_000, [0, 0, 1_000_000, 1_100_000, 1_200_000], [0], note="at the flip time the deadline is not yet reached: the LED flips")
key_wait("clock_wraps", 0, [M64 - 5, M64 - 5, M64 - 4, M64 - 3, 3], [0, 0, 0, 1], note="the clock compared unsigned: the next flip time wraps past zero")
key_wait("deadline_wraps", M64 - 2, [10, 11, 12, 13], [0, 0, 1], note="a deadline that wraps to below the start is compared unsigned")
key_wait("high_clock", 7, [1 << 63, (1 << 63) + 1, (1 << 63) + 3, (1 << 63) + 9], [0, 0, 0, 0, 0], note="a clock with the top bit set compared unsigned against the deadline")

# ---- 0x18430, 0x43c78, 0x59a84, 0x24ed0
for i, v in enumerate((0, 1, M64, 1 << 40, 0x7FFFFFFF)):
    add(Scenario(name="boot1.pass_table_span_wrapper.%d" % i, function=0x18430, stubs={0x59A84: Stub(ret=v, args=0)}, note="0x59a84's result returned"))
    add(Scenario(name="boot1.read_console_key.%d" % i, function=0x43C78, stubs={0x144B8: Stub(ret=v, args=1)}, note="0x144b8 with a timeout of 0, its result returned"))
    add(Scenario(name="boot1.call_with_scratch_buffer.%d" % i, function=0x24ED0, args=(0x11 + i, 0x2200 + i, M64 - i), ram=RAM,
                 stubs={0x24CC8: Stub(ret=v, args=5, view=lambda m, a: (a[0], a[1], a[2], a[4]))},
                 note="the three arguments and a 1 handed on (the fourth is the caller's own scratch buffer), the result returned"))
    tbl = BUF + 0x4000 + 0x100 * i
    add(Scenario(name="boot1.pass_table_span.%d" % i, function=0x59A84, ram=RAM, regs={"gp": GP}, init=[(GP - 28888, dword(tbl))],
                 stubs={0x46268: Stub(ret=v, args=2)}, note="the table's start plus 22480 and plus 22520 handed on, the result returned"))
add(Scenario(name="boot1.pass_table_span.wide", function=0x59A84, ram=RAM, regs={"gp": GP}, init=[(GP - 28888, dword(0xFFFFFFFF_FFFFF000))],
             stubs={0x46268: Stub(ret=3, args=2)}, note="the additions wrap in 64 bits"))

# ---- 0x1df78: the speeds and the Config word of a record
SUMMARY = {POOL + 10256: 2, POOL + 10280: 2, POOL + 10304: 3}


def print_view(table):
    return lambda m, a: a[:table.get(a[0], 3)]


for i, (c16, c24, w) in enumerate([(0, 0, 0), (1_000_000, 2_000_000, 0x12345678), (999_999, 1_000_001, 0x80000001), (400_000_000, 200_000_000, 0xFFFFFFFF),
                                   (M64, 1 << 63, 0x7FFFFFFF), (1 << 40, 123_456_789_012, 0x00008000), (3_999_999, 5_000_000, 0x80000000)]):
    add(Scenario(name="boot1.print_config_summary.%d" % i, function=0x1DF78, args=(BUF + 0x300,), ram=RAM, ret_bits=0,
                 init=[(BUF + 0x304, word(w)), (BUF + 0x310, dword(c16)), (BUF + 0x318, dword(c24))],
                 stubs={0x680CC: Stub(ret=0, args=3, view=print_view(SUMMARY)), 0x1DC74: Stub(ret=0, args=2)},
                 note="the two quotients by a million, the Config word as a signed value in the text and unsigned in the clock fields call"))

# ---- 0x1e034: where the configuration values came from
CONFIG_TEXT = {POOL + 10336: 1, POOL + 10384: 3, POOL + 10304: 3, POOL + 10440: 1, POOL + 10496: 1, POOL + 10552: 1}
CPU_NUM = 0x9200000001000020


def record_view(m, a):
    return (bytes(m.model.read(a[0], 80)),)


def id_view(m, a):
    return (a[0], bytes(m.model.read(a[1], 80)))


for i, (flags, via_flag, node, local, eeprom, psc, cpu) in enumerate([
        (0, 0, 5, 5, 1, 0, 0), (0, 0, 5, 5, 0, 1, 1), (0, 0, 5, 5, 0, 0, 2), (0, 0, 9, 5, 1, 0, 0), (0, 0, 9, 5, 0, 1, 3), (0, 0, 9, 5, 0, 0, 0),
        (1, 1, 0x12, 0x12, 1, 0, 1), (1, 1, 0x12, 4, 0, 1, 2), (3, 1, 0x12, 4, 0, 0, 0), (0xFE, 0, 0x7F, 0x7F, 0, 1, 25), (1, 1, 0x8000, 0x8000, 1, 0, 0),
        (0, 0, 0x18001, 3, 0, 1, 0), (0, 0, 0, 0, 1, 1, 1), (0, 0, 0x3FF, 0x3FF, 1 << 33, 0, 3)]):
    src = 0x9000000038000060 + ((node & M64) << 33)
    src &= M64
    rec = bytes((i * 31 + k * 7 + 1) & 0xFF for k in range(80))
    add(Scenario(name="boot1.load_config_values.%d" % i, function=0x1E034, args=(0xDEAD, flags), ret_bits=0,
                 ram=RAM + [(src & ~0xFFF, (src & ~0xFFF) + 0x2000)], init=[(src, rec)], dev={CPU_NUM: cpu}, dev_default=lambda m, a, w: 0,
                 real=(0x64BE8,),
                 stubs={0x3D28C: Stub(ret=node, args=1), 0x6B5D0: Stub(ret=[local] * 3 if flags & 1 else [node, local, local], args=0), 0x680CC: Stub(ret=0, args=3, view=print_view(CONFIG_TEXT)),
                        0x1DF78: Stub(ret=0, args=1, view=record_view), 0x3C40: Stub(ret=0x1234_5678 + i, args=1), 0x1DC74: Stub(ret=0, args=2),
                        0x1F4DC: Stub(ret=eeprom, args=2, view=id_view), 0x1F3A0: Stub(ret=psc, args=2, view=id_view)},
                 note="the node from 0x3d28c (flag set) or 0x6b5d0, its 80-byte record copied; a local node reports its processor and Config; the EEPROM, the controller or neither named"))

# ---- 0x30434: the paging prompt
KEYS = list(range(-3, 140)) + [255, 256, 257, 0x100000020, 0x100000063, 1 << 63, M64 - 31, M64]
for k in KEYS:
    add(Scenario(name="boot1.prompt_more_output.key%d" % k if k >= 0 else "boot1.prompt_more_output.neg%d" % -k, function=0x30434,
                 stubs={0x680CC: Stub(ret=0, args=1), 0x43C78: Stub(ret=[k & M64, 32], args=0), 0x3C9AC: Stub(ret=0, args=1)},
                 note="the key read until one answers: space 0, newline or return 0x7ffffffe, Ctrl-C, Q or q 0x7fffffff, C or c 0xffffffff80000001; then the prompt blanked"))
add(Scenario(name="boot1.prompt_more_output.many", function=0x30434, stubs={0x680CC: Stub(ret=0, args=1), 0x43C78: Stub(ret=[1, 2, 9, 11, 12, 14, 31, 33, 66, 68, 80, 82, 98, 100, 112, 114, 255, 13], args=0),
                                                                           0x3C9AC: Stub(ret=0, args=1)}, note="keys that do not answer are read past"))

# ---- 0x33b10: a processor enabled or disabled, for now or for good
TEXTS = {POOL_LOW + 11248: 5}


def formatted(m, a):
    """The formatter's stand-in leaves what it was given in the buffer, so the call that takes the buffer can show it."""
    m.model.write(a[0], struct.pack(">QQ", a[1], a[2]) + bytes(48))
    return 0


def buffer_view(m, a):
    def tag(p):
        return bytes(m.model.read(p, 16)) if p else 0
    return (a[0], a[1], tag(a[2]), tag(a[3]), a[4], a[5])


for i, (nasid, cpu, enable, temporary) in enumerate([(n, c, e, t) for t in (0, 1) for e in (0, 1) for n, c in ((0, 0), (5, 1), (0x7F, 2), (3, 3), (9, 4), (0x1234, 7), (2, M64), (1, 0x12345))]):
    off = 80 + 8 * (cpu & 1) + (0x200000 if cpu & 2 else 0)
    target = (0x9200000001800000 + (nasid << 33) + off) & M64
    add(Scenario(name="boot1.set_cpu_enable.%d" % i, function=0x33B10, args=(nasid, cpu, enable, temporary), ram=RAM, dev_default=lambda m, a, w: 0,
                 dev={target: 0x5A5A},
                 stubs={0x680CC: Stub(ret=0, args=5, view=print_view(TEXTS)), 0x675F4: Stub(ret=formatted, args=3, view=lambda m, a: a[1:3]),
                        0x64300: Stub(ret=[0x1234, M64, 7], args=6, view=buffer_view)},
                 note="the report text; a temporary disable stores 0 in the processor's word of the node, a temporary enable gives -1, a permanent change sets or removes DisableA to DisableD"))
