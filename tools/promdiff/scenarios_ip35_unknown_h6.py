"""Package ip35-unknown-h6 of the IP35 PROM rebuild: leftover routines in ip35/prom/src/unknown.rs: the number reader with size
suffixes (0x38eb0), the number-to-text routine with a radix prefix (0x39244), the character send of the slice console
(0x3cefc), the router board text copier (0x59c40), the stop code poster (0x65670) and the router neighbour agreement (0x5e4fc).

Callees are stubs; the routines that call through the global pointer table get its slots set to flash-window addresses.
Stack addresses are never logged: the stubs that receive one log what it holds instead.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, dword

WINDOW = 0xC000_0000_1FC0_0000
RAM = [(BUF, BUF + 0x30000)]
GP = BUF + 0x20000
SEXT = lambda v: ((v & 0xFFFF_FFFF) ^ 0x8000_0000) - 0x8000_0000


def add(scn, same_count=False):
    # same_count=False: the rebuilds retire a few instructions fewer or more than SGI's (delay slots, folded tests)
    scn.same_count = same_count
    ALL.append(scn)
    return scn


def gp_slots(table):
    return [(GP + slot, dword(WINDOW + off if off < 0x10_0000 else off)) for slot, off in table.items()]


# ---- 0x38eb0: a number with an optional sign, a radix prefix and a k, m or g suffix
TEXT, END = BUF + 0x100, BUF + 0x200
for i, s in enumerate((b"123", b"-45k", b"+7m", b"-0", b"0x1fG", b"0X", b"0xg1 ", b"0xAbZz!", b"0b101m", b"0B2", b"0b", b"0177g", b"08",
                       b"09", b"0", b"0k", b"k", b"g", b"abc", b"", b"-", b"+-5", b"99999999999999999999g", b"-9223372036854775808",
                       b"12k34", b"0x", b"0xk", b"0b1k", b"07k8", b"1:", b"0/", b"5m", b"0xdeadBEEFg", b"0b102")):
    add(Scenario(name="unknown_h6.parse_size_number.%d" % i, function=0x38EB0, args=(TEXT, END if i % 5 != 4 else 0), ram=RAM,
                 init=[(TEXT, s + b"\0"), (END, bytes([0xCC]) * 8)], out=[(END, 8)],
                 note="sign, 0x hex taking every letter and digit, 0b binary, leading 0 octal, decimal; the k, m and g suffix is consumed; the end pointer only when given"))

# ---- 0x39244: a value as text in base 2, 8, 10 or 16 with an optional prefix
FORMAT = 0x38E3C
OUT = BUF + 0x300


def digits_stub(text):
    def put(m, a):
        if a[1] == 10 and text is not None:
            m.model.write(a[0], text + b"\0")
        return 0
    return put


for i, (radix, value, bits, prefix, text) in enumerate((
        (2, 0b1011, 8, 1, None), (2, 5, 0x1_0000_0003, 0, None), (8, 0o777, 9, 1, None), (8, 8, 10, 0, None), (8, 1, 0, 1, None),
        (8, 1, 0x7FFF_FFFE, 1, None), (16, 0xBEEF, 32, 1, None), (16, 0xBEEF, 0x7FFF_FFF0, 1, None), (16, 0xAB, M64 - 4, 1, None),
        (16, 0xAB, 64, 0, None), (16, 0x1, M64 - 1, 0, None), (3, 7, 8, 1, None), (0, 7, 8, 1, None), (10, 0, 20, 1, b"00000000000000000000"),
        (10, 123, 64, 0, b"00000000000000000123"), (10, M64, 64, 1, b"18446744073709551615"), (10, 5, 8, 1, b"0"),
        (10, 5, 8, 1, b""), (10, 5, 8, 1, b"05"), (10, 100, 8, 0, b"00000000000000000100"), (10, 0, 8, 1, b"0000000000000000000a"))):
    add(Scenario(name="unknown_h6.format_number_with_prefix.%d" % i, function=0x39244, args=(OUT, radix, value, bits, prefix), ram=RAM,
                 regs={"gp": GP}, init=gp_slots({-30888: FORMAT}) + [(OUT, bytes([0xCC]) * 40)], out=[(OUT, 40)], ret_bits=0,
                 stubs={FORMAT: Stub(ret=digits_stub(text), args=4, view=lambda m, a: (a[0] - OUT, a[1], a[2], a[3]))},
                 note="the prefix 0b, 0 or 0x only when asked, the digit count from the width, base 10 shifted down over leading zeros keeping one"))

# ---- 0x3cefc: one character through the slice console channel
SLICE, PUT, TIMER, NODE = 0x3A8C, 0x3C000, 0x6B73C, 0x6B5D0
PEND, PEND2, TBL, REQ = BUF + 0x400, BUF + 0x408, BUF + 0x500, BUF + 0x600
SLOTS = {-31424: SLICE, -32168: PEND, -32160: PEND2, -30400: PUT, -30480: TIMER, -30944: NODE, -32152: TBL, -32144: REQ}
for i, (slice, c, pend, put_ret, times, node) in enumerate((
        (0, 0x41, 1 << 16, 0, [100], 0), (1, 0x41, 1 << 17, 0, [100], 3), (2, 0x41, 1 << 16, 0, [100], 1), (3, 0x41, 1 << 17, 0, [100], 1),
        (0, 0x41, 0, 0, [100], 0), (0, 0x41, 1 << 17, 0, [100], 0), (1, 0x41, 1 << 16, 0, [100], 0), (0, 10, 1 << 16, 0, [100], 2),
        (0, 10, 1 << 16, -1, [100], 0), (1, 0x141, 1 << 17, 0, [100], 0), (1, 0x100, 1 << 17, 0, [100], 0), (0, -5, 1 << 16, 0, [100], 0),
        (0, 0x7FFF_FFFF, 1 << 16, 0, [100], 0), (0, 0x41, (1 << 16) | (1 << 12), 0, [100, 200, 200000], 0),
        (1, 0x41, (1 << 17) | (1 << 13), 0, [100, 50000, 200000], 4), (0, 0x41, (1 << 16) | (1 << 12), 0, [100, 100100], 0),
        (0, 0x41, (1 << 16) | (1 << 12), 0, [100, 100099, 100100], 0), (0x8000_0001, 0x41, 1 << 17, 0, [100], 0),
        (0xFFFF_FFFF_0000_0002, 0x41, 1 << 16, 0, [100], 5))):
    add(Scenario(name="unknown_h6.put_char_slice_console.%d" % i, function=0x3CEFC, args=(c & M64,), ram=RAM, regs={"gp": GP},
                 init=gp_slots(SLOTS) + [(PEND, dword(pend)), (PEND2, dword(0)), (TBL, bytes([0xCC]) * 32), (REQ, bytes([0xCC]) * 8)],
                 out=[(TBL, 32), (REQ, 8)],
                 stubs={SLICE: Stub(ret=slice, args=0), PUT: Stub(ret=put_ret & M64, args=1), TIMER: Stub(ret=times, args=0),
                        NODE: Stub(ret=node, args=0)},
                 note="nothing unless the slice's enable level is up; a newline is 13 then 10, 256 and up less 256; waits up to 100000 for the busy level; the word and the request level"))

# ---- 0x65670: post a stop code to both processors' mailboxes and quiesce the node
NODE_REGS = 0x9200_0000_0100_0000
for i, (ident, code, nodes) in enumerate((
        (0, 133, [0, 0]), (1, 152, [1, 2]), (2, 0x1234, [0, 0]), (3, 0, [3, 1]), (0xFFFF_FFFF_FFFF_FFFC, M64, [0, 0]), (0x8000_0001, 5, [2, 2]),
        (0x1_0000_0002, 7, [1, 0]), (0x5, 9, [0, 4]))):
    add(Scenario(name="unknown_h6.post_stop_code.%d" % i, function=0x65670, args=(code,), ret_bits=0,
                 dev={NODE_REGS + 0x20: ident, 0x9200_0000_0140_0150: 0xFFFF_FFFF_FFFF_FFFF, 0x9200_0000_0160_8008: 0x1234},
                 stubs={0x6B54C: Stub(ret=0, args=1), 0x6B5D0: Stub(ret=nodes, args=0)},
                 note="the code to the mailbox words by bit 0 of the id, bits 4 to 6 masked, the clears at 0x180 or 0x1a0 by bit 1 and 0x50 or 0x58 by bit 0"))

# ---- 0x59c40: the router board text copied to the records around the first router entry
POOLP = 0xC000_0000_1FC7_6FA8
TABLE, SLOT1, SLOT2, REC1, REC2 = BUF + 0x1000, BUF + 0x7000, BUF + 0x7400, BUF + 0x7800, BUF + 0x7900
MASK = 0xFF_FFFF_FFFF
COMP = [(0x9600_0002_0000_0000, 0x9600_0002_0001_0000), (0x9600_0004_0000_0000, 0x9600_0004_0001_0000), (0x9600_0006_0000_0000, 0x9600_0006_0001_0000)]


def put(buf, at, size, v):
    buf[at:at + size] = (v & ((1 << (8 * size)) - 1)).to_bytes(size, "big")


def entry(buf, i, typ=0, link=-1, num=0, key=0, ports=(), flags=0):
    b = 1024 * i
    put(buf, b + 0x20, 1, typ)
    put(buf, b + 0x30, 2, link)
    put(buf, b + 0x32, 1, num)
    put(buf, b + 0x28, 8, key)
    put(buf, b + 0x24, 4, flags)
    for k, p in enumerate(ports):
        put(buf, b + 0x40 + 16 * k, 2, p)


def board_text(m, a):
    m.model.write(a[1], b"IP35 router\0")
    return 0


def find_results(results):
    def find(m, a):
        n = m.state.get("find", 0)
        m.state["find"] = n + 1
        rc, rec, slot = results[min(n, len(results) - 1)]
        m.model.write(a[2], dword(rec))
        m.model.write(a[3], dword(slot))
        return rc & M64
    return find


def router_scn(i, note, count=3, ents=(), nodes=(0,), finds=((0, REC1, SLOT1),), heaps=(0x4000,), links=(), flag=0, comps=()):
    tbl = bytearray(1024 * 8)
    put(tbl, 8, 4, count)
    for e in ents:
        entry(tbl, **e)
    slot1 = bytearray(0x100)
    for k, (node, word) in enumerate(links):
        put(slot1, 0x50 + 8 * k, 2, node)
        put(slot1, 0x54 + 8 * k, 4, word)
    for k in range(len(links), 8):
        put(slot1, 0x50 + 8 * k, 2, -1)
    init = [(TABLE, bytes(tbl)), (SLOT1, bytes(slot1)), (SLOT2, bytes(0x100)), (REC1 + 9, bytes([flag])), (REC2 + 9, b"\0")]
    init += comps
    init += [(GP - 32440, dword(TABLE)), (GP - 28872, dword(POOLP))]
    add(Scenario(
        name="unknown_h6.copy_router_board_text.%d" % i, function=0x59C40, ram=RAM + COMP, regs={"gp": GP}, init=init,
        out=[(SLOT1, 0x100), (SLOT2, 0x100)], ret_bits=0,
        stubs={0x6B5D0: Stub(ret=list(nodes), args=0), 0x50B14: Stub(ret=0, args=1),
               0x509B8: Stub(ret=board_text, args=2, view=lambda m, a: (a[0],)),
               0x67D4C: Stub(ret=0, args=2, view=lambda m, a: (a[0] - POOLP, bytes(m.model.read(a[1], 16)))),
               0x51A98: Stub(ret=find_results(finds), args=4, view=lambda m, a: (a[0] & 0xFFFF_FFFF_FFFF, a[1])),
               0x675A0: Stub(ret=11, args=1, view=lambda m, a: (bytes(m.model.read(a[0], 16)),)),
               0x50934: Stub(ret=list(heaps), args=2), 0x675C8: Stub(ret=0, args=2, view=lambda m, a: (a[0], bytes(m.model.read(a[1], 16))))},
        note=note))


def comp_rec(addr, typ, unit):
    return [(addr + 5, bytes([typ])), (addr + 0x20, (unit & 0xFFFF).to_bytes(2, "big"))]


R0 = dict(i=0, typ=1, link=2, num=5, key=0x77)
ROUTER = dict(i=2, typ=2, key=0x99, ports=[-1, 0, -1, 4, 0, -1, 0, 9])
router_scn(0, "no entries", count=0)
router_scn(1, "negative count", count=-5)
router_scn(2, "no entry of type 1: the spinner runs for each", count=3, ents=[dict(i=1, typ=3)])
router_scn(3, "a type 1 entry whose link is -1", ents=[dict(i=0, typ=1, link=-1)])
router_scn(4, "the link leads to an entry that is not type 2", ents=[dict(i=0, typ=1, link=2), dict(i=2, typ=1)])
router_scn(5, "no port leads to a type 1 entry", ents=[dict(i=0, typ=1, link=2, num=1), dict(i=2, typ=2, ports=[-1, 3, 2, 5, 6, 7, 8, 9])])
router_scn(6, "the highest port to a type 1 entry is 4, the entry says 5", ents=[R0, ROUTER, dict(i=4, typ=1)])
router_scn(7, "the port number matches but the finder fails", ents=[dict(R0, num=4), ROUTER], finds=((-1, 0, 0),))
router_scn(8, "the finder gives no slot", ents=[dict(R0, num=4), ROUTER], finds=((0, REC1, 0),))
router_scn(9, "the record has flag 4: no copy for the first, every link empty", ents=[dict(R0, num=4), ROUTER], flag=4)
router_scn(10, "no heap for the first record", ents=[dict(R0, num=4), ROUTER], heaps=(0,))
router_scn(11, "a heap block with its high bit set is copied to through its sign-extended low word", ents=[dict(R0, num=4), ROUTER],
           heaps=(0x1_8000_0010,))
router_scn(12, "an entry before the router: the spinner once", count=3, ents=[dict(i=1, typ=1, link=2, num=4, key=0x55), ROUTER],
           nodes=(0, 1, 1, 1, 1))
LINKS = [(-1, 0), (1, 0x1000), (2, 0x1000), (2, 0x1100), (3, 0x1000), (3, 0x1100), (2, 0x1200), (1, 0x1300)]
CMP = comp_rec(0x9600_0004_0000_1000, 0x10, 5) + comp_rec(0x9600_0004_0000_1100, 0x11, 7) + comp_rec(0x9600_0006_0000_1000, 0x11, 9) \
    + comp_rec(0x9600_0006_0000_1100, 0x11, -2) + comp_rec(0x9600_0004_0000_1200, 0x11, 0x20) + comp_rec(0x9600_0002_0000_1300, 0x11, 3)
router_scn(13, "eight links: empty, the local node, not a component, a failing finder, no slot, no heap, a copy, the local node",
           ents=[dict(R0, num=4), ROUTER], flag=4, links=LINKS, comps=CMP,
           nodes=(0, 0, 1, 1, 1, 1, 1, 1, 1), finds=((0, REC1, SLOT1), (-1, 0, 0), (0, REC2, 0), (0, REC2, SLOT2), (0, REC2, SLOT2)),
           heaps=(0, 0x1_8000_0010))
router_scn(14, "flag clear, both copies: the first and links with a heap result above 32 bits", ents=[dict(R0, num=4), ROUTER], links=LINKS,
           comps=CMP, nodes=(0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1), finds=((0, REC1, SLOT1), (0, REC2, SLOT2)),
           heaps=(0x4000, 0x1_8000_0010, 0x20, 0x8000_0000, 0x30, 0, 0x50))


# ---- 0x5e4fc: the byte at +0x28 the neighbours of a router entry agree on
def neighbours(ids):
    def fill(m, a):
        m.model.write(a[3], b"".join((n & 0xFFFF_FFFF).to_bytes(4, "big") for n in ids))
        return len(ids)
    return fill


def agree_scn(i, note, link, ents, ids=(), votes=(0,), index=1):
    tbl = bytearray(1024 * 12)
    put(tbl, 1024 * index + 0x30, 2, link)
    for e in ents:
        entry(tbl, **e)
    add(Scenario(
        name="unknown_h6.majority_neighbour_tag.%d" % i, function=0x5E4FC, args=(TABLE, index), ram=RAM, init=[(TABLE, bytes(tbl))],
        stubs={0x53364: Stub(ret=neighbours(ids), args=4, view=lambda m, a: (a[1], a[2])),
               0x53314: Stub(ret=list(votes), args=2,
                             view=lambda m, a: (a[0] & M64, tuple(int.from_bytes(m.model.read(a[1] + 4 * k, 4), "big") for k in range(a[0] & 0xFF))))},
        note=note))


def ents_of(*rows):
    out = []
    for i, typ, key, flags in rows:
        out.append(dict(i=i, typ=typ, key=key << 56, flags=flags))
    return out


agree_scn(0, "no link", -1, [])
agree_scn(1, "the link leads to a type 1 entry: its byte, signed", 3, ents_of((3, 1, 0x85, 0)))
agree_scn(2, "a type 1 entry with a positive byte", 3, ents_of((3, 1, 0x42, 0)))
agree_scn(3, "a router with no neighbours", 3, ents_of((3, 2, 0x11, 0)))
agree_scn(4, "three neighbours, the first agrees with most", 3, ents_of((3, 2, 0, 0), (4, 1, 7, 0), (5, 1, 7, 0), (6, 1, 9, 0)),
          ids=(4, 5, 6), votes=(1,))
agree_scn(5, "the second wins; bytes with the high bit", 3, ents_of((3, 2, 0, 0), (4, 1, 0x91, 0), (5, 1, 0x92, 0), (6, 1, 0x91, 0)),
          ids=(4, -1, 5, 6), votes=(0, 1))
agree_scn(6, "nobody wins", 3, ents_of((3, 2, 0, 0), (4, 1, 1, 0), (5, 1, 2, 0)), ids=(4, 5), votes=(0,))
agree_scn(7, "eight neighbours, the last wins", 4, ents_of((4, 2, 0, 0), (5, 1, 1, 0), (6, 1, 2, 0), (7, 1, 3, 0), (8, 1, 1, 0), (9, 1, 2, 0),
                                                      (10, 1, 3, 0), (11, 1, 1, 0), (2, 1, 2, 0)),
          ids=(5, 6, 7, 8, 9, 10, 11, 2), votes=(0, 0, 0, 0, 0, 0, 0, 1), index=0)
agree_scn(8, "neighbours with bit 16 of the word at +0x24 are left out", 3,
          ents_of((3, 2, 0, 0), (4, 1, 5, 0x8000), (5, 1, 5, 0x10000), (6, 1, 6, 0x30000), (7, 1, 5, 0xFFFE_FFFF)), ids=(4, 5, 6, 7), votes=(1,))
