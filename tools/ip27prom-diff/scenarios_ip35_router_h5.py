"""Package ip35-router-h5 of the IP35 PROM rebuild: the hub discovery (0x26938), the network setup command (0x27da0) and the
vector status poll (0x29054), in ip35/prom/src/router.rs.

The Rust retires fewer instructions than SGI's, so these scenarios do not require the same count. Callees are stubs that log
their arguments (a stack address is never logged: the frames differ); the vector registers are scripted devices.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


POOL = 0xC000_0000_1FC7_6FA8
POOL_LOW = 0xC000_0000_1FC6_EFA8
PLAT = 0x9000_0000_1400_0000
DEBUG = BUF + 0x100
VALID = 1 << 63


def print_view(argc, base=POOL):
    """A print: the format as a pool offset and the arguments its text takes (`argc`: offset -> count)."""
    return lambda m, a: (a[0] - base,) + tuple(a[1:1 + argc.get(a[0] - base, 0)])


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


# ---- 0x29054: one vector request and the poll of its status
VEC = 0x9200_0000_0160_C000
VECTOR_SLOTS = {-32416: VEC + 0x38, -32408: VEC + 0x08, -32392: VEC + 0x28, -32384: VEC + 0x30, -32376: VEC + 0x10, -32368: VEC, -32360: VEC + 0x20}
STATUS = VEC + 0x20
VPRINT = print_view({6648: 1, 6800: 1, 6848: 1, 6864: 1, 6880: 1, 6912: 1})
OUT = BUF + 0x200
M = 0x5_4328
MARK = 0x123 << 40


def vector_case(tag, link, status, write, req=M, polls=0, note=""):
    init = [(GP - 31496, dword(POOL)), (GP - 32400, dword(0xDEAD_BEEF_DEAD_BEEF)), (OUT, dword(0x0123_4567_89AB_CDEF))]
    init += [(GP + s, dword(a)) for s, a in VECTOR_SLOTS.items()]
    add(Scenario(name="router_h5.poll_vector_status.%s" % tag, function=0x29054, args=(0x1357_9BDF, req, write, OUT), ram=RAM, regs={"gp": GP}, init=init,
                 dev={STATUS: [0] * polls + [status], VEC + 0x28: 0x1111_2222_3333_4444, VEC + 0x30: 0x5555_6666_7777_8888},
                 out=[(OUT, 8)], budget=600000,
                 stubs={0x34B50: Stub(ret=link, args=0), 0x680CC: Stub(ret=0, args=2, view=VPRINT)}, note=note))


vector_case("link_down", 0, VALID | MARK | M, 0, note="the local link down: a text and -1, nothing written")
vector_case("timeout.read", 1, 0, 0, note="no valid status in 10,000 polls: -1 and the read-data register stored")
vector_case("timeout.write", 1, 0, 1, note="the same with code 1: nothing stored")
vector_case("clean.read_late", 1, VALID | MARK | M, 0, polls=7, note="valid after seven polls, nothing wrong: 0")
vector_case("clean.write", 1, VALID | MARK | M, 1, note="code 1 writes the buffer's word first and stores nothing back")
vector_case("clean.code3", 1, VALID | MARK | (M & 0xFFFFF8) | 3, 3, req=M | 0xFFF0_0000, polls=2, note="a code above 1 writes the word first and stores the answer")
vector_case("overrun", 1, VALID | MARK | M | 1 << 62, 0, note="the overrun bit")
vector_case("status4", 1, VALID | MARK | M | 4, 0, note="status 4")
vector_case("status5", 1, VALID | MARK | M | 5, 1, note="status 5")
vector_case("status6", 1, VALID | MARK | M | 6, 3, note="status 6")
vector_case("marker", 1, VALID | 0x120 << 40 | M | 0x555 << 51, 0, note="a marker other than 0x123")
vector_case("write_id", 1, VALID | MARK | M | 0x5A << 32, 0, note="a non-zero byte at bit 32")
vector_case("address", 1, VALID | MARK | (M ^ 0x1000), 0, note="the address field differs from the request")
vector_case("everything", 1, VALID | MARK ^ (3 << 40) | M | 1 << 62 | 6 | 0x77 << 32 | 0x3FF << 51, 3, req=M | 0x10, note="all faults at once")


# ---- 0x27da0: the network setup command
SETUP_SLOTS = {-32624: PLAT, -32440: BUF + 0x2000}
TABLE = BUF + 0x2000
SPRINT = print_view({4384: 1, 7480: 1, 7520: 1})


def pops(*values):
    """The command's two pops, in turn."""
    return Stub(ret=list(values), args=1, view=lambda m, a: ())


def records(kinds):
    """A node table: the count at +8 and, from record 1, the kind byte at +32 and the id halfword at +34 of each record."""
    t = bytearray(1024 * (len(kinds) + 1))
    t[8:12] = word(len(kinds) + 1)
    for i, k in enumerate(kinds, 1):
        t[1024 * i + 32] = k
        t[1024 * i + 34:1024 * i + 36] = half(0x40 + i)
    return bytes(t)


def setup_case(tag, argc, reads=(0x1000,), link=1, refuse=0, local=3, discover=0, nasids=0, routes=0, distribute=0, setid=(0,), kinds=(1, 2, 1, 1), note=""):
    init = [(GP - 31496, dword(POOL)), (GP - 31512, dword(POOL_LOW))] + [(GP + s, dword(a)) for s, a in SETUP_SLOTS.items()] + [(TABLE, records(kinds))]

    def set_remote(m, a):
        n = m.state.get("sid", 0)
        m.state["sid"] = n + 1
        return setid[min(n, len(setid) - 1)] & M64

    add(Scenario(name="router_h5.configure_network_command.%s" % tag, function=0x27DA0, args=(BUF + 0x40, argc), ram=RAM, ret_bits=0, regs={"gp": GP}, init=init,
                 dev={PLAT: list(reads)}, out=[(TABLE, 1024 * (len(kinds) + 1))],
                 stubs={0x3D28C: pops(0x1_2345 if argc else 0, 0x9100_0000_0000_0077),
                        0x34B50: Stub(ret=link, args=0), 0x27C90: Stub(ret=0, args=2), 0x38BA8: Stub(ret=refuse, args=2, view=lambda m, a: (a[1],)),
                        0x6B5D0: Stub(ret=local, args=0), 0x587A4: Stub(ret=discover & M64, args=1),
                        0x5D63C: Stub(ret=nasids & M64, args=2, view=lambda m, a: (a[0] - TABLE, a[1])), 0x5D450: Stub(ret=routes & M64, args=1, view=lambda m, a: (a[0] - TABLE,)),
                        0x5CFF0: Stub(ret=distribute & M64, args=0), 0x67D4C: Stub(ret=0, args=1, view=lambda m, a: (a[0] - POOL_LOW,)),
                        0x5306C: Stub(ret=lambda m, a: 0x7000 + a[2], args=4, view=lambda m, a: (a[0] - TABLE, a[1], a[2], a[3])),
                        0x27C20: Stub(ret=set_remote, args=2), 0x27B70: Stub(ret=0x1_0000_0AAA, args=1), 0x680CC: Stub(ret=0, args=2, view=SPRINT)},
                 note=note))


for tag, seq in [("idle", [0x1000]), ("nibble2", [0x2BEE]), ("platform4", [0x4000, 0x4000]), ("platform4_8", [0x4BEE, 0x8000]), ("platform4_2_8", [0x4000, 0x2000, 0x8BEE]),
                 ("platform4_2_4", [0x4000, 0x2000, 0x4000]), ("platform4_f_8", [0x4000, 0xF000, 0x8000])]:
    for argc in (0, 1):
        if tag in ("idle", "nibble2") and argc == 0:
            continue
        setup_case("refuse.%s.%d" % (tag, argc), argc, reads=seq, note="a platform field of 4 names the platform and ends the command; the register is read up to three times")
setup_case("link_down", 0, link=0, note="a down local link is reported")
setup_case("link_down.args", 1, link=0, note="the link check comes before the argument path")
setup_case("one_node", 1, note="a node number (16 bits, signed) and a route popped for the single node setup")
setup_case("mode_refused", 0, refuse=1, note="a command refused in the current mode ends silently")
setup_case("discover_fails", 0, discover=-4, note="a failed discovery ends the command")
setup_case("nasids_fail", 0, nasids=-2, note="a failed NASID numbering ends the command")
setup_case("routes_fail", 0, routes=-1, note="a failed route calculation ends the command")
setup_case("distribute_fails", 0, distribute=-6, note="a failed table distribution ends the command")
setup_case("done", 0, note="every step passes: NASIDs listed, remote node ids set, Done")
setup_case("done.no_remote", 0, kinds=(), note="a table with no record after the first lists nothing and sets nothing")
setup_case("done.only_routers", 0, kinds=(2, 2, 3), note="records of other kinds are skipped by both walks")
setup_case("done.local_zero", 0, local=0, kinds=(1,), note="the local byte shifted into the table address")
setup_case("setid_fails", 0, setid=(0, -3, 0), note="the second remote node's id fails: the text is printed and the command ends")
setup_case("setid_fails.first", 0, setid=(-9,), kinds=(1,), note="the first fails")
setup_case("setid_positive", 0, setid=(5,), note="a positive answer is a success")


# ---- 0x26938: the hub behind a port
HUB_SLOTS = {-31520: DEBUG, -31512: POOL_LOW}
HBASE = BUF + 0x3000
ROUTE = 0x9100_0000_0000_0123
HPRINT = print_view({14888: 4, 14936: 2, 14984: 1, 15016: 2, 15064: 2, 15096: 1, 15144: 0, 15176: 1, 15224: 3}, POOL_LOW)
HREGS = {0x608000: "id", 0x608008: "flags", 0x680010: "up"}


def hub_table(kind, from_kind=None):
    t = bytearray(1024 * 6)
    t[1024 * 1 + 32] = from_kind if from_kind is not None else 1
    for i in range(6):
        t[1024 * i + 36:1024 * i + 40] = word(0x1234_0000 + i)
        t[1024 * i + 40:1024 * i + 48] = dword(0x1111_0000 + i)
    return bytes(t)


def hub_case(tag, ids=(0x00AB_CDEF_0123_4567,), flags=0x77, up=1, reads=None, ctr=(0,), key=(0,), find=3, add_index=4, diag=0, bit28=True, debug=0, from_kind=1,
             ident=0x0003_0000_5A00_0000, port=2, note="", real=()):
    """`reads`: register -> failing result; `ids`: the id register's reads in turn, the last repeating; `ctr`: the counter's values in turn."""
    reads = reads or {}

    def chip_read(m, a):
        reg = a[2]
        n = m.state.get(reg, 0)
        m.state[reg] = n + 1
        if reg in reads:
            return reads[reg] & M64
        if reg == 0x608000:
            m.model.write(a[3], dword(ids[min(n, len(ids) - 1)]))
        elif reg == 0x608008:
            m.model.write(a[3], dword(flags))
        else:
            m.model.write(a[3], dword(up))
        return 0

    def counter(m, a):
        n = m.state.get("ctr", 0)
        m.state["ctr"] = n + 1
        return ctr[min(n, len(ctr) - 1)]

    def key_check(m, a):
        n = m.state.get("key", 0)
        m.state["key"] = n + 1
        return key[min(n, len(key) - 1)]

    def decode(m, a):
        m.model.write(a[0] + 4, word(0x1000_0000 if bit28 else 0x0000_0001))
        m.model.write(a[0] + 9, bytes([0x5C]))
        return 0

    init = [(GP + s, dword(a)) for s, a in HUB_SLOTS.items()] + [(DEBUG, word(debug)), (HBASE, hub_table(1, from_kind))]
    add(Scenario(name="router_h5.discover_hub.%s" % tag, function=0x26938, args=(HBASE, 1, port, 0x0000_0000_0000_0231, ROUTE, ident, 0x77AA), ram=RAM, regs={"gp": GP},
                 init=init, out=[(HBASE, 1024 * 6)], budget=400000,
                 stubs={0x5875C: Stub(ret=chip_read, args=4, view=lambda m, a: (a[0], a[1], a[2])), 0x6B73C: Stub(ret=counter, args=0),
                        0x5C3C4: Stub(ret=key_check, args=1, view=lambda m, a: ()), 0x6B79C: Stub(ret=0, args=1),
                        0x263FC: Stub(ret=find & M64, args=2, view=lambda m, a: (a[0] - HBASE, a[1])), 0x27210: Stub(ret=add_index & M64, args=2, view=lambda m, a: (a[0] - HBASE, a[1])),
                        0x25C90: Stub(ret=diag, args=7, view=lambda m, a: (a[0], a[1] - HBASE, a[2], a[3], a[4], a[5], a[6])),
                        0x270B8: Stub(ret=decode, args=2, view=lambda m, a: (a[0] - HBASE, a[1])), 0x27B70: Stub(ret=0x1_0000_0BBB, args=1),
                        0x67D4C: Stub(ret=0, args=5, view=HPRINT), 0x680CC: Stub(ret=0, args=3, view=HPRINT)},
                 note=note))


hub_case("known", note="a hub found by its id: the record kept, linked to a hub neighbour, the flag bits and the stale id byte set")
hub_case("known.debug", debug=1, note="the same with the debug prints")
hub_case("new", find=-1, note="no record with that id: one is added")
hub_case("new.debug", find=-1, debug=1, diag=1, note="the same with the debug prints and a failing link check")
hub_case("add_fails", find=-1, add_index=-1, note="no record can be made: -1")
hub_case("id_zero", ids=(0x0000_0000_0000_0000,), find=-1, note="an id of zero skips the search and the second read")
hub_case("id_zero.debug", ids=(0x0000_0000_0000_0000,), debug=1, note="the same with the debug prints")
hub_case("id_upper_only", ids=(0xBEEF_0000_0000_0000,), find=-1, add_index=2, note="all the id's low 48 bits clear: the id register's upper bits go into the record's +40 byte")
hub_case("read_fails", reads={0x608000: -3}, note="the id register read fails: its text and -1")
hub_case("flags_fail", reads={0x608008: -5}, note="the second register read fails: its text and -1")
hub_case("up_fails", reads={0x680010: -7}, note="the link register read fails: a message, the link taken as down")
hub_case("up_clear", up=0, note="bit 0 of the link register clear marks the record")
hub_case("up_set", up=0xFFFF_FFFF_FFFF_FFFF, note="bit 0 of the link register set clears the mark")
hub_case("wait.valid_late", ids=(M64, M64, M64, 0x1234_5678_9ABC_DEF0), ctr=(100, 200, 300, 400), find=-1, note="all ones twice then an id: the delay between reads")
hub_case("wait.timeout", ids=(M64,), ctr=(0, 0, 0, 120_000_001 + 5), find=-1, note="the counter passes its deadline: id zero and a new record")
hub_case("wait.timeout.debug", ids=(M64,), ctr=(0, 0, 130_000_000), debug=1, find=-1, note="the same with the debug prints")
hub_case("wait.key", ids=(M64,), key=(0, 1), ctr=(0, 1, 2, 3), find=-1, note="the interrupt key ends the wait early")
hub_case("link_flags.clear", bit28=False, note="bit 28 of the record's word after the port flags decode clear: the stale id byte stays")
hub_case("link_flags.set.debug", bit28=True, debug=1, note="bit 28 set: the id byte 39:32 stored at +34")
hub_case("from_router", from_kind=2, port=3, note="a router neighbour: the link array entry of the port is pointed at the new record")
hub_case("from_router.port0", from_kind=2, port=0, debug=1, note="port zero of a router neighbour")
hub_case("from_other", from_kind=3, note="a neighbour of any other kind keeps its links")
hub_case("diag", diag=1, note="the link diagnostic reports a problem: the record's halfword at +46 is printed")
