"""Package ip35-monitor-h1 of the IP35 PROM rebuild: leftover monitor routines in ip35/prom/src/monitor.rs (0x5468, 0x54d8,
0x161d0, 0x1b4d8, 0x1b514, 0x2cf10, 0x3a258).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

CODE = 0xC000_0000_1FC0_0000
TEXT = CODE + 0x8A258
R = random.Random(35)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def cstr(m, at):
    return bytes(m.model.read(at, 40)).split(b"\0")[0]


# ---- 0x5468: step over the trapping instruction, reload the parked registers, return from the exception
for i, epc in enumerate((0x1000, 0xFFFF_FFFF_9FC0_1234, 0, 0x7FFF_FFFF_FFFF_0000)):
    add(Scenario(name="monitor_h1.resume_after_trap.%d" % i, function=0x5468, ret_bits=0,
                 regs={"f%d" % n: R.getrandbits(64) for n in range(6, 32)}, cp0={(14, 0): epc},
                 note="EPC moves on by 4 and the registers come from floating-point registers 6 to 25, 27 to 29 and 31"))

# ---- 0x54d8: the breakpoint prompt
WORDS = (0x12345678, 0xFFFF0000, 0x0000FFFF, 0x80000001)
for i, (key, ins) in enumerate(((0x71, WORDS[0]), (0x72, WORDS[1]), (0, WORDS[2]), (0x171, WORDS[3]), (0x51, WORDS[0]), (M64, WORDS[1]))):
    epc = BUF + 0x100 + 8 * i
    add(Scenario(name="monitor_h1.breakpoint_prompt.%d" % i, function=0x54D8, args=(7, 9), ret_bits=0, ram=RAM,
                 init=[(epc, word(ins))], cp0={(14, 0): epc},
                 stubs={0x43988: Stub(args=1, view=lambda m, a: (cstr(m, a[0]),)), 0x3C9E0: Stub(args=1, view=lambda m, a: (a[0] if a[0] < 1 << 20 else a[0] - BUF,)),
                        0x43C78: Stub(ret=key, args=0), 0x5468: Stub(stop=True, args=0), 0x1F64: Stub(stop=True, args=2, view=lambda m, a: (a[0], cstr(m, a[1])))},
                 note="reports the upper half of the word at EPC and EPC, then 'q' goes to 0x1f64 with 242 and a text, any other key to 0x5468"))

# ---- 0x161d0: the first byte that differs
A, B = BUF + 0x200, BUF + 0x400
for i, (n, a, b) in enumerate(((0, b"", b""), (5, b"hello", b"hello"), (5, b"hello", b"jello"), (5, b"hello", b"hellp"), (6, b"ab\x80cd\xff", b"ab\x80cd\x7f"),
                                (3, b"\xff\x01\x02", b"\x7f\x01\x02"), (1, b"x", b"y"))):
    add(Scenario(name="monitor_h1.first_mismatch.%d" % i, function=0x161D0, args=(A, B, n), ram=RAM, init=[(A, a), (B, b)],
                 note="the address of the first differing byte, or -1 when the bytes are equal or there are none"))

# ---- 0x3a258: a store by size
for i, (size, value) in enumerate(((1, 0x1122334455667788), (2, 0x1122334455667788), (4, 0x1122334455667788), (8, 0x1122334455667788),
                                   (0, M64), (3, M64), (16, M64), (0x1_0000_0001, M64), (M64, M64), (8, M64))):
    add(Scenario(name="monitor_h1.store_sized.%d" % i, function=0x3A258, args=(BUF + 0x40, size, value), ret_bits=0, ram=RAM,
                 init=[(BUF + 0x40, b"\xaa" * 16)], out=[(BUF + 0x40, 16)], note="only the sizes 1, 2, 4 and 8 store, with that many bytes"))

# ---- 0x1b4d8 and 0x1b514: the error text routine table
TARGETS = (0x1B538, 0x1B558, 0x1B578, 0x1B598, 0x1B5B8, 0x1B5D8, 0x1B5F8, 0x1B618, 0x1B638, 0x1B658, 0x1B678, 0x1B698, 0x1B6B8, 0x1B6D8, 0x1B6F4)
STUBS = {t: Stub(ret=0x7000 + t, args=0, name="text_%x" % t) for t in TARGETS}
for i, code in enumerate((-125, -124, -120, -119, -114, -113, -104, -100, -126, -99, 0, 7, -1, (1 << 32) - 120, (1 << 32) + 5, 0x7FFFFFFF, 0x80000000)):
    add(Scenario(name="monitor_h1.error_text.%d" % i, function=0x1B4D8, args=(code & M64,), real=(0x1B514,), stubs=STUBS,
                 note="codes -125 to -100 take their table routine (six entries are the default text), any other code the default text"))
add(Scenario(name="monitor_h1.error_text_unknown", function=0x1B514, note="the text address of an error code with no routine of its own"))

# ---- 0x2cf10: invalidate the NVRAM inventory when its checksum holds
for i, (ok, sum_) in enumerate(((1, 0x1234), (1, 0), (2, M64), (1 << 32, 7), (0, 5), (0, 0))):
    add(Scenario(name="monitor_h1.invalidate_nvram_inventory.%d" % i, function=0x2CF10, ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 31512, dword(CODE + 0x76FA8))],
                 stubs={0x2CEA8: Stub(ret=ok, args=0), 0x2CE84: Stub(args=2), 0x2CDE4: Stub(ret=sum_, args=0),
                        0x680CC: Stub(args=1, view=lambda m, a: (a[0] - (CODE + 0x76FA8),))},
                 note="with a passing self test the valid flag is cleared and the new checksum stored, else the 'already invalid' text is printed"))
