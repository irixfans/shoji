"""Package boot-h1 of the IP35 PROM rebuild: the console character writer and the console UART set-up in ip35/prom/src/uart.rs.

Inputs are synthetic, from the rebuild's source. The timer, the register block address and the set-up callees are stubs; the
line status reads and the writes to the transmit register are what is compared.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM

UART = 0x9000_0000_1000_0080          # a console UART register block, registers 8 bytes apart
LSR = UART + 0x28


def add(scn):
    scn.same_count = True
    ALL.append(scn)
    return scn


# ---- 0x5e94: one character to the console UART, with a timed wait for the transmit register
CASES = [
    ("ready", 0x41, [0x20], [1000]),
    ("ready_high_bits", 0x41, [0xFFFF_FFFF_FFFF_FF20], [1000]),
    ("newline", 10, [0x20, 0x20], [1000, 1000]),
    ("newline_first_times_out", 10, [0, 0], [1000, 60000]),
    ("newline_second_times_out", 10, [0x20, 0, 0], [1000, 1000, 70000]),
    ("polls_then_ready", 0x41, [0, 0, 0x20], [1000, 1100, 1200]),
    ("times_out", 0x41, [0, 0], [1000, 51001]),
    ("deadline_exact", 0x41, [0, 0, 0x20], [1000, 51000, 51000]),
    ("high_value", 0x141, [0x20], [1000]),
    ("high_value_zero", 0x100, [0x20], [1000]),
    ("wide_value", 0x1_0000_0100, [0x20], [1000]),
    ("negative", M64, [0x20], [1000]),
    ("just_below", 255, [0x20], [1000]),
    ("timer_wraps", 0x41, [0, 0x20], [M64 - 10, 5]),
]
for name, c, lsr, timer in CASES:
    add(Scenario(name="boot_h1.uart_putc.%s" % name, function=0x5E94, args=(c,), ram=RAM, regs={"gp": GP},
                 dev={LSR: lsr}, dev_default=lambda m, a, w: 0,
                 stubs={0x294EC: Stub(ret=UART, args=0), 0x6B73C: Stub(ret=timer, args=0)},
                 note="the transmit-ready test after the timer's first read, the 50000-unit deadline, newline as CR LF, values from 256 less 256"))

# ---- 0xd118: the console UART at the default rate when listed, else 9600
for i, (rate, listed) in enumerate([(57600, 1), (115200, 1), (0, 0), (38400, 0), (0x1_0000_E100, 0), (9600, 7), (M64, 0)]):
    add(Scenario(name="boot_h1.init_console_uart.%d" % i, function=0xD118, ram=RAM, regs={"gp": GP}, ret_bits=0,
                 stubs={0x294EC: Stub(ret=UART, args=0), 0xD110: Stub(ret=rate, args=0), 0xD0C0: Stub(ret=listed, args=1),
                        0xCFA8: Stub(ret=0, args=2)},
                 note="the rate kept across the list check goes to the set-up when the check answers nonzero, else 9600"))
