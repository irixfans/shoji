"""Package uart-1 of the IP35 PROM rebuild: the UART routines in ip35/prom/src/uart.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Every callee is a stub; its arguments, the device accesses and the return value are what is compared.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

POOL_A = 0xC000_0000_1FC6_EFA8       # the text pool the lui-formed addresses name
UART = 0x9000_0000_1000_0080         # a console UART register block, registers 8 bytes apart
TEXT = BUF + 0x4000
STUB_BASE = BUF + 0x5000


def ptr(off):
    return 0xC000_0000_1FC0_0000 + off


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def text_view(m, a):
    return a[:1]


# ---- 0x294ec: the register block address from the global pointer table
for i, v in enumerate([0x9000_0000_1000_0080, 0, M64, 0x1234_5678_9ABC_DEF0]):
    add(Scenario(name="uart.console_uart_base.%d" % i, function=0x294EC, ram=RAM, regs={"gp": GP}, init=[(GP - 32352, dword(v))],
                 note="the word at gp - 32352 returned whole"))

# ---- 0x5f4c: a text to the console UART a character at a time
for i, (s, fails) in enumerate([(b"hello", None), (b"hello", 2), (b"x", 0), (b"", None), (b"\xff\x80\x01", None), (b"abcdef", 5), (None, None), (None, 3)]):
    ret = [0] * 8 if fails is None else [0] * fails + [M64]
    add(Scenario(name="uart.put_string.%d" % i, function=0x5F4C, args=(TEXT if s is not None else 0,), ram=RAM, regs={"gp": GP},
                 init=([(TEXT, s + b"\0")] if s is not None else []),
                 stubs={0x5E94: Stub(ret=ret, args=1)},
                 note="each byte through 0x5e94 until the zero byte; a negative answer ends it with -1; no text is the default text"))
add(Scenario(name="uart.put_string.nonneg", function=0x5F4C, args=(TEXT,), ram=RAM, init=[(TEXT, b"ab\0")],
             stubs={0x5E94: Stub(ret=[7, 0x8000_0000, 0], args=1)},
             note="any answer that is not negative (a 32-bit value with bit 31 set included) goes on"))

# ---- 0x6024, 0x3cbb4, 0x3cdfc: a character waiting, or an error report
LSR = [0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x08, 0x09, 0x0A, 0x0C, 0x0E, 0x0F, 0x20, 0x60, 0x61, 0xE0, 0xFF, 0x1_00, 0x1_01,
       0xFFFF_FFFF_FFFF_FF00, 0xFFFF_FFFF_FFFF_FF01, 0xFFFF_FFFF_FFFF_FF0C]
for i, v in enumerate(LSR):
    add(Scenario(name="uart.receive_ready.%d" % i, function=0x6024, ram=RAM, dev={UART + 0x28: v}, dev_default=lambda m, a, w: 0,
                 stubs={0x294EC: Stub(ret=UART, args=0), 0x5F4C: Stub(ret=0x55, args=1)},
                 note="line status bit 0 returned when no error bit is set; else the overrun, framing or parity text, tested in that order, and 0"))
for i, v in enumerate(LSR[:18]):
    b = v & 0xFF
    for name, fn, base, put, slots in (
            ("report_uart_errors", 0x3CBB4, 0x3AB0, 0x3CB2C, {-30488: ptr(0x3AB0), -30472: ptr(0x3CB2C)}),
            ("report_uart_errors_b", 0x3CDFC, 0x3A8C, 0x3CD74, {-30432: ptr(0x3A8C), -30424: ptr(0x3CD74)})):
        slots = dict(slots)
        slots[-31376] = POOL_A
        add(Scenario(name="uart.%s.%d" % (name, i), function=fn, ram=RAM, regs={"gp": GP},
                     init=[(GP + k, dword(x)) for k, x in slots.items()] + [(STUB_BASE, b"\xCC" * 5 + bytes([b]) + b"\xCC" * 2)],
                     stubs={base: Stub(ret=STUB_BASE, args=0), put: Stub(ret=0x55, args=1, view=text_view)},
                     note="the byte at +5 of the port's block is its line status: bit 0 when no error bit is set; else the error text through the port's writer and 0"))

# ---- 0x3cc40, 0x3ce88: wait for a character
for i, (polls, byte) in enumerate([(0, 0x41), (1, 0x42), (1999, 0x43), (2000, 0x44), (2001, 0x45), (4000, 0x46), (4001, 0x47), (6000, 0x48)]):
    for name, fn, ready, get, slots in (
            ("wait_for_uart_character", 0x3CC40, 0x3CBB4, 0x3CB90, {-30464: ptr(0x3CBB4), -30456: ptr(0x3CB90), -30448: ptr(0x6B54C)}),
            ("wait_for_uart_character_b", 0x3CE88, 0x3CDFC, 0x3CDD8, {-30416: ptr(0x3CDFC), -30408: ptr(0x3CDD8), -30448: ptr(0x6B54C)})):
        add(Scenario(name="uart.%s.%d" % (name, i), function=fn, ram=RAM, regs={"gp": GP}, budget=600000,
                     init=[(GP + k, dword(x)) for k, x in slots.items()],
                     stubs={ready: Stub(ret=[0] * polls + [1], args=0), get: Stub(ret=byte, args=0), 0x6B54C: Stub(ret=0, args=1)},
                     note="the readiness routine polled 2000 times, then a progress code (0xc0, 0xcc, 0xc0, ...) written and polled again; the byte routine's answer is returned"))

# ---- 0x29c4c: a rate in the table of six
for i, (x, k) in enumerate([(0x11, 0), (0x66, 5), (0xFFFFFFFF, 3), (0x1_0000_0033, 2), (0x77, 5), (0, 0), (M64, 4), (0x2580, 1), (0x80000000, 2)]):
    tbl = BUF + 0x200
    words = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66]
    words[k] = x & 0xFFFFFFFF
    base = (tbl - 0xB0000 + 3080) & M64
    add(Scenario(name="uart.baud_rate_supported.%d" % i, function=0x29C4C, args=(x & M64,), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31480, dword(base))] + [(tbl + 4 * j, word(w)) for j, w in enumerate(words)],
                 note="a six-word table searched, 32-bit words compared as signed 64-bit values"))

# ---- 0x437c4: the scratch register test
for i, reads in enumerate([[0x55, 0xAA], [0xFFFFFF55, 0xFFFFFFAA], [0x155, 0x1AA], [0x54, 0xAA], [0x55, 0xAB], [0, 0], [0x55, 0x55],
                           [0xAA, 0xAA], [0x55, 0xAA, 0x77], [0xFFFFFFFFFFFFFF55, 0xFFFFFFFFFFFFFFAA]]):
    add(Scenario(name="uart.scratch_test.%d" % i, function=0x437C4, ram=RAM, dev={UART + 56: reads}, dev_default=lambda m, a, w: 0,
                 stubs={0x294EC: Stub(ret=UART, args=0)},
                 note="0x55 then 0xaa written to register 7, each followed by a zero to register 1 and read back on the low byte; zero left in it on success"))
