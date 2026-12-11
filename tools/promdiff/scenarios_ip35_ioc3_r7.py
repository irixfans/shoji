"""Package ip35-ioc3-r7 of the IP35 PROM rebuild: six serial port routines (ip35/prom/src/ioc3.rs), the port set-up (0x29c88), the
register block setters (0x29dd4, 0x2af84), the receive byte poll (0x2aee0), a byte store (0x2af7c) and the control register report
(0x66810).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees are stubs;
each print is logged with as many arguments as its format takes, so unused registers never differ.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

PORT = 0x9000000014000000
BLOCK = 0x9000000014001000
REC = BUF + 0x1000
TEXT = 0xC000_0000_1FC6_EFA8
RATES = {300, 1200, 2400, 9600, 19200, 38400}
DELAY = {0x40E0: Stub(ret=0, args=1)}


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def zero(m, a, w):
    return 0


# ---- 0x29c88: the serial port set-up
def port_record(rate, clock_word):
    return [(REC + 24, struct.pack(">H", rate & 0xFFFF)), (REC + 48, dword(REC + 0x100)), (REC + 0x100 + 36, word(clock_word)),
            (GP - 31512, dword(TEXT))]


def counter(*values):
    return Stub(ret=list(values), args=0)


for i, (rate, clock_word, lsr, ticks) in enumerate([
        (300, 0, [0x40], [1000]),
        (38400, 0x10, [0, 0, 0x40], [0, 100, 200]),
        (7, 0x20, [0, 0, 0, 0x40], [50, 60, 70, 80]),
        (-1, 0x30, [0xBF, 0xFF], [0, 10, 20]),
        (19200, 0x8000_0000, [0], [0, 9999, 10000]),
        (1200, 0xFFFF_FFCF, [0], [5, 10004, 10005, 10006]),
        (2400, 0x30, [0x3F, 0xC0, 0x40], [0, 1, 2])]):
    add(Scenario(name="ioc3.init_uart_port.%d" % i, function=0x29C88, args=(PORT, REC), ram=RAM, regs={"gp": GP},
                 init=port_record(rate, clock_word), dev={PORT + 5: lsr}, dev_default=zero,
                 stubs={0x29C4C: Stub(ret=lambda m, a: int(a[0] in RATES), args=1), 0x66D3C: Stub(ret=0, args=2),
                        0x6B73C: counter(*ticks), **DELAY},
                 note="unsupported rates give 9600; bits 0x30 of the clock word pick 66.67 or 33.33 MHz; the transmitter wait ends on bit 6 or at 10 ms"))

# ---- 0x29dd4: bits 1 and 2 of +4, and 0xff00 to +12
for i, v in enumerate([0, 6, 0xF9, 0xFFFF_FFFF, 0x8000_0000]):
    add(Scenario(name="ioc3.set_port_block_bits.%d" % i, function=0x29DD4, args=(REC,), ram=RAM, init=[(REC + 8, dword(PORT))],
                 dev={PORT + 4: v}, dev_default=zero, ret_bits=0, note="the word at +4 or-ed with 6 and written back; +12 gets 0xff00"))

# ---- 0x2aee0: the receive byte poll
GOT = {PORT + 0: 0x5A}
for i, (lsr, port) in enumerate([
        ([1], 0), ([0, 0, 1], 2), ([0xFE, 0xFE, 0x03], 1), ([0] * 999 + [1], 3), ([0xFE], 7), ([0], 0)]):
    add(Scenario(name="ioc3.receive_byte.%d" % i, function=0x2AEE0, args=(PORT, port, 0x1234), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31488, dword(TEXT + 0x10000))], dev={PORT + 5: lsr, **GOT}, dev_default=zero,
                 stubs={0x6B79C: Stub(ret=0, args=1), 0x680CC: Stub(ret=0, args=3)},
                 note="up to 1000 polls 20 us apart; the timeout text is printed only when no poll saw bit 0; 10 ms more and the receive byte"))

# ---- 0x2af7c: a byte store
for i, v in enumerate([0x5A, 0x1FF, 0xDEADBEEF, M64]):
    add(Scenario(name="ioc3.write_byte.%d" % i, function=0x2AF7C, args=(BUF + 0x40 + i, v), ram=RAM, out=[(BUF + 0x38, 16)], ret_bits=0,
                 note="the low byte of the value only"))
add(Scenario(name="ioc3.write_byte.device", function=0x2AF7C, args=(PORT + 3, 0x1_80), dev_default=zero, ret_bits=0,
             note="the store is one byte wide"))

# ---- 0x2af84: the register block reset
for i, v in enumerate([0, 0x4000_0000, 0xFFFF_FFFF, 0xBFFF_FFFF, 0x1234_5678]):
    add(Scenario(name="ioc3.reset_port_block.%d" % i, function=0x2AF84, args=(PORT,), dev={PORT + 40: v}, dev_default=zero, ret_bits=0,
                 note="bit 30 of the word at +40 cleared, the others kept; the order of the six stores is the contract"))

# ---- 0x66810: the control register report
for i, v in enumerate([0, 0x1234, 0x8000_0001, 0xFFFF_FFFF]):
    add(Scenario(name="ioc3.report_serial_control.%d" % i, function=0x66810, args=(REC,), ram=RAM,
                 init=[(REC, dword(PORT + 0x20 * i)), (REC + 16, dword(BLOCK))], dev={BLOCK + 32: v}, dev_default=zero, ret_bits=0,
                 stubs={0x3AA4: Stub(ret=0, args=1), 0x66D3C: Stub(ret=0, args=2), 0x29DD4: Stub(ret=0, args=1),
                        0x29C88: Stub(ret=0, args=2)},
                 note="the address and the sign-extended value of the control word are printed; the two stores follow the setter, then the port set-up"))
