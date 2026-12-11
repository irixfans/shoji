"""Package router-1 of the IP35 PROM rebuild: the network vector register accessors, the router port report and the router
record walks in ip35/prom/src/router.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs. The vector registers are scripted devices: each read of a register returns the next value of its list
(the last repeats), so both runs must make the same reads in the same order to see the same replies.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


BUSY = 1 << 63
FAILED = 1 << 62
NI = 0x9200_0000_01E0_C000                 # the vector registers of node 0
WRITE_POLLS = 0x151F14                     # the PROM's two poll counts, 256 each in the image
READ_POLLS = 0x151F10
SLEEP = {0x6B79C: Stub(ret=0, args=1)}
NODES = (0, 3, 0x2A, 0x7F)


def polls_patch(addr, n):
    return [(addr, word(n))] if n is not None else []


def reply(code, kind, space, reg, bits=BUSY):
    return bits | (kind << 40) | ((space & 0xFF) << 32) | (reg & 0xFFFFF8) | code


def good_write(space, reg):
    return reply(1, 123, space, reg)


def good_read(space, reg):
    return reply(0, 456, space, reg)


def vector_dev(node, status, cmd, data=0):
    ni = NI + (node << 33)
    return {ni + 0x38: [0x5A5A], ni + 0x20: status, ni: cmd, ni + 0x30: [data]}


# ---- 0x163a4: the vector write
def write_case(tag, status, cmd, node=0, space=0, reg=0x258, polls=None, route=0x9100_0000_1234_0008, value=0x80, note=""):
    add(Scenario(name="router.vector_write_register.%s" % tag, function=0x163A4, args=(route, node, space, reg, value), ram=RAM,
                 dev=vector_dev(node, status, cmd), dev_default=lambda m, a, w: 0, patch=polls_patch(WRITE_POLLS, polls), stubs=dict(SLEEP),
                 note=note or "the write goes through the vector registers and ends with the reply's verdict"))


for i, (node, space, reg) in enumerate([(0, 0, 0x258), (3, 0, 0x240), (0x2A, 5, 0x123457), (0x7F, 0xFF, 0xFFFFF8), (1, 0, 0)]):
    write_case("good.%d" % i, [0, good_write(space, reg)], [0], node, space, reg, note="a clear status and an idle command word, then the reply of this write: 0")
for k, polls in enumerate((1, 2, 4, 256)):
    write_case("top_bit63.%d" % k, [BUSY | 5], [0], polls=polls, note="bit 63 of the status word before the write ends it with -1")
    write_case("never_idle.%d" % k, [0], [BUSY | 3], polls=polls, note="the command word never goes idle: eight sleeps of 100 microseconds and -7")
    write_case("never_replies.%d" % k, [0, 0x7FFF_FFFF_FFFF_FFFF], [0], polls=polls, note="no reply within the poll count: eight tries, then -7")
for k, polls in enumerate((0, 1, 2)):
    write_case("poll_count.%d" % k, [0, good_write(0, 0x258)], [0, 0, BUSY, 0], polls=polls, note="a count of 0 never polls and sleeps through all eight tries")
write_case("poll_count.negative", [0, good_write(0, 0x258)], [0], polls=-1, note="a negative count skips both waits; the reply word is then taken as 0 and refused with -3")
write_case("poll_count.negative.noreply", [0, 0], [0], polls=-1, note="a negative count with nothing replying")
for k, busy in enumerate((1, 2, 3, 5)):
    write_case("busy_then_idle.%d" % k, [0, good_write(0, 0x258)], [BUSY] * busy + [0], polls=4, note="the command word idle after some polls; at the poll count it is a timeout")
for k, wait in enumerate((0, 1, 2, 3, 4)):
    write_case("reply_after.%d" % k, [0] + [0] * wait + [good_write(0, 0x258)], [0], polls=4,
               note="the reply seen on the poll after %d empty ones; a reply on the fifth is too late" % wait)
write_case("error_then_good", [0, FAILED | BUSY | 1, 0, good_write(0, 0x258)], [0], note="bit 62: -2, tried again; the good reply that follows still returns -2")
write_case("error_always", [0, FAILED | BUSY], [0], note="bit 62 on every try: eight tries and -7")
write_case("error_then_bad_code", [0, FAILED | BUSY, 0, reply(5, 123, 0, 0x258)], [0], note="bit 62 once, then a refused reply: the code's error")
write_case("top_bit63_late", [0, FAILED | BUSY, BUSY | 1], [0], note="a try after an error finding bit 63 of the status word set: -1")
for code in range(8):
    write_case("code.%d" % code, [0, reply(code, 123, 0, 0x258)], [0], note="reply code %d: 1 is the write's, 4 to 6 their own errors, the rest -3" % code)
write_case("wrong_type", [0, reply(1, 124, 0, 0x258)], [0], note="the reply is not a write's")
write_case("wrong_type_read", [0, reply(1, 456, 0, 0x258)], [0], note="the reply is a read's")
write_case("wrong_space", [0, good_write(1, 0x258)], [0], space=0, note="the reply names another space")
write_case("wrong_reg", [0, good_write(0, 0x260)], [0], note="the reply names another register")
write_case("wide_space", [0, good_write(0x1FF, 0x258)], [0], space=0x1FF, note="a space that does not fit the reply's byte is never matched")
write_case("reg_masked", [0, good_write(0, 0x123456)], [0], reg=0xFF123457, note="the register is masked to 24 bits and doubleword aligned before the comparison")
write_case("value", [0, good_write(0, 0x258)], [0], value=M64, route=M64, note="data and route are stored as given")
write_case("no_reply_bit_set_status", [0, BUSY | 1], [0], note="a status with bit 63 set after the write is the reply word")


# ---- 0x1663c: the vector read
def read_case(tag, status, cmd, node=0, space=0, reg=0x258, polls=None, data=0x1122_3344_5566_7788, route=0x9100_0000_1234_0008, note=""):
    add(Scenario(name="router.vector_read_register.%s" % tag, function=0x1663C, args=(route, node, space, reg, BUF + 0x100), ram=RAM,
                 init=[(BUF + 0x100, dword(0xABAB_ABAB_ABAB_ABAB))], out=[(BUF + 0x100, 8)],
                 dev=vector_dev(node, status, cmd, data), dev_default=lambda m, a, w: 0, patch=polls_patch(READ_POLLS, polls), stubs=dict(SLEEP),
                 note=note or "the read goes through the vector registers and its data is stored at the out pointer"))


for i, (node, space, reg) in enumerate([(0, 0, 0x258), (3, 0, 0x240), (0x2A, 5, 0x123457), (0x7F, 0xFF, 0xFFFFF8), (1, 0, 0)]):
    read_case("good.%d" % i, [0, good_read(space, reg)], [0], node, space, reg, data=0xFEDC_BA98_7654_3210 + i, note="the reply of this read, then the data register stored: 0")
for k, polls in enumerate((1, 2, 4, 256)):
    read_case("top_bit63.%d" % k, [BUSY | 5], [0], polls=polls, note="bit 63 of the status word before the read ends it with -1")
    read_case("never_idle.%d" % k, [0], [BUSY | 3], polls=polls, note="the command word never goes idle: eight sleeps and -7")
    read_case("never_replies.%d" % k, [0, 0x7FFF_FFFF_FFFF_FFFF], [0], polls=polls, note="no reply within the poll count: eight tries, then -7")
for k, polls in enumerate((0, 1, 2)):
    read_case("poll_count.%d" % k, [0, good_read(0, 0x258)], [0, 0, BUSY, 0], polls=polls, note="a count of 0 never polls and sleeps through all eight tries")
read_case("poll_count.negative", [0, good_read(0, 0x258)], [0], polls=-1, note="a negative count skips both waits; the reply word taken as 0 reads as a good reply code but fails the type")
read_case("poll_count.negative.noreply", [0, 0], [0], polls=-1, note="a negative count with nothing replying")
for k, busy in enumerate((1, 2, 3, 5)):
    read_case("busy_then_idle.%d" % k, [0, good_read(0, 0x258)], [BUSY] * busy + [0], polls=4, note="the command word idle after some polls; at the poll count it is a timeout")
for k, wait in enumerate((0, 1, 2, 3, 4)):
    read_case("reply_after.%d" % k, [0] + [0] * wait + [good_read(0, 0x258)], [0], polls=4,
              note="the reply seen on the poll after %d empty ones; a reply on the fifth is too late" % wait)
read_case("error", [0, FAILED | BUSY], [0], note="bit 62 in the reply ends the read with -2 at once")
read_case("error_late_top", [0, 0, FAILED | BUSY], [0], polls=4, note="bit 62 after a timed-out try")
for code in range(8):
    read_case("code.%d" % code, [0, reply(code, 456, 0, 0x258)], [0], note="reply code %d: 0 is the read's, 4 to 6 their own errors, the rest -3" % code)
read_case("wrong_type", [0, reply(0, 123, 0, 0x258)], [0], note="the reply is a write's")
read_case("wrong_space", [0, good_read(1, 0x258)], [0], note="the reply names another space")
read_case("wrong_reg", [0, good_read(0, 0x260)], [0], note="the reply names another register")
read_case("wide_space", [0, good_read(0x1FF, 0x258)], [0], space=0x1FF, note="a space that does not fit the reply's byte is never matched")
read_case("reg_masked", [0, good_read(0, 0x123456)], [0], reg=0xFF123457, note="the register is masked to 24 bits and doubleword aligned")
read_case("data_all_ones", [0, good_read(0, 0x258)], [0], data=M64, note="all ones through the data register")
read_case("bad_leaves_out", [0, reply(2, 456, 0, 0x258)], [0], data=0x77, note="a refused reply leaves the out word as it was")


# ---- 0x168d4: the router port report
POOL = 0xC000_0000_1FC8_6FA8
FMT_ERR, FMT_DEST, FMT_STATUS, FMT_HEAD, FMT_ROW = (0xC000_0000_1FC8_0000 | v for v in (0x9310, 0x9330, 0x9350, 0x9370, 0x93C0))
CONVERSIONS = {FMT_ERR: 1, FMT_DEST: 0, FMT_STATUS: 1, FMT_HEAD: 0}


def print_view(m, a):
    """The text pointer and the arguments its conversions take; the row text takes thirteen, the last six from the stack."""
    if a[0] == FMT_ROW:
        stack = struct.unpack(">6Q", m.model.read(m.r(29), 48))
        return a[:8] + stack
    return a[:1 + CONVERSIONS.get(a[0], 0)]


def router_head(part=0x3017, status=0x5, low=0x123):
    return (status << 32) | (part << 12) | low


def port_regs(seed):
    r = random.Random(seed)
    return {k: r.getrandbits(64) if r.random() < 0.7 else r.getrandbits(r.choice((8, 16, 32))) for k in range(24)}


def report_case(tag, head, regs, fail_read=None, fail_write=None, route=0x9100_0000_AAAA_0000, note=""):
    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n == fail_read:
            return (-5 - n) & M64
        reg = a[2]
        v = head if reg == 0 else regs[n % 24]
        m.model.write(a[3], dword(v))
        return 0

    def write(m, a):
        n = m.state.get("wr", 0)
        m.state["wr"] = n + 1
        return (-9 - n) & M64 if n == fail_write else 0

    add(Scenario(name="router.report_router_port_counters.%s" % tag, function=0x168D4, args=(route,), ram=RAM, ret_bits=0,
                 stubs={0x5875C: Stub(ret=read, args=4, view=lambda m, a: a[:3]), 0x58714: Stub(ret=write, args=4), 0x27B70: Stub(ret=POOL + 0x100, args=1),
                        0x680CC: Stub(ret=0, args=8, view=print_view)}, note=note or "the head word, the heading and a row for each of the eight ports, the counter registers cleared after each"))


for i in range(6):
    report_case("ok.%d" % i, router_head(status=i * 3 + 1, low=i), port_regs(i))
report_case("not_router", router_head(part=0x3018), port_regs(1), note="the part field is not a router's")
report_case("not_router.high_bits", router_head(part=0xFFFF), port_regs(2), note="every bit of the part field set")
report_case("status_bits", router_head(status=0xFFFFFFF7), port_regs(3), note="only the low four bits of the upper word are the status")
for k in range(0, 25):
    report_case("fail_read.%d" % k, router_head(), port_regs(4), fail_read=k, note="the %d-th read failing prints the error text through 0x27b70 and ends the report" % k)
for k in range(0, 17):
    report_case("fail_write.%d" % k, router_head(), port_regs(5), fail_write=k, note="the %d-th clearing write failing prints the error text and ends the report" % k)


# ---- 0x1f32c
for i, (sa, sb) in enumerate([(0x1234, 0x1230), (0x12, 0x34), (0x1FF, 0x2FF), (0, 0), (0xFF, 0), (0, 0xFF), (0x100, 0x1), (M64, 0), (1 << 40 | 7, 7)]):
    add(Scenario(name="router.record_checksum_delta.%d" % i, function=0x1F32C, args=(BUF + 0x200, BUF + 0x400), ram=RAM,
                 init=[(BUF + 0x400 + 52, word(0x5555AAAA)), (BUF + 0x400 + 48, word(0x11112222))], out=[(BUF + 0x400, 96)],
                 stubs={0x2F744: Stub(ret=[sa, sb], args=2)},
                 note="the low bytes of the two sums: how far the first is above the second, wrapping, stored as a byte at +52 of the second"))

# ---- 0x208e8
for i, (timeout, key) in enumerate([(0, 0), (0x1234, 0), (0, M64), (0xFFFF_FFFF_0000_0001, M64), (5, 7), (1 << 63, 0)]):
    add(Scenario(name="router.poll_record_timeout.%d" % i, function=0x208E8, args=(BUF + 0x800,), ram=RAM,
                 init=[(BUF + 0x800 + 24, dword(timeout)), (BUF + 0x800 + 32, dword(0x77))],
                 stubs={0x20864: Stub(ret=0, args=2), 0x5C3C4: Stub(ret=key, args=1)},
                 note="the timeout started only when the record holds one, then the key check on the deadline word, whose answer is returned"))

# ---- 0x20920
r = random.Random(0x20920)
for i, v in enumerate([0, 1, 0xF, 0x10, 0x1234, 0xABCDEF, 0x100000, 0xFFFF_FFFF, 0x1_0000_0000, 0x8000_0000_0000_0000, M64, 0x0FED_CBA9_8765_4321,
                       0x0100_0000_0000_0000] + [r.getrandbits(r.choice((8, 16, 32, 64))) for _ in range(12)]):
    add(Scenario(name="router.reverse_hex_digits.%d" % i, function=0x20920, args=(v,),
                 note="the hexadecimal digits of the argument in reverse order; 0 stays 0 and zero digits at the low end are lost to the front"))


# ---- 0x20950: the route search over the router records
GRAPH = BUF + 0x2000
SKIP = BUF + 0x1000


def route_stub(m, a):
    return ((a[1] << 4) | (a[0] & 0xF)) & M64


def graph(links, types):
    """links: node -> list of eight neighbour ids (port 8 first); types: node -> type byte; 1,024 bytes a node."""
    img = bytearray(1024 * 16)
    for n in range(8):
        img[1024 * n + 32] = types.get(n, 2)
        for k, other in enumerate(links.get(n, [0xFFFF] * 8)):
            struct.pack_into(">H", img, 1024 * n + 176 - 16 * k, other & 0xFFFF)
    return bytes(img)


def route_case(tag, links, types, node, target, depth, skip=0, route=0x1, note=""):
    add(Scenario(name="router.find_router_route.%s" % tag, function=0x20950, args=(GRAPH + 0x2000, node, target, depth, route, SKIP), ram=RAM,
                 init=[(GRAPH + 0x2000, graph(links, types)), (SKIP, word(skip))], out=[(SKIP, 4)],
                 stubs={0x58268: Stub(ret=route_stub, args=2)}, note=note or "a depth-first search for the target through the records of type 2"))


LINKS = {
    0: [1, 2, 3, 0xFFFF, 0xFFFF, 4, 0xFFFF, 5],
    1: [0, 6, 0xFFFF, 2, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF],
    2: [0, 1, 6, 0xFFFF, 7, 0xFFFF, 0xFFFF, 0xFFFF],
    3: [0, 3, 3, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF],
    4: [0, 5, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF],
    5: [4, 0, 7, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF],
    6: [1, 2, 7, 7, 7, 0xFFFF, 0xFFFF, 0xFFFF],
    7: [6, 2, 5, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF],
}
for depth in (0, 1, 2, 3, 4, 5):
    for target in (1, 4, 6, 7, 5, 0, 3):
        route_case("d%d.t%d" % (depth, target), LINKS, {}, 0, target, depth, note="target %d within depth %d from router 0" % (target, depth))
for skip in range(4):
    route_case("skip%d" % skip, LINKS, {}, 0, 6, 4, skip, note="the routes to skip counted down before one is taken")
route_case("skip.many", LINKS, {}, 0, 7, 5, 9, note="more routes to skip than there are: -1")
route_case("types.0", LINKS, {1: 1, 2: 0}, 0, 7, 4, note="routers whose type is not 2 are not searched through")
route_case("types.1", LINKS, {6: 3}, 0, 7, 4, note="a router of another type in the way")
route_case("types.2", LINKS, {n: 0 for n in range(8)}, 0, 7, 4, note="nothing searched through")
route_case("start.1", LINKS, {}, 1, 5, 5, note="starting from another router")
route_case("start.6", LINKS, {}, 6, 0, 5, note="starting from another router")
route_case("route.high", LINKS, {}, 0, 6, 3, route=0xFFFF_FFFF_FFFF_FFF0, note="the route argument is passed to 0x58268 as it is")
route_case("negative.target", {0: [0xFFFF] * 8}, {}, 0, -1, 2, note="a halfword is a signed neighbour id: 0xffff is -1 and equals a target of -1")
route_case("depth.negative", LINKS, {}, 0, 6, -3, note="a depth below 1 does not search through other routers")
