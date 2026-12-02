"""Package ip35-unknown-r10 of the IP35 PROM rebuild: eight routines of no common family, now in Rust in
ip35/prom/src/unknown.rs: the remote scratch register test, the sleep on a list of sleepers, the controller revision read, the
node ID, vector register read, slave restart and zero memory commands, and the memory BIST failure collector.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees
are stubs; locals live at different stack addresses on the two sides, so a stack address is logged as an offset or "stk".
"""
from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

POOL = 0xC000_0000_1FC7_6FA8
PLAT = 0x9000_0000_1400_0000
ARGS = BUF + 0x40
SAVED = 0xA5A5_0000_0000_0001
BLOCK = 0x9200_0000_0000_0000
GPINIT = [(GP - 31608, dword(POOL)), (GP - 31496, dword(POOL)), (GP - 32608, dword(BLOCK | 0x1F9_0000)), (GP - 32624, dword(PLAT)),
          (GP - 32448, dword(0xFFFF_FF00_FFFF_FFFF))]


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def stk(x):
    return "stk" if STACK_TOP - STACK_SIZE <= x <= STACK_TOP else x


ARGC = {7568: 1, 7616: 1, 7672: 1, 6992: 0, 7112: 0, 7048: 1, 4384: 1, 6944: 1, 18360: 4}


def print_view(m, a):
    """A print: the format as a pool offset and the arguments its text takes (a stack address is "stk")."""
    off = a[0] - POOL
    return (off,) + tuple(stk(x) for x in a[1:1 + ARGC.get(off, 0)])


PRINT = lambda n: Stub(ret=0, args=5, view=print_view)
POP = lambda *v: Stub(ret=list(v), args=1, view=lambda m, a: (a[0] - ARGS,))


def guard(fault):
    def f(m, a):
        m.model.write(a[1], dword(SAVED))
        return 1 if fault else 0
    return f


# ---- 0x201ec: the remote scratch register test
for i, (node, reads, fault, note) in enumerate([
        (0, [0x5555, 0xAAAA], False, "both patterns read back: 1"),
        (3, [0x5555, 0xAAAA], False, "the node's register block is at node << 33"),
        (0x7F, [0xDEAD_BEEF_0000_5555, 0x1_2345_AAAA], False, "only the low 16 bits are compared"),
        (5, [0x5554], False, "the first read differs: line 5 and 0"),
        (5, [0x0000], False, "the first read zero"),
        (6, [0x5555, 0xAAAB], False, "the second read differs: line A and 0"),
        (6, [0x5555, 0x5555], False, "the second read still the first pattern"),
        (0, [0x5555, 0xAAAA], True, "an exception on the guard prints the access line"),
        (0x1_0000_0003, [0x5555, 0xAAAA], True, "the node number printed whole"),
        (M64, [0x5555, 0xAAAA], False, "a node argument with every bit set shifts out of the address's node field")]):
    reg = (BLOCK | 0x1F9_0018) + (node << 33)
    add(Scenario(name="test_remote_scratch_register.%d" % i, function=0x201EC, args=(node,), ram=RAM, regs={"gp": GP}, init=GPINIT, dev={reg & (2**64 - 1): reads},
                 stubs={0x6B934: Stub(ret=guard(fault), args=2, view=lambda m, a: (a[1] - a[0],)), 0x6B99C: Stub(ret=0, args=1), 0x680CC: PRINT(2)}, note=note))

# ---- 0x20864: the sleep on a list
LIST = BUF + 0x400
for i, (count, entries, delay, now, saved, resumed) in enumerate([
        (0, 0, 100, 5000, 0, 0x77), (1, 1, 7, 5000, 0, 0x77), (3, 3, 0xFFFF_FFFF_FFFF_FFF0, 40, 0, 0x77),
        (2, 2, 0, 0, 1, 0x77), (0, 0, 9, 1, 0x1234_5678_9ABC_DEF0, 0x77), (0xFFFFFFFF, 0, 5, 77, 0, 0x78),
        (4, 4, 1 << 40, 1 << 63, 0, 0x79)]):
    add(Scenario(name="sleep_on_list.%d" % i, function=0x20864, args=(LIST, delay), ram=RAM, ret_bits=64, out=[(LIST - 0x80, 0x500)],
                 init=[(LIST, word(count))],
                 stubs={0x6B73C: Stub(ret=now, args=0), 0x6B8C0: Stub(ret=saved, args=1, view=lambda m, a: (a[0] - LIST,)), 0x1EC20: Stub(ret=resumed, args=1, view=lambda m, a: (a[0] - LIST,))},
                 note="an entry added with the wake time, the count bumped, the context saved in it; a zero return from the save resumes the earliest sleeper, else the value it returned comes back"))


# ---- 0x25018: the controller revision read
def query(words, r):
    def f(m, a):
        m.model.write(a[1], word(words[0]))
        m.model.write(a[2], word(words[1]))
        return r
    return f


for i, (words, r, rev) in enumerate([((3, 7), 0, 0x1234), ((0, 0), 0, 0x1234), ((0, 5), 0, 0x4321), ((7, 0), 0, 0x55), ((199, 63), 0, 0x66),
                                     ((0x80000000, 0xFFFFFFFF), 0, 0x77), ((3, 7), -1 & M64, 0x1234), ((0, 0), -11 & M64, 0x1234), ((3, 7), 1, 0x88),
                                     ((9, 9), 0x1_0000_0000, 0x99), ((9, 9), 0x8000_0000_0000_0000, 0x99)]):
    add(Scenario(name="read_controller_revision.%d" % i, function=0x25018, args=(0x1234 + i, 0x5678 - i), ram=RAM, ret_bits=64,
                 stubs={0x503BC: Stub(ret=0, args=3, view=lambda m, a: (a[1], a[2])), 0x24ED0: Stub(ret=query(words, r), args=3, view=lambda m, a: (a[1] - a[0], a[2] - a[0])),
                        0x4E2C8: Stub(ret=rev, args=3)},
                 note="a negative result is returned as it is; two zero words give 0; else the words are packed with the letter R"))

# ---- the platform reads shared by the three commands
READS = [("idle", [0x1000]), ("nibble2", [0x2BEE]), ("p4_p4", [0x4000, 0x4000]), ("p4_8", [0x4BEE, 0x8000]), ("p4_2_8", [0x4000, 0x2000, 0x8BEE]),
         ("p4_2_4", [0x4000, 0x2000, 0x4000]), ("p4_1_1", [0x4000, 0x1000, 0x1000]), ("p4_f_8", [0x4000, 0xF000, 0x8000]),
         ("high_bits", [0xDEAD_BEEF_0000_4FFF, 0xAAAA_AAAA_AAAA_8000, 0x3_0000_8000])]
ALLOWED = [t for t in READS if t[0] in ("idle", "nibble2")]


def vector(value, r):
    def f(m, a):
        if a[2] == 0:
            m.model.write(a[3], dword(value))
        return r(m, a) if callable(r) else r
    return f


# ---- 0x28a54: the node ID command
def vector_view(m, a):
    return (a[0], a[1], a[2], int.from_bytes(m.model.read(a[3], 8), "big") if a[2] else 0)


for tag, seq in READS:
    for args in (0, 1, 2, 3):
        if seq not in ([0x1000], [0x4000, 0x4000], [0x4000, 0x1000, 0x8000], [0x4000, 0x1000, 0x1000]) and args != 2:
            continue
        add(Scenario(name="node_id_command.%s.%d" % (tag, args), function=0x28A54, args=(ARGS, args), ram=RAM, ret_bits=0, regs={"gp": GP}, init=GPINIT, dev={PLAT: seq},
                     stubs={0x3D28C: POP(0x1234, 0xFFFF_FFFF_8000_0005), 0x6B5D0: Stub(ret=3, args=0), 0x5C328: Stub(ret=0, args=2),
                            0x29054: Stub(ret=vector(0x1122_3344_5566_7788, 0), args=4, view=vector_view), 0x680CC: PRINT(2)},
                     note="the pops by argument count, the dangerous-change warning, the local or the remote path; a platform field of 4 refuses"))
for i, (r, value) in enumerate([(-5 & M64, 0), (1, 0), (0x1_0000_0000, 0), (0, M64), (0, 0xFFFF_FF00_FFFF_FFFF)]):
    add(Scenario(name="node_id_command.remote.%d" % i, function=0x28A54, args=(ARGS, 2), ram=RAM, ret_bits=0, regs={"gp": GP}, init=GPINIT, dev={PLAT: [0x1000]},
                 stubs={0x3D28C: POP(0x77, 0x1_0000_00AB), 0x6B5D0: Stub(ret=3, args=0), 0x5C328: Stub(ret=0, args=2),
                        0x29054: Stub(ret=vector(value, lambda m, a, r=r: r if a[2] == 0 else 0), args=4, view=vector_view), 0x680CC: PRINT(2)},
                 note="a failed read ends the command, else the node field is replaced and written back"))
for i, (mask, ident) in enumerate([(0xFFFF_FF00_FFFF_FFFF, 0x1_FF), (0x0000_0000_FFFF_FFFF, 0x12), (M64, 0xFFFF_FFFF_FFFF_FFFF), (0, 0)]):
    add(Scenario(name="node_id_command.mask.%d" % i, function=0x28A54, args=(ARGS, 2), ram=RAM, ret_bits=0, regs={"gp": GP},
                 init=GPINIT[:-1] + [(GP - 32448, dword(mask))], dev={PLAT: [0x1000]},
                 stubs={0x3D28C: POP(0x55, ident), 0x29054: Stub(ret=vector(0xAABB_CCDD_EEFF_0011, 0), args=4, view=vector_view), 0x680CC: PRINT(2)},
                 note="the new ID goes through the mask of the global pointer table"))
for i, ident in enumerate([0x1234, 0x8000_0000, 0xFFFF_FFFF_FFFF_FFFF, 0]):
    add(Scenario(name="node_id_command.local.%d" % i, function=0x28A54, args=(ARGS, 1), ram=RAM, ret_bits=0, regs={"gp": GP}, init=GPINIT, dev={PLAT: [0x1000]},
                 stubs={0x3D28C: POP(ident), 0x6B5D0: Stub(ret=9, args=0), 0x5C328: Stub(ret=0, args=2), 0x680CC: PRINT(2)},
                 note="one argument: the local node ID register, the ID as a signed 32-bit value"))

# ---- 0x29300: the vector register read command
for tag, seq in READS:
    for r in ((0,) if seq not in ([0x1000],) else (0, 1)):
        add(Scenario(name="vector_read_command.%s.%d" % (tag, r), function=0x29300, args=(ARGS,), ram=RAM, ret_bits=0, regs={"gp": GP}, init=GPINIT, dev={PLAT: seq},
                     stubs={0x3D28C: POP(0x600000, 0x9100_0000_1234_5678), 0x29054: Stub(ret=vector(0xCAFE_F00D_0123_4567, r), args=4, view=vector_view), 0x680CC: PRINT(2)},
                     note="a register and a route popped, the register read and printed unless the platform field is 4"))
for i, r in enumerate([-3 & M64, 0x1_0000_0000, 0x8000_0000_0000_0000]):
    add(Scenario(name="vector_read_command.fail.%d" % i, function=0x29300, args=(ARGS,), ram=RAM, ret_bits=0, regs={"gp": GP}, init=GPINIT, dev={PLAT: [0x1000]},
                 stubs={0x3D28C: POP(0x20, 0x44), 0x29054: Stub(ret=vector(0x5, r), args=4, view=vector_view), 0x680CC: PRINT(2)},
                 note="any non-zero result, whatever its width, prints nothing"))

# ---- 0x3030c: the slave restart command
for tag, seq in READS:
    add(Scenario(name="slave_restart_command.%s" % tag, function=0x3030C, args=(ARGS,), ram=RAM, ret_bits=0, regs={"gp": GP}, init=GPINIT, dev={PLAT: seq},
                 stubs={0x10: Stub(ret=0, args=0, name="slot2"), 0x680CC: PRINT(2)},
                 note="the reset-vector slot unless the platform field is 4, else the refusal naming the platform"))

# ---- 0x32fc0: the zero memory command
REGS = 0x9200_0000_01FE_0000
for i, (length, start, old) in enumerate([(0x100, 0x9000_0000_1234_5000, 0), (0x40, 0x9000_0000_0000_0000 | (5 << 33), 1), (0, 0x8000_0000_0000_0000, 2),
                                          (0x2000, 0xA800_0000_0100_0000 | (0x7F << 33), 0xFFFF_FFFF_FFFF_FFFE), (7, (0x80 << 33) | 0x1000, 0x8000_0000_0000_0001),
                                          (M64, 0x1234, 0x10)]):
    reg = (REGS + (((start >> 33) & 0x7F) << 33)) & M64
    add(Scenario(name="zero_memory_command.%d" % i, function=0x32FC0, args=(ARGS,), ram=RAM, ret_bits=0, dev={reg: old},
                 stubs={0x3D28C: POP(length, start), 0x3A4C0: Stub(ret=0, args=2, view=lambda m, a: (a[1],)), 0x58948: Stub(ret=0, args=3)},
                 note="a length and an address popped, the node register's bit 0 set around the fill unless it already was, and put back"))


# ---- 0x309cc: the memory BIST failure collector
def bist_regs(node):
    base = (BLOCK | 0x1FA_0000) + (node << 33)
    return base, (BLOCK | 0x1FC_0000) + (node << 33), (BLOCK | 0x1FE_0000) + (node << 33)


def bist(tag, node=0, pair=2, bank=1, data=0x1234_5678_9ABC_DEF0, mode=0, status=(2,), clock=(100,), extra=None, note=""):
    b0, b1, b2 = bist_regs(node)
    dev = {b0 + 0x48: list(status), b0 + 0x40: [0x1000 + k for k in range(9)], b1 + 0x58: [0x2000 + k for k in range(9)]}
    for k, off in enumerate((0x20, 0x28, 0x30, 0x38)):
        dev[b2 + off] = [0x3000 + 0x100 * k + j for j in range(9)]
    dev.update(extra or {})
    add(Scenario(name="collect_bist_failures.%s" % tag, function=0x309CC, args=(node, pair, bank, data, mode, BUF + 0x400), ram=RAM, ret_bits=64, dev=dev,
                 out=[(BUF + 0x3F0, 56 * 9 + 32)], init=[(BUF + 0x400, b"\xAA" * 56 * 9)],
                 stubs={0x6B54C: Stub(ret=0, args=1), 0x6B73C: Stub(ret=list(clock), args=0), 0x680CC: PRINT(5)}, note=note))


DONE_REC = (2, 2)      # first command done, second done with a record
for mode, count in ((0, 4), (1, 6), (2, 1), (3, 8), (0x1F, 4), (0x11, 6), (4, 4)):
    bist("records.mode%x" % mode, mode=mode, status=(2, 2) * 12, note="records collected up to the count the mode sets (mode 2 runs one command only)")
bist("end_early", status=(2, 2, 2, 2, 2, 3), note="a second command that reports no record ends the walk with the records so far")
bist("end_first", status=(2, 3), note="no record from the first round: zero")
bist("end_both_bits", status=(3, 3), mode=1, note="the first command's bit 0 does not end it, only bit 1 counts")
bist("node1", node=1, pair=1, bank=0, status=(2, 2, 2, 3), note="the node's register blocks sit at node << 33")
bist("node7f", node=0x7F, pair=3, bank=3, data=0xFFFF_FFFF_FFFF_FFFF, status=(2, 2) * 12, mode=3, note="the largest node, pair and bank field widths, the data word in full")
bist("pair_fields", node=2, pair=0xFFFFFFFF_FFFFFFFF, bank=0xFFFFFFFF_FFFFFFFE, status=(2, 2, 2, 2) * 6, note="the pair and bank arguments contribute only their low bits")
bist("data_small", data=0, status=(2, 2) * 12, note="a zero data word")
bist("hang_first", status=(0, 0, 0), clock=(100, 200, 625_101), note="a first command that never completes: the abort, the hang line and -2")
bist("hang_first_exact", status=(0, 0, 0), clock=(100, 200, 625_100, 625_101), note="the deadline itself is not yet late")
bist("hang_first_late_done", status=(0, 0, 2), clock=(100, 200, 625_101), note="done only after the deadline passed is a hang")
bist("hang_second", status=(2, 0, 0, 0), clock=(100, 100, 300, 625_200), note="a second command that never completes")
bist("hang_second_mode2", mode=2, status=(0, 0, 0), clock=(5, 6, 625_006), note="mode 2 hangs on the first command too")
bist("hang_third", status=(2, 2, 2, 0, 0, 0), clock=(100,) * 4 + (625_500,), note="a later round that hangs after one record")
bist("hang_pair", pair=5, bank=7, node=3, status=(0, 0), clock=(1, 625_002), note="the hang line gives the node, the pair of DIMMs and the bank")
bist("poll_then_done", status=(0, 0, 2, 0, 0, 2, 3), clock=(100, 150, 200, 250, 300, 350), note="polling until bit 1 shows on both commands")
bist("clock_wraps", status=(0, 2, 2, 3), clock=(M64 - 5, 10, 20), note="a deadline that wraps past 2^64")
