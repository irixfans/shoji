"""Package ip35-environment-r6 of the IP35 PROM rebuild: LastModule (0x51ba8), the configuration variable reader and record builder
(0x1c498, 0x1db94), the remote flash rewrite (0x1e624), the clear-all-logs command (0x14698) and the scache failure counter (0x6481c)
in ip35/prom/src/environment.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees are stubs;
each print is logged with as many arguments as its format takes, so unused registers never differ, and a buffer on the stack is
logged by what it holds, never by its address.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

FLASH = 0xC000_0000_1FC0_0000
LOW = FLASH + 0x6EFA8
POOL = FLASH + 0x76FA8
HIGH = FLASH + 0x86FA8
PORT = 0x9000000014000000
OUT = BUF + 0x2000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def cstr(m, a, n=64):
    return bytes(m.model.read(a, n)).split(b"\0")[0]


def printed(formats):
    return lambda m, a: tuple(a[:1 + formats[a[0]]]) if a[0] in formats else tuple(a[:8])


def struct_half(v):
    return struct.pack(">H", v & 0xFFFF)


def put(text):
    """A callee that leaves `text` in the buffer its third argument names."""
    return lambda m, a: m.model.write(a[2], text + b"\0") or 0


# ---- 0x51ba8: LastModule as a number, its low 16 bits stored at +14
for i, (node, text, value) in enumerate([(0, b"7", 7), (5, b"12", 12), (0x7F, b"65537", 65537), (1, b"0", 0), (3, b"x", M64), (0x40, b"99", 99), (2, b"-1", M64)]):
    rec = (node << 33) | 0x10000
    add(Scenario(name="env6.read_last_module.%d" % i, function=0x51BA8, args=(rec,), regs={"gp": GP},
                 ram=RAM + [(rec & ~0xFFF, (rec & ~0xFFF) + 0x1000)], init=[(GP - 28952, dword(LOW)), (rec, b"\x55" * 32)], out=[(rec, 32)],
                 stubs={0x697EC: Stub(ret=put(text), args=5, view=lambda m, a: (a[0], a[1], a[3], a[4])),
                        0x67518: Stub(ret=value, args=1, view=lambda m, a: (cstr(m, a[0]),))},
                 note="the node is bits 39:33 of the record's address; the variable is looked up with default 0 and its number stored at +14 as 16 bits"))

# ---- 0x1c498 and 0x1db94: the configuration variables, and the record built from them
NAMES = ["DataValid", "HubModeBits", "CpuCfg0Reg", "CpuCfg1Reg", "CpuCfg2Reg", "CpuCfg3Reg", "HubSpeed", "CpuSpeed", "MinIrixVer", "MinPromVer", "MinL1Ver"]
NAME_ADDR = {HIGH + 9360 + {0: 0, 1: 24}.get(k, 24 + 16 * (k - 1)): n for k, n in enumerate(NAMES)}
TEXT = BUF + 0x100
REC = BUF + 0x1000


def finder(fail_at, values):
    """0x1c410: the n-th lookup (0-based) fails when n == fail_at; the others leave the variable's text in the buffer."""
    def f(m, a):
        n = m.state.get("find", 0)
        m.state["find"] = n + 1
        if n == fail_at:
            return 0
        m.model.write(a[2], values.get(NAME_ADDR.get(a[1], "?"), b"1") + b"\0")
        return 1
    return f


def number(m, a):
    text = cstr(m, a[0]).decode()
    try:
        return int(text, a[2]) & M64
    except ValueError:
        return 0


def finder_view(m, a):
    return (a[0], NAME_ADDR.get(a[1], a[1]))


def variables_stubs(fail_at, values, equal=0):
    return {0x1C410: Stub(ret=finder(fail_at, values), args=3, view=finder_view),
            0x667F0: Stub(ret=equal, args=2, view=lambda m, a: (cstr(m, a[0]), a[1] - (HIGH + 9376))),
            0x683B8: Stub(ret=number, args=3, view=lambda m, a: (cstr(m, a[0]), a[1], a[2]))}



GOOD = {HIGH + 9400: b"1f", HIGH + 9464: b"200", HIGH + 9480: b"400"}
GOOD = {NAME_ADDR[k]: v for k, v in GOOD.items()}
for i, (fail_at, values, equal) in enumerate(
        [(k, GOOD, 0) for k in range(0, 12)]
        + [(99, GOOD, 1), (99, {"CpuCfg0Reg": b"ffffffff", "HubSpeed": b"4294", "CpuSpeed": b"18446744073"}, 0), (99, {"CpuCfg0Reg": b"0x10", "HubSpeed": b"0", "CpuSpeed": b"-5"}, 0),
           (99, {"CpuCfg0Reg": b"zz", "HubSpeed": b"12ab", "CpuSpeed": b""}, 0)]):
    add(Scenario(name="env6.read_cpu_variables.%d" % i, function=0x1C498, args=(TEXT, REC), ram=RAM, init=[(REC, b"\xa5" * 64)], out=[(REC, 64)],
                 stubs=variables_stubs(fail_at, values, equal),
                 note="0 at the first missing or unequal variable, else CpuCfg0Reg (hex) at +4 and the two speeds times a million at +24 and +16"))

PORT_KIND = {0x4000: 2, 0x8000: 1, 0xC000: 0, 0: 0, 0xF000: 0, 0x4FFF: 0}
for i, (ok, port) in enumerate([(1, 0x4000), (1, 0x8000), (1, 0xC000), (1, 0x0), (1, 0xFFFF4000), (1, 0xF000), (1, 0x1_0000_8000), (0, 0x4000), (1, 0xFFFFFFFFFFFF0000 | 0x8000)]):
    add(Scenario(name="env6.build_config_record.%d" % i, function=0x1DB94, args=(TEXT, REC), ram=RAM, init=[(REC, b"\xa5" * 80)], out=[(REC, 80)],
                 dev={PORT: [port, port]},
                 stubs={0x1C498: Stub(ret=ok, args=2, view=lambda m, a: (a[0], a[1]))},
                 note="0 when the variables are incomplete, else the fixed fields, and the kind from bits 15:12 of the port register (4 gives 2, 8 gives 1)"))

# ---- 0x6481c: count scache failures, try a power cycle below three, then report and reset the count
SCACHE_FORMATS = {LOW + 9816: 1, LOW + 9776: 0}


def sprinter(m, a):
    m.model.write(a[0], str(a[2] & 0xFFFFFFFF).encode() + b"\0")
    return 0


for i, (count, text, port, cls) in enumerate([(0, b"0", 0x4000, 3), (1, b"1", 0x8000, 0), (2, b"2", 0x4000, 0), (3, b"3", 0x4000, 3), (7, b"7", 0, 3), (M64, b"-1", 0xC000, 5),
                                              (0x7FFFFFFE, b"2147483646", 0x4000, 3), (0, b"", 0x4FFF, 0), (2, b"2", 0xFFFFFFFFFFFF4000, 4), (5, b"5", 0x4000, 3)]):
    add(Scenario(name="env6.count_scache_failures.%d" % i, function=0x6481C, ram=RAM, dev={PORT: [port]}, ret_bits=64,
                 stubs={0x6B5D0: Stub(ret=0x17 + i, args=0), 0x697EC: Stub(ret=put(text), args=5, view=lambda m, a: (a[0], a[1], a[3], a[4])),
                        0x67518: Stub(ret=count, args=1, view=lambda m, a: (cstr(m, a[0]),)),
                        0x675F4: Stub(ret=sprinter, args=3, view=lambda m, a: (a[1], a[2])),
                        0x64F90: Stub(ret=0, args=4, view=lambda m, a: (a[0], a[1], cstr(m, a[2]), a[3])),
                        0x680CC: Stub(ret=0, args=3, view=printed(SCACHE_FORMATS)), 0x3AD4: Stub(ret=0x7700 + i, args=0),
                        0x62CA4: Stub(ret=0, args=1), 0x40E0: Stub(ret=0, args=1), 0x68D20: Stub(ret=0, args=2), 0x68AD8: Stub(ret=0, args=2),
                        0x68BA0: Stub(ret=cls, args=1), 0x65670: Stub(ret=0x6500 + i, args=1)},
                 note="below three failures the count is stored plus one and a power cycle asked for; then the port kind and node class are reported, the count reset and 0x65670 answers"))

# ---- 0x1e624: rewrite the first sector of a node's flash
G_REG, G_HIGH, G_LOW, G_MASK, G_WIN, G_CB, G_POOL = 0x9200000001FA0000, 0x900000001800009C, 0x900000001800008C, 0xFFFF0C020000, 0x9000000038000000, FLASH + 0x208E8, POOL
SESSION_FORMATS = {POOL + 8968: 2, POOL + 9016: 3, POOL + 9856: 1, POOL + 9912: 2, POOL + 9168: 2, POOL + 9944: 2, POOL + 9256: 2, POOL + 9976: 1}
DATA = BUF + 0x8000
REGS_RAM = [(0x9200000001FA0000 + (n << 33), 0x9200000001FA0000 + (n << 33) + 0x1000) for n in (3, 9, 0xFFFE, 0x7FFF)]


def session_fields(m, a):
    """The session record's fields the routine fills, read where the stubs see it."""
    return tuple(bytes(m.model.read(a + o, n)).hex() for o, n in ((0, 8), (12, 4), (16, 8), (24, 8), (32, 8)))


def starter(r, manufacturer, device):
    def f(m, a):
        m.model.write(a[1], word(manufacturer))
        m.model.write(a[2], word(device))
        return r & M64
    return f


def copier(m, a):
    m.model.write(a[0], bytes((a[1] + k) & 0xFF for k in range(min(a[2], 0x100))) if a[2] == 0x10000 else bytes(m.model.read(a[1], a[2])))
    return 0


for i, (node, local, r, erase, write, quiet) in enumerate([
        (3, 3, 0, 0, 0, 0), (3, 9, 0, 0, 0, 0), (9, 3, -6, 0, 0, 0), (3, 3, -1, 0, 0, 0), (3, 9, -1, 0, 0, 1), (3, 3, 5, -3, 0, 0), (3, 9, 5, -3, 0, 1), (3, 3, 0, 0, -5, 0),
        (3, 9, -6, 0, -5, 1), (0xFFFE, 3, 0, 0, 0, 0), (0xFFFE, 0xFFFE, 0, 0, 0, 7), (0x7FFF, 3, 0x7FFFFFFF, 0, 0, 0), (3, 3, -7, 0, 0, 0), (3, 3, -6, 1 << 40, 0, 0), (3, 3, 0, 0, -(1 << 40), 0)]):
    add(Scenario(name="env6.rewrite_remote_config_sector.%d" % i, function=0x1E624, args=(BUF + 0x400, DATA, quiet), ram=RAM + [(DATA, DATA + 0x10100)] + REGS_RAM,
                 regs={"gp": GP},
                 init=[(GP - 32752, dword(G_REG)), (GP - 32736, dword(G_HIGH)), (GP - 32744, dword(G_LOW)), (GP - 32728, dword(G_MASK)), (GP - 32720, dword(G_WIN)),
                       (GP - 31616, dword(G_CB)), (GP - 31608, dword(G_POOL)), (BUF + 0x400, struct_half(node) + b"\0\0" + bytes(range(4, 100))),
                       (G_REG + (node << 33) + 8, dword(0x1234_5678_9ABC_DEF0)), (DATA, b"\x77" * 0x200)],
                 dev={G_HIGH: 0x11223344, G_LOW: 0x55667788}, out=[(DATA, 0x200), (G_REG + (node << 33), 16)],
                 stubs={0x6B5D0: Stub(ret=local, args=0), 0x64BE8: Stub(ret=copier, args=3, view=lambda m, a: (a[0] if a[0] == DATA else a[0] - DATA, a[1], a[2])),
                        0x1EDEC: Stub(ret=starter(r, 0x1F, 0xA3), args=3, view=lambda m, a: session_fields(m, a[0])),
                        0x1ED4C: Stub(ret=erase & M64, args=2, view=lambda m, a: (session_fields(m, a[0]), a[1])),
                        0x1ED30: Stub(ret=write & M64, args=4, view=lambda m, a: (session_fields(m, a[0]), a[1], a[2], a[3])),
                        0x1EDD0: Stub(ret=POOL + 0x100, args=1), 0x680CC: Stub(ret=0, args=4, view=printed(SESSION_FORMATS))},
                 note="the remote flash register is set for another node, the sector read, patched with the record and written back; each failure and each step is reported unless quiet"))

# ---- 0x14698: clear the log of every node after a question
CLEAR_FORMATS = {POOL + 12840: 0, POOL + 12912: 0, POOL + 12976: 0, POOL + 12776: 1, POOL + 4152: 0, POOL + 13024: 2, POOL + 13064: 0, POOL + 13072: 1,
                 LOW + 2064: 0, POOL + 13104: 0}
LOCAL = 1
HEAD = 0xA800000002000000 | (LOCAL << 33)


def asker(answer, got):
    def f(m, a):
        m.model.write(a[0], answer + b"\0")
        return got
    return f


def port_dev(entries, kinds):
    return {0x9000000034000000 + (((n & 0xFFFF) - (0x10000 if n & 0x8000 else 0)) << 33) + 0: kinds.get(n, 0x8000) for _, n, _, _ in entries}


for i, (flags, answer, got, count, entries, kinds, opened, tag0) in enumerate([
        (0, b"y", 1, 3, [(1, 2, 7, 11), (1, 3, 7, 12), (1, 4, 7, 13)], {}, 0, 7),
        (1, b"Y", 1, 3, [(1, 2, 7, 11), (1, 3, 7, 12), (1, 4, 7, 13)], {}, 0, 7),
        (0, b"n", 1, 3, [(1, 2, 7, 11)], {}, 0, 7),
        (0, b"y", 0, 3, [(1, 2, 7, 11)], {}, 0, 7),
        (0, b"", 1, 3, [(1, 2, 7, 11)], {}, 0, 7),
        (0, b"yes", 1, 2, [(1, 2, 7, 11), (1, 3, 7, 12)], {}, -1, 7),
        (4, b"y", 1, 4, [(1, 2, 7, 11), (2, 3, 7, 12), (1, 4, 8, 13), (1, 5, 7, 14)], {5: 0xC000, 2: 0xC000}, -4, 7),
        (0, b"y", 1, 0, [(1, 2, 7, 11)], {}, 0, 7),
        (0, b"y", 1, 0xFFFFFFFF, [(1, 2, 7, 11)], {}, 0, 7),
        (1, b"y", 1, 3, [(1, 2, 0x90, 11), (1, 3, 0x90, 12), (1, 0xFFFE, 0x90, 13)], {}, -9, 0x90),
        (0, b"y", 1, 1, [(1, 2, 7, 11)], {}, 0, 7),
        (0, b"X", 1, 3, [(1, 2, 7, 11)], {}, 0, 7),
        (0, b"y\0", 1, 3, [(1, 2, 7, 11), (1, 3, 7, 12), (1, 4, 7, 13)], {2: 0x4000, 3: 0xC000, 4: 0xF000}, -1 << 40, 7)]):
    init = [(HEAD, b"\0" * 8 + word(count)), (HEAD + 40, bytes([tag0]))]
    for k, (kind, node, tag, other) in enumerate(entries):
        if k == 0:
            init += [(HEAD + 32, bytes([kind, 0]) + struct_half(node)), (HEAD + 46, struct_half(other))]
        else:
            e = HEAD + 1024 * k
            init += [(e + 32, bytes([kind, 0]) + struct_half(node)), (e + 40, bytes([tag])), (e + 46, struct_half(other))]
    if entries and entries[0][2] != tag0:
        init.append((HEAD + 40, bytes([tag0])))
    add(Scenario(name="env6.check_prom_logs.%d" % i, function=0x14698, args=(0x55, flags), ret_bits=0,
                 ram=[(HEAD & ~0xFFF, (HEAD & ~0xFFF) + 0x6000)], init=init, dev=port_dev(entries, kinds) or {0x9000000034000000: 0},
                 stubs={0x6B5D0: Stub(ret=LOCAL, args=0), 0x680CC: Stub(ret=0, args=3, view=printed(CLEAR_FORMATS)),
                        0x67DC8: Stub(ret=asker(answer, got), args=4, view=lambda m, a: (a[1], a[2], a[3])),
                        0x3336C: Stub(ret=opened & M64, args=3, view=lambda m, a: (a[1], a[2]))},
                 note="the prompt and its answer; for y or Y each entry of the running node's log header of type 1 with the header's tag byte is opened unless its node reads 0xc in bits 15:12"))
