"""Package ip35-unknown-h5 of the IP35 PROM rebuild: eight leftover routines in ip35/prom/src/unknown.rs: the link test table
entry (0x35160), the command field collector (0x39b1c), the character send of the second byte-register UART (0x3ccb0), the
gigabit Ethernet component record (0x4653c), the board information request filler (0x50758), the node record and slot
finder (0x51a98), the register write and wait (0x5860c) and the first name piece send (0x68ad8).

Callees are stubs; the routines that call through the global pointer table get its slots set to flash-window addresses.
Stack addresses are never logged: the stubs that receive one log what it holds instead.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword

WINDOW = 0xC000_0000_1FC0_0000
POOL = 0xC000_0000_1FC7_6FA8


def add(scn, same_count=False):
    # same_count=False: the rebuild retires a few instructions fewer than SGI's (delay slots SGI fills, a nop here)
    scn.same_count = same_count
    ALL.append(scn)
    return scn


def gp_slots(table):
    return [(GP + slot, dword(WINDOW + off)) for slot, off in table.items()]


# ---- 0x35160: the platform register's bits 15:12 pick the link test or the "Not implemented" message
PLATFORM = 0x9000_0000_1400_0000
for i, vals in enumerate([[0x0000], [0x1000], [0x5000], [0xF000], [0x4000, 0x4000], [0x4000, 0x8000, 0x8000],
                          [0x4000, 0x0000, 0x8000], [0x4000, 0x8000, 0x4000], [0x4FFF, 0x4000], [0xFFFF_FFFF_FFFF_4000, 0xF000, 0xF000]]):
    add(Scenario(name="unknown_h5.run_link_test_unless_ip34.%d" % i, function=0x35160, dev={PLATFORM: vals},
                 stubs={0x34B70: Stub(ret=0x1234 + i, args=1), 0x680CC: Stub(ret=0x55 + i, args=2, view=lambda m, a: a[:2])},
                 note="the test with mode 1 unless the nibble is 4, giving its result; else a name chosen by the second and third reads, giving the print's result"))

# ---- 0x39b1c: the OR of the selected fields of a command's register, shifted by their bytes at +5
CMD, TBL, ENT = BUF + 0x100, BUF + 0x200, BUF + 0x400
ENTRIES = [(1, 0, 0x1), (0, 3, 0x2), (1, 4, 0x4), (0xFF, 63, 0x8000_0000_0000_0001), (1, 64, 0x10), (0, 9, 0xFFFF), (2, 70, 3), (1, 33, 0x7FFF_FFFF)]


def entries_blob():
    out = bytearray(16 * len(ENTRIES))
    for k, (flag, shift, value) in enumerate(ENTRIES):
        out[16 * k + 5], out[16 * k + 7] = shift, flag
        out[16 * k + 8:16 * k + 16] = dword(value)
    return bytes(out)


for i, (cmd, first, count) in enumerate(((CMD, 0, 0), (CMD, 0, 1), (CMD, 0, 8), (CMD, 2, 3), (CMD + 4, 1, 2), (CMD + 2, 3, 4),
                                         (CMD + 8, 7, 1), (CMD, 5, 0x80), (CMD, 0, 0xFF))):
    count = min(count, len(ENTRIES) - first) if count < 0x80 else count
    add(Scenario(name="unknown_h5.collect_command_fields.%d" % i, function=0x39B1C, args=(TBL, cmd), ram=RAM,
                 init=[(TBL + 8, dword(ENT)), (ENT, entries_blob() * 40), (cmd + 16, first.to_bytes(2, "big")), (cmd + 18, bytes([count]))],
                 note="entries with a non-zero byte at +7 add the doubleword at +8 shifted by the byte at +5; a count of 0 gives 0 and a first index and count fall anywhere in the table"))

# ---- 0x3ccb0: one character to the byte-register UART of the second port
UART = 0x9200_0000_0300_0000
TIMER = 0x6B73C
SLOTS = {-30432: 0x3A8C, -30480: TIMER, -30440: 0x3CCB0}
for i, (c, status, times) in enumerate(((0x41, [0x20], [100]), (10, [0x20, 0x20], [100, 100]), (0x141, [0x20], [100]),
                                        (0x41, [0, 0, 0x20], [100, 200, 300]), (0x41, [0, 0, 0, 0], [100, 5000, 20000, 30000]),
                                        (10, [0, 0, 0], [100, 200, 90000]), (-5, [0x20], [100]), (0x7FFF_FFFF, [0x20], [100]),
                                        (10, [0x20, 0, 0x20], [100, 200, 300, 400]), (0xFF, [0x2F], [100]), (0x100, [0xFF], [100]))):
    add(Scenario(name="unknown_h5.uart_putc_byte_register_b.%d" % i, function=0x3CCB0, args=(c & M64,), ram=RAM, regs={"gp": GP},
                 init=gp_slots(SLOTS), dev={UART + 5: status},
                 stubs={0x3A8C: Stub(ret=UART, args=0), TIMER: Stub(ret=times, args=0)},
                 note="a newline goes as 13 then 10, 256 and up less 256; the status bit 5 polled until the deadline 10000 past the first time"))

# ---- 0x4653c: a gigabit Ethernet record under a parent, the word at 0x20008 of the slot's registers in byte 3
REC, PARENT = BUF + 0x300, BUF + 0x200
GBASE = 0x9200_0000_0300_0000


def sext32(v):
    return ((v & 0xFFFF_FFFF) ^ 0x8000_0000) - 0x8000_0000


for i, (node, slot, cls, word, heap, base, rec) in enumerate((
        (3, 2, 7, 0x1234_5678, 0x40, GBASE, REC), (0x7F, 0, 0x1FF, 0xFFFF_FFFF, 0x41, GBASE + 0x1000, REC),
        (0x8001, 0x80000, 5, 0x55, 0x42, GBASE, REC), (4, 9, 1, 0xAB, 0xFFFF_FFFF, GBASE | (0x1234 << 24), REC),
        (4, 1, 2, 0xCD, M64, GBASE, REC), (6, 1, 2, 0xCD, 0x1_0000_FFFF, GBASE, REC), (9, 1, 2, 0xCD, 0, GBASE, 0), (0xFFFF, 3, 0xFF, 0x7, 5, GBASE, 0))):
    word_at = (base + sext32(slot << 12) + 0x20008) & M64
    add(Scenario(name="unknown_h5.add_gige_record.%d" % i, function=0x4653C, args=(base, PARENT, slot, cls), ram=RAM, regs={"gp": GP},
                 init=[(GP - 29032, dword(POOL)), (PARENT + 32, node.to_bytes(2, "big")), (REC, bytes([0xCC]) * 64)],
                 dev={word_at: word}, out=[(REC, 64)],
                 stubs={0x54494: Stub(ret=rec, args=2), 0x53FB0: Stub(ret=heap, args=3),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - POOL, a[1]))},
                 note="type 53 and the class at +0/+2, node halfword at +34, slot at +24, the base's byte 3 at +32, the word's low byte at +3; a pool result of -1 or no record prints a warning"))

# ---- 0x50758: the request record of the board information reader
RECD = BUF + 0x100
CALLS = {0x503BC: Stub(ret=0, args=3, view=lambda m, a: a[1:3]), 0x4FD80: Stub(ret=0x44, args=3, view=lambda m, a: (a[0], a[2])),
         0x502D8: Stub(ret=0, args=4, view=lambda m, a: a[1:4]), 0x500A8: Stub(ret=0, args=4, view=lambda m, a: a[1:4]),
         0x63E18: Stub(ret=0, args=2, view=lambda m, a: a[1:2])}
for i, (flags, claim, r502, r500) in enumerate(((0, 5, 0, 0), (0x100, 5, 0, 0), (0x110, 5, 0, 0), (0x200, 5, 0, 0), (0x200, 5, 9, 0),
                                                (0x200, 5, 0, 7), (0x210, 6, 0, 0), (0x210, 6, 0, 3), (0x200, -1, 0, 0), (0x210, -1, 0, 0),
                                                (0x201, 5, 0, 0), (0x220, 5, 0, 0), (0x300, 5, 0, 0), (0x400, 5, 0, 0), (0x1000, 5, 0, 0),
                                                (0x2200, 5, 0, 0))):
    stubs = dict(CALLS)
    stubs[0x640F4] = Stub(ret=claim & M64, args=2, view=lambda m, a: a[1:2])
    stubs[0x502D8] = Stub(ret=r502, args=4, view=lambda m, a: a[1:4])
    stubs[0x500A8] = Stub(ret=r500, args=4, view=lambda m, a: a[1:4])
    add(Scenario(name="unknown_h5.fill_board_info_request.%d" % i, function=0x50758, args=(RECD, 0x1111, 0x2222, flags), ram=RAM,
                 init=[(RECD, dword(0xABCD_0000_1234)), (RECD + 8, dword(0x5678_0000_9ABC))], stubs=stubs,
                 note="6 without a bit of 0x300; 0x100 hands the buffer on; 0x200 and 0x210 claim an entry and run the two readers on it, any other low bits release it with 6"))

# ---- 0x51a98: the record and slot of a node, by key or the first of kind 49
SPACE = 0x9600_0000_0000_0000
MASK = 0xFF_FFFF_FFFF
ROUT, SOUT = BUF + 0x100, BUF + 0x108
for i, (node, key, ptr, head, found, slot, outs) in enumerate((
        (1, M64, 0x1_2345_6000, 0x4000, 0x777, 0x888, (ROUT, SOUT)), (2, 0x31, 0x2_0000, 0x500, 0x777, 0x888, (ROUT, SOUT)),
        (3, M64, 0x40, 0, 0x777, 0x888, (ROUT, SOUT)), (0, 5, 0x8000, 0, 0x777, 0x888, (ROUT, 0)), (5, 5, 0x80, 0x10, 0, 0x888, (ROUT, SOUT)),
        (5, M64, 0x80, 0x10, 0x777, 0, (ROUT, SOUT)), (0x7F, M64, 0xFF_FFFF_FFF0, 0xFFFF_FFF0, 0x777, 0x888, (0, SOUT)),
        (4, 0, 0x1234_5678_9ABC, 0x80, 0x999, 0xAAA, (0, 0)), (4, 0xFFFF_FFFF, 0x1234, 0x7FFF_FFFF, 0x999, 0xAAA, (ROUT, SOUT)))):
    block = SPACE + (node << 33)
    table = (block | (ptr & MASK))
    add(Scenario(name="unknown_h5.find_node_record_and_slot.%d" % i, function=0x51A98, args=(node, key, outs[0], outs[1]), ram=RAM,
                 init=[(ROUT, bytes([0xCC]) * 16)], out=[(ROUT, 16)],
                 dev={(block | 0x2000) + 72: ptr, table + 20: head},
                 stubs={0x5442C: Stub(ret=found, args=2), 0x50CEC: Stub(ret=found, args=2), 0x58A88: Stub(ret=slot, args=3)},
                 note="the node block's head word, the record by kind or key, then its first kind 9 slot; the outputs are stored only when not null"))

# ---- 0x5860c: write 1 to a node register and wait for its bit 0 to change
BASE = 0x9000_0000_0000_0000
OUT = BUF + 0x100
for i, (index, timeout, node, regs, keys, times) in enumerate((
        (1, 500, 3, [0, 1], [0], [10, 20]), (0, 500, 0, [1, 3, 3, 2], [0, 0, 0], [10, 20, 30, 40, 50]),
        (0xFFFF, 100, 1, [0, 0, 0, 0], [0, 0, 0], [10, 20, 30, 40, 50, 60, 70, 80, 120]), (2, 100, 5, [0, 0, 0, 0], [0, 7], [10, 20, 30]),
        (7, 0, 2, [4, 4], [0], [10, 10]), (3, 100, 0x7F, [0x10, 0xFFFF_FFFF_FFFF_FFFF], [0], [5, 5]),
        (0x1_0000_0003, 50, 4, [8, 8, 9], [0, 0], [10, 59, 60]), (0x8000_0000_0000_0001, 50, 1, [0, 0, 0], [0, 0], [10, 59, 61]))):
    off = ((index & 0xFFFF_FFFF) << 14 & 0xFFFF_FFFF | 0x20_0000)
    reg = BASE + (off | (node << 33))
    add(Scenario(name="unknown_h5.write_one_and_wait_for_change.%d" % i, function=0x5860C, args=(index, timeout, OUT), ram=RAM, regs={"gp": GP},
                 init=[(GP - 32424, dword(BASE)), (OUT, bytes([0xCC]) * 8)], out=[(OUT, 8)], dev={reg: regs},
                 stubs={0x6B5D0: Stub(ret=node, args=0), 0x6B73C: Stub(ret=times, args=0), 0x5C3C4: Stub(ret=keys, args=1, view=lambda m, a: (0,))},
                 note="the register read once, 1 written, then read until bit 0 differs from the first read, the interrupt key polled between reads, the deadline from the first time"))

# ---- 0x68ad8: the first 12-character piece of a name to the controller
NAME = BUF + 0x200


def copy_piece(m, a):
    m.model.write(a[0], bytes(m.model.read(a[1], 12)))
    return a[0]


for i, (length, r) in enumerate(((0, 0), (1, 0), (11, 0), (12, 5), (13, -100), (24, -103), (100, 0), (0x1_0000_0000, -1), (5, -112))):
    add(Scenario(name="unknown_h5.send_name_first_piece.%d" % i, function=0x68AD8, args=(0x1357, NAME), ram=RAM,
                 init=[(NAME, b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789")],
                 stubs={0x675A0: Stub(ret=length, args=1), 0x45208: Stub(ret=copy_piece, args=3, view=lambda m, a: a[1:3]),
                        0x44A10: Stub(ret=r & M64, args=3, view=lambda m, a: (a[0], bytes(m.model.read(a[1], 13)), a[2]))},
                 note="a name of up to 12 characters is one piece, none for an empty name, never more than one; a negative send result is returned"))
