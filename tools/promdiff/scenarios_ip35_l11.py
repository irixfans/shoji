"""Package l1-1 of the IP35 PROM rebuild: the system controller routines in ip35/prom/src/l1.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs, except the string and copy routines that 0x438c8 is checked against end to end.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, mix, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


TBL = BUF + 0x1000
RING1 = BUF + 0x2000
RING2 = BUF + 0x3000
REC = BUF + 0x4000
OUT = BUF + 0x5000
TEXT = BUF + 0x6000
PTR = BUF + 0x7000
PTR_VALUE = 0xFFFFFFFF80ABCDEF

# ---- 0xd88c, 0xd8e8: wait for the entry, then take a byte
for i, entries in enumerate(([0, 0, 0xFFFFFFFF80001234], [5], [0, 7], [M64 - 4], [1 << 63], [0, 0, 0, 1])):
    add(Scenario(name="l1.wait_console_byte.%d" % i, function=0xD88C, args=(TBL + i,),
                 stubs={0xD9DC: Stub(ret=entries, args=1), 0xD90C: Stub(ret=0x41 + i, args=1)},
                 note="0xd9dc polled until it gives a non-zero entry; an address entry takes a byte through 0xd90c, anything else is returned"))
    add(Scenario(name="l1.wait_console_byte_current.%d" % i, function=0xD8E8,
                 stubs={0x3AD4: Stub(ret=TBL + 8 * i, args=0), 0xD88C: Stub(ret=0x88 + i, args=1)},
                 note="0xd88c on the table $f5 holds"))
    add(Scenario(name="l1.take_console_byte_current.%d" % i, function=0xD9B8,
                 stubs={0x3AD4: Stub(ret=TBL + 8 * i, args=0), 0xD90C: Stub(ret=0x99 + i, args=1)},
                 note="0xd90c on the table $f5 holds"))


# ---- 0xd90c: a byte from the table's own ring, else from the running processor's slot
def ring(w, r):
    return bytes((i * 7 + 3) & 0xFF for i in range(128)) + word(w) + word(r)


for i, (flag, w1, r1, w2, r2, cpu) in enumerate([
        (1, 5, 3, 0, 0, 0), (1, 4, 3, 0, 0, 0), (1, 0, 127, 0, 0, 0), (1, 9, 9, 7, 2, 0), (1, 9, 9, 3, 2, 1),
        (0, 5, 3, 8, 8, 2), (0, 5, 3, 6, 0, 3), (0, 5, 3, 1, 0, 1), (1, 127, 126, 0, 0, 0), (0, 0, 0, 0, 127, 2)]):
    add(Scenario(name="l1.take_console_byte.%d" % i, function=0xD90C, args=(TBL,), ram=RAM,
                 init=[(TBL + 320, word(flag)), (TBL + 432, word(0x55)), (TBL + 440, dword(RING1)), (RING1, ring(w1, r1)),
                       (TBL + 336 + 24 * cpu, word(0x66)), (TBL + 344 + 24 * cpu, dword(RING2)), (RING2, ring(w2, r2))],
                 out=[(TBL + 320, 0x100), (RING1, 136), (RING2, 136)], stubs={0xF2E8: Stub(ret=cpu, args=0)},
                 note="the byte at the read index, the index moved on, and the ready word cleared when that empties the ring; -1 for an empty slot ring"))

# ---- 0xeefc
for i, us in enumerate((10, 0, 1 << 40, M64)):
    add(Scenario(name="l1.wait_microseconds.%d" % i, function=0xEEFC, args=(us,), ret_bits=0, stubs={0x6B79C: Stub(ret=0, args=1)},
                 note="the argument handed to the timer wait"))

# ---- 0xef18 and 0xf160: the UART set-up, through the checked accessors and directly
BAUDS = (9600, 115200, 38400, 1, 0x0800_0000, (1 << 40) + 9600, 3_000_000)


def reader(statuses, fail_at=None):
    def f(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n == fail_at:
            return 5
        m.model.write(a[4], dword(statuses[min(n, len(statuses) - 1)]))
        return 0
    return f


CHECKED_CASES = [
    ([0x40], None, [100]), ([0x00, 0x00, 0x40], None, [100, 200, 300, 400, 500]), ([0x01], None, [100, 200, 2_000_100]),
    ([0xFFFFFFFFFFFFFFBF], None, [100, 200, 300, 2_000_000]), ([0x00], None, [100, 200, 1_000_101]), ([0x40], 0, [100]), ([0x00, 0x00], 1, [100, 200]),
]
for i, (statuses, fail_at, times) in enumerate(CHECKED_CASES):
    add(Scenario(name="l1.init_uart_checked.status.%d" % i, function=0xEF18, args=(REC, BAUDS[i % len(BAUDS)]), ram=RAM,
                 init=[(REC, half(i * 3)), (REC + 8, dword(0x9100000012340000 + i))],
                 stubs={0x6B73C: Stub(ret=times, args=0), 0x1663C: Stub(ret=reader(statuses, fail_at), args=5, view=lambda m, a: a[:4]),
                        0x163A4: Stub(ret=0, args=5), 0xEEFC: Stub(ret=0, args=1)},
                 note="the line status polled for bit 6 for a second (counter in microseconds), then the register writes"))
for k in range(8):
    add(Scenario(name="l1.init_uart_checked.write_fails.%d" % k, function=0xEF18, args=(REC, BAUDS[k % len(BAUDS)]), ram=RAM,
                 init=[(REC, half(0xFFFE + k)), (REC + 8, dword(0x9100000012340000 + k))],
                 stubs={0x6B73C: Stub(ret=[50], args=0), 0x1663C: Stub(ret=reader([0x40]), args=5, view=lambda m, a: a[:4]),
                        0x163A4: Stub(ret=[0] * k + [1], args=5), 0xEEFC: Stub(ret=0, args=1)},
                 note="the k-th register write failing ends the set-up with -4"))
for j, baud in enumerate(BAUDS):
    add(Scenario(name="l1.init_uart_checked.baud.%d" % j, function=0xEF18, args=(REC, baud), ram=RAM,
                 init=[(REC, half(1)), (REC + 8, dword(0x91000000AAAA0000))],
                 stubs={0x6B73C: Stub(ret=[7], args=0), 0x1663C: Stub(ret=reader([0x40]), args=5, view=lambda m, a: a[:4]),
                        0x163A4: Stub(ret=0, args=5), 0xEEFC: Stub(ret=0, args=1)},
                 note="the divisor is 12,000,000 over sixteen times the baud rate in 32-bit signed arithmetic; its two bytes are written"))

for i, (lsr, times, uid) in enumerate([([0x40], [10], 0), ([0, 0x40], [10, 20, 30], 1), ([0, 0, 0], [10, 20, 30, 100_020], 0x7F),
                                       ([0x3F, 0x00, 0xFFFFFFFFFFFFFFC0], [10, 20, 30, 40, 50], 5), ([0], [10, 100_011], 2)]):
    base = 0x9000000030000080 + (uid << 33)
    add(Scenario(name="l1.init_uart_direct.%d" % i, function=0xF160, args=(REC, BAUDS[i % len(BAUDS)]), ram=RAM, ret_bits=0,
                 init=[(REC, half(uid))], dev={base | 0x28: lsr}, dev_default=lambda m, a, w: 0,
                 stubs={0x6B73C: Stub(ret=times, args=0), 0xEEFC: Stub(ret=0, args=1)},
                 note="line status bit 6 polled for 100 ms, then the divisor, line control, modem control, interrupt enable and FIFO writes"))
for j, baud in enumerate(BAUDS):
    add(Scenario(name="l1.init_uart_direct.baud.%d" % j, function=0xF160, args=(REC, baud), ram=RAM, ret_bits=0,
                 init=[(REC, half(3))], dev={0x9000000030000080 + (3 << 33) + 0x28: [0x40]}, dev_default=lambda m, a, w: 0,
                 stubs={0x6B73C: Stub(ret=[1], args=0), 0xEEFC: Stub(ret=0, args=1)},
                 note="the divisor's two bytes at the data and interrupt-enable registers"))

# ---- 0x1ae60
POOL = 0xC000_0000_1FC7_6FA8


def print_view(m, a):
    """The text pointer and the arguments it takes; SGI's call leaves a stale value in the registers a text without conversions does not read."""
    n = {POOL + 11368: 1, POOL + 5072: 1, POOL + 5152: 1, POOL + 11312: 2, POOL + 5096: 2}.get(a[0], 3)
    return a[:n]


for i, (flag, code) in enumerate([(1, 5), (0, 0), (0, 5), (0, 0x12345), (0, 0x18000), (0, 0x7FFFFFFF), (0, M64), (0, M64 - 6), (1 << 40, M64), (M64, 0)]):
    add(Scenario(name="l1.report_revision_code.%d" % i, function=0x1AE60, args=(0x77, flag), ret_bits=0,
                 stubs={0x3AD4: Stub(ret=0xABC000 + i, args=0), 0x68724: Stub(ret=code, args=1), 0x680CC: Stub(ret=0, args=3, view=print_view)},
                 note="one text for a set flag; else the revision code as text with its low halfword, or the error"))

# ---- 0x29450, 0x29474
for i, r in enumerate((0, 5, M64, 0x7FFFFFFF, 1 << 63, M64 - 8)):
    add(Scenario(name="l1.revision_readable.%d" % i, function=0x29450, args=(0x4000 + i,),
                 stubs={0x293F4: Stub(ret=r, args=2, view=lambda m, a: (a[0],))},
                 note="1 unless 0x293f4 gave a negative answer"))
    add(Scenario(name="l1.revision_readable_current.%d" % i, function=0x29474,
                 stubs={0x3AD4: Stub(ret=0x4100 + i, args=0), 0x29450: Stub(ret=i & 1, args=1)}, note="0x29450 on the node $f5 holds"))

# ---- 0x35af0
for i, r in enumerate((0, 3, M64, 0x1234, 1 << 40)):
    add(Scenario(name="l1.print_table_status.%d" % i, function=0x35AF0, ret_bits=0,
                 stubs={0x3AD4: Stub(ret=0x4100 + i, args=0), 0x62CA4: Stub(ret=r, args=1), 0x680CC: Stub(ret=0, args=2, view=print_view)},
                 note="heading, an error text only for a non-zero answer, then the closing text"))

# ---- 0x438c8: the string routines run for real, so the spliced string is the check
for i, (base, off, n, s) in enumerate([(b"0123456789ABCDEF", 4, 3, b"xy"), (b"0123456789ABCDEF", 0, 0, b"HELLO"), (b"0123456789ABCDEF", 16, 0, b"tail"),
                                       (b"0123456789ABCDEF", 2, 14, b""), (b"0123456789ABCDEF", 8, 2, b"a-much-longer-replacement-text-than-the-gap-it-fills"),
                                       (b"", 0, 0, b"only"), (b"abc", 1, 1, b"")]):
    add(Scenario(name="l1.splice_string.%d" % i, function=0x438C8, args=(TEXT + 3, off, n, TEXT + 0x400), ram=RAM,
                 init=[(TEXT, b"\xAA" * 3 + base + b"\0" + b"\xAA" * 0xF0), (TEXT + 0x400, s + b"\0")], out=[(TEXT, 0x100)],
                 real=(0x675A0, 0x64BE8), note="the tail moved to make room, the new text copied in, the base returned"))

# ---- 0x43b78
for i, v in enumerate((PTR_VALUE, 0, M64)):
    add(Scenario(name="l1.read_f3_record_word.%d" % i, function=0x43B78, ram=RAM, init=[(PTR + 64, dword(v))],
                 stubs={0x3A38: Stub(ret=PTR, args=0)}, note="the doubleword at +64 of the record 0x3a38 gives"))

# ---- 0x43b98: a read-modify-write of one register word, stored four times
TB = 0x9000000000100000
MASKS = {-32096: 0xFFFF_FFFF_0000_0000, -32088: 0x0000_FFFF_0000_0000, -32080: 0xFFFF_FFFF_FFFF_00FF, -32200: 0x9000_0000_3000_0000}
r = random.Random(4398)
for i in range(32):
    addr = r.getrandbits(64) if i % 3 else (r.randrange(128) << 33) | (r.getrandbits(30) << 3)
    flags = r.getrandbits(6) if i % 4 else (i * 7) & 0x3F
    value = r.getrandbits(64) if i % 2 else r.getrandbits(16)
    node = (addr >> 33) & 0x7F
    mode = (i // 2) & 1
    gp_init = [(GP - 32272, dword(TB))] + [(GP + k, dword(v)) for k, v in MASKS.items() if k != -32200] + [(GP - 32200, dword(MASKS[-32200]))]
    add(Scenario(name="l1.write_masked_register_quad.%d" % i, function=0x43B98, args=(addr, flags, value), ram=RAM, ret_bits=0, regs={"gp": GP},
                 init=gp_init, dev={((node << 33) + TB) & M64: [mode]}, dev_default=lambda m, a, w, s=i: mix(s, a, w),
                 note="mode word bit 0 and the flags pick the mask and shifts; the register is read once and written at +48, +32, +16 and +0"))

# ---- 0x43c94
TBASE = BUF + 0x100000
ENTRY0 = TBASE + 0xA0000 + 6664
for i, (found_at, ident) in enumerate([(0, 0x11), (11, 0x22), (23, 0x33), (None, 0x44), (7, 0x1FF), (None, 0x1AA), (23, 0), (None, 0x100)]):
    body = bytearray(24 * 24)
    for k in range(24):
        body[24 * k] = (0x70 + k) & 0xFF
    if found_at is not None:
        body[24 * found_at] = ident & 0xFF
    add(Scenario(name="l1.id_in_table.%d" % i, function=0x43C94, args=(ident,), ram=RAM + [(TBASE + 0xA0000, TBASE + 0xA2000)], regs={"gp": GP},
                 init=[(GP - 29000, dword(TBASE)), (ENTRY0, bytes(body))], stubs={0x41B7C: Stub(ret=0, args=2, view=lambda m, a: (a[0],))},
                 note="the byte at +6664 of each 24-byte entry compared with the whole argument; a miss is reported through 0x41b7c"))
