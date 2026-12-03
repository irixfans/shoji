"""Package ip35-unknown-h4 of the IP35 PROM rebuild: ten leftover routines in ip35/prom/src/unknown.rs: the number formatter
(0x38e3c), the byte-register UART character send and set-up (0x3ca6c, 0x45624), the slice interrupt test, wait and take
(0x3d140, 0x3d1e4, 0x3d0e4), the exception register print (0x462c8), the last module read (0x4ca14), the router neighbour list
(0x53364) and the directory range clear (0x5c2c0).

Callees are stubs; the routines that call through the global pointer table get its slots set to flash-window addresses.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword

WINDOW = 0xC000_0000_1FC0_0000


def add(scn, same_count=True):
    # same_count=False: the rebuild retires a few instructions more or fewer than SGI's (delay slots SGI fills, a nop here)
    scn.same_count = same_count
    ALL.append(scn)
    return scn


def gp_slots(table):
    return [(GP + slot, dword(WINDOW + off)) for slot, off in table.items()]


# ---- 0x38e3c: width digits in a base, a NUL after them; a width whose low 32 bits are not positive gives only the NUL
OUT = BUF + 0x100
for i, (base, value, width) in enumerate(((10, 12345, 8), (16, 0xDEADBEEF, 4), (2, 5, 0), (36, 0x7FFFFFFF, 6), (10, 0, 1),
                                          (16, M64, 16), (8, 0o7777, 3), (10, 99, M64), (7, 1, 1))):
    add(Scenario(name="unknown_h4.format_number_padded.%d" % i, function=0x38E3C, args=(OUT, base, value, width), ram=RAM,
                 init=[(BUF + 0xF0, bytes([0xAA]) * 0x40)], out=[(BUF + 0xF0, 0x40)],
                 note="width digits of the value in the base, lowercase letters from ten, a NUL after them; 0 is one digit; a width of -1 writes one NUL below the buffer"),
        same_count=False)
# ---- 0x3ca6c: one character to the byte-register UART at the base the callback gives, the status polled with a deadline
UART = 0x9200_0000_0300_0000
TIMER = 0x6B73C
SLOTS = {-30488: 0x3AB0, -30480: TIMER, -30496: 0x3CA6C}
for i, (c, status, times) in enumerate(((0x41, [0x20], [100]), (10, [0x20, 0x20], [100, 100]), (0x141, [0x20], [100]),
                                        (0x41, [0, 0, 0x20], [100, 200, 300]), (0x41, [0, 0, 0, 0], [100, 5000, 20000, 30000]),
                                        (10, [0, 0, 0], [100, 200, 90000]), (-5, [0x20], [100]), (0x7FFF_FFFF, [0x20], [100]),
                                        (10, [0x20, 0, 0x20], [100, 200, 300, 400]), (0xFF, [0x2F], [100]), (0x100, [0xFF], [100]))):
    add(Scenario(name="unknown_h4.uart_putc_byte_register.%d" % i, function=0x3CA6C, args=(c & M64,), ram=RAM, regs={"gp": GP},
                 init=gp_slots(SLOTS), dev={UART + 5: status},
                 stubs={0x3AB0: Stub(ret=UART, args=0), TIMER: Stub(ret=times, args=0)},
                 note="a newline goes as 13 then 10, 256 and up less 256; the status bit 5 polled until the deadline 10000 past the first time"),
        same_count=False)
# ---- 0x3d0e4, 0x3d140, 0x3d1e4: the slice interrupt of the processor interface
PEND_MOD, PEND0, PEND1 = 0x9200_0000_0100_0090, 0x9200_0000_0100_0098, 0x9200_0000_0100_00A0
WORD_AT = 0x9600_0000_020D_F210
for i, (cpu, node, word) in enumerate(((0, 0, 0x1234), (1, 3, 0x8000_0001), (2, 5, 0), (3, 0x7F, 0xFFFF_FFFF),
                                       (0x1_0000_0003, 1, 0x7FFF_FFFF), (M64, 2, 0x55), (0x8000_0000, 0, 9))):
    at = (WORD_AT + (((cpu << 2) & 0xFFFFFFFF) ^ 0x80000000) - 0x80000000 + (1 << 64) & M64) | (node << 33)
    add(Scenario(name="unknown_h4.take_slice_interrupt.%d" % i, function=0x3D0E4, ram=RAM, regs={"gp": GP},
                 init=gp_slots({-31424: 0x6B530, -30944: 0x6B5D0}) + [(GP - 32136, dword(WORD_AT)), (GP - 32144, dword(PEND_MOD))],
                 dev={PEND_MOD: 0, at: word},
                 stubs={0x6B530: Stub(ret=cpu, args=0), 0x6B5D0: Stub(ret=node, args=0)},
                 note="the word at 4 * slice past the table's address of the node's block is read and returned sign-extended, then 14 plus the slice's low bit is stored"),
        same_count=False)

for i, (cpu, p0, p1) in enumerate(((0, 0x14000, 0), (1, 0x28000, 0), (0, 0x10000, 0), (0, 0x4000, 0), (1, 0x20000, 0),
                                   (1, 0x8000, 0), (2, 0x14000, 0), (3, 0x28000, 0), (0x1_0000_0001, 0x28000, M64), (0, 0, M64))):
    add(Scenario(name="unknown_h4.slice_interrupt_pending.%d" % i, function=0x3D140, ram=RAM, regs={"gp": GP},
                 init=gp_slots({-31424: 0x6B530}) + [(GP - 32168, dword(PEND0)), (GP - 32160, dword(PEND1))],
                 dev={PEND0: p0, PEND1: p1}, stubs={0x6B530: Stub(ret=cpu, args=0)},
                 note="1 only when both level 16 and level 14 plus the slice's low bit are set"),
        same_count=False)
WAIT = gp_slots({-30392: 0x3D140, -30384: 0x3D0E4, -30448: 0x6B54C})
for i, (pending, taken) in enumerate(((1, 0x55), (M64, 0), ([0] * 5 + [1], 0x8000_0000_0000_0001), ([0] * 1999 + [1], 3),
                                      ([0] * 2000 + [1], 4), ([0] * 4001 + [1], 5))):
    add(Scenario(name="unknown_h4.wait_slice_interrupt.%d" % i, function=0x3D1E4, ram=RAM, regs={"gp": GP}, init=WAIT,
                 stubs={0x3D140: Stub(ret=pending, args=0), 0x3D0E4: Stub(ret=taken, args=0), 0x6B54C: Stub(ret=0, args=1)},
                 note="0x3d140 polled up to 2000 times, a progress code of 0xc0 then 0xff between rounds, then 0x3d0e4's word returns"),
        same_count=False)

# ---- 0x45624: the byte-register UART set-up, then the delay and four reads
for i, base in enumerate((UART, UART + 0x100, 0x9200_0000_0300_0800)):
    add(Scenario(name="unknown_h4.init_byte_register_uart.%d" % i, function=0x45624, args=(base,), ret_bits=0, ram=RAM,
                 dev={base + 5: [0x60, 0x20], base: [0x41], base + 6: [0xB0]}, stubs={0x6B79C: Stub(ret=0, args=1)},
                 note="the stores in SGI's order around the 100 microsecond delay, then line status, receive byte, line status, modem status"),
        same_count=False)

# ---- 0x462c8: EPC, BadVAddr and Cause printed
PRINT = 0x680CC
POOL86 = 0xC000_0000_1FC8_6FA8
for i, (epc, bad, cause) in enumerate(((0, 0, 0), (0x1234_5678_9ABC_DEF0, M64, 0x8000_0000), (M64, 1, 0x24), (5, 0xFFFF_FFFF_8000_0000, 0x1000_0000))):
    add(Scenario(name="unknown_h4.print_exception_registers.%d" % i, function=0x462C8, ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 29016, dword(POOL86))],
                 stubs={0x6B860: Stub(ret=epc, args=0), 0x6B86C: Stub(ret=bad, args=0), 0x6B878: Stub(ret=cause, args=0),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - POOL86, a[1]))},
                 note="the three registers each printed with its own format text, in order"))

# ---- 0x4ca14: the LastModule variable of the node in bits 39:33, its number as a halfword, bits 31:24 of the word as a word
POOL = 0xC000_0000_1FC6_EFA8
MOD, FLD = BUF + 0x200, BUF + 0x210


def put_text(m, a):
    m.model.write(a[2], b"17\0\0\0\0\0\0")
    return 0


for i, (word, number) in enumerate(((0, 0), (0x1_FF00_0000 | 0x1234, 17), (0x7F << 33 | 0xAB00_0000, -1), (M64, 0x7FFF), (0x2_8000_0000, 0x12345),
                                    (0x0000_00FE_0000_0000, 0x8000_0000))):
    add(Scenario(name="unknown_h4.read_last_module.%d" % i, function=0x4CA14, args=(word, MOD, FLD), ret_bits=0, ram=RAM,
                 init=[(MOD, bytes([0xCC]) * 4), (FLD, bytes([0xCC]) * 8)], out=[(MOD, 4), (FLD, 8)],
                 stubs={0x697EC: Stub(ret=put_text, args=5, view=lambda m, a: (a[0], a[1] - POOL, a[3] - POOL, a[4])),
                        0x67518: Stub(ret=number & 0xFFFF_FFFF_FFFF_FFFF, args=1, view=lambda m, a: bytes(m.model.read(a[0], 4)))},
                 note="the node of the word and LastModule go to 0x697ec; the number 0x67518 reads is stored as a halfword, bits 31:24 of the word as a word"),
        same_count=False)
# ---- 0x53364: type-1 neighbours through the masked ports of a router record
TABLE = BUF + 0x4000
TYPES = (2, 1, 2, 1, 0, 1)
LINKS = (1, 2, 0xFFFF, 3, 4, 5, 1, 0xFFFE)


def table():
    out = bytearray(0x1800)
    for r, t in enumerate(TYPES):
        out[r * 1024 + 32] = t
    for k, link in enumerate(LINKS):
        struct.pack_into(">H", out, 64 + 16 * k, link)
    struct.pack_into(">H", out, 2 * 1024 + 64, 0)
    struct.pack_into(">H", out, 2 * 1024 + 80, 3)
    return bytes(out)


for i, (index, mask) in enumerate(((0, 0x1FE), (0, 0), (0, 0x2), (0, 0x1FF), (0, 0x155), (1, 0x1FE), (4, 0x1FE), (2, 0x1FE), (0, 0x7FFF_FFFE),
                                   (0, 1 << 9), (0, 0xFFFF_FFFF_FFFF_FFFF))):
    add(Scenario(name="unknown_h4.list_node_neighbours.%d" % i, function=0x53364, args=(TABLE, index, mask, BUF + 0x100), ram=RAM,
                 init=[(TABLE, table()), (BUF + 0xF0, bytes([0xAA]) * 0x40)], out=[(BUF + 0xF0, 0x40)],
                 note="a record not of type 2 gives -1; each port of the mask with a link to a type-1 record adds its index; -1 and out-of-table links are skipped"),
        same_count=False)

# ---- 0x5c2c0: the directory range of two addresses
SPACE = 0x9000_0001_C000_0000
for i, (start, end) in enumerate(((0x4000, 0x8000), (5 << 33 | 0x1000_0000, 5 << 33 | 0x1000_8000), (0x7F << 33 | 0x3FFF_C000, 0x7F << 33 | 0x4000_0000),
                                  (M64 & ~0x3FFF, 0), (0, 0x4000), (0x1234_5678_9000, 0x1234_567A_0000))):
    add(Scenario(name="unknown_h4.clear_directory_range.%d" % i, function=0x5C2C0, args=(i & 1, start, end), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 32192, dword(SPACE))],
                 stubs={0x5850: Stub(ret=0, args=5, view=lambda m, a: a[:5])},
                 note="0x5850 clears from the directory address of the start to that of the end less 16384, plus 2048, with zero patterns; the flag is ignored"))
