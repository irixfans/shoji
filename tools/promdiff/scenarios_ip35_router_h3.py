"""Package ip35-router-h3 of the IP35 PROM rebuild: the node entry search (0x50ec8), the router register wait (0x52800), the link
matcher (0x52abc), the link marker (0x52c74), the ordered list insert (0x52e08), the listed register writes (0x582a0) and the named
register write and read (0x5ce88, 0x5cf3c), in ip35/prom/src/router.rs.

Callees are stubs that log their arguments. None requires SGI's instruction count: SGI's frames and argument spills, the Rust's
leaf form of 0x52abc and the jumps to the overflow holes make each run retire a few instructions more or less.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


TBL = BUF + 0x1000
CELL, CELL2, LIST = BUF + 0x8000, BUF + 0x8100, BUF + 0x8200
POOL = 0xC000_0000_1FC7_6FA8


def counter(values):
    """A callee that answers the values in turn, the last one repeating."""
    def f(m, a):
        n = m.state.get("seq%d" % id(values), 0)
        m.state["seq%d" % id(values)] = n + 1
        return values[min(n, len(values) - 1)] & M64
    return f


# ---- 0x50ec8: the first node entry whose record has the wanted flag

RECORD = BUF + 0x6000


def find_case(tag, entries, answers, id=3, flag=0, count=None, shrink=None):
    """`entries`: (kind, id byte, flags, halfword); `answers`: halfword -> (result, record bit 2 set or None for no record)."""
    recs = bytearray(1024 * max(len(entries), 1))
    recs[8:12] = word(len(entries) if count is None else count)
    for i, (kind, ident, flags, hw) in enumerate(entries):
        o = i * 1024
        recs[o + 32] = kind
        recs[o + 40] = ident
        recs[o + 36:o + 40] = word(flags)
        recs[o + 34:o + 36] = half(hw)

    def lookup(m, a):
        res, rec = answers.get(a[0] & 0xFFFF, (1, None))
        m.model.write(a[2], dword(0 if rec is None else RECORD))
        if rec is not None:
            m.model.write(RECORD + 9, bytes([4 if rec else 0xFB]))
        if shrink is not None:
            m.model.write(TBL + 8, word(shrink))
        return res

    add(Scenario(name="router_h3.find_node_by_record_flag.%s" % tag, function=0x50EC8, args=(TBL, 0x1234, CELL, CELL2, id & M64, flag), ram=RAM,
                 init=[(TBL, bytes(recs)), (CELL, dword(0xAA)), (CELL2, dword(0xBB))], out=[(CELL, 8), (CELL2, 8)],
                 stubs={0x51A98: Stub(ret=lookup, args=4, view=lambda m, a: (a[0] & 0xFFFF, a[1], a[2], a[3]))},
                 note="type 1 entries with the id and bit 31 clear are asked about; the answer's record flag decides"))


find_case("empty", [], {})
find_case("not_type_1", [(2, 3, 0, 9), (0, 3, 0, 9)], {9: (0, False)})
find_case("id_mismatch", [(1, 4, 0, 9)], {9: (0, False)})
find_case("any_id", [(1, 4, 0, 9)], {9: (0, False)}, id=-1)
find_case("bit31", [(1, 3, 0x8000_0000, 9), (1, 3, 0x7FFF_FFFF, 10)], {9: (0, False), 10: (0, False)})
find_case("any_id.bit31", [(1, 7, 0x8000_0000, 9)], {9: (0, False)}, id=-1)
find_case("fails_then_none", [(1, 3, 0, 9)], {9: (-1, False)})
find_case("no_record", [(1, 3, 0, 9)], {9: (0, None)})
find_case("clear_wanted", [(1, 3, 0, 9)], {9: (0, False)}, flag=0)
find_case("set_not_wanted", [(1, 3, 0, 9), (1, 3, 0, 11)], {9: (0, True), 11: (0, False)}, flag=0)
find_case("set_wanted", [(1, 3, 0, 9)], {9: (0, True)}, flag=1)
find_case("clear_not_wanted", [(1, 3, 0, 9), (1, 3, 0, 11)], {9: (0, False), 11: (0, True)}, flag=1)
find_case("none_found", [(1, 3, 0, 9), (1, 3, 0, 11)], {9: (0, True), 11: (0, True)}, flag=0)
find_case("count_shrinks", [(1, 3, 0, 9), (1, 3, 0, 11)], {9: (1, None), 11: (0, False)}, shrink=1)
find_case("negative_count", [(1, 3, 0, 9)], {9: (0, False)}, count=-2)

# ---- 0x52800: wait for bit 0 of register 0x518 to clear


def wait_case(tag, reads, clock, delay=7, timeout=100):
    """`reads`: (result, value) the register read answers in turn."""
    def read(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        res, value = reads[min(n, len(reads) - 1)]
        m.model.write(a[3], dword(value))
        return res & M64

    add(Scenario(name="router_h3.wait_router_register_clear.%s" % tag, function=0x52800, args=(0x9100_0000_0000_0042, delay, timeout),
                 stubs={0x5875C: Stub(ret=read, args=4, view=lambda m, a: a[:3]), 0x6B73C: Stub(ret=counter(clock), args=0),
                        0x6B79C: Stub(ret=0, args=1)},
                 note="the register read until bit 0 clears, a read fails or the counter passes the deadline"))


wait_case("clear", [(0, 0)], [5])
wait_case("even_value", [(0, 0xFFFF_FFFF_FFFF_FFFE)], [5])
wait_case("read_fails", [(-3, 1)], [5])
wait_case("polls_then_clear", [(0, 1), (0, 0xFF), (0, 0x10)], [1000, 1010, 1020])
wait_case("late_read_fails", [(0, 1), (-7, 1)], [1000, 1010])
wait_case("timeout", [(0, 1)], [1000, 1101])
wait_case("timeout.exact", [(0, 1)], [1000, 1100, 1100])
wait_case("deadline_wraps", [(0, 1)], [M64 - 10, 5, 100], timeout=50)
wait_case("last_poll_before_deadline", [(0, 1), (0, 1), (0, 0)], [1000, 1099, 1099, 1099], timeout=100)

# ---- 0x52abc: the links of a record that lead to a router or hub with the wanted id


def links_case(tag, links, want=5, kinds=None, junk=0):
    """`links`: halfword at +32 of each of the record's eight link entries (-1 for none); `kinds`: index -> (type, +40 byte, +193 byte)."""
    recs = bytearray(1024 * 6)
    for j, far in enumerate(links):
        recs[1024 * 0 + 32 + 16 * j:1024 * 0 + 34 + 16 * j] = half(far)
    for i, (kind, b40, b193) in (kinds or {}).items():
        recs[1024 * i + 32] = kind
        recs[1024 * i + 40] = b40
        recs[1024 * i + 193] = b193
    add(Scenario(name="router_h3.match_links_to_id.%s" % tag, function=0x52ABC, args=(TBL, TBL, want, CELL), ram=RAM,
                 init=[(TBL, bytes(recs)), (CELL, dword(junk))], out=[(CELL, 8)],
                 note="a type 2 record matches by byte 193, a type 1 by byte 40; each matching link sets its bit"))


NONE8 = [-1] * 8
links_case("no_links", NONE8, junk=M64)
links_case("no_match", [1, 2, 3, 4, 1, 2, 3, 4], kinds={1: (2, 0, 9), 2: (1, 6, 0), 3: (3, 5, 5), 4: (0, 5, 5)}, junk=M64)
links_case("type2_match", [-1, 1, -1, -1, -1, -1, -1, -1], kinds={1: (2, 0, 5)})
links_case("type1_match", [-1, -1, -1, 2, -1, -1, -1, -1], kinds={2: (1, 5, 0)})
links_case("type1_ignores_193", [-1, 1, -1, -1, -1, -1, -1, -1], kinds={1: (1, 0, 5)})
links_case("type2_ignores_40", [-1, 1, -1, -1, -1, -1, -1, -1], kinds={1: (2, 5, 0)})
links_case("all_match", [1, 2, 1, 2, 1, 2, 1, 2], kinds={1: (2, 0, 5), 2: (1, 5, 0)})
links_case("last_only", [-1, -1, -1, -1, -1, -1, -1, 3], kinds={3: (2, 0, 5)}, junk=0x77)
links_case("signed_want", [1, -1, -1, -1, -1, -1, -1, -1], want=M64 - 1, kinds={1: (2, 0, 0xFE)})
links_case("self_link", [0, -1, -1, -1, -1, -1, -1, -1], kinds={0: (2, 0, 5)})

# ---- 0x52c74: the flag bit of each link of a node record


def mark_case(tag, index, links, byte193, far, flags=0x00, stub=0):
    """`links`: halfword at +64 of each link (-1 for none); `far`: record index -> (type, +40 byte, +193 byte); `stub`: 0x52b58's answers."""
    recs = bytearray(random.Random(0x52C74 + len(tag)).getrandbits(8) for _ in range(1024 * 6))
    o = index * 1024
    recs[o + 193] = byte193
    for j, f in enumerate(links):
        recs[o + 64 + 16 * j:o + 66 + 16 * j] = half(f)
        recs[o + 67 + 16 * j] = flags
    for i, (kind, b40, b193) in far.items():
        recs[1024 * i + 32] = kind
        recs[1024 * i + 40] = b40
        recs[1024 * i + 193] = b193
    answers = stub if isinstance(stub, list) else [stub]
    add(Scenario(name="router_h3.mark_links_off_the_path.%s" % tag, function=0x52C74, args=(TBL, index), ram=RAM,
                 init=[(TBL, bytes(recs))], out=[(TBL, 1024 * 6)],
                 stubs={0x52B58: Stub(ret=counter(answers), args=3)},
                 note="each link's flag bit 1 set when it leads nowhere or off the wanted id, else cleared"))


mark_case("no_id", 3, [0] * 8, 0xFF, {0: (1, 0, 0)})
mark_case("unused", 2, [-1] * 8, 7, {})
mark_case("unused.flags_kept", 2, [-1] * 8, 7, {}, flags=0xFD)
mark_case("type1_match", 2, [4] * 8, 7, {4: (1, 7, 0)}, flags=0xFF)
mark_case("type1_other", 2, [4] * 8, 7, {4: (1, 8, 0)}, flags=0x01)
mark_case("type2_match", 2, [4] * 8, 7, {4: (2, 0, 7)}, flags=0x02)
mark_case("type2_other.reaches_one", 2, [4, 4, 4, 4, 4, 4, 4, 4], 7, {4: (2, 0, 8)}, stub=[0])
mark_case("type2_other.reaches_many", 2, [4, 4, 4, 4, 4, 4, 4, 4], 7, {4: (2, 0, 8)}, flags=0x03, stub=[1])
mark_case("other_type", 2, [4, 5, 4, 5, 4, 5, 4, 5], 7, {4: (0, 7, 7), 5: (3, 7, 7)}, flags=0x02)
mark_case("mixed", 1, [-1, 3, 4, 5, -1, 3, 4, 5], 9, {3: (1, 9, 0), 4: (1, 2, 0), 5: (2, 0, 4)}, flags=0x10, stub=[0, 1])
mark_case("signed_id", 1, [3, -1, 3, -1, 3, -1, 3, -1], 0xFE, {3: (2, 0, 0xFE)}, stub=[0])

# ---- 0x52e08: a record put into an ordered list, a duplicate refused


def insert_case(tag, keys, new_key, order=0):
    """`keys`: the keys of the list's records in order; 0x52784 is stubbed with a signed compare of the keys (`order` 1: reversed)."""
    recs = bytearray(32 * 8)
    base = BUF + 0x4000
    for i, k in enumerate(keys + [new_key]):
        o = 32 * i
        recs[o:o + 8] = dword(k)
        nxt = base + 32 * (i + 1) if i + 1 < len(keys) else 0
        recs[o + 16:o + 24] = dword(nxt if i < len(keys) else 0xDEAD)
    head = base if keys else 0
    new = base + 32 * len(keys)

    def compare(m, a):
        x = int.from_bytes(m.model.read(a[0], 8), "big", signed=True)
        y = int.from_bytes(m.model.read(a[1], 8), "big", signed=True)
        return ((x > y) - (x < y)) & M64

    add(Scenario(name="router_h3.insert_record_in_order.%s" % tag, function=0x52E08, args=(new, CELL), ram=RAM,
                 init=[(base, bytes(recs)), (CELL, dword(head))], out=[(base, len(recs)), (CELL, 8)],
                 stubs={0x52784: Stub(ret=compare, args=2)},
                 note="a record compares against the list until one is not smaller; an equal one is returned"))


insert_case("empty", [], 5)
insert_case("before_first", [4, 8], 1)
insert_case("middle", [1, 4, 9], 6)
insert_case("last", [1, 4, 9], 12)
insert_case("single_after", [2], 3)
insert_case("single_before", [2], 1)
insert_case("duplicate_first", [5, 7], 5)
insert_case("duplicate_later", [1, 5, 7], 5)
insert_case("negative_keys", [-9, -4, 0], -5)

# ---- 0x582a0: a router register written for each listed node that has a value


def listed_case(tag, entries, n=3, count=None, fail_at=None, shrink=None):
    """`entries`: (value at +784, route at +776) of the nodes the list names in order."""
    recs = bytearray(1024 * 6)
    lst = bytearray(2 + 2 * 6)
    lst[0:2] = half(len(entries) if count is None else count)
    for k, (value, route, idx) in enumerate(entries):
        lst[2 + 2 * k:4 + 2 * k] = half(idx)
        recs[1024 * idx + 784:1024 * idx + 792] = dword(value)
        recs[1024 * idx + 776:1024 * idx + 784] = dword(route)

    def write(m, a):
        k = m.state.get("w", 0)
        m.state["w"] = k + 1
        if shrink is not None:
            m.model.write(LIST, half(shrink))
        return (-5 & M64) if k == fail_at else 0

    add(Scenario(name="router_h3.write_listed_router_registers.%s" % tag, function=0x582A0, args=(TBL, LIST, n), ram=RAM,
                 init=[(TBL, bytes(recs)), (LIST, bytes(lst))], out=[(LIST, 14)],
                 stubs={0x58714: Stub(ret=write, args=4)},
                 note="register 0x8000 | n << 3 of the router at +776 gets the value at +784 when it is nonzero"))


listed_case("empty", [])
listed_case("negative_count", [(1, 0x91, 1)], count=-1)
listed_case("one", [(0x1234, 0x9100_0000_0000_0011, 1)])
listed_case("zero_value_skipped", [(0, 0x91, 1), (7, 0x92, 2)], n=0)
listed_case("all_zero", [(0, 0x91, 1), (0, 0x92, 2), (0, 0x93, 3)])
listed_case("three", [(1, 0x91, 3), (M64, 0x92, 1), (3, 0x93, 5)], n=0x1F)
listed_case("fails_second", [(1, 0x91, 3), (2, 0x92, 1), (3, 0x93, 5)], fail_at=1)
listed_case("fails_first", [(1, 0x91, 3), (2, 0x92, 1)], fail_at=0, n=9)
listed_case("count_shrinks", [(1, 0x91, 3), (2, 0x92, 1), (3, 0x93, 5)], shrink=1)
listed_case("repeat_node", [(5, 0x91, 2), (5, 0x91, 2)], n=1)

# ---- 0x5ce88 and 0x5cf3c: a named router register written or read through the local node

PRINT = {488: 1, 544: 4, 600: 4}


def named_case(tag, which, lookup, access, reg=0x1234_0000_0518, name=0x6666_0042, arg=0x5555):
    write = which == "write"
    fn, callee, off = (0x5CE88, 0x58714, 544) if write else (0x5CF3C, 0x5875C, 600)
    prints = []

    def text(m, a):
        return POOL + 0x100 + 8 * (a[0] & 0xFF)

    def view(m, a):
        return a[:1 + PRINT[a[0] - POOL]] if a[0] - POOL in PRINT else a[:5]

    add(Scenario(name="router_h3.%s_named_router_register.%s" % (which, tag), function=fn, args=(0x4000_0000_0009, name, reg, arg), ram=RAM,
                 regs={"gp": GP}, init=[(GP - 28872, dword(POOL))],
                 stubs={0x5306C: Stub(ret=lookup & M64, args=4), callee: Stub(ret=access & M64, args=4),
                        0x27B70: Stub(ret=text, args=1), 0x680CC: Stub(ret=0, args=5, view=view)},
                 note="the lookup, the access through the local node, and the two failure reports"))


for which in ("write", "read"):
    named_case("ok", which, 0x9100_0000_0000_00AB, 0)
    named_case("ok.zero_route", which, 0, 5)
    named_case("lookup_fails", which, -1, 0)
    named_case("access_fails", which, 0x9100_0000_0000_00AB, -3)
    named_case("access_fails.far", which, 5, -7, reg=0x8000_0000_0000_8010)
    named_case("reg_truncated", which, 0x42, 0, reg=0xFFFF_FFFF_8000_0008)
