"""Record the SCSI routines of the 4.18 firmware: tools/re-run --workspace DIR python3 rec/scsi_scenarios.py > scsi_stock.txt

DIR/rec holds uc.py, scsi_engine.py, fw418.flat and this script. Writes the fixture
src/scsi_stock_tests.rs replays. Arguments written cdb:NAME or cb:NAME are the stock addresses of
a command block template or a callback; the replay uses its own copy of them.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import scsi_engine as E
from scsi_engine import MANUAL, USER, Stock

CDB = {"inquiry": 0x8105B5B0, "read10": 0x8105B5B8, "write10": 0x8105B5C4, "capacity": 0x8105B5D0,
       "defect": 0x8105B5DC, "reassign": 0x8105B5E8, "sense": 0x8105B5F0, "tur": 0x8105B5F8,
       "diag": 0x8105B600, "modesense": 0x8105B608, "modeselect": 0x8105B610, "format": 0x8105B618,
       "start": 0x8105B620, "blocksize": 0x8105B628}
CB = {"02985c": 0x8102985C, "02987c": 0x8102987C}
UNITS = 0x8106EF00
MEDIA = 0x8106F680
REQUEST = 0x8106F720
MAGIC = 0x0BE5A941


class Sc(Stock):
    def CALL(self, name, *args):
        """Arguments may be numbers or the cdb:/cb: names."""
        real = [CDB[a[4:]] if isinstance(a, str) and a.startswith("cdb:") else CB[a[3:]] if isinstance(a, str) else a
                for a in args]
        mark = len(self.out)
        ret = super().CALL(name, *real)
        words = self.out[mark].split(" ")
        for i, a in enumerate(args):
            if isinstance(a, str):
                words[2 + i] = a
        self.out[mark] = " ".join(words)
        return ret


def dev(ctrl, tgt, part=0):
    return ctrl << 9 | tgt << 5 | part


def unit(sc, n=0, ctrl=0, tgt=1, blk=0x200, flags=0, header=True, parts=((0x1000, 0x20, 0), (0x800, 0x1020, 3)),
         inquiry=0, lock=0x1111):
    """A unit as the open leaves it, in memory of its own, and its entry in the unit table."""
    u = MANUAL + n * 0x1000
    sub, cap, sense, inq = u + 0x400, u + 0x500, u + 0x540, u + 0x580
    sc.W32(u + 0x314, sub)
    sc.W32(u + 0x318, cap)
    sc.W32(u + 0x31C, blk)
    sc.W32(u + 0x320, sense)
    sc.W32(u + 0x364, inq)
    sc.W8(inq, inquiry)
    sc.W32(u + 0x354, lock)
    sc.W32(u + 0x21C, dev(ctrl, tgt))
    if flags:
        sc.W16(u + 0x350, flags)
    sc.W32(sub + 0x14, u)
    sc.STR(sub + 0x1D, bytes([ctrl, tgt, 0]))
    sc.W32(UNITS + ctrl * 0x40 + tgt * 4, u)
    if header:
        sc.W32(u, MAGIC)
        for i, (blocks, first, kind) in enumerate(parts):
            sc.W32(u + 0x138 + 12 * i, blocks)
            sc.W32(u + 0x13C + 12 * i, first)
            sc.W32(u + 0x140 + 12 * i, kind)
    return u


def request(sc, addr, flags=0, count=0, buf=0, block=0, device=0):
    sc.W32(addr + 8, flags)
    sc.W32(addr + 0x1C, device)
    sc.W32(addr + 0x24, count)
    sc.W32(addr + 0x28, buf)
    sc.W32(addr + 0x2C, block)


def entry(sc, addr, op, ctrl=0, tgt=1, part=0, buf=0, count=0, block=0, mode=0):
    """An open file entry: operation, key, partition, buffer, count, block, unit and mode words."""
    sc.W32(addr + 0x00, op)
    sc.W32(addr + 0x04, tgt)
    sc.W32(addr + 0x08, part)
    sc.W32(addr + 0x0C, buf)
    sc.W32(addr + 0x10, count)
    sc.W32(addr + 0x1C, block)
    sc.W32(addr + 0x24, ctrl)
    sc.W32(addr + 0x2C, mode)


def sense_block(key=0, asc=0, ascq=0, info=None, ili=False, deferred=False, sks=None, first=0x70):
    s = bytearray(18)
    s[0] = first | (1 if deferred else 0) | (0x80 if info is not None else 0)
    s[2] = key | (0x20 if ili else 0)
    if info is not None:
        s[3:7] = struct.pack(">I", info)
    s[7] = 10
    s[0xC], s[0xD] = asc, ascq
    if sks is not None:
        s[0xF] = sks[0]
        s[0x10:0x12] = struct.pack(">H", sks[1])
    return bytes(s)


def mode_sense(wp=False, descriptor=None, page3=None, length=None, size=None):
    """MODE SENSE data: header (length, 0, device byte, descriptor length), descriptor, pages."""
    desc = b""
    if descriptor is not None:
        desc = bytes(4) + descriptor.to_bytes(4, "big")
    body = bytes([0, 0, 0x80 if wp else 0, len(desc)]) + desc
    if page3 is not None:
        body += bytes([0x03, 0x16]) + bytes(10) + page3.to_bytes(2, "big") + bytes(10)
    n = len(body) - 1 if length is None else length
    return bytes([n]) + body[1:]


def run(sc, name):
    return sc.done(name)


# ---------------------------------------------------------------- scenarios
def glue():
    sc = Sc()
    sc.STR(USER + 0x100, b"dks\0")
    sc.CALL("fn_022a20", USER + 0x100, USER + 0x200, 0, 1, 2)
    sc.CALL("fn_022a20", USER + 0x100, USER + 0x200, 9, 15, 7)
    sc.STR(USER + 0x20, bytes(range(0x30, 0x50)))
    sc.CALL("fn_022a74", USER + 0x20, USER + 0x40, 0x10)
    sc.CALL("fn_022a98", USER + 0x24, USER + 0x60, 5)
    q = USER + 0x300
    for i in range(1, 4):
        request(sc, USER + 0x340 + 0x40 * i)
    sc.CALL("fn_022abc", q, USER + 0x380)
    sc.CALL("fn_022abc", q, USER + 0x3C0)
    sc.CALL("fn_022abc", q, USER + 0x400)
    r = USER + 0x500
    sc.W32(r + 8, 4)
    sc.W8(r + 0x20, 0x11)
    sc.CALL("fn_022b00", r)
    sc.W32(r + 8, 4)
    sc.W8(r + 0x20, 0)
    sc.CALL("fn_022b00", r)
    sc.W32(r + 8, 1)
    sc.W8(r + 0x20, 9)
    sc.CALL("fn_022b00", r)
    sc.CALL("fn_022b3c", 0x40)
    sc.CALL("fn_022b3c", 0)
    sc.CALL("fn_022b5c", 0x81400000)
    return run(sc, "glue")


def arp():
    sc = Sc()
    # Addresses in one bucket: the hash of an address is ((a >> 16) ^ a) & 0x7fff, mod 19.
    keys, a = [], 0x0A000001
    while len(keys) < 8:
        h = (((a >> 16) ^ a) & 0x7FFF) % 19
        if h == 7:
            keys.append(a)
        a += 1
    for i, k in enumerate(keys):
        sc.W32(USER + 4 * i, k)
    for i in range(len(keys)):
        sc.CALL("fn_027154", USER + 4 * i)
    sc.CALL("fn_027154", USER)
    sc.W32(USER + 0x40, 0x0A000002)
    sc.CALL("fn_027154", USER + 0x40)
    sc.CALL("fn_02714c", 0x8106EA10 + 12 * 5 * 7)
    sc.CALL("fn_027280")
    return run(sc, "arp")


def sense_decode():
    sc = Sc()
    u = unit(sc, 0, parts=((0x1000, 0x20, 0), (0x800, 0x1020, 3)))
    s = USER + 0x400
    d = dev(0, 1, 1)
    cases = [
        sense_block(first=0x00), sense_block(key=0), sense_block(key=6, asc=0x28), sense_block(key=2, asc=4),
        sense_block(key=3, asc=0x11, info=0x1040), sense_block(key=3, asc=0x11, info=0x1020 + 5),
        sense_block(key=3, asc=0), sense_block(key=3, asc=0x29), sense_block(key=1, asc=0x19),
        sense_block(key=1, asc=0x17), sense_block(key=5, asc=0x24, ascq=3, sks=(0xC8, 0x0102)),
        sense_block(key=5, asc=0x26, sks=(0x80, 7)), sense_block(key=4, asc=0x65), sense_block(key=4, asc=0x7F, ascq=1),
        sense_block(key=3, asc=0x64), sense_block(key=5, asc=0x89), sense_block(key=3, asc=0x30, ili=True, deferred=True),
        sense_block(key=11, asc=0x47, info=0x20), sense_block(key=7, asc=0x27, first=0x71),
        sense_block(key=3, asc=0x22, sks=(0x08, 0)), sense_block(key=15, asc=0x58),
    ]
    for c in cases:
        sc.STR(s, c)
        sc.CALL("fn_02904c", u, s, d)
    # Device type 5 and the audio text; then the ready check silences "not ready".
    sc.W8(u + 0x580, 5)
    for c in (sense_block(key=5, asc=0x89), sense_block(key=3, asc=0x70)):
        sc.STR(s, c)
        sc.CALL("fn_02904c", u, s, d)
    sc.W16(u + 0x350, 2)
    for c in (sense_block(key=2, asc=4), sense_block(key=2, asc=5)):
        sc.STR(s, c)
        sc.CALL("fn_02904c", u, s, d)
    sc.W32(0x8106F680, 0)
    sc.STR(s, sense_block(key=2, asc=4))
    sc.CALL("fn_02904c", u, s, dev(1, 3, 0))
    return run(sc, "sense_decode")


def status_flow():
    sc = Sc()
    u = unit(sc, 0)
    d = dev(0, 1)
    sense = u + 0x540
    sc.CALL("fn_028ed8", u, 0, 1)
    sc.CALL("fn_028ed8", u, 8, 1)
    sc.CALL("fn_028ed8", u, 3, 0)
    sc.SCSI(0, 0, sense_block(key=6, asc=0x28))
    sc.CALL("fn_028ed8", u, 2, 1)
    sc.SCSI(0, 0, sense_block(key=3, asc=0x11, info=0x25))
    sc.CALL("fn_028ed8", u, 2, 0)
    sc.SCSI(2, 0, b"")
    sc.CALL("fn_028ed8", u, 2, 1)
    sc.SCSI(0, 2, b"")
    sc.CALL("fn_028ed8", u, 2, 0)
    sc.SCSI(0, 0, sense_block(key=0))
    sc.CALL("fn_028ed8", u, 0x102, 1)
    # Polled commands: success, busy twice, check condition with unit attention, host errors.
    inq = u + 0x580
    sc.CALL("fn_028d58", u, "cdb:inquiry", 6, 6000, inq, 1, 1)
    sc.SCSI(0, 8)
    sc.SCSI(0, 8)
    sc.CALL("fn_028d58", u, "cdb:tur", 6, 6000, 0, 0, 1)
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=6, asc=0x29))
    sc.CALL("fn_028d58", u, "cdb:tur", 6, 6000, 0, 0, 1)
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=5, asc=0x24))
    sc.CALL("fn_028d58", u, "cdb:tur", 6, 6000, 0, 0, 0)
    for h in (2, 2, 2, 2, 2):
        sc.SCSI(h, 0)
    sc.CALL("fn_028d58", u, "cdb:inquiry", 6, 6000, inq, 1, 1)
    for h in (6,):
        sc.SCSI(h, 0)
    sc.CALL("fn_028d58", u, "cdb:inquiry", 6, 6000, inq, 1, 1)
    sc.SCSI(5, 0)
    sc.CALL("fn_028d58", u, "cdb:inquiry", 6, 6000, inq, 1, 1)
    sc.SCSI(1, 0)
    sc.CALL("fn_028d58", u, "cdb:inquiry", 6, 6000, inq, 1, 1)
    sc.SCSI(2, 0)
    sc.SCSI(0, 0)
    sc.CALL("fn_028d58", u, "cdb:diag", 6, 12000, 0, 0, 0)
    sc.SCSI(0, 3)
    sc.CALL("fn_028d58", u, "cdb:diag", 6, 12000, 0, 0, 0)
    return run(sc, "status_flow")


def ready_loops():
    sc = Sc()
    u = unit(sc, 0)
    sc.CALL("fn_029550", u, 1)
    sc.SCSI(0, 8)
    sc.SCSI(0, 8)
    sc.CALL("fn_029550", u, 0)
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=6, asc=0x29))
    sc.CALL("fn_029550", u, 1)
    # not ready: sense "logical unit not ready" (key 2, asc 4) asks for a start; the start works.
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=2, asc=4))
    sc.SCSI(0, 0)
    sc.CALL("fn_029550", u, 1)
    # start answers 4 again, then ready.
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=2, asc=4))
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=2, asc=4))
    sc.CALL("fn_029550", u, 0)
    # an error the loop gives up on, and one that is not retried
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=3, asc=0x11))
    sc.CALL("fn_029550", u, 1)
    sc.SCSI(0, 3)
    sc.CALL("fn_029550", u, 1)
    # adapter errors until the tries run out: 41 commands, the last one the last
    for _ in range(0x29):
        sc.SCSI(2, 0)
    sc.CALL("fn_029550", u, 1)
    # busy status all the way: 41 commands with a pause each but the last
    for _ in range(0x29):
        sc.SCSI(0, 8)
    sc.CALL("fn_029550", u, 0)
    # start-unit paths
    sc.CALL("fn_029704", u, 1)
    sc.SCSI(2, 0)
    sc.CALL("fn_029704", u, 0)
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=2, asc=4))
    sc.CALL("fn_029704", u, 1)
    return run(sc, "ready_loops")


def sizes():
    sc = Sc()
    u = unit(sc, 0)
    cap = u + 0x500
    # capacity: answer 0x1fff (last block) -> 0x2000; failure restores the word.
    sc.W32(cap, 0x55)
    sc.SCSI(0, 0, struct.pack(">II", 0x1FFF, 0x200))
    sc.CALL("fn_02992c", u)
    sc.W32(cap, 0x66)
    sc.SCSI(0, 0, struct.pack(">II", 0x1FFF, 0x200))
    sc.SCSI(0, 8)
    sc.SCSI(0, 8)
    sc.SCSI(3, 0)
    sc.CALL("fn_02992c", u)
    sc.SCSI(6, 0)
    sc.CALL("fn_02992c", u)
    # block size by MODE SENSE
    for data in (mode_sense(descriptor=0x400), mode_sense(wp=True, descriptor=0x800), mode_sense(descriptor=0, page3=0x100),
                 mode_sense(page3=0x200, wp=True), mode_sense(), mode_sense(descriptor=0, length=3)):
        sc.SCSI(0, 0, data)
        sc.CALL("fn_0299b0", u)
    sc.SCSI(6, 0)
    sc.CALL("fn_0299b0", u)
    # set the block size
    sc.W32(u + 0x31C, 0x200)
    sc.CALL("fn_029b4c", u, 0x200)
    sc.SCSI(0, 0)
    sc.SCSI(0, 0, mode_sense(descriptor=0x400))
    sc.CALL("fn_029b4c", u, 0x400)
    sc.SCSI(0, 0)
    sc.SCSI(0, 0, mode_sense(descriptor=0x200))
    sc.CALL("fn_029b4c", u, 0x800)
    # open masks
    sc.CALL("fn_02989c", u)
    sc.W16(u + 0x32A, 1)
    sc.CALL("fn_02989c", u)
    sc.W16(u + 0x324, 4)
    sc.W16(u + 0x32A, 0)
    sc.CALL("fn_02989c", u)
    return run(sc, "sizes")


def polled_io():
    sc = Sc()
    u = unit(sc, 0)
    buf = USER + 0x800
    # 028c0c: read, write, write protected, host error, status error
    sc.SCSI(0, 0, bytes(range(16)))
    sc.CALL("fn_028c0c", u, buf, 0x100, 2, "cdb:read10")
    sc.CALL("fn_028c0c", u, buf, 0x123456, 1, "cdb:write10")
    sc.SCSI(2, 0)
    sc.CALL("fn_028c0c", u, buf, 0, 1, "cdb:read10")
    sc.SCSI(0, 8)
    sc.CALL("fn_028c0c", u, buf, 0, 1, "cdb:read10")
    sc.W16(u + 0x350, 1)
    sc.CALL("fn_028c0c", u, buf, 0, 1, "cdb:read10")
    sc.CALL("fn_028c0c", u, buf, 0, 1, "cdb:write10")
    return run(sc, "polled_io")


def queued_io(name, steps):
    sc = Sc()
    u = unit(sc, 0, parts=((0x1000, 0x20, 0), (0x800, 0x1020, 3)))
    steps(sc, u)
    return run(sc, name)


def io_ok(sc, u):
    e = USER + 0x1000
    buf = USER + 0x800
    # read 3 blocks of partition 0 at block 4; then a write of 1; then a read of 64 blocks
    entry(sc, e, 3, buf=buf, count=0x600, block=4)
    sc.SCSI(0, 0, bytes(range(32)))
    sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 4, buf=buf, count=0x200, block=0x10, part=1)
    sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 3, buf=buf, count=0x8000, block=0)
    sc.CALL("fn_0272c8", 0, e)
    for count, op in ((0x10000, 3), (0x20000, 3), (0x400, 4), (0x1800, 4), (0x40000, 3)):
        entry(sc, e, op, buf=buf, count=count, block=0x40)
        sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 3, buf=buf, count=0, block=0)
    sc.CALL("fn_0272c8", 0, e)
    sc.SET("DEBUG", 1)
    entry(sc, e, 3, buf=buf, count=0x200, block=0xFFF)
    sc.CALL("fn_0272c8", 0, e)
    sc.SET("DEBUG", 0)
    # errors: past the end, negative block, odd count, no unit, write protected, unit attention flag
    entry(sc, e, 3, buf=buf, count=0x400, block=0xFFF)
    sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 3, buf=buf, count=0x200, block=0x80000000)
    sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 3, buf=buf, count=0x180, block=0)
    sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 3, buf=buf, count=0x200, block=0, tgt=5)
    sc.CALL("fn_0272c8", 0, e)
    sc.W8(MEDIA + 1, 1)
    entry(sc, e, 3, buf=buf, count=0x200, block=0)
    sc.CALL("fn_0272c8", 0, e)
    sc.W16(u + 0x350, 1)
    entry(sc, e, 4, buf=buf, count=0x200, block=0)
    sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 3, buf=buf, count=0x200, block=0)
    sc.CALL("fn_0272c8", 0, e)
    # read status, bad operations
    entry(sc, e, 6, block=0x10)
    sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 6, block=0x1000)
    sc.CALL("fn_0272c8", 0, e)
    for op in (5, 7, 10, 0x11, 0x20):
        entry(sc, e, op)
        sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 0)
    sc.CALL("fn_0272c8", 0, e)
    sc.CALL("fn_027380", e)


def io_errors(sc, u):
    e = USER + 0x1000
    buf = USER + 0x800
    entry(sc, e, 3, buf=buf, count=0x200, block=0)
    # busy then good
    sc.SCSI(0, 8)
    sc.CALL("fn_0272c8", 0, e)
    # busy for good: five times
    for _ in range(5):
        sc.SCSI(0, 8)
    sc.CALL("fn_0272c8", 0, e)
    # check condition, sense says unit attention, then good
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=6, asc=0x28))
    sc.CALL("fn_0272c8", 0, e)
    # check condition, medium error, retried until it gives up
    for _ in range(6):
        sc.SCSI(0, 2)
        sc.SCSI(0, 0, sense_block(key=3, asc=0x11, info=0x20))
    sc.CALL("fn_0272c8", 0, e)
    # the request sense fails: busy, previous failure, host errors
    sc.SCSI(0, 2)
    sc.SCSI(0, 8)
    sc.SCSI(0, 0, sense_block(key=3, asc=0x11))
    sc.CALL("fn_0272c8", 0, e)
    sc.SCSI(0, 2)
    sc.SCSI(3, 0)
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=1, asc=0x18))
    sc.CALL("fn_0272c8", 0, e)
    for _ in range(5):
        sc.SCSI(0, 2)
        sc.SCSI(0, 3)
    sc.CALL("fn_0272c8", 0, e)
    # host errors: timeout then good, reset, aborted, unknown, unexpected status
    sc.SCSI(2, 0)
    sc.CALL("fn_0272c8", 0, e)
    sc.SCSI(5, 0)
    sc.CALL("fn_0272c8", 0, e)
    sc.SCSI(6, 0)
    sc.CALL("fn_0272c8", 0, e)
    sc.SCSI(9, 0)
    sc.CALL("fn_0272c8", 0, e)
    sc.SCSI(0, 0x18)
    sc.CALL("fn_0272c8", 0, e)
    for _ in range(5):
        sc.SCSI(0, 0x18)
    sc.CALL("fn_0272c8", 0, e)
    for _ in range(5):
        sc.SCSI(2, 0)
    sc.CALL("fn_0272c8", 0, e)
    # two requests queued behind each other
    sc.W8(u + 0x280, 1)
    sc.CALL("fn_0272c8", 0, e)


def callbacks(sc, u):
    """The completion routines called directly with a sub-channel, to reach each of their branches."""
    sub = u + 0x400
    req = USER + 0x1100
    for host, status in [(0, 0), (0, 8), (0, 2), (0, 5), (2, 0), (5, 0), (6, 0), (3, 0)]:
        for tries in (0, 4):
            request(sc, req, flags=9, count=0x200, buf=USER + 0x800, block=0, device=dev(0, 1))
            sc.W32(sub + 8, req)
            sc.W32(sub + 0x18, host)
            sc.W8(sub + 0x1C, status)
            sc.W8(u + 0x363, tries)
            sc.W32(u + 0x274, req)
            sc.CALL("fn_028774", sub)
    # request sense completions
    for host, status in [(0, 0), (0, 8), (0, 2), (3, 0)]:
        for tries in (0, 2, 4):
            request(sc, req, flags=9, count=0x200, buf=USER + 0x800, block=0, device=dev(0, 1))
            sc.W32(sub + 8, u + 0x200)
            sc.W32(sub + 0x18, host)
            sc.W8(sub + 0x1C, status)
            sc.W8(u + 0x363, tries)
            sc.W32(u + 0x274, req)
            sc.W32(u + 0x320 + 0, u + 0x540)
            sc.STR(u + 0x540, sense_block(key=3, asc=0x11))
            sc.CALL("reqsense", sub)
    sc.CALL("fn_027288", "cb:02985c", u, 0x64, req)
    sc.CALL("fn_027288", "cb:02987c", sub, 0x32, 0)
    sc.CALL("fn_02985c", u, req)
    sc.CALL("fn_02987c", sub, 0)
    sc.CALL("fn_028adc", u, req)
    # a request finishing with another queued behind it starts the next; the same from the polled path
    first, second, third = USER + 0x1100, USER + 0x1200, USER + 0x1300
    for r in (first, second, third):
        request(sc, r, flags=9, count=0x400, buf=USER + 0x800, block=0x10, device=dev(0, 1))
    sc.W32(first + 0x14, second)
    sc.W32(second + 0x14, third)
    sc.W32(u + 0x260 + 0x14, first)
    sc.W32(u + 0x260 + 0x44, 3)
    sc.W8(u + 0x363, 2)
    sc.CALL("fn_028adc", u, first)
    sc.W32(u + 0x260 + 0x14, third)
    sc.W32(third + 0x14, 0)
    sc.CALL("fn_0294c4", u)
    sc.CALL("fn_0294c4", u)
    sc.CALL("fn_029414", u)
    sc.CALL("fn_0294c4", u)
    sc.W32(u + 0x314, 0)
    sc.CALL("fn_027664", u, 1)
    sc.CALL("fn_027884", u)


def open_close():
    sc = Sc()
    sc.SET("CTRLS", 2)
    e = USER + 0x1000
    d0 = dev(0, 1, 0)
    header = bytes([0xA9, 0x41, 0xE5, 0x0B]) + bytes(508)
    inq = lambda t: bytes([t, 0, 2, 2, 0x1F])
    # first open: all good; the header is valid
    sc.SCSI(0, 0, inq(0))               # INQUIRY
    sc.SCSI(0, 0)                       # test unit ready
    sc.SCSI(0, 0, mode_sense(descriptor=0x200))  # MODE SENSE
    sc.SCSI(0, 0, header)               # READ(10) of the header
    sc.VH(1)
    sc.CALL("fn_0278fc", d0, 0, 4)
    # an open of the same disk whose ready check fails
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=3, asc=0x11))
    sc.CALL("fn_0278fc", d0, 0, 4)
    # a second open of the same disk and another partition; then closes
    sc.SCSI(0, 0)
    sc.CALL("fn_0278fc", dev(0, 1, 1), 0, 4)
    sc.SCSI(0, 0)
    sc.CALL("fn_0278fc", dev(0, 1, 9), 0, 4)
    sc.CALL("fn_027cb0", dev(0, 1, 9), 0, 4)
    sc.CALL("fn_027cb0", dev(0, 1, 1), 0, 4)
    sc.CALL("fn_027cb0", d0, 0, 4)
    # opened as another kind (1), closed as another kind
    sc.SCSI(0, 0, inq(0))
    sc.SCSI(0, 0)
    sc.SCSI(0, 0, mode_sense(descriptor=0x200))
    sc.SCSI(0, 0, header)
    sc.VH(1)
    sc.CALL("fn_0278fc", d0, 0, 1)
    sc.CALL("fn_027cb0", d0, 0, 1)
    # closes of a disk that is not open, a controller that is not there
    sc.CALL("fn_027cb0", dev(1, 3, 0), 0, 4)
    sc.CALL("fn_0278fc", dev(5, 3, 0), 0, 4)
    # open failures
    sc.ALLOC(0)
    sc.CALL("fn_0278fc", dev(0, 2, 0), 0, 4)
    sc.SCSI(3, 0)
    for _ in range(5):
        sc.SCSI(3, 0)
    sc.CALL("fn_0278fc", dev(0, 2, 0), 0, 4)
    sc.SCSI(0, 0, inq(1))               # a tape
    sc.CALL("fn_0278fc", dev(0, 2, 0), 0, 4)
    sc.SCSI(0, 0, inq(5))               # a CD-ROM: no per-unit work
    for _ in range(0x29):
        sc.SCSI(2, 0)
    sc.CALL("fn_0278fc", dev(0, 2, 0), 0, 4)
    sc.SCSI(0, 0, inq(4))
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=3, asc=0x11))
    sc.CALL("fn_0278fc", dev(0, 2, 0), 0, 4)
    # invalid header, and a header read that fails
    sc.SCSI(0, 0, inq(5))
    sc.SCSI(0, 0)
    sc.SCSI(0, 0, mode_sense(descriptor=0x800))
    sc.SCSI(0, 0, header)
    sc.VH(0)
    sc.CALL("fn_0278fc", dev(0, 3, 0), 0, 4)
    sc.CALL("fn_0278fc", dev(0, 3, 2), 0, 4)     # opening a partition of a disk with no header
    sc.CALL("fn_027cb0", dev(0, 3, 2), 0, 4)
    sc.CALL("fn_027cb0", dev(0, 3, 0), 0, 4)
    sc.SCSI(0, 0, inq(7))
    sc.SCSI(0, 0)
    sc.SCSI(0, 0, mode_sense(wp=True, descriptor=0x200))
    sc.SCSI(3, 0)
    sc.CALL("fn_0278fc", dev(1, 3, 0), 0, 4)
    # an open that fails on the first try at ready, and one that finds an empty partition
    sc.SCSI(0, 0, inq(0))
    sc.SCSI(0, 2)
    sc.SCSI(0, 0, sense_block(key=3, asc=0x11))
    sc.CALL("fn_0278fc", dev(1, 4, 0), 0, 4)
    return run(sc, "open_close")


def driver_open():
    sc = Sc()
    sc.SET("CTRLS", 2)
    e = USER + 0x1000
    header = bytes([0xA9, 0x41, 0xE5, 0x0B]) + bytes(508)
    sc.SCSI(0, 0, bytes([0, 0, 2, 2, 0x1F]))
    sc.SCSI(0, 0)
    sc.SCSI(0, 0, mode_sense(descriptor=0x200))
    sc.SCSI(0, 0, header)
    sc.VH(1)
    entry(sc, e, 1, ctrl=0, tgt=1, part=0, mode=1)
    sc.CALL("fn_0272c8", 0, e)
    # the unit now exists: read, status, close
    entry(sc, e, 3, ctrl=0, tgt=1, part=0, buf=USER + 0x800, count=0x200, block=0)
    sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 2, ctrl=0, tgt=1, part=0, mode=1)
    sc.CALL("fn_0272c8", 0, e)
    # open of a controller that is missing, and an open that finds the unit busy (sub-channel refused)
    entry(sc, e, 1, ctrl=6, tgt=1, part=0)
    sc.CALL("fn_0272c8", 0, e)
    sc.ALLOC(0)
    entry(sc, e, 1, ctrl=0, tgt=4, part=0)
    sc.CALL("fn_0272c8", 0, e)
    entry(sc, e, 2, ctrl=0, tgt=4, part=0)
    sc.CALL("fn_0272c8", 0, e)
    sc.CALL("fn_0276c8")
    sc.CALL("fn_0276c8")
    return run(sc, "driver_open")


def ioc(sc, d, cmd, arg):
    sc.SET("DISKERR", 0)
    sc.CALL("fn_027de4", d, cmd, arg, 0)


def ioctls():
    sc = Sc()
    sc.SET("CTRLS", 2)
    u = unit(sc, 0, parts=((0x1000, 0x20, 0), (0x800, 0x1020, 3)))
    d = dev(0, 1, 0)
    arg = USER + 0x600
    sc.STR(arg, bytes(range(1, 0x41)))
    # copy the header out, in (valid and not), and the commands
    ioc(sc, d, 0x6406, arg)
    header = bytes([0xA9, 0x41, 0xE5, 0x0B]) + bytes(range(100)) + bytes(408)
    sc.STR(arg + 0x100, header)
    sc.VH(1)
    ioc(sc, d, 0x6407, arg + 0x100)
    sc.VH(0)
    ioc(sc, d, 0x6407, arg + 0x100)
    ioc(sc, d, 0x6408, arg)
    ioc(sc, d, 0x6409, arg)
    sc.SCSI(3, 0)
    for _ in range(5):
        sc.SCSI(3, 0)
    ioc(sc, d, 0x6409, arg)
    ioc(sc, d, 0x640A, arg)
    # mode sense: pass-through of a page into the user's buffer
    sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, 0x20, 0x01000000))
    sc.SCSI(0, 0, bytes(range(0x40, 0x60)))
    ioc(sc, d, 0x640B, arg + 0x200)
    sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, 0x2000, 0))
    ioc(sc, d, 0x640B, arg + 0x200)
    sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, 0x20, 0x08000000))
    sc.SCSI(0, 3)
    for _ in range(5):
        sc.SCSI(0, 3)
    ioc(sc, d, 0x640B, arg + 0x200)
    # mode select: copy in, select, ready check, new block size
    sc.STR(USER + 0x700, bytes(range(0x80, 0xA0)))
    sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, 0x20, 0))
    sc.SCSI(0, 0)
    sc.SCSI(0, 0)
    sc.SCSI(0, 0, mode_sense(descriptor=0x200))
    ioc(sc, d, 0x640C, arg + 0x200)
    sc.SCSI(3, 0)
    sc.SCSI(3, 0)
    sc.SCSI(3, 0)
    sc.SCSI(3, 0)
    sc.SCSI(3, 0)
    sc.SCSI(3, 0)
    ioc(sc, d, 0x640C, arg + 0x200)
    sc.SCSI(0, 0)
    sc.SCSI(0, 3)
    sc.SCSI(0, 3)
    sc.SCSI(0, 3)
    sc.SCSI(0, 3)
    sc.SCSI(0, 3)
    sc.SCSI(0, 3)
    ioc(sc, d, 0x640C, arg + 0x200)
    sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, 0x2000, 0))
    ioc(sc, d, 0x640C, arg + 0x200)
    # capacity
    sc.SCSI(0, 0, struct.pack(">II", 0xFFF, 0x200))
    ioc(sc, d, 0x640D, arg + 0x300)
    sc.SCSI(3, 0)
    for _ in range(5):
        sc.SCSI(3, 0)
    ioc(sc, d, 0x640D, arg + 0x300)
    # read defect data
    sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, 0x30, 0x04000000))
    sc.SCSI(0, 0, bytes(range(0x30)))
    ioc(sc, d, 0x640E, arg + 0x200)
    sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, 0x64001, 0))
    ioc(sc, d, 0x640E, arg + 0x200)
    sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, 0x10, 0))
    sc.SCSI(3, 0)
    for _ in range(5):
        sc.SCSI(3, 0)
    ioc(sc, d, 0x640E, arg + 0x200)
    # reassign
    ioc(sc, d, 0x640F, 0x01020304)
    sc.SCSI(3, 0)
    for _ in range(5):
        sc.SCSI(3, 0)
    ioc(sc, d, 0x640F, 0x01020304)
    # inquiry
    sc.SCSI(0, 0, bytes(range(0x50, 0x74)))
    ioc(sc, d, 0x6418, arg + 0x400)
    sc.SCSI(3, 0)
    for _ in range(5):
        sc.SCSI(3, 0)
    ioc(sc, d, 0x6418, arg + 0x400)
    # mode byte
    ioc(sc, d, 0x641A, 0x11)
    ioc(sc, d, 0x641A, 0x31)
    # block size
    sc.STR(arg + 0x300, struct.pack(">I", 0x200))
    ioc(sc, d, 0x641D, arg + 0x300)
    sc.STR(arg + 0x300, struct.pack(">I", 0x400))
    sc.SCSI(0, 0)
    sc.SCSI(0, 0, mode_sense(descriptor=0x400))
    ioc(sc, d, 0x641D, arg + 0x300)
    sc.STR(arg + 0x300, struct.pack(">I", 0x800))
    sc.SCSI(0, 0)
    sc.SCSI(0, 0, mode_sense(descriptor=0x400))
    ioc(sc, d, 0x641D, arg + 0x300)
    # unknown commands
    for c in (0x6405, 0x6410, 0x6419, 0x641B, 0x641E, 0x7000):
        ioc(sc, d, c, arg)
    # through the driver entry
    e = USER + 0x1000
    entry(sc, e, 0x10, ctrl=0, tgt=1, part=0)
    sc.W32(e + 0x0C, 0x641A)
    sc.W32(e + 0x10, 0x05)
    sc.CALL("fn_0272c8", 0, e)
    sc.W32(e + 0x10, 0xE5)
    sc.CALL("fn_0272c8", 0, e)
    # the length limits: the largest accepted length and the first refused one
    for length, scsi in ((0x1000, True), (0x1001, False)):
        sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, length, 0))
        if scsi:
            sc.SCSI(0, 0, bytes(range(1, 0x31)))
        ioc(sc, d, 0x640B, arg + 0x200)
    sc.STR(arg + 0x200, struct.pack(">III", USER + 0x700, 0x64000, 0))
    sc.SCSI(0, 0, bytes(range(1, 0x31)))
    ioc(sc, d, 0x640E, arg + 0x200)
    return run(sc, "ioctls")


def units():
    sc = Sc()
    sc.CALL("fn_0277ec")
    sc.CALL("fn_0277ec")
    u = unit(sc, 0)
    sc.CALL("fn_027884", u)
    u2 = unit(sc, 1, ctrl=1, tgt=2)
    sc.CALL("fn_027840", u2)
    return run(sc, "units")


def main():
    scenarios = [
        glue(), arp(), sense_decode(), status_flow(), ready_loops(), sizes(), polled_io(),
        queued_io("io_ok", io_ok), queued_io("io_errors", io_errors), queued_io("callbacks", callbacks),
        open_close(), driver_open(), ioctls(), units(),
    ]
    print("# Recorded from the 4.18 firmware routines under an emulator; see scsi_stock_tests.rs.")
    for s in scenarios:
        print("\n".join(s))


main()
