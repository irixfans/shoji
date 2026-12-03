"""Package ip35-klconfig-h1 of the IP35 PROM rebuild: the log message routine (0xac34), the entry word load (0x4a4ec), the crossbar
pair entry copy (0x4f4f0) and the node record lookup (0x50d54) in ip35/prom/src/klconfig.rs.

All but the entry word load retire fewer instructions than SGI's, so those scenarios do not require the same count; none runs
before a timed wait. Callees are stubs, or SGI's own string routines where the text itself is compared.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word

KSEG = 0x9600000000000000
AREA = 0x96000000020D0000


def add(scn, same_count=False):
    scn.same_count = same_count
    ALL.append(scn)
    return scn


# ---- 0x4a4ec: the word at +300 of the 64-byte entry that bits 2:0 of the index select, loaded into $at
for i, idx in enumerate((0, 1, 5, 7, 8, 0xFFFFFFFFFFFFFFFB)):
    add(Scenario(name="klconfig.entry_word_at_300.%d" % i, function=0x4A4EC, args=(BUF + 0x400, idx), ram=RAM, ret_bits=0,
                 init=[(BUF + 0x400 + 300 + 64 * k, word(0x11110000 + k)) for k in range(8)],
                 note="the entry is chosen by the low three bits of the index; the load is the return's delay slot"), same_count=True)

# ---- 0x4f4f0: the eight entries of a crossbar pair table
TABLE = BUF + 0x800
SRC = BUF + 0xA00
for i, (nibble, ident, value) in enumerate([(8, 0x1234, 0xBEEF), (11, 0xFFFF, 0), (15, 0x10001, 0x8001), (7, 0x55, 0x66), (0, 0x77, 0x88),
                                            (16, 0x99, 0xAA), (9, 0x0102, 0x0304)]):
    add(Scenario(name="klconfig.copy_port_entries.%d" % i, function=0x4F4F0, args=(TABLE, ident, SRC, value), ram=RAM, ret_bits=0,
                 init=[(TABLE, b"\xCC" * 0x80), (SRC, bytes((k * 7 + 3) & 0xFF for k in range(0x80)))], out=[(TABLE, 0x80)],
                 stubs={0x53208: Stub(ret=nibble, args=1)},
                 note="the entry the node's nibble names gets the id; the other seven get the value and the source's byte and word"))

# ---- 0x50d54: the record of a type in a node's directory chain
HEAD = 0x3000
REC = BUF + 0x100


def lookup(name, node, kind, key, rec, link=0x4000, locals_=(), table_node=None, dir_node=None, ptr_high=False):
    nodes = {node} if node != M64 else set(locals_)
    base = lambda n: KSEG + (n << 33)
    init = []
    ram = list(RAM)
    for n in nodes:
        ram.append((base(n), base(n) + 0x8000))
    if node != M64:
        a = b = node
        init += [(base(a) + 0x2048, dword(HEAD | (0xFF00000000000000 if ptr_high else 0))), (base(b) + HEAD + 20, word(link))]
    else:
        a, b, c = locals_[0], locals_[1], locals_[-1]
        init += [(base(a) + 0x2048, dword(HEAD | (0xFF00000000000000 if ptr_high else 0))), (base(b) + HEAD + 20, word(link))]
    init += [(REC + 5, bytes([kind if rec_kind_ok(name) else kind ^ 1]))]
    stubs = {0x5442C: Stub(ret=rec, args=2), 0x50CEC: Stub(ret=rec, args=2)}
    if node == M64:
        stubs[0x6B5D0] = Stub(ret=list(locals_), args=0)
    add(Scenario(name="klconfig.find_record_in_node.%s" % name, function=0x50D54, args=(node, kind, key), ram=ram, init=init, stubs=stubs,
                 note="the chain head from the directory link of the node (the local one for -1), then the record by type or by key"))


def rec_kind_ok(name):
    return "mismatch" not in name


lookup("first_of_type", 0, 17, M64, REC)
lookup("first_node3", 3, 2, M64, REC, link=-0x2000, ptr_high=True)
lookup("first_node7f", 0x7F, 17, M64, 0x1234)
lookup("no_link", 1, 17, M64, REC, link=0)
lookup("key_match", 2, 9, 0x5A, REC)
lookup("key_mismatch_kind", 5, 9, 0x5A, REC)
lookup("key_none", 4, 9, 0x5A, 0)
lookup("key_no_link", 6, 9, 0x5A, REC, link=0)
lookup("local_first", M64, 17, M64, REC, locals_=(1, 1, 1, 1, 1))
lookup("local_apart", M64, 17, M64, REC, locals_=(1, 2, 3, 2, 3), link=-0x400)
lookup("local_key", M64, 9, 0x77, REC, locals_=(2, 2, 2, 2, 2))
lookup("local_no_link", M64, 17, M64, REC, locals_=(1, 1, 1, 1, 1), link=0)
lookup("local_key_high", M64, 9, 3, REC, locals_=(3, 0, 3, 0, 3), ptr_high=True)

# ---- 0xac34: the log message
FMT = BUF + 0x3000
LONG = b"x" * 300


def fake_format(text):
    def run(m, a):
        m.model.write(a[0], text + b"\0")
        return len(text)
    return run


def args_words(m, a):
    """The format and the six argument words the pointer names, whatever the frame they sit in."""
    return (a[0], a[1], bytes(m.model.read(a[2], 48)).hex())


def log(name, level, text, local, area_init=(), extra=(M64,) * 6, locals_=None):
    node_ret = [local] * 40 if locals_ is None else list(locals_) + [local] * 40
    base = AREA | (local << 33)
    ram = list(RAM) + [(base, base + 0x5000)]
    for n in set(node_ret):
        ram.append((AREA | (n << 33), (AREA | (n << 33)) + 0x5000))
    add(Scenario(name="klconfig.log_message.%s" % name, function=0xAC34, args=(level, FMT, *extra), ram=ram, ret_bits=0,
                 init=[(base + 0x4604, b"\xEE" * 8)] + list(area_init) + [(FMT, b"fmt\0")],
                 out=[(AREA | (n << 33), 0x4800) for n in sorted(set(node_ret))], real=(0x675A0, 0x45208, 0x64BE8),
                 stubs={0x6B5D0: Stub(ret=node_ret, args=0), 0x3368C: Stub(ret=fake_format(text), args=3, view=args_words)},
                 note="the message onto the line for its depth after a plus and two spaces per level; with the echo, the lines appended to the area"))


def lines(node, items):
    base = AREA | (node << 33)
    return [(base + 0x4004 + 256 * k, t + b"\0") for k, t in items]


log("level0_noecho", 0, b"hello", 0)
log("level2_noecho", 2, b"msg two", 1)
log("level3_long", 3, LONG, 0)
log("level0_long", 0, LONG, 2)
log("level5_echo", 5, b"echoed line", 0, area_init=lines(0, [(0, b"first"), (1, b"second"), (2, b"third"), (3, b"fourth"), (4, b"fifth")]))
log("flag_level1", 0x11, b"flagged", 3, area_init=lines(3, [(0, b"zero"), (1, b"one")]))
log("flag_level0", 0x10, b"flag zero", 0, area_init=lines(0, [(0, b"previous zero")]))
log("echo_clamp", 5, b"near the end", 0, area_init=[(AREA, word(0x3FF0))] + lines(0, [(0, b"A" * 40), (1, b"B" * 20), (2, b"C" * 10), (4, b"D" * 70)]))
log("echo_full", 0x10, b"x", 0, area_init=[(AREA, word(0x3FFF))] + lines(0, [(0, b"stored")]))
log("negative_level", M64 & ~0xF, b"neg", 0)
log("args", 4, b"with args", 1, extra=(1, 2, 3, 4, 5, 0xFFFFFFFFFFFFFFFF))
log("split_nodes", 5, b"split", 0, locals_=[1, 2, 3, 0, 2, 1, 1, 0], area_init=lines(0, [(0, b"abc")]))
