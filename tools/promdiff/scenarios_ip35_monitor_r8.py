"""Package ip35-monitor-r8 of the IP35 PROM rebuild: the register show commands and the self test command in
ip35/prom/src/monitor.rs (0x39504-0x39a84, 0x34058).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs, except the byte search the self test command's options go through.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, mix

CODE = 0xC000_0000_1FC0_0000
POOL = 0xC000_0000_1FC7_6FA8
TABLES = 0xC000_0000_1FD3_2958
ARGS = BUF + 0x40
CMD = BUF + 0x200
PLAT = 0x9000_0000_1400_0000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


SLOTS = {-31280: CODE + 0x3D28C, -30944: CODE + 0x6B5D0, -30880: TABLES, -30872: CODE + 0x39C60, -30864: CODE + 0x39B1C,
         -30856: CODE + 0x3999C, -30848: CODE + 0x3C688, -32680: 0x9200_0000_0180_0000, -32424: 0x9200_0000_0100_0000,
         -32312: 0x9000_0000_3000_0000, -32304: 0x9000_0000_1000_0000}
GPI = [(GP + off, dword(v)) for off, v in SLOTS.items()]
SHOW = Stub(ret=0, args=5, view=lambda m, a: (a[0] - TABLES, a[1] - CMD, a[2], a[3], a[4]))
POP = lambda *v: Stub(ret=list(v), args=1, view=lambda m, a: (a[0] - ARGS,))


def scn(name, fn, offset, stubs, note, **kw):
    add(Scenario(name="monitor_r8.%s" % name, function=fn, args=(ARGS, CMD), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=GPI + [(CMD + 8, dword(offset))], dev_default=lambda m, a, w: mix(5, a, w), stubs=stubs, note=note, **kw))


OFFSETS = (0x20, 0x1000, 0x7FFFF0, M64 - 7, 1 << 40)
POPPED = (3, 0x8000, 0xFFFF, 0x12345, M64)

# ---- the popped value shown (kind 0) and the value 0x39b1c gives (kind 1), in each table
for name, fn, nodepop in (("show_popped_value_of_local_node_register", 0x39504, True), ("show_popped_value_b", 0x395CC, False),
                          ("show_popped_value_c", 0x39704, False), ("show_popped_value_d", 0x39844, False)):
    for i, (off, v) in enumerate(zip(OFFSETS, POPPED)):
        stubs = {0x3D28C: POP(v), 0x39C60: SHOW}
        if nodepop:
            stubs[0x6B5D0] = Stub(ret=[1, 0x7F, 0x80, M64, 0x1_0000][i], args=0)
        scn("%s.%d" % (name, i), fn, off, stubs, "the popped word is the value as popped; the address is the offset (plus the window or the local node's block)")
for name, fn in (("show_register_value_b", 0x3957C), ("show_register_value_c", 0x396AC), ("show_register_value_d", 0x397EC)):
    for i, off in enumerate(OFFSETS):
        scn("%s.%d" % (name, i), fn, off, {0x39B1C: Stub(ret=0x1111 * (i + 1), args=2, view=lambda m, a: (a[0] - TABLES, a[1] - CMD)), 0x39C60: SHOW},
            "the value 0x39b1c gives is shown with kind 1")

# ---- the 64-bit read in a chosen node's window (kind 3) and in a fixed window (kind 2)
for name, fn in (("show_register_of_node_c", 0x39614), ("show_register_of_node_d", 0x39754), ("show_pi_register_of_node", 0x39A84)):
    for i, (off, v) in enumerate(zip(OFFSETS, POPPED)):
        scn("%s.%d" % (name, i), fn, off, {0x3D28C: POP(v), 0x39C60: SHOW}, "the node is the popped word's low 16 bits, sign-extended")
for name, fn in (("show_register_c", 0x39674), ("show_register_d", 0x397B4)):
    for i, off in enumerate(OFFSETS):
        scn("%s.%d" % (name, i), fn, off, {0x39C60: SHOW}, "the register is the offset in the fixed window, read as 64 bits")

# ---- the processor interface registers through 0x3999c
PI = Stub(ret=lambda m, a: 0x9200_0000_0180_0000 + (a[1] << 33) + a[0], args=3, view=lambda m, a: (a[0], a[1], a[2]))
for i, (node, flag) in enumerate(((3, 0), (0x8001, 1), (0x12345, 0x1_0000_0000), (M64, 0x8000_0000), (0x7F, M64))):
    off = OFFSETS[i]
    scn("show_pi_register_of_node_and_block.%d" % i, 0x39894, off, {0x3D28C: POP(node, flag), 0x3999C: PI, 0x39C60: SHOW},
        "node first (low 16 bits), then the block flag (low 32 bits), both sign-extended")
    scn("show_pi_register_of_block_and_node.%d" % i, 0x39918, off, {0x3D28C: POP(flag, node), 0x3999C: PI, 0x39C60: SHOW},
        "the block flag first, then the node")
    scn("show_pi_register_of_block.%d" % i, 0x39A0C, off, {0x3D28C: POP(flag), 0x3C688: Stub(ret=node, args=0), 0x3999C: PI, 0x39C60: SHOW},
        "the block flag is popped, the node is 0x3c688's")

# ---- 0x34058: the self test command
def text(s, at=1):
    def f(m, a):
        m.model.write(a[at], s + b"\0")
        return 0
    return f


def platform(*p):
    return {PLAT: [x | 0xBEE for x in p]}


def bist(name, mode, opts, plat=0x1000, answer=b"", note=""):
    scn(name, 0x34058, 0, {0x3D28C: POP(0x55), 0x6B5D0: Stub(ret=2, args=0), 0x3C7A4: Stub(ret=text(opts), args=2, view=lambda m, a: (a[0] - ARGS,)),
                           0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - POOL, a[1] - POOL) if a[0] - POOL == 4384 else (a[0] - POOL,)),
                           0x43968: Stub(ret=text(answer, 0), args=2, view=lambda m, a: (a[1],))},
        note, dev=platform(*plat) if isinstance(plat, tuple) else platform(plat), real=(0x57264,))
    ALL[-1].args = (ARGS, mode)


for i, (mode, opts) in enumerate([(0, b""), (1, b"x"), (2, b"e"), (0, b"lfa"), (0, b"LA"), (1, b"laer"), (2, b"ER"), (0, b"Er"), (1, b"eRF"), (0, b"F")]):
    bist("bist_command.options.%d" % i, mode, opts, note="a pair of L and A, or of E and R, in either case is refused; with neither, only mode 0 or 1 with E goes on")
for i, (mode, opts, ans) in enumerate([(0, b"e", b"y"), (0, b"E", b"Y"), (1, b"e", b"n"), (0, b"e", b""), (1, b"ef", b"n"), (2, b"e", b"n"), (0, b"a", b"n")]):
    bist("bist_command.prompt.%d" % i, mode, opts, answer=ans, note="the warning and the answer: y or Y goes on, anything else prints Cancelled; F and mode 2 skip it")
for i, (mode, plat) in enumerate([(0, (0x4000, 0x4000)), (2, (0x4000, 0x8000)), (0, (0x4000, 0x2000, 0x8000)), (2, (0x4000, 0x2000, 0x1000)), (1, (0x4000,)),
                                  (0, (0x8000,)), (1, (0x4000, 0x4000))]):
    bist("bist_command.platform.%d" % i, mode, b"e", plat=plat, answer=b"y", note="the IP34 is refused unless mode 1, naming the platform the next reads give")
