"""Package ip35-xtalk-r7 of the IP35 PROM rebuild: six crosstalk routines in ip35/prom/src/xtalk.rs (0x17d1c, 0x18008,
0x1dc54, 0x4c4c0, 0x4dc10, 0x4f588).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees
are stubs, except the byte fill; a stack address is logged as "stk" because the two frames differ by design. Widget
registers are device reads, so their count and order are compared; the id word is scripted per read.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, mix, word

WIDGETS = 0x9200_0000_0000_0000
POOL = 0xC000_0000_1FC7_6FA8
TEXT_A = 0xC000_0000_1FC7_EFA8
SAVED = 0xA5A5000000000001
SAVED_PARTS = (0xC002, 0xD002, 0xD102, 0xD112)
rnd = random.Random(0x17D1C)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def stk(x):
    return "stk" if STACK_TOP - STACK_SIZE <= x <= STACK_TOP else x


def view(n):
    return lambda m, a: tuple(stk(x) for x in a[:n])


def guard(fail):
    def f(m, a):
        m.model.write(a[1], dword(SAVED))
        return fail
    return f


def idw(part, size=36):
    """The id word of a widget: the part number at bit 12 and the manufacturer field at bit 1."""
    return (part << 12) | (size << 1)


# ---- 0x1dc54 and 0x4dc10: a forwarding call each
for i, (obj, node, mode, b) in enumerate([(0, 0, 0, 0), (BUF, 3, 0x12, 0x55), (M64, M64, 7, M64), (0x1234, 0x7F, 0x80000000, 9)]):
    add(Scenario(name="xtalk.dispatch_by_mode_with_flag.%d" % i, function=0x1DC54, args=(obj, node, mode, b), ret_bits=0,
                 stubs={0x42020: Stub(ret=0, args=5)}, note="the fourth argument 1 and the caller's fourth as the fifth"))
for i, node in enumerate([0, 1, 0x7F, 0x1_2345_6789]):
    add(Scenario(name="xtalk.set_node_port_entry.%d" % i, function=0x4DC10, args=(node,), ret_bits=0,
                 stubs={0x4D20C: Stub(ret=0, args=3)}, note="widget 0 of the node's register space, port 0 and value 0x4003200"))

# ---- 0x4c4c0: the ready ports of a crossbar whose widget has a saved part number
IDS = {8: SAVED_PARTS[0], 9: SAVED_PARTS[1], 10: 0xD100, 11: SAVED_PARTS[2], 12: SAVED_PARTS[3], 13: 0xC012, 14: 0, 15: 0xD111}


def ready_case(i, node, flagged, nibble, ports, skip):
    w = WIDGETS + (node << 33)

    def part_of(m, a):
        p = IDS.get(a[1], 0)
        return M64 if a[1] == 14 else p << 12

    add(Scenario(name="xtalk.init_ready_devices.%d" % i, function=0x4C4C0, args=(w, 0x77 + i), ret_bits=0,
                 stubs={0x4C440: Stub(ret=flagged, args=1), 0x53208: Stub(ret=nibble, args=1), 0x4BDEC: Stub(ret=ports + [M64], args=2),
                        0x4BDD4: Stub(ret=lambda m, a: int(a[1] in skip), args=2), 0x4EA30: Stub(ret=part_of, args=2), 0x4C830: Stub(ret=0, args=2)},
                 note="nothing unless the flagged port is the node's nibble; each ready port with its bit clear and a saved part number gets its device node set up"))


ready_case(0, 2, 9, 8, [8, 9], set())
ready_case(1, 5, 12, 12, [], set())
ready_case(2, 5, 12, 12, [8, 9, 10, 11, 12, 13, 14, 15], set())
ready_case(3, 0x7F, 8, 8, [8, 9, 11, 12], {9, 12})
ready_case(4, 1, 15, 15, [15, 14, 13, 8], {8})

# ---- 0x17d1c: a widget's registers saved into a record
REC = BUF + 0x1000
CFG = BUF + 0x3000
SIZE_WORDS = [idw(0xD102, 35), idw(0xD112, 5), idw(0xD003), 0, idw(0xC002), idw(0xD102), idw(0xD112)]


def save_case(name, node, port, wide, words, fail=0):
    x = WIDGETS + (node << 33) + (port << 24)
    add(Scenario(name="xtalk.save_widget_registers.%s" % name, function=0x17D1C, args=(node, REC, port, CFG), ram=RAM, ret_bits=0,
                 init=[(CFG + 12, word(wide)), (REC, bytes(range(1, 255)) * 2)], out=[(REC, 0x180)], real=(0x58948,),
                 dev={x + 4: words}, dev_default=lambda m, a, w, s=node + port: mix(s, a, w),
                 stubs={0x6B934: Stub(ret=guard(fail), args=2, view=view(2)), 0x6B99C: Stub(ret=0, args=1),
                        0x680CC: Stub(ret=0, args=3, view=lambda m, a: a[:3] if a[0] == TEXT_A + 11216 else a[:1])},
                 note="the record cleared and filled from the widget; a bridge's id read again for each of three groups of fields"))


save_case("bridge_0xd102", 1, 8, 0, [idw(0xD102)])
save_case("bridge_0xd112_wide", 2, 9, 1, [idw(0xD112)])
save_case("other_part", 3, 10, 0, [idw(0xD101)])
save_case("size_wrong", 0, 8, 1, [idw(0xD102, 35)])
save_case("no_widget", 5, 15, 0, [0])
for k in range(6):
    save_case("mixed.%d" % k, k + 1, 8 + k, k & 1, [rnd.choice(SIZE_WORDS) for _ in range(14)])
save_case("exception", 4, 9, 1, [idw(0xD102)], fail=1)
save_case("exception_plain", 6, 8, 0, [idw(0xD102)], fail=3)

# ---- 0x18008: the registers of a node's widgets saved and reported
PORT_PART = {8: 0xC002, 9: 0xD100, 10: 0xD002, 11: 0xD102, 12: 0xD112, 13: 0xD001, 14: 0x0, 15: 0xC003}


def report_case(name, node, part, ports, own, fail=0):
    x = WIDGETS + (node << 33)
    add(Scenario(name="xtalk.report_widget_errors.%s" % name, function=0x18008, args=(node,), ret_bits=0, ram=RAM,
                 dev={x + 4: part << 12},
                 stubs={0x53208: Stub(ret=own, args=1), 0x6B934: Stub(ret=guard(fail), args=2, view=view(2)), 0x6B99C: Stub(ret=0, args=1),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: a[:2] if a[0] == POOL + 11984 else a[:1]),
                        0x17D1C: Stub(ret=0, args=4, view=view(4)), 0x1755C: Stub(ret=0, args=2, view=view(2)),
                        0x17440: Stub(ret=0, args=2), 0x4BDEC: Stub(ret=ports + [M64], args=2),
                        0x4EA30: Stub(ret=lambda m, a: PORT_PART.get(a[1], 0) << 12, args=2)},
                 note="the report for widget 8 or each other port with a saved part number, then the log drain; a guard failure prints and stops"))


for part in (0xC002, 0xD002, 0xD102, 0xD112):
    report_case("widget_%x" % part, 3, part, [], 0)
for part in (0, 0xD000, 0xD100):
    report_case("crossbar_%x" % part, 2, part, [8, 9, 10, 11, 12, 13, 14, 15], 10)
report_case("crossbar_empty", 4, 0xD000, [], 9)
report_case("crossbar_one_own", 1, 0, [11], 11)
for part in (0xD001, 0xC003, 0xD101, 0xFFFF, 0x1):
    report_case("other_%x" % part, 7, part, [8], 8)
report_case("exception", 5, 0xC002, [], 0, fail=1)

# ---- 0x4f588: the table entry that leads to the same node as the link of the node's crossbar
LOCAL = 3
TAB = 0xA800_0000_0200_0000 | (LOCAL << 33)


def tab_window(local):
    base = 0xA800_0000_0200_0000 | (local << 33)
    return (base, base + 0x2000)


def link_dev(n, link, chan):
    """The two doublewords of a node's crossbar the routine reads: the link in bits 26:11 and the channel byte in bits 55:48."""
    base = WIDGETS + (n << 33)
    return {base + 0x01C0_0150: (link & 0xFFFF) << 11, base + 0x01E0_8000: (chan & 0xFF) << 48}


def link_case(name, node, kind, ok, link, chan, entries, others=None, probe=0xC000, count=None):
    """`entries`: (type, widget, byte at +40, halfword at +44) per 1 KiB table entry; `others` gives each widget's (link, channel)."""
    dev = {}
    dev.update(link_dev(node, link, chan))
    remote = {}
    for wid, (l, c, *r) in (others or {}).items():
        dev.update(link_dev(wid, l, c))
        remote[wid] = r[0] if r else 0x55
    dev[0x9000_0000_3400_0000 + (node << 33)] = probe
    init = [(TAB + 8, word(len(entries) if count is None else count))]
    for i, (typ, wid, b40, h44) in enumerate(entries):
        e = TAB + 1024 * i
        init += [(e + 32, bytes([typ])), (e + 34, (wid & 0xFFFF).to_bytes(2, "big")), (e + 40, bytes([b40 & 0xFF])), (e + 44, (h44 & 0xFFFF).to_bytes(2, "big"))]
    windows = [tab_window(LOCAL)] + [tab_window(wid) for _, wid, _, _ in entries if wid != LOCAL]
    init += [(tab_window(wid)[0] + 44, (remote.get(wid, 0x55) & 0xFFFF).to_bytes(2, "big")) for _, wid, _, _ in entries if wid != LOCAL]
    w = WIDGETS + (node << 33)
    add(Scenario(name="xtalk.read_link_nasid.%s" % name, function=0x4F588, args=(w, kind), ret_bits=64, ram=RAM + windows, init=init, dev=dev,
                 stubs={0x6B5D0: Stub(ret=LOCAL, args=0), 0x4F3EC: Stub(ret=lambda m, a: int(ok), args=2),
                        0x680CC: Stub(ret=0, args=1)},
                 note="refused at once, the table scan for a missing link, the entry with the same channel and link, or none"))


E_OWN = (1, 7, 4, 0x21)
link_case("refused_10", 7, 10, False, 5, 4, [])
link_case("refused_other", 7, 3, False, 5, 4, [])
link_case("no_table", 7, 3, True, 5, 4, [])
link_case("no_match_entries", 7, 3, True, 5, 4, [(1, 7, 4, 5), (2, 9, 4, 5), (1, 9, 6, 5), (1, 10, 4, 6)], {9: (5, 6), 10: (6, 4)})
link_case("match", 7, 10, True, 5, 4, [(1, 7, 4, 5), (2, 9, 4, 5), (1, 11, 4, 5)], {9: (5, 4), 11: (5, 4)})
link_case("match_third", 7, 3, True, 5, -3, [(1, 7, -3, 5), (1, 9, -3, 4), (1, 10, 1, 5), (1, 11, -3, 5)], {9: (4, -3), 10: (5, 1), 11: (5, -3)})
link_case("link_zero_found", 7, 3, True, 0, 4, [(2, 7, 4, 0x2A), (1, 7, 4, 0x2A), (1, 9, 4, 0x2A)], {9: (0x2A, 4)})
link_case("link_unset_none", 7, 3, True, -2, 4, [(1, 8, 4, 5), (2, 7, 4, 5)], {8: (5, 4)})
link_case("link_unset_empty", 7, 3, True, 0, 4, [], {})
link_case("link_unset_other_nonzero", 7, 3, True, 0, 4, [(1, 7, 4, 0x33), (1, 9, 4, 0x33)], {9: (0x33, 4)})
link_case("peer_unset_local", 7, 3, True, 5, 4, [(1, 7, 4, 5), (1, 9, 4, 5), (1, 10, 4, 5)], {9: (0, 4), 10: (-2, 4)}, probe=0xC000)
link_case("peer_unset_remote", 7, 3, True, 5, 4, [(1, 7, 4, 5), (1, 9, 4, 5), (1, 10, 4, 5)], {9: (0, 4, 0x77), 10: (-2, 4, 5)}, probe=0x8000)
