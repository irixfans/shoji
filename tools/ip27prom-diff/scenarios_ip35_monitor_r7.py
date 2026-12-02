"""Package ip35-monitor-r7 of the IP35 PROM rebuild: debug monitor commands in ip35/prom/src/monitor.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs, except the string routines the commands use; stack buffers are logged by content.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, mix, word

POOL = 0xC000_0000_1FC7_6FA8
STRINGS = 0xC000_0000_1FC6_EFA8
CODE = 0xC000_0000_1FC0_0000
ARGS = BUF + 0x40
CMD = BUF + 0x200
REC = BUF + 0x300
NODE_REGS = 0x9200_0000_0000_0000
PLAT = 0x9000_0000_1400_0000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def gp_slots(**by):
    """The global pointer words the commands call through, as (address, bytes) pairs."""
    table = {"pop": (-31280, CODE + 0x3D28C), "tlb": (-31032, CODE + 0x38948), "prompt": (-30976, CODE + 0x5468), "show": (-30872, CODE + 0x39C60),
             "node": (-30944, CODE + 0x6B5D0), "base": (-30880, 0xC000_0000_1FD3_2958), "value": (-30864, CODE + 0x39B1C), "print": (-31392, CODE + 0x680CC), "strings": (-31400, STRINGS),
             "node_regs": (-32680, 0x9200_0000_0180_0000)}
    return [(GP + off, dword(v)) for off, v in table.values()]


GPI = gp_slots()


def cstr(m, at):
    return bytes(m.model.read(at, 40)).split(b"\0")[0]


def writes(*items, at=1):
    """A stub that writes the next item (the last repeats) at its argument `at`."""
    def f(m, a):
        n = m.state.get("w", 0)
        m.state["w"] = n + 1
        m.model.write(a[at], items[min(n, len(items) - 1)])
        return 1
    return f


def fmt(m, a):
    """A print call: the format's pool offset and the first word."""
    return (a[0] - POOL, a[1])


# ---- 0x1e3fc: the secondary cache size prompt
def prompt_print(m, a):
    k = a[0] - POOL
    return (k, a[2]) if k == 7728 else (k,)


def reads(texts):
    """A line read: the next text (then failure) at the buffer."""
    def f(m, a):
        n = m.state.get("rd", 0)
        m.state["rd"] = n + 1
        if n >= len(texts):
            return 0
        m.model.write(a[0], texts[n] + b"\0")
        return 1
    return f


for i, (value, texts, same, sizes) in enumerate([
        (0x10000, [b""], [1], [0]), (0x20000, [b"0.5"], [0], [0]), (0x30000, [b"1"], [1], [1]), (0x40000, [b"2"], [1], [2]), (0x50000, [b"4"], [1], [4]),
        (0x60000, [b"8"], [1], [8]), (M64, [b"16"], [1], [16]), (0x70000, [b"3"], [1], [3]), (0x12345, [b"3", b"0.5"], [1, 0], [3, 7]),
        (0x7FFFF, [b"3", b"32", b"-1", b"4"], [1, 1, 1, 1], [3, 32, M64, 4]), (0x1_0007_0000, [b"x"], [1], [0]), (5, [b"0.5"], [0], [99]),
        (0x80000000, [b"17", b"7", b"24"], [1, 1, 1], [17, 7, 24]), (0x30000, [], [1], [0]), (0x20000, [b"5"], [1], [5])]):
    add(Scenario(name="monitor_r7.prompt_cache_size.%d" % i, function=0x1E3FC, args=(value,), ram=RAM, real=(0x675A0,),
                 stubs={0x680CC: Stub(ret=0, args=3, view=prompt_print), 0x43968: Stub(ret=reads(texts), args=2, view=lambda m, a: (a[1],)),
                        0x667F0: Stub(ret=[0 if s == 0 else 1 for s in same], args=2, view=lambda m, a: (cstr(m, a[0]), a[1] - POOL)),
                        0x67518: Stub(ret=sizes, args=1, view=lambda m, a: (cstr(m, a[0]),))},
                 note="the answer picks code 0 (the default text) or 1 to 5 for 1, 2, 4, 8 and 16 into bits 18:16, anything else asks again, an empty or unread answer keeps the value"))

# ---- 0x2cde4: the checksum of the NVRAM registers


def reg_value(kind):
    def f(m, a):
        i = a[0]
        if kind == 0:
            return 0
        if kind == 1:
            return i
        if kind == 2:
            return 0xFF if i in (1135, 1212) else 0
        if kind == 3:
            return (i * 0x9E3779B97F4A7C15) & M64
        if kind == 4:
            return M64
        return 1 << (i % 17)
    return f


for kind in range(6):
    add(Scenario(name="monitor_r7.nvram_checksum.%d" % kind, function=0x2CDE4, budget=3_000_000,
                 stubs={0x2CDC0: Stub(ret=reg_value(kind), args=1, quiet=True)},
                 note="the rotating exclusive-or of the register values, leaving out registers 1135 and 1212"))

# ---- 0x2cf64: the command that runs 0x2cf10
for i, r in enumerate((0, 1, 0x1234, M64)):
    add(Scenario(name="monitor_r7.invalidate_nvram_inventory_command.%d" % i, function=0x2CF64,
                 stubs={0x2CF10: Stub(ret=r, args=0)}, note="runs 0x2cf10 and gives back its result"))


# ---- 0x301b8 and 0x302a0: a name, a number and two status bits for 0x58c34
def entry_view(m, a):
    return (cstr(m, a[0]) if a[0] else None, a[1], a[2])


def f0_pair(bits):
    return [(1 << 49) * (bits & 1) | 0x5A, (1 << 48) * ((bits >> 1) & 1) | 0xA5]


for i, (refuse, mode, pops, bits, text) in enumerate([
        (0, 0, [], 0, b""), (0, 0, [], 3, b""), (0, 1, [], 1, b"name"), (0, 1, [], 2, b"a\0longer text"), (0, 2, [5], 3, b"node"), (0, 2, [0x80000000], 0, b"x"),
        (0, 2, [M64], 1, b""), (0, 2, [0x1_0000_0002], 2, b"y"), (0, 3, [], 3, b""), (0, 9, [], 0, b""), (1, 0, [], 3, b""), (1, 2, [7], 1, b"z")]):
    add(Scenario(name="monitor_r7.load_named_entry_command.%d" % i, function=0x301B8, args=(ARGS, mode), ram=RAM, real=(0x675C8,), ret_bits=0,
                 stubs={0x38BA8: Stub(ret=refuse, args=2, view=lambda m, a: (a[0] - ARGS, a[1])), 0x3C7A4: Stub(ret=writes(text + b"\0"), args=2, view=lambda m, a: (a[0] - ARGS,)),
                        0x3D28C: Stub(ret=pops or [0], args=1), 0x3A20: Stub(ret=f0_pair(bits), args=0),
                        0x58C34: Stub(ret=0, args=3, view=(lambda m, a: (a[1], a[2])) if mode in (3, 9) else entry_view)},
                 note="mode 0 names the default image, 1 takes the text, 2 takes a 32-bit number and then the text; the status bits come from two reads of $f0; a refusal ends it"))
for i, (flag, pops, bits) in enumerate([(0, [], 0), (0, [], 3), (1, [4], 1), (1, [0x80000000], 2), (1, [M64], 3), (1, [0x1_0000_0000], 0), (5, [9], 1)]):
    add(Scenario(name="monitor_r7.load_default_entry_command.%d" % i, function=0x302A0, args=(ARGS, flag), ret_bits=0,
                 stubs={0x3D28C: Stub(ret=pops or [0], args=1), 0x3A20: Stub(ret=f0_pair(bits), args=0), 0x58C34: Stub(ret=0, args=3)},
                 note="no name; the number is 1 or, with the flag, the popped word as 32 bits"))

# ---- 0x32eb8 and 0x33080: the directory range commands
FLAG_OFF = 0x01FC0000


def dir_reg(start, val):
    return {NODE_REGS | FLAG_OFF | (((start >> 33) & 0x7F) << 33): val}


for i, (len_, start, flag, f0, n) in enumerate([
        (0x1000, 0x2000, 1, 0, 8), (0x4000, 0x8000, 0, 0x10, 0x80000000), (0x1000, 0x2000 | (3 << 33), 3, 0, 1), (0x2000, 0x1_0000_0000 | (0x7F << 33), 0xFFFE, M64, 0),
        (0, 0x1000, 1, 0, 3), (0x1000, 0, 1, 0, 3), (0x800, 0x1000, 1, 0, 3), (0x1000, 0x1800, 1, 0, 3), (0x1001, 0x1000, 0, 0, 3), (M64, 0x1000, 1, 0, 3),
        (0, 0, 1, 0x10000, 3), (0x2000, 0x2000 | (0x80 << 33), 1, M64, 5)]):
    add(Scenario(name="monitor_r7.test_directory_command.%d" % i, function=0x32EB8, args=(ARGS,), ram=RAM, ret_bits=0, dev=dir_reg(start, flag), init=[(ARGS + 8, dword(REC)), (REC + 16, word(n))],
                 stubs={0x3D28C: Stub(ret=[len_, start], args=1), 0x3A20: Stub(ret=f0, args=0), 0x3A14: Stub(ret=0, args=1),
                        0x32E38: Stub(ret=0, args=6, view=lambda m, a: (a[0], a[1], a[2], a[3], a[5])), 0x680CC: Stub(ret=0, args=1, view=lambda m, a: (a[0] - POOL,))},
                 note="a length and start with a low bit set (12 bits) refuse; else the patterns run unless the length is 0; $f0 gets bit 16 and is restored; the warning always follows"))
for i, (len_, start, flag) in enumerate([
        (0x4000, 0x8000, 1), (0x4000, 0x8000 | (5 << 33), 0), (0x4000, 0x8000 | (0x7F << 33), 3), (0, 0x4000, 1), (0x4000, 0, 1), (0x1000, 0x4000, 1),
        (0x4000, 0x1000, 1), (0x2000, 0x4000, 0), (0x3FFF, 0x4000, 1), (0x4000, 0x4001, 1), (M64, 0, 1), (0x8000, 0x10000 | (0x80 << 33), 0xFFFE)]):
    add(Scenario(name="monitor_r7.init_directory_command.%d" % i, function=0x33080, args=(ARGS,), ram=RAM, ret_bits=0, dev=dir_reg(start, flag),
                 stubs={0x3D28C: Stub(ret=[len_, start], args=1), 0x5C2C0: Stub(ret=0, args=3), 0x680CC: Stub(ret=0, args=1, view=lambda m, a: (a[0] - POOL,))},
                 note="a length or start with a bit below 14 set refuses; else 0x5c2c0 runs on the range unless the length is 0"))

# ---- 0x33cd4: the letter that comes before a p
for i, (text, c) in enumerate([(b"cp", 99), (b"cP", 99), (b"cq cp ccp", 99), (b"Cp Cx CP", 67), (b"c", 99), (b"", 99), (b"pcpcp", 99), (b"cpcp", 99), (b"abc", 120), (b"xpxP", 120)]):
    add(Scenario(name="monitor_r7.replace_before_p_with_x.%d" % i, function=0x33CD4, args=(BUF + 0x100, c), ram=RAM, real=(0x57264,), ret_bits=0, init=[(BUF + 0x100, text + b"\0" * 8)],
                 out=[(BUF + 0x100, 16)], note="each character c followed by p or P becomes x, whatever follows"))


# ---- 0x33d4c: enabling and disabling processors and memory banks
def mem_stub(m, a):
    m.model.write(a[0], bytes(a[1]))
    return 0


def disable_view(m, a):
    return (a[0], a[1], a[2], a[3])


for i, (flags, text, node, plat) in enumerate([
        (1, b"a", 3, [0]), (1, b"ABCD", 5, [0x8000]), (1, b"cp", 0, [0]), (1, b"dCp", 0x12345, [0x4000, 0x4000]), (1, b"3", 7, [0x2000]), (1, b"ac5b2", 9, [0]),
        (0, b"", 1, [0]), (2, b"", 2, [0xF000]), (4, b"", 3, [0x4000, 0x4000]), (6, b"", 3, [0x4000, 0x4000]), (0, b"", 0x7FFF, [0x4000, 0x4000, 0x4000]),
        (0, b"", 4, [0x4000, 0x8000]), (0, b"", M64, [0x4000, 0x0, 0x8000]), (3, b"", 2, [0x4000, 0x4000, 0x8000]), (1, b"x07", 8, [0]), (5, b"D7", 1, [0x4000]),
        (1, b"BbaA", 2, [0]), (1, b"Cp7Cp", 6, [0]), (1, b"0", 1, [0x4000]), (1, b"7654", 0x18000, [0]), (7, b"b", 5, [0xFFFF_4000])]):
    add(Scenario(name="monitor_r7.enable_disable_command.%d" % i, function=0x33D4C, args=(ARGS, flags), ram=RAM, real=(0x57264, 0x675A0, 0x64BE8, 0x33CD4), ret_bits=0, dev={PLAT: plat},
                 stubs={0x64198: Stub(ret=mem_stub, args=2, quiet=True), 0x3C7A4: Stub(ret=writes(text + b"\0"), args=2, view=lambda m, a: (a[0] - ARGS,)),
                        0x3D28C: Stub(ret=node, args=1), 0x33B10: Stub(ret=0, args=4), 0x336DC: Stub(ret=0, args=3, view=lambda m, a: (a[0], cstr(m, a[1]), a[2])),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - POOL, a[1] - POOL if a[0] - POOL == 5880 else None))},
                 note="the platform check refuses an IP34 unless enabling; letters A to D go to 0x33b10 by number, the first digit found sends the text from it to 0x336dc"))

# ---- 0x389c4, 0x38b88, 0x38ba8: small commands that call through the global pointer table
for i, (flag, pop) in enumerate([(0, 5), (1, 5), (1, 0x80000000), (1, M64), (1, 0x1_0000_0007), (1, 0x7FFFFFFF), (3, 0)]):
    add(Scenario(name="monitor_r7.check_tlb_slot_command.%d" % i, function=0x389C4, args=(ARGS, flag), ret_bits=0, ram=RAM, regs={"gp": GP}, init=GPI,
                 stubs={0x3D28C: Stub(ret=pop, args=1, view=lambda m, a: (a[0] - ARGS,)), 0x38948: Stub(ret=0, args=1)},
                 note="the slot is -1, or with the flag the word popped, as 32 bits"))
for i, r in enumerate((0, 1, 0x1234, M64)):
    add(Scenario(name="monitor_r7.breakpoint_prompt_command.%d" % i, function=0x38B88, ram=RAM, regs={"gp": GP}, init=GPI,
                 stubs={0x5468: Stub(ret=r, args=0)}, note="runs the breakpoint prompt and gives back its result"))
for i, (mode, word_, text) in enumerate([(0, 0, 688), (1, 1, 684), (2, 2, 680), (3, 3, 688), (1, 2, None), (0xFFFFFFFFFFFFFFFE, 0xFFFFFFFE, 688), (0xFFFFFFFE, 0xFFFFFFFE, None),
                                         (0x1_0000_0001, 1, None), (2, 0x80000000, None), (0, 5, None)]):
    add(Scenario(name="monitor_r7.refuse_in_mode.%d" % i, function=0x38BA8, args=(ARGS, mode), ram=RAM, regs={"gp": GP},
                 init=GPI + [(ARGS + 8, dword(REC)), (REC, word(word_))],
                 stubs={0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - STRINGS, a[1] - STRINGS))},
                 note="a mode equal to the (sign-extended) mode word is refused with the name 680 for 2, 684 for 1 and 688 otherwise"))

# ---- 0x393cc, 0x3942c, 0x39488: showing a node register
SHOW = Stub(ret=0, args=5, view=lambda m, a: (a[1] - CMD, a[2], a[3], a[4]))
for i, (off, pop) in enumerate([(0x20, 3), (0x1000, 0), (0x30, 0x7F), (0x40, 0x8000), (0x50, 0xFFFF), (0x60, 0x12345), (0x70, M64), (0x80, 1 << 40)]):
    add(Scenario(name="monitor_r7.show_register_of_node.%d" % i, function=0x393CC, args=(ARGS, CMD), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=GPI + [(CMD + 8, dword(off))], dev_default=lambda m, a, w: mix(7, a, w),
                 stubs={0x3D28C: Stub(ret=pop, args=1, view=lambda m, a: (a[0] - ARGS,)), 0x39C60: SHOW},
                 note="the node is the popped word's low 16 bits sign-extended; the register is read as a signed 32-bit word"))
for i, (off, node) in enumerate([(0x20, 3), (0x1000, 0), (0x30, 0x7F), (0x40, 0x80), (0x50, 0x1_0000), (0x60, M64)]):
    add(Scenario(name="monitor_r7.show_register_of_local_node.%d" % i, function=0x3942C, args=(ARGS, CMD), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=GPI + [(CMD + 8, dword(off))], dev_default=lambda m, a, w: mix(9, a, w),
                 stubs={0x6B5D0: Stub(ret=node, args=0), 0x39C60: SHOW}, note="the register of the local node, with its 32-bit value, kind 2"))
    add(Scenario(name="monitor_r7.show_register_value_of_local_node.%d" % i, function=0x39488, args=(ARGS, CMD), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=GPI + [(CMD + 8, dword(off))],
                 stubs={0x6B5D0: Stub(ret=node, args=0), 0x39B1C: Stub(ret=0x1111 * (i + 1), args=2, view=lambda m, a: (a[1] - CMD,)), 0x39C60: SHOW},
                 note="the value 0x39b1c gives with the local node's register address, kind 1"))
