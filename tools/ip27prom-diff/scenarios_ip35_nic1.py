"""Package nic-1 of the IP35 PROM rebuild: the 1-wire part (NIC) routines in ip35/prom/src/nic.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs, except the CRC step and the field copy that the page reads and the field parser are checked against.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, PTR, RAM, dword, word

NEG = M64 - 2          # a negative status from the bus


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def parity(x):
    return bin(x).count("1") & 1


def crc_add(crc, b):
    """One step of the Dallas CRC16, as the table-driven routine at 0x29f44 does it."""
    x = (b ^ crc) & 0xFF
    crc >>= 8
    if parity(x):
        crc ^= 0xC001
    return (crc ^ (x << 6) ^ (x << 7)) & 0xFFFF


def crc_of(data, crc=0):
    for b in data:
        crc = crc_add(crc, b)
    return crc


def sealed(data, prefix=b""):
    """`data` followed by the inverted CRC (low byte first) over `prefix` and `data`: the residue is then 0xb001."""
    c = crc_of(data, crc_of(prefix))
    return bytes(data) + bytes([~c & 0xFF, (~c >> 8) & 0xFF])


PORT = BUF + 0x40
FAM, SER, CRCB = BUF + 0x100, BUF + 0x110, BUF + 0x120
MAP, OUT, OUT2 = BUF + 0x200, BUF + 0x400, BUF + 0x500
TBASE = BUF + 0x100000
MSGS = 0xC00000001FC70000
CRC_RAM = RAM + [(TBASE + 0xD9000, TBASE + 0xDA000)]
# The pointers the PROM keeps in its global pointer table: the parity table of nibbles and the message pool.
CRC_INIT = [(GP - 31480, dword(TBASE)), (TBASE + 889696, b"".join(word(parity(i)) for i in range(16))), (GP - 31464, dword(MSGS))]
PART = [(FAM, b"\x01"), (SER, bytes(range(0x21, 0x27))), (CRCB, b"\x5C")]


# ---- 0x2a32c, 0x2a2ec: one bit through the bus operation in the port record
for i, r in enumerate((0, 1, NEG, M64, 5, 1 << 40)):
    add(Scenario(name="nic.read_bit.%d" % i, function=0x2A32C, args=(PORT,), ram=RAM, init=[(PORT, dword(PTR)), (PORT + 8, dword(0x1111 + i))],
                 stubs={0x300000: Stub(ret=r, args=4, name="bus")}, note="the bus operation called with the port's context, 6, 13 and 100; its answer returned"))
for i, (bit, r) in enumerate([(0, 0), (1, 1), (2, NEG), (M64, 0), (1 << 40, 7), (0x80, 0)]):
    add(Scenario(name="nic.write_bit.%d" % i, function=0x2A2EC, args=(PORT, bit), ram=RAM, init=[(PORT, dword(PTR)), (PORT + 8, dword(0x2222 + i))],
                 stubs={0x300000: Stub(ret=r, args=4, name="bus")}, note="a non-zero bit is 6 and 110, a zero 80 and 30, both with 0 last"))

# ---- 0x2a358: the eight bits of a byte, least significant first
for i, (byte, fail) in enumerate([(0, None), (0xA5, None), (0xFF, None), (0x1FF, None), (0x80, None), (M64, None), (0x55, 0), (0xA5, 3), (0xFF, 7), (0x01, 8)]):
    add(Scenario(name="nic.write_byte.%d" % i, function=0x2A358, args=(PORT, byte), ram=RAM,
                 stubs={0x2A2EC: Stub(ret=[0] * (8 if fail is None else fail) + [NEG], args=2)},
                 note="0x2a2ec called for each bit with the byte masked by it; the first negative status returned, else 0"))

# ---- 0x29fb8: eight bits read, least significant first
for i, (bits, fail) in enumerate([([0] * 8, None), ([1] * 8, None), ([1, 0, 1, 1, 0, 0, 1, 0], None), ([0x80000000] + [0] * 7, None), ([0x1_0000_0001] + [1] * 7, None),
                                  ([2, 4, 8, 0, 0, 0, 0, 0], None), ([1, 1, 1], 3), ([1], 1), ([1] * 7, 7)]):
    seq = bits if fail is None else bits[:fail] + [NEG]
    add(Scenario(name="nic.read_byte.%d" % i, function=0x29FB8, args=(PORT,), stubs={0x2A32C: Stub(ret=seq, args=1)},
                 note="eight bit reads shifted into place with a 32-bit shift; the first negative read returned"))

# ---- 0x29f44: one CRC16 step through the parity table of nibbles
for i, (byte, crc) in enumerate([(0, 0), (1, 0), (0xFF, 0), (0x12, 0xFFFF), (0xAB, 0x1234), (0x100 + 0x5A, 0xB001), (M64, 0x8000), (0x80, 0x00FF), (3, 0xC001)]):
    add(Scenario(name="nic.crc16_add_byte.%d" % i, function=0x29F44, args=(byte, BUF + 0x800), ram=CRC_RAM, regs={"gp": GP}, ret_bits=0,
                 init=CRC_INIT + [(BUF + 0x800, crc.to_bytes(2, "big"))], out=[(BUF + 0x800, 8)],
                 note="the CRC halfword updated in place; the byte's high bits ignored"))
r = random.Random(35)
for i in range(6):
    table = b"".join(word(r.getrandbits(32) if r.random() < 0.5 else 0) for _ in range(16))
    add(Scenario(name="nic.crc16_add_byte.table.%d" % i, function=0x29F44, args=(r.getrandbits(64), BUF + 0x800), ram=CRC_RAM, regs={"gp": GP}, ret_bits=0,
                 init=CRC_INIT + [(TBASE + 889696, table), (BUF + 0x800, r.getrandbits(16).to_bytes(2, "big"))], out=[(BUF + 0x800, 8)],
                 note="the parity is whether the two table words differ, whatever they hold"))

# ---- 0x1d408: a character from the timer
for i, (t, fb) in enumerate([(0, 0), (9, 0), (10, 0), (35, 0), (36, 0), (37, 0), (0, 0x2D), (36, 0x2D), (36 + 37, 0x2D), (47, 0x2D), (M64, 0), (M64, 0x2D), (1 << 40, 0x12345)]):
    add(Scenario(name="nic.random_text_char.%d" % i, function=0x1D408, args=(fb,), stubs={0x6B73C: Stub(ret=t, args=0)},
                 note="the timer modulo 36 or 37: a digit, a letter, or the argument itself for the 37th value"))

# ---- 0x1d478: six hexadecimal digits, or six random characters
for i, v in enumerate([0x1, 0xABCDEF, 0x123456789, M64, 0x10, 1 << 63]):
    add(Scenario(name="nic.write_id_text.hex.%d" % i, function=0x1D478, args=(BUF + 0x100, v), ram=RAM, ret_bits=0, init=[(BUF + 0x100, b"\xAA" * 16)], out=[(BUF + 0x100, 16)],
                 note="the six low nibbles written most significant first from the digit table"))
add(Scenario(name="nic.write_id_text.random", function=0x1D478, args=(BUF + 0x100, 0), ram=RAM, ret_bits=0, init=[(BUF + 0x100, b"\xAA" * 16)], out=[(BUF + 0x100, 16)],
             stubs={0x1D408: Stub(ret=[0x30, 0x41, 0x5A, 0x39, 0x31, 0x32], args=1)}, note="six characters from 0x1d408, asked with no fallback"))

# ---- 0x2a024: reset, then Match ROM, family, serial from the last byte and the CRC byte
for i, (reset, writes, fail) in enumerate([(0, 9, None), (NEG, 0, None), (1, 0, None), (M64, 0, None), (0, 9, 0), (0, 9, 1), (0, 9, 2), (0, 9, 4), (0, 9, 5), (0, 9, 6), (0, 9, 7), (0, 9, 8), (0, 9, 3)]):
    add(Scenario(name="nic.match_rom.%d" % i, function=0x2A024, args=(PORT, FAM, SER, CRCB), ram=RAM, regs={"gp": GP}, init=PART + [(GP - 31464, dword(MSGS))],
                 stubs={0x2AB6C: Stub(ret=reset, args=1), 0x2A358: Stub(ret=[0] * (fail if fail is not None else 9) + [NEG], args=2),
                        0x680CC: Stub(ret=0, args=1)},
                 note="the reset's status checked (negative, then non-zero with a message and 4), then 0x55, the family, the serial from the last byte and the CRC byte"))


# ---- 0x2a164: the redirection map, the part select, the address and the 32 bytes
def page_case(name, family, first, links, select, writes_ok, reads=None, bad_crc=False):
    mp = bytearray(b"\xFF" * 256)
    for k, v in links.items():
        mp[k] = v
    payload = sealed(bytes((i * 11 + family + first) & 0xFF for i in range(30)))
    if bad_crc:
        payload = payload[:31] + bytes([payload[31] ^ 0x40])
    seq = ([0x77] if family == 9 else []) + list(payload)
    if reads is not None:
        seq = seq[:reads] + [NEG]
    add(Scenario(name="nic.read_page.%s" % name, function=0x2A164, args=(PORT, FAM, SER, CRCB, first, MAP, OUT), ram=CRC_RAM, regs={"gp": GP},
                 init=CRC_INIT + [(FAM, bytes([family])), (SER, bytes(range(0x21, 0x27))), (CRCB, b"\x5C"), (MAP, bytes(mp)), (OUT, b"\xEE" * 40)], out=[(OUT, 40)],
                 stubs={0x2A024: Stub(ret=select, args=4), 0x2A358: Stub(ret=[0] * writes_ok + [NEG], args=2), 0x29FB8: Stub(ret=seq, args=1),
                        0x680CC: Stub(ret=0, args=1)},
                 real=(0x29F44,), note="the map followed from the first page, then select, 0xf0, the address, the bytes and the CRC16 check"))


page_case("plain", 1, 0, {}, 0, 3)
page_case("plain_page5", 1, 5, {}, 0, 3)
page_case("redirect_one", 1, 0, {0: 0xFE}, 0, 3)
page_case("redirect_chain", 1, 2, {2: ~7 & 0xFF, 7: ~0x30 & 0xFF, 0x30: 0xFF}, 0, 3)
page_case("redirect_high", 1, 0, {0: 0x00, }, 0, 3)
page_case("redirect_loop", 1, 4, {4: ~4 & 0xFF}, 0, 3)
page_case("redirect_long", 1, 0, {k: ~(k + 1) & 0xFF for k in range(0, 62)}, 0, 3)
page_case("redirect_too_long", 1, 0, {k: ~(k + 1) & 0xFF for k in range(0, 70)}, 0, 3)
page_case("select_fails", 1, 0, {}, 4, 3)
page_case("select_negative", 1, 0, {}, NEG, 3)
page_case("family9", 9, 1, {}, 0, 3)
page_case("family9_page200", 9, 200, {}, 0, 3)
for k in range(3):
    page_case("write_fails.%d" % k, 1, 3, {}, 0, k)
page_case("dummy_fails", 9, 0, {}, 0, 3, reads=0)
for k in (0, 1, 17, 31):
    page_case("read_fails.%d" % k, 1, 0, {}, 0, 3, reads=k)
page_case("bad_crc", 1, 0, {}, 0, 3, bad_crc=True)
page_case("bad_crc_family9", 9, 0, {}, 0, 3, bad_crc=True)


# ---- 0x2a734: the two data pages, with the redirection map read first for a part that has one
def pages_case(name, family, select, writes_ok, page_rets, bad_page=None, read_fail=None):
    seq = []
    for p in range(8):
        data = bytes((p * 16 + i * 3 + 1) & 0xFF for i in range(8))
        pkt = sealed(data, b"\xAA\x00\x01" if p == 0 else b"")
        if bad_page == p:
            pkt = pkt[:9] + bytes([pkt[9] ^ 1])
        seq += list(pkt)
    if read_fail is not None:
        seq = seq[:read_fail] + [NEG]

    add(Scenario(name="nic.read_pages.%s" % name, function=0x2A734, args=(PORT, FAM, SER, CRCB, OUT, OUT2), ram=CRC_RAM, regs={"gp": GP},
                 init=CRC_INIT + [(FAM, bytes([family])), (SER, bytes(range(0x21, 0x27))), (CRCB, b"\x5C")],
                 stubs={0x2A024: Stub(ret=select, args=4), 0x2A358: Stub(ret=[0] * writes_ok + [NEG], args=2), 0x29FB8: Stub(ret=seq, args=1),
                        0x2A164: Stub(ret=page_rets, args=7, view=lambda m, a: (a[:5], a[6], bytes(m.model.read(a[5], 64)).hex())),
                        0x680CC: Stub(ret=0, args=2)},
                 real=(0x29F44,), note="family 9 reads both pages with an all-0xff map; another family reads its eight map pages first"))


pages_case("family9", 9, 0, 9, [0, 0])
pages_case("family9_first_fails", 9, 0, 9, [3, 0])
pages_case("family9_second_fails", 9, 0, 9, [0, 5])
pages_case("family9_negative", 9, 0, 9, [NEG, 0])
pages_case("plain", 1, 0, 9, [0, 0])
pages_case("plain_family11", 11, 0, 9, [0, 0])
pages_case("select_fails", 1, 4, 9, [0, 0])
pages_case("select_negative", 1, NEG, 9, [0, 0])
for k in range(3):
    pages_case("write_fails.%d" % k, 1, 0, k, [0, 0])
for k in (0, 9, 10, 40, 79):
    pages_case("read_fails.%d" % k, 1, 0, 9, [0, 0], read_fail=k)
for p in (0, 1, 7):
    pages_case("bad_crc.%d" % p, 1, 0, 9, [0, 0], bad_page=p)
pages_case("first_page_fails", 1, 0, 9, [6, 0])
pages_case("second_page_fails", 1, 0, 9, [0, 6])
pages_case("second_page_negative", 1, 0, 9, [0, NEG])

# ---- 0x508a0: the request record on the stack, built from the flags, filled by 0x50758 and read by 0x503d8
for i, (flags, filled, read) in enumerate([(0, 0, 1), (0x100, 0, 1), (0x200, 0, 0), (0x300, 0, 1), (0x310, 0, 1), (0x0F0 | 0x100, 0, 0), (0x1000, 0, 1), (0x3F0, 5, 1),
                                           (0x10, 0, 1), (0x100, M64, 1), (0x301, 7, 0), (M64, 0, 9), (0x0F, 0, 1), (1 << 40, 0, 1)]):
    def filler(m, a):
        return (int.from_bytes(m.model.read(a[0], 8), "big") != 0,) + tuple(a[1:])
    add(Scenario(name="nic.read_board_info_request.%d" % i, function=0x508A0, args=(0x1111 + i, 0x2222 + i, flags, 0x3333 + i),
                 stubs={0x50758: Stub(ret=filled, args=4, view=filler),
                        0x503D8: Stub(ret=read, args=3, view=lambda m, a: (a[0], a[2], int.from_bytes(m.model.read(a[1], 8), "big") != 0))},
                 note="6 without a bit of 0x300; else the filler's non-zero answer, else 0 or 4 by the reader's answer"))

# ---- 0x1c9d4: ten length-prefixed fields copied into the record (the copy routine runs for real)
PP, SRCBUF, REC = BUF + 0x100, BUF + 0x200, BUF + 0x1000


def fields_case(i, lengths):
    r = random.Random(900 + i)
    src = b""
    for n in lengths:
        high = r.choice((0x00, 0x40, 0x80, 0xC0))
        src += bytes([high | n]) + bytes(r.randrange(1, 255) for _ in range(n))
    src += b"\xEE" * 8
    add(Scenario(name="nic.copy_ten_fields.%d" % i, function=0x1C9D4, args=(PP, REC), ram=RAM, ret_bits=0, real=(0x64BE8,),
                 init=[(PP, dword(SRCBUF)), (SRCBUF, src), (REC, b"\xAA" * 0x100)], out=[(PP, 8), (REC, 0x100)],
                 note="each field's length byte kept whole, its text copied with the low six bits as the count, the source pointer moved past all ten"))


for i, lengths in enumerate([[0] * 10, [1] * 10, [5, 6, 7, 8, 9, 10, 11, 12, 13, 14], [63, 0, 1, 0, 2, 0, 3, 0, 4, 0], [0, 0, 0, 0, 0, 0, 0, 0, 0, 20], [20, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                             [8] * 10, [3, 1, 4, 1, 5, 9, 2, 6, 5, 3]]):
    fields_case(i, lengths)
