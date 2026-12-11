"""Package ip35-miscb-r10 of the IP35 PROM rebuild: the PLL counter reset (hub), the processor interface modifier (hub),
the disabled memory report (partition), the controller pair in $f0 and the controller 0x1009 request (l1), and the meta
router NIC reader (nic).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; one that takes a pointer into the caller's frame logs through a view, because the frames differ.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

KSEG = 0x9600000000000000
FLASHA = 0xFFFFFFFFBFC00000          # flash alias: a function pointer for a stub in the tail
TBL = BUF + 0x20000
OUT = BUF + 0x3000
OUT2 = BUF + 0x3100
NAMEBUF = BUF + 0x3200
TBL_RAM = [(TBL, TBL + 0x10000)]


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def cstr(m, a, n=48):
    out = b""
    while len(out) < n:
        c = bytes(m.model.read(a + len(out), 1))
        if c == b"\0":
            break
        out += c
    return out


def shown(count, ret=0):
    return Stub(ret=ret, args=count)


# ---- 0x68964: the controller byte pair into $f0
def pair_stub(rc, a, b):
    def ret(m, args):
        m.model.write(args[1], bytes([a]))
        m.model.write(args[2], bytes([b]))
        return rc
    return Stub(ret=ret, args=3, view=lambda m, args: (args[0],))


for i, (f5, f0, rc, a, b) in enumerate([
        (0x1234, 0x0123456789ABCDEF, M64 - 3, 0x11, 0x22),
        (0x77, 0xFFFFFFFFFFFFFFFF, 0, 0, 0),
        (0x78, 0x0000FFFFFFFFFFFF, 0, 1, 0),
        (0x79, 0xA5A5A5A5A5A5A5A5, 0, 0, 0x80),
        (0x7A, 0x0000000000000000, 0, 0xFF, 0xFF),
        (0x7B, 0x1020304050607080, 5, 0x42, 0x24)]):
    add(Scenario(name="l1.record_pair_in_f0.%d" % i, function=0x68964, regs={"f5": f5, "f0": f0}, fout=(0,), real=(0x3A20, 0x3A14, 0x3AD4),
                 stubs={0x28D04: pair_stub(rc, a, b)},
                 note="a negative answer returns as it is; else the two bytes go to bits 63:48 of $f0 with bit 17 and, for a non-zero pair, bit 23"))


# ---- 0x68d20: the controller request with code 0x1009
def request_scn(name, req, claim, built, poll, unpack, note):
    def poll_view(m, a):
        return (a[0], a[1], struct.unpack(">I", bytes(m.model.read(a[4], 4)))[0])

    def build_view(m, a):
        sp = m.r(29)
        return (a[0], a[1], a[3], a[4], a[5], a[6], a[7]) + struct.unpack(">I", bytes(m.model.read(sp + 4, 4))) + struct.unpack(">I", bytes(m.model.read(sp + 20, 4)))

    add(Scenario(name="l1.query_l1_code_1009.%s" % name, function=0x68D20, args=(TBL, req), ram=RAM,
                 stubs={0x64198: Stub(ret=0, args=2, name="clear", view=lambda m, a: (a[1],)), 0x640F4: Stub(ret=claim, args=2, name="claim"),
                        0x63E78: Stub(ret=built, args=8, name="build", view=build_view),
                        0x63D38: Stub(ret=poll, args=5, name="poll", view=poll_view),
                        0x63E18: Stub(ret=0, args=2, name="release"),
                        0x63B24: Stub(ret=unpack, args=2, name="unpack", view=lambda m, a: (a[1],))},
                 note=note))


request_scn("ok", 0x0A5B, 3, 17, 0, 4, "claim, build, poll, release, unpack all succeed: zero")
request_scn("ok_big", 0xFFFF, 0, 128, 0, 0, "the request's low byte and bits 11:8 are passed on; entry 0 is a valid entry")
request_scn("no_entry", 0x0102, M64 - 4, 0, 0, 0, "no entry to claim: -100 with nothing built")
request_scn("build_fails", 0x0102, 2, M64 - 1, 0, 0, "the request is not built: the entry is released and -103 returned")
request_scn("no_reply", 0x0102, 2, 9, 1, 0, "no reply: the entry is released and -100 returned")
request_scn("unpack_fails", 0x0102, 2, 9, 0, M64 - 7, "the reply does not unpack: -112 after the release")


# ---- 0x3c564: the processor interface modifier, through the function pointers in the global pointer table
A, PR, D, C = 0x300000, 0x300100, 0x300200, 0x300300
SLOTS = {-31280: FLASHA + A, -31392: FLASHA + PR, -30848: FLASHA + D, -30752: FLASHA + C, -31400: 0xC00000001FC70000,
         -32184: 0xFF00000000000000, -32424: 0x9200000000000000, -32296: 0x00000000FFE00000, -32680: 0x1C00000, -32280: 0x1FFFFFFFF}


def modifier(name, first, sel, node=3, note=""):
    add(Scenario(name="hub.parse_pi_modifier.%s" % name, function=0x3C564, args=(9,), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP + k, dword(v)) for k, v in SLOTS.items()],
                 stubs={A: Stub(ret=[first, sel], args=1, name="read"), PR: Stub(args=2, name="print"),
                        D: Stub(ret=node, args=0, name="node"), C: Stub(args=2, name="write")},
                 note=note))


modifier("match_first", 0x9200000001C00040, 0, note="a matching address takes the node's number; selector 0 writes it as it is")
modifier("match_second", 0x9200000001C00040, 1, note="selector 1 adds 0x200000")
modifier("plain_first", 0x9300000001C00040, 0, note="an address that does not match is written as it is")
modifier("plain_second", 0x9300000001C00040, 1, 0, note="selector 1 adds 0x200000 to it")
modifier("selector_bad", 0x9300000001C00040, 2, note="a selector of 2 prints and writes the first answer")
modifier("selector_huge", 0x9200000001C00040, 0x77, note="a large selector is refused the same way")
modifier("outside", 0x9300000002000000, 1, note="an address outside the register window prints and is written back")
modifier("outside_after", 0x9200000003000000, 0, 5, note="a matching address that leaves the window after the node is added prints it")


# ---- 0x35968: the PLL counter variables
def pll(name, f0, local, note):
    def name_view(m, a):
        return (a[0], cstr(m, a[1]), a[2])
    add(Scenario(name="hub.clear_pll_counters.%s" % name, function=0x35968, ret_bits=0, ram=RAM, regs={"f0": f0},
                 dev={0x9200000001600000: local}, real=(0x3A20, 0x675C8, 0x675A0, 0x6B5D0),
                 stubs={0x680CC: shown(1), 0x65108: Stub(ret=0, args=3, name="unset", view=name_view)}, note=note))


pll("disabled", 0, 0, "bit 59 of $f0 clear: only the notice is printed")
pll("disabled_other_bits", 0xF7FFFFFFFFFFFFFF, 0x0000000500000000, "every other bit set, bit 59 clear: the notice again")
pll("enabled", 1 << 59, 0x0000000200000000, "bit 59 set: the heading, twelve variables unset (three names for each of A to D), the trailer")
pll("enabled_all", 0xFFFFFFFFFFFFFFFF, 0x0000007F00000000, "all bits set: the same twelve")


# ---- 0x59aa8: the meta router NIC reader
def entry(kind, ident, key, extra=b""):
    b = bytearray(1024)
    b[32] = kind
    b[40:48] = dword(key)
    b[193] = ident
    return bytes(b)


def meta(name, entries, accept, found, first_half=0x0005, second_ok=True, heap=0x0000000123456000, note=""):
    """`entries` (kind, id, key); `accept` the 0x52188 answers; `found` the 0x50ec8 answers; the heap answer for 0x50934."""
    init = [(TBL + 8, word(len(entries)))]
    for i, (k, ident, key) in enumerate(entries):
        init.append((TBL + (i << 10), entry(k, ident, key)))
    init += [(OUT, struct.pack(">h", first_half) * 0 + bytes(32) + struct.pack(">h", first_half) + bytes(30)), (OUT2, b"\xEE" * 160), (GP - 28872, dword(0xC00000001FC76FA8))]

    def nic_text(m, a):
        m.model.write(a[1], b"NIC-%d\0" % a[0])
        return 0

    def find(m, a):
        if second_ok:
            m.model.write(a[2], dword(OUT))
            m.model.write(a[3], dword(OUT2))
        return found

    add(Scenario(name="nic.read_meta_router_nic.%s" % name, function=0x59AA8, args=(TBL, 7), ret_bits=0, ram=RAM + TBL_RAM, regs={"gp": GP}, init=init,
                 out=[(OUT, 64), (OUT2, 160)], real=(0x675A0,),
                 stubs={0x52188: Stub(ret=accept, args=3, name="accept", view=lambda m, a: (a[0], a[1], a[2])),
                        0x509B8: Stub(ret=nic_text, args=2, name="name", view=lambda m, a: (a[0],)),
                        0x67D4C: Stub(ret=0, args=2, name="shown", view=lambda m, a: (a[0], cstr(m, a[1]))),
                        0x50EC8: Stub(ret=find, args=6, name="find", view=lambda m, a: (a[0], a[1], a[4], a[5])),
                        0x50934: Stub(ret=heap, args=2, name="room"),
                        0x675C8: Stub(ret=0, args=2, name="copy", view=lambda m, a: (a[0], cstr(m, a[1]))),
                        0x50B14: Stub(ret=0, args=1, name="spin")},
                 note=note))


meta("empty", [], [1], 0, note="no entries: nothing")
meta("one", [(2, 7, 0x1111)], [1], 0, note="a meta router with the id: named, shown, found, its node copied and the text stored in the heap")
meta("mixed", [(1, 7, 0x2222), (2, 3, 0x3333), (2, 7, 0x4444), (2, 7, 0x5555)], [1, 0], 0,
     note="only kind 2 with the id; the second of the two is refused by the acceptance check")
meta("find_fails", [(2, 7, 0x6666), (2, 7, 0x7777)], [1], 1, note="a failed lookup skips the copy and the spinner")
meta("no_record", [(2, 7, 0x8888)], [1], 0, second_ok=False, note="the lookup answers with no first record: only the spinner")
meta("no_room", [(2, 7, 0x9999)], [1], 0, heap=0, note="no heap room: the node halfword is copied but nothing is stored")
meta("negative_node", [(2, 7, 0xAAAA)], [1], 0, first_half=-3, heap=0x0000000200001000, note="a negative node halfword shifts into the window address as sign-extended")


# ---- 0x59338: the disabled memory report
NODE_BASE = lambda n: KSEG + (n << 33)
REC1, REC2 = BUF + 0x4000, BUF + 0x4100
COMP = BUF + 0x4200
NAMEB = 0xC00000001FC6EFA8 + 24520       # gp-28864 plus 24520: the mask variable's name
NAMEA = 0xC00000001FC76FA8 + 11384       # gp-28872 plus 11384: the size variable's name


def hubs(name, entries, chains, comps, texts, unit=0x12345, note="", id_nodes=(1,)):
    """`entries`: (kind, node, flags); `chains`: the answers of 0x5442c; `comps`: {(rec, prev, kind): component};
    `texts`: {name pointer: (rc, text)} for 0x697ec."""
    init = [(TBL + 8, word(len(entries))), (GP - 28864, dword(0xC00000001FC6EFA8)), (GP - 28872, dword(0xC00000001FC76FA8)),
            (REC1, word(0)), (REC2, word(0))]
    for i, (k, n, fl) in enumerate(entries):
        b = bytearray(1024)
        b[32] = k
        b[34:36] = struct.pack(">h", n)
        b[36:40] = word(fl)
        init.append((TBL + (i << 10), bytes(b)))
    for n in id_nodes:
        base = NODE_BASE(n)
        init += [(base + 0x2048, dword(0x1000)), (base | 0x1000 | 0x14, word(0x3000))]
    for addr, data in comps.items():
        init.append((addr, data))

    def components(m, a):
        return {(a[0], a[1], a[2]): 0}.get((a[0], a[1], a[2]), 0) or 0

    def text(m, a):
        rc, s = texts.get(a[1], (-1, b""))
        m.model.write(a[2], s + b"\0")
        return rc & M64

    ram = RAM + TBL_RAM + [(NODE_BASE(n), NODE_BASE(n) + 0x4000) for n in id_nodes]
    add(Scenario(name="partition.report_disabled_memory.%s" % name, function=0x59338, args=(TBL,), ret_bits=0, ram=ram, regs={"gp": GP}, init=init,
                 real=(0x57264, 0x6B5D0), dev={0x9200000001600000: 0x0000000300000000},
                 stubs={0x5442C: Stub(ret=chains, args=2, name="chain"),
                        0x44CA8: Stub(ret=unit, args=1, name="unit"),
                        0x58A88: Stub(ret=lambda m, a: comps_answer(a), args=3, name="component"),
                        0x697EC: Stub(ret=text, args=5, name="variable", view=lambda m, a: (a[0], a[1], a[3], a[4])),
                        0x53220: Stub(ret=0, args=4, name="report")},
                 note=note))


def comps_answer(a):
    return COMP_TABLE.get((a[0], a[1], a[2]), 0)


FLAG0, FLAG1, SIZEREC = COMP, COMP + 0x40, COMP + 0x80
COMP_TABLE = {(REC1, 0, 1): FLAG0, (REC1, FLAG0, 1): FLAG1, (REC1, FLAG1, 1): 0, (REC1, 0, 3): SIZEREC,
              (REC2, 0, 1): FLAG1, (REC2, FLAG1, 1): 0, (REC2, 0, 3): 0}
COMPS = {FLAG0 + 2: b"\x00", FLAG1 + 2: b"\x01", SIZEREC + 2: b"\x02", SIZEREC + 56: struct.pack(">h", 64)}
NOHEAD = {NODE_BASE(1) | 0x3014: word(0)}
TEXTS = {NAMEB: (0, b"01204"), NAMEA: (0, b"31")}

hubs("none", [], [0], COMPS, TEXTS, note="no entries: nothing is reported")
hubs("one_record", [(1, 1, 0)], [REC1, 0], COMPS, TEXTS,
     note="one hub with a record: its flagged banks are counted and the size record added; digits of the variables add 32 shifted")
hubs("skipped", [(2, 1, 0), (1, 1, 0x10000000), (1, 1, 0x80000000), (1, 1, 0x7FFFFFFF)], [0], COMPS, TEXTS,
     note="a non-hub entry and both disabled hubs are skipped; the last has no record chain")
hubs("two_records", [(1, 1, 0)], [REC1, REC2, 0], {**COMPS, REC1: word(0x2000), REC2: word(0)}, TEXTS,
     note="a record whose first word is non-zero leads to a second through the node's window")
hubs("variable_missing", [(1, 1, 0)], [REC1, 0], COMPS, {NAMEB: (-1, b"")}, note="the mask variable is missing: only the counts")
hubs("size_flags", [(1, 1, 0)], [REC1, 0], {**COMPS, SIZEREC + 2: b"\x03"}, {NAMEB: (0, b"76543210"), NAMEA: (0, b"01234567")},
     note="the size record with bits 0 and 1 both set counts; every digit found")
hubs("size_skipped", [(1, 1, 0)], [REC1, 0], {**COMPS, SIZEREC + 2: b"\x01"}, {NAMEB: (0, b"00"), NAMEA: (0, b"00")},
     note="the size record with only bit 0 set is not counted; zero digits add nothing")
