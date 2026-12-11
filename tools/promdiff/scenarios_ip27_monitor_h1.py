"""Seeded scenarios for six monitor routines of the CPU PROM: the option parser (0x992c) and the crossbow diagnostic command that calls it (0x9bd4), the directory run
scan (0x1485c), the cache size prompt (0x1c12c), the node ID command (0x25a40) and the popped-string printer (0x325e8). Every callee is a stub."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios_nw05 import seq
from scenarios_nw06 import ordered, pick, run_index, scripted

P = "printf"


def be64(v):
    return struct.pack(">Q", v & M64)


def words(vals):
    """A callee that writes the k-th text to the buffer in its second argument (the k-th call of the run) and gives 0."""
    def fac(r):
        st = [None, 0]

        def f(m, a):
            k = run_index(m, st)
            m.model.write(a[1], vals[min(k, len(vals) - 1)] + b"\0")
            return 0
        return f
    return ("callrng", 2, fac)


# ---- 0x325e8: no strings, and one to three of them, written back in reverse ----
for n in (0, 1, 2, 3, 3):
    fuzz("ip27_monitor_h1.fn_325e8.print_popped_strings.n%d" % n, 0x325E8, 1, lambda r, n=n: (FZ, n),
         {0x32560: scripted(2, lambda r: (0, [(1, bytes(r.randrange(65, 91) for _ in range(r.randrange(1, 20))) + b"\0")])), 0x37FB0: ("callview", 1)}, ret_bits=0,
         note="each popped string is printed, the last popped first; a zero count prints nothing")

# ---- 0x25a40: no arguments, one (the local node) and two (the target and the new ID) ----
VIEW = lambda m, a: (a[0], a[1], a[2], int.from_bytes(m.model.read(a[3], 8), "big"))


def txn(r):
    script = [(r.choice((0, 0, 1, M64, 0x8000000000000000)), r.getrandbits(64)) for _ in range(12)]
    st = [None, 0]

    def f(m, a):
        res, v = script[run_index(m, st) % 12]
        m.model.write(a[3], be64(v))
        return res & M64
    return f


for argc in (0, 1, 2, 3):
    for k in range(2 if argc >= 2 else 1):
        fuzz("ip27_monitor_h1.fn_25a40.node_id_command.argc%d_%d" % (argc, k), 0x25A40, 2, lambda r, c=argc: (FZ, c),
             {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64), r.getrandbits(64)])), 0x57844: P, 0x5AC1C: (0, "a"), 0x4D320: (1, "a"),
              0x25EA0: ("callrngview", 4, txn, VIEW)}, ret_bits=0,
             note="with one argument the port field is set to the popped ID; otherwise the register's bits 15:8 are rewritten on the target unless the read fails")

# ---- 0x1c12c: every answer, an empty or failed read, and a second round after a bad one ----
for k in range(10):
    fuzz("ip27_monitor_h1.fn_1c12c.prompt_cache_size.%d" % k, 0x1C12C, 1, lambda r: (r.getrandbits(64),),
         {0x57844: P, 0x37F90: pick(2, (1, 1, 1, 1, 0)), 0x54E20: pick(1, (0, 3, 3, 3, 3)), 0x4791C: pick(2, (0, 1, 1)), 0x55590: pick(1, (1, 2, 4, 8, 16, 3, 0, M64, 32, 5))},
         note="the first accepted size, as 0 to 5, replaces bits 18:16; an empty answer keeps the word; an unknown size asks again unless the zero text matched")

# ---- 0x1485c: runs of equal lines, one line, a stopped walk and both layouts ----
LEN_ARGS = (0x180, 0x80, 0x1000, 0x7F, 0x100)


def dirword(cur, second):
    base = 0x9000_0000_C000_0200 | (8 if second else 0)
    return base | ((cur >> 3) & 0x1F0) | ((cur >> 2) & 0x3FFF_FC00) | (cur & (0xFF << 32))


def scan_case(tag, argc, length, addr, premium, runlen, polls):
    def devs(r, a):
        d = {0x9200_0000_01A0_0018 + (addr & (0xFF << 32)): 0x1000_0000 if premium else 0}
        first = addr & ~0x7F
        for line in range(0, 40):
            cur = first + 0x80 * line
            d[dirword(cur, False)] = 0x100 + line // runlen
            d[dirword(cur, True)] = 0x55
        return d
    vals = ([length] if argc > 1 else []) + [addr]
    fuzz("ip27_monitor_h1.fn_1485c.scan_directory_runs." + tag, 0x1485C, 1, lambda r: (FZ, argc),
         {0x32CBC: ("callrng", 1, lambda r: seq(vals)), 0x4D61C: ordered(1, polls), 0x147C8: (4, "a")}, ret_bits=0, dev=devs,
         note="a line whose two words differ from the last one's ends a run, which is printed with its first address and last words")


scan_case("runs2", 2, 0x400, 0x0000_0012_3456_7000 | 0x80, 0, 2, [[0]])
scan_case("runs3_premium", 2, 0x500, 0x0000_0003_0000_1080, 1, 3, [[0]])
scan_case("one_line", 1, 0, 0x0000_0001_0000_0100, 0, 5, [[0]])
scan_case("rounded", 2, 0x7F, 0x0000_0001_0000_017F, 1, 1, [[0]])
scan_case("same_all", 2, 0x1000, 0x0000_0002_0000_0000, 0, 100, [[0]])
scan_case("stopped", 2, 0x1000, 0x0000_0004_0000_2000, 0, 2, [[0], [0], [0], [1]])

# ---- 0x992c: each option letter and value, both cases, the pointers that may be null, and every error ----
OUT = FZ + 0x100


def opts(*items):
    """A pop stub for the k-th option text and a strtoul stub for the k-th conversion: items are (text, value, end_moved)."""
    return [i[0] for i in items]


def parse_case(tag, items, nullpci=False, nullslot=False, count=None):
    texts = [t for t, _, _ in items]
    convs = [(v, e) for t, v, e in items if t[:1] in (b"N", b"n", b"P", b"p", b"S", b"s")]

    def strtoul(r):
        st = [None, 0]

        def f(m, a):
            k = run_index(m, st)
            v, e = convs[min(k, len(convs) - 1)] if convs else (0, 0)
            m.model.write(a[1], be64(a[0] + (1 if e else 0)))
            return v & M64
        return f
    fuzz("ip27_monitor_h1.fn_0992c.parse_diag_options." + tag, 0x992C, 1,
         lambda r: (FZ, len(items) if count is None else count, OUT, OUT + 8, 0 if nullslot else OUT + 16, 0 if nullpci else OUT + 24),
         {0x32560: words(texts), 0x57AFC: ("callrng", 3, strtoul), 0x57844: P}, ret_bits=64, out=[(OUT, 64)],
         init=lambda r, a: [(OUT, bytes([0x5A]) * 64)], note="each popped option is applied in order; the first invalid one prints its message and ends with 0")


parse_case("none", [], count=0)
for c, v in ((b"Mh", 1), (b"MH", 1), (b"mm", 3), (b"MN", 0), (b"mx", 4), (b"Mq", 0), (b"M\0", 0)):
    parse_case("mode_" + c.decode("latin-1").replace("\0", "nul"), [(c, 0, 0)])
for v, e in ((5, 1), (255, 1), (256, 1), (0, 0), (0, 1), (0xFFFF8000, 1), (0x7FFF, 1), (0x18000, 1)):
    parse_case("nasid_%x_%d" % (v, e), [(b"N12", v, e)])
    parse_case("nasid_lc_%x_%d" % (v, e), [(b"n12", v, e)])
for v, e in ((3, 1), (7, 1), (8, 1), (0, 0), (0xFFFFFFFF, 1)):
    parse_case("pci_%x_%d" % (v, e), [(b"P3", v, e)])
    parse_case("pci_null_%x_%d" % (v, e), [(b"p3", v, e)], nullpci=True)
for v, e in ((1, 1), (12, 1), (13, 1), (0, 0), (0x105, 1), (0x100, 1)):
    parse_case("slot_%x_%d" % (v, e), [(b"S4", v, e)])
    parse_case("slot_null_%x_%d" % (v, e), [(b"s4", v, e)], nullslot=True)
parse_case("unknown", [(b"Zz", 0, 0)])
parse_case("all", [(b"Mm", 0, 0), (b"N4", 4, 1), (b"P2", 2, 1), (b"S3", 3, 1)])
parse_case("stop_at_bad", [(b"N4", 4, 1), (b"Q1", 0, 0), (b"S3", 3, 1)])

# ---- 0x9bd4: a good parse runs the diagnostic with bit 6 set on the parsed node, a bad one does not ----
for res in (0, 1):
    for kind in (0, 1, 4, 0x80000000):
        fuzz("ip27_monitor_h1.fn_09bd4.xbow_diag_command.res%d_kind%x" % (res, kind), 0x9BD4, 1, lambda r: (FZ, r.randrange(0, 4)),
             {0x5AC1C: (0, "a"), 0x992C: scripted(6, lambda r, k=kind: (res, [(2, struct.pack(">I", k)), (3, struct.pack(">H", r.choice((0, 0x7F, 0x8001, r.getrandbits(16)))))])),
              0x43878: (2, "a")}, ret_bits=0,
             note="the node starts as this one's; the diagnostic runs on the node the parse leaves, with the kind or'd with 0x40")
