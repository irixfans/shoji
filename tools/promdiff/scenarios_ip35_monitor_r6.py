"""Package ip35-monitor-r6 of the IP35 PROM rebuild: debug monitor commands in ip35/prom/src/monitor.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs, except the string search and copy that two commands use; stack buffers are logged by content.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword

POOL = 0xC000_0000_1FC7_6FA8
ARGS = BUF + 0x40
NL = 1092 - 0x8000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def fmt(m, a):
    """A print call: the format's pool offset and the first word."""
    return (a[0] - POOL, a[1])


def fmt0(m, a):
    return (a[0] - POOL,)


def fmt_text(at):
    """A print whose second word is a text on the stack (at the offset `at`) or a plain value."""
    def f(m, a):
        if a[0] - POOL == at:
            return (at, bytes(m.model.read(a[1], 12)).split(b"\0")[0])
        return (a[0] - POOL, a[1])
    return f


def writes(*items):
    """A stub that writes the next item (the last repeats) at its second argument."""
    def f(m, a):
        n = m.state.get("w", 0)
        m.state["w"] = n + 1
        m.model.write(a[1], items[min(n, len(items) - 1)])
        return 0
    return f


ERR = POOL + 0x5000          # what the error text routine returns

# ---- 0x1ac38: the quality checking register
REG = 0x9200_0000_0100_0490
for i, (pop, node_reg) in enumerate([(0, 0), (1, 0), (0x1_0000_0000, 5), (M64, 63), (1 << 63, 1)]):
    add(Scenario(name="monitor_r6.quality_checking_command.set.%d" % i, function=0x1AC38, args=(ARGS, 1), ret_bits=0, dev={REG: node_reg},
                 stubs={0x3D28C: Stub(ret=pop, args=1)},
                 note="a nonzero popped word writes 63, zero writes 0"))
for i, v in enumerate((0, 1, 63, M64, 1 << 63)):
    add(Scenario(name="monitor_r6.quality_checking_command.say.%d" % i, function=0x1AC38, args=(ARGS, 0), ret_bits=0, dev={REG: v},
                 stubs={0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - POOL, a[1] - POOL))},
                 note="without a flag the register says on or off"))

# ---- 0x1af1c: the controller password
for i, (set_, rc, text) in enumerate([(1, 0, b"abc"), (1, -3, b"x"), (1, 0, b""), (0, 0, b"secret"), (0, -1, b"zz"), (7, 5, b"q")]):
    add(Scenario(name="monitor_r6.password_command.%d" % i, function=0x1AF1C, args=(ARGS, set_), ret_bits=0, ram=RAM,
                 stubs={0x3AD4: Stub(ret=0x12 + i, args=0), 0x3C7A4: Stub(ret=writes(text + b"\0"), args=2, view=lambda m, a: (a[0],)),
                        0x1AF14: Stub(ret=rc & (2**64 - 1), args=2, view=lambda m, a: (a[0], bytes(m.model.read(a[1], 8)))),
                        0x1AF0C: Stub(ret=lambda m, a, rc=rc, text=text: (m.model.write(a[1], text + b"\0") or rc) & (2**64 - 1), args=2, view=lambda m, a: (a[0],)),
                        0x1B4D8: Stub(ret=ERR, args=1), 0x680CC: Stub(ret=0, args=2, view=fmt_text(11288))},
                 note="a flag sets the password from the command text, else it is read; a negative result prints the error text"))

# ---- 0x1b01c: the controller's debug switches
for i, (set_, pops, rc, rd) in enumerate([(1, [0x12, 0x34], 0, 0), (1, [0x1FF, 0x2AB], -2, 0), (1, [0, 0], 0, 0), (0, [], 0, (0xAB, 0xCD)),
                                          (0, [], -5, (1, 2)), (0, [], 0, (0, 0xFF)), (9, [M64, 7], 0, 0)]):
    add(Scenario(name="monitor_r6.debug_switches_command.%d" % i, function=0x1B01C, args=(ARGS, set_), ret_bits=0, ram=RAM,
                 stubs={0x3AD4: Stub(ret=0x21 + i, args=0), 0x3D28C: Stub(ret=pops or [0], args=1),
                        0x1B014: Stub(ret=rc & (2**64 - 1), args=3), 0x1B4D8: Stub(ret=ERR, args=1),
                        0x28D04: Stub(ret=lambda m, a, rc=rc, rd=rd: (m.model.write(a[2], bytes([rd[0]])), m.model.write(a[1], bytes([rd[1]])), rc & (2**64 - 1))[2],
                                      args=3, view=lambda m, a: (a[0], a[1] - a[2])),
                        0x680CC: Stub(ret=0, args=3, view=lambda m, a: (a[0] - POOL, a[1], a[2]) if a[0] - POOL == 11208 else (a[0] - POOL, a[1]))},
                 note="a flag sets the two bytes (the second popped is the first passed on); else they are read and printed as hex"))

# ---- 0x1b134: a space, then eight bits as XX or --
for i, v in enumerate((0, 0xFF, 0xA5, 0x5A, 0x100, 0x80, 1, M64, 0x1_0000_0081)):
    add(Scenario(name="monitor_r6.print_bits.%d" % i, function=0x1B134, args=(v,), ret_bits=0,
                 stubs={0x3D2D4: Stub(ret=0, args=1), 0x680CC: Stub(ret=0, args=1, view=fmt0)},
                 note="bit 7 first, set bits as XX and clear ones as --"))

# ---- 0x1b1f0: the debug switch report
for i, (rc, rd) in enumerate([(0, (0x00, 0x00)), (0, (0xA5, 0x5A)), (0, (0xFF, 0x01)), (-4, (1, 2)), (-1, (0, 0))]):
    add(Scenario(name="monitor_r6.debug_switches_report.%d" % i, function=0x1B1F0, ret_bits=0, ram=RAM,
                 stubs={0x3AD4: Stub(ret=0x31 + i, args=0), 0x1B4D8: Stub(ret=ERR, args=1), 0x3D2D4: Stub(ret=0, args=1), 0x1B134: Stub(ret=0, args=1),
                        0x28D04: Stub(ret=lambda m, a, rc=rc, rd=rd: (m.model.write(a[1], bytes([rd[0]])), m.model.write(a[2], bytes([rd[1]])), rc & (2**64 - 1))[2],
                                      args=3, view=lambda m, a: (a[0], a[2] - a[1])),
                        0x680CC: Stub(ret=0, args=3, view=lambda m, a: (a[0] - POOL, a[1], a[2]) if a[0] - POOL == 11096 else (a[0] - POOL, a[1]) if a[0] - POOL == 10976 else (a[0] - POOL,))},
                 note="the two bytes in order as hex and as bit patterns, or the error text"))

# ---- 0x1b2b4: the NVRAM dump


def bytes_for(fail_at=None):
    def f(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n == fail_at:
            return M64 - 6
        m.model.write(a[2], bytes([(a[1] * 7 + 3) & 0xFF]))
        return 1
    return f


def nvram_view(m, a):
    k = a[0] - POOL
    return (k,) if k == NL else (k, a[1])


for i, (n, pops, stops, fail_at) in enumerate([
        (0, [0x10], [0], None), (1, [0x7F0], [0], None), (2, [20, 0x10], [0], None), (2, [16, 0x100], [0], None), (2, [17, 0x100], [0], None),
        (2, [0, 0x100], [0], None), (2, [20, 0x7F8], [0], None), (2, [3, 0x900], [0], None), (2, [3, 0x1_0000_0010], [0], None),
        (2, [40, 0x20], [0, 0, 0, 1], None), (2, [40, 0x20], [1], None), (2, [40, 0x20], [0], 5), (2, [40, 0x20], [0], 16), (2, [40, 0x20], [0], 0),
        (3, [M64, 0x7FA], [0], None), (2, [1 << 40, 0x400], [0] * 33 + [1], None), (5, [4, 0x7FF], [0], None), (1, [0x7FF], [0], None)]):
    add(Scenario(name="monitor_r6.nvram_dump.%d" % i, function=0x1B2B4, args=(ARGS, n), ret_bits=0, ram=RAM,
                 stubs={0x3D28C: Stub(ret=pops, args=1), 0x3AD4: Stub(ret=9, args=0), 0x5C3C4: Stub(ret=stops, args=1, view=lambda m, a: (a[0] - ARGS,)),
                        0x1B714: Stub(ret=bytes_for(fail_at), args=4, view=lambda m, a: (a[0], a[1], a[3])), 0x1B4D8: Stub(ret=ERR, args=1),
                        0x680CC: Stub(ret=0, args=2, view=nvram_view)},
                 note="16 bytes a line from the address, the count (2 or more words) or one byte; stops on the pager, an address from 0x800 or a read failure, ending a partial line"))

# ---- 0x1bf5c and 0x1c0e0: the processors a letter text names
PTR = 0x9200_0000_0100_0020
for i, (n, text, node, cpu_reg) in enumerate([(2, b"A", 3, 0), (2, b"d", 0x12345, 0), (2, b"abcd", 0x8000, 0), (2, b"DCBA", M64, 0), (2, b"x", 1, 0), (2, b"", 1, 0),
                                              (2, b"bBc", 0x7F, 0), (0, b"", 5, 0), (1, b"", 6, 2), (1, b"", 7, 3), (0, b"", 8, 0x1_0000_0001), (1, b"", 9, 190)]):
    add(Scenario(name="monitor_r6.error_spool_command.%d" % i, function=0x1BF5C, args=(ARGS, n), ret_bits=0, ram=RAM, dev={PTR: cpu_reg},
                 real=(0x57264,),
                 stubs={0x3C7A4: Stub(ret=writes(text + b"\0"), args=2, view=lambda m, a: (a[0],)), 0x3D28C: Stub(ret=node, args=1), 0x6B5D0: Stub(ret=node, args=0),
                        0x1BD00: Stub(ret=0, args=3)},
                 note="the error spool of each processor A to D named (either case), else of the local processor; the node is 16 bits sign-extended"))

NMI = 0x9200_0000_0180_0000
for i, (n, text, node) in enumerate([(2, b"A", 3), (2, b"b", 0), (2, b"C", 5), (2, b"d", 0x7F), (2, b"abcd", 1), (2, b"DCBA", 0x20), (2, b"", 2), (2, b"zz", 2),
                                     (0, b"", 4), (1, b"", 0x41), (2, b"cC", M64), (2, b"Ad", 1 << 40)]):
    add(Scenario(name="monitor_r6.nmi_command.%d" % i, function=0x1C0E0, args=(ARGS, n), ret_bits=0, ram=RAM, real=(0x57264, 0x675C8),
                 stubs={0x3C7A4: Stub(ret=writes(text + b"\0"), args=2, view=lambda m, a: (a[0],)), 0x3D28C: Stub(ret=node, args=1),
                        0x680CC: Stub(ret=0, args=2, view=fmt)},
                 note="each processor named (all four when no text is given) is told and has -1 written to its register: A and B in the first block, C and D in the second"))

# ---- 0x1c2e8: the soft reset
PLAT = 0x9000_0000_1400_0000
for i, (node, plat) in enumerate([(3, [0x0000]), (0, [0x8000]), (0x7F, [0xF000]), (1 << 40, [0x1000]), (M64, [0x4000, 0x4000]), (5, [0x4000, 0x0, 0x8000]),
                                  (5, [0x4000, 0x2000, 0x2000]), (5, [0x4000, 0x4000, 0x8000]), (6, [0x14000]), (6, [0xFFFF_4000, 0x4000])]):
    add(Scenario(name="monitor_r6.soft_reset_command.%d" % i, function=0x1C2E8, args=(ARGS,), ret_bits=0, dev={PLAT: plat},
                 stubs={0x3D28C: Stub(ret=node, args=1), 0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - POOL, a[1] - POOL if a[0] - POOL == 4384 else a[1]))},
                 note="the platform field 4 refuses and names the platform; any other value says so and writes 1 to the node's reset register"))

# ---- 0x2cdc0, 0x2ce84: two fixed prints
GPV = 0xC000_0000_1FC7_6FA8 - 0x1000
for i, (fn, off) in enumerate([(0x2CDC0, 12528), (0x2CE84, 12552)]):
    for j, a0 in enumerate((0, 1212, M64)):
        add(Scenario(name="monitor_r6.fixed_print.%d.%d" % (i, j), function=fn, args=(a0,), ram=RAM, regs={"gp": GP}, init=[(GP - 31512, dword(GPV))],
                     stubs={0x680CC: Stub(ret=0, args=1, view=lambda m, a: (a[0] - GPV,))},
                     note="the text at gp[-31512] plus %d is printed and 0 returned" % off))

# ---- 0x2cea8: the sum self test
for i, (refused, x, y) in enumerate([(0, 0, 0), (0, 5, 5), (0, 5, 0), (0, M64, M64), (0, 1 << 32, 0), (0, 0x80, 0x80 << 8), (1, 7, 7), (5, 0, 0)]):
    add(Scenario(name="monitor_r6.sum_self_test.%d" % i, function=0x2CEA8, ram=RAM,
                 stubs={0x6B934: Stub(ret=lambda m, a, refused=refused: (m.model.write(a[1], dword(0x1234)), refused)[1], args=2, view=lambda m, a: (a[1] - a[0],)),
                        0x6B99C: Stub(ret=0, args=1), 0x2CDE4: Stub(ret=x, args=0), 0x2CDC0: Stub(ret=y, args=1)},
                 note="1 when the sum equals what 0x2cdc0 gives, 0 when not or when the register swap is refused"))
