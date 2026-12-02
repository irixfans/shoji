"""Package ip35-monitor-r9 of the IP35 PROM rebuild: the processor interface register show commands, the help, call,
register and memory commands in ip35/prom/src/monitor.rs (0x39ae4-0x3a1a8, 0x3a2ac, 0x3a518, 0x3b4f4).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; the store and load by size routines (0x3a258, 0x3a464) stay SGI's bytes and are stubbed too.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, mix, word

CODE = 0xC000_0000_1FC0_0000
POOL = 0xC000_0000_1FC7_6FA8
STRINGS = 0xC000_0000_1FC6_EFA8
RECORDS = 0xC000_0000_1FC8_A958
DATA = 0xC000_0000_1FD3_A958
TABLES = 0xC000_0000_1FD3_2958
ARGS = BUF + 0x40
CMD = BUF + 0x200
TABLE = BUF + 0x400
REGS = BUF + 0x600
REC = BUF + 0x800
TEXT = BUF + 0xA00
ROUTINE = 0x5E70          # a function start the call scenarios stub as the routine called


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


SLOTS = {-31280: 0x3D28C, -30880: TABLES, -30872: 0x39C60, -30864: 0x39B1C, -31392: 0x680CC, -31400: POOL, -31376: STRINGS,
         -31384: RECORDS, -30824: DATA, -32424: 0x9200_0000_0100_0000, -30752: 0x3D948, -30584: 0x3E90, -30800: 0x3A20,
         -30792: 0x5824, -30744: 0x3A4C0, -30736: 0x3A464, -30728: 0x43968, -30720: 0x683B8, -30712: 0x3A258, -30704: 0x5C3C4,
         -30816: 0x3D304, -31000: 0x3C7A4, -30808: 0x39D54, -30832: 0x3D780, -30840: 0x3B6AC, -30784: 0x41F8, -30776: 0x411C,
         -30768: 0x4224, -30760: 0x39FD0, -31008: 0x3084}
GPI = [(GP + off, dword(v if v > 0x1_0000_0000 else CODE + v)) for off, v in SLOTS.items()]


def cstr(m, at):
    return bytes(m.model.read(at, 40)).split(b"\0")[0]


def rec(m, at, n):
    return int.from_bytes(m.model.read(at, n), "big")


POP = lambda *v: Stub(ret=list(v), args=1, view=lambda m, a: (a[0] - ARGS,))
# The formats the commands print, with the argument registers each really reads.
FORMATS = {POOL + 3864: 2, POOL + 3880: 3, POOL + 3888: 2, POOL + 3896: 2, STRINGS + 1092: 1, POOL + 3904: 4, POOL + 3984: 3, POOL + 4000: 2,
           POOL + 4040: 2, STRINGS + 11992: 2, POOL + 3968: 2, POOL + 4048: 3, POOL + 1168: 3}
PRINT = Stub(ret=0, args=4, view=lambda m, a: tuple(a[:FORMATS[a[0]]]))
KEY = lambda *v: Stub(ret=list(v), args=1, view=lambda m, a: (a[0] - ARGS,))


def scn(name, fn, args, stubs, note, init=(), out=(), regs=None, **kw):
    add(Scenario(name="monitor_r9.%s" % name, function=fn, args=args, ram=RAM, regs={"gp": GP}, ret_bits=kw.pop("ret_bits", 0),
                 init=GPI + [(ARGS + 8, dword(REC))] + list(init), dev_default=lambda m, a, w: mix(5, a, w), stubs=stubs, out=list(out),
                 note=note, **kw))


OFFSETS = (0x20, 0x1000, 0x7FFFF0, M64 - 7, 1 << 40)
VALUES = (3, 0x8000, 0xFFFF, 0x12345, M64)

# ---- the processor interface register commands: the fixed window of the table at gp -30880 + 31120
SHOW = Stub(ret=0, args=5, view=lambda m, a: (a[0] - TABLES, a[1] - CMD, a[2], a[3], a[4]))
for i, off in enumerate(OFFSETS):
    scn("show_pi_register.%d" % i, 0x39AE4, (ARGS, CMD), {0x39C60: SHOW}, "the register is the offset in the fixed window, read as 64 bits, kind 2",
        init=[(CMD + 8, dword(off))])
    scn("show_pi_register_value.%d" % i, 0x39C08, (ARGS, CMD),
        {0x39B1C: Stub(ret=0x1111 * (i + 1), args=2, view=lambda m, a: (a[0] - TABLES, a[1] - CMD)), 0x39C60: SHOW},
        "the value 0x39b1c gives is shown with kind 1", init=[(CMD + 8, dword(off))])
    scn("show_popped_pi_register_value.%d" % i, 0x39D04, (ARGS, CMD), {0x3D28C: POP(VALUES[i]), 0x39C60: SHOW},
        "the popped word is shown with kind 0", init=[(CMD + 8, dword(off))])

# ---- 0x39c60: the register name and address, the value with its kind's text, then the bit fields
FIELDS = Stub(ret=0, args=7, view=lambda m, a: (a[0] - TABLE, a[1] - CMD, a[2], a[3], a[4], a[5], a[6] - CODE))
for i, (name, address, value, kind) in enumerate([(0x10, 0x9200_0000_0100_0020, 0x1234, 0), (0xFFFFFFF0, M64, M64, 1), (0, 0, 0, 2),
                                                  (0x7FFFFFFF, 0x1_0000_0000, 0x8000_0000, 3), (0x80000000, 5, 1 << 63, 4)]):
    scn("print_register_value.%d" % i, 0x39C60, (TABLE, CMD, address, value, kind),
        {0x680CC: PRINT, 0x3B6AC: FIELDS},
        "the name is the command's 32-bit offset (zero-extended) into the table's strings, the text for the kind comes from the table at 0x5988 into the data",
        init=[(TABLE + 16, dword(BUF + 0x900)), (CMD, word(name))])

# ---- 0x39d54 and 0x39d88: the help text of a command and the help command
for i, (record, text) in enumerate([(0, 0), (REC, 0x1234), (REC, 0), (REC, M64)]):
    scn("command_help_text.%d" % i, 0x39D54, (TEXT,), {0x3D780: Stub(ret=record, args=1, view=lambda m, a: (a[0] - TEXT,))},
        "the doubleword at +16 of the record the lookup gives, or 0 for none", init=[(REC + 16, dword(text))], ret_bits=64)


def names(*texts):
    """0x3c7a4: writes the next text at the buffer."""
    def f(m, a):
        n = m.state.get("w", 0)
        m.state["w"] = n + 1
        m.model.write(a[1], texts[min(n, len(texts) - 1)] + b"\0")
        return 0
    return f


for i, text in enumerate([0, 0x1234, M64]):
    scn("help_command.name.%d" % i, 0x39D88, (ARGS, 1 + i),
        {0x3C7A4: Stub(ret=names(b"go", b"x"), args=2, view=lambda m, a: (a[0] - ARGS,)),
         0x39D54: Stub(ret=text, args=1, view=lambda m, a: (cstr(m, a[0]),)),
         0x680CC: Stub(ret=0, args=2, view=(lambda m, a: (a[0], a[1])) if text else (lambda m, a: (a[0], cstr(m, a[1]))))},
        "with a flag: the name is popped and its help text printed, or the apology with the name")
for i, shown in enumerate([0, 1, 5, 40, 1000]):
    scn("help_command.list.%d" % i, 0x39D88, (ARGS, 0),
        {0x3D304: Stub(ret=[1] * shown + [0], args=2, view=lambda m, a: (rec(m, a[0], 4), a[1])), 0x680CC: PRINT}, budget=2_000_000,
        note="the names of the command table, those starting with a dot left out, a flagged one indented; the pager can stop it")

# ---- 0x39e98: a routine called with up to four popped arguments
SAVED = [(REGS + 8 * i, dword(0x1000 + i)) for i in range(34)]
ROUT = Stub(ret=0xAB, args=4)
WITH_GP = Stub(ret=0xCD, args=6, view=lambda m, a: tuple(a[:5]) + (a[5],))
for i, (flag, status, gp) in enumerate([(0, 0, 7), (1, 0, 7), (2, 0, 7), (3, 1 << 18, 0x5555), (4, 0, 7), (5, 1 << 18, 0xAAAA), (6, 1 << 17, 7), (5, 0x3FFFF, 9),
                                        (3, M64, M64), (2, 0, 7)]):
    pops = [0x11, 0x22, 0x33, 0x44][:min(max(flag - 1, 0), 4)] + [CODE + ROUTINE]
    scn("call_with_arguments_command.%d" % i, 0x39E98, (ARGS, flag),
        {0x3D28C: POP(*pops), 0x3A20: Stub(ret=status, args=0), ROUTINE: ROUT, 0x5824: WITH_GP},
        "up to four arguments are popped, then the routine; bit 18 of the status word picks the call with the saved gp",
        init=[(ARGS, dword(REGS)), (REGS + 224, dword(gp))] + SAVED, out=[(REGS, 8 * 34)])

# ---- 0x39fd0: a routine called with two arguments after the callee registers are kept, the secondary cache invalidated when cached
for i, (mode, quiet, result) in enumerate([(2, 0, 0x55), (1, 0, 0x66), (0, 1, 0), (2, 1, M64), (3, 0, 7), (0x1_0000_0002, 0, 9), (0x80000002, 1, 4)]):
    scn("call_routine.%d" % i, 0x39FD0, (CODE + ROUTINE, 0x1111, 0x2222, REC),
        {0x680CC: PRINT, 0x41F8: Stub(ret=0, args=0), 0x4224: Stub(ret=0, args=0), 0x3084: Stub(ret=0, args=0),
         0x411C: Stub(ret=result, args=5)},
        "Jump address is said unless byte 15 of the mode record is set; in mode 2 the secondary cache is invalidated and the flags are 5, else 0",
        init=[(REC, word(mode)), (REC + 15, bytes([quiet]))], ret_bits=64)

# ---- 0x3a09c: the call command
for i, (flag, result) in enumerate([(0, 0), (1, 1), (2, 0x12), (3, M64), (4, 0x80000000), (9, 5)]):
    scn("call_routine_command.%d" % i, 0x3A09C, (ARGS, flag),
        {0x3D28C: POP(*([0x111, 0x222][:min(max(flag - 1, 0), 2)] + [CODE + ROUTINE])),
         0x39FD0: Stub(ret=result, args=4, view=lambda m, a: (a[0], a[1], a[2], a[3] - REC)), 0x680CC: PRINT},
        "the last pop is the routine, a second and a first argument are popped before it for a flag of 2 and 3 or more; the result is printed")

# ---- 0x3a148, 0x3a1a8 and 0x3b4f4: the saved register commands and the floating-point register command
for i, (value, number) in enumerate([(0xAAAA, 0), (0xBBBB, 5), (M64, 31), (0x1234, 32), (0x4321, 33), (7, 1)]):
    scn("set_saved_register_command.%d" % i, 0x3A148, (ARGS, 0), {0x3D28C: POP(value, number)},
        "the first pop is the value, the second the register number; 32 is stored as 31", init=[(ARGS, dword(REGS))] + SAVED, out=[(REGS, 8 * 34)])
    scn("get_saved_register_command.%d" % i, 0x3A1A8, (ARGS, 0),
        {0x3D28C: POP(number), 0x3D948: Stub(ret=0, args=2, view=lambda m, a: (a[0] - ARGS, a[1]))},
        "the register popped is pushed", init=[(ARGS, dword(REGS))] + SAVED)
    scn("get_fp_register_command.%d" % i, 0x3B4F4, (ARGS, 0),
        {0x3D28C: POP(number), 0x3E90: Stub(ret=value, args=1), 0x3D948: Stub(ret=0, args=2, view=lambda m, a: (a[0] - ARGS, a[1]))},
        "the floating-point register popped is pushed")

# ---- 0x3a2ac: the modify memory command
UNITS = {1: 0x1_0100, 2: 0x2_0200, 4: 0x4_0400, 8: 0x8_0800}


def lines(*texts):
    """0x43968: writes the next line at the buffer and says so; none left is a failure."""
    def f(m, a):
        n = m.state.get("l", 0)
        m.state["l"] = n + 1
        if n >= len(texts):
            return 0
        m.model.write(a[0], texts[n] + b"\0")
        return 1
    return f


def modify(name, flag, pops, texts=(), note=""):
    scn("modify_memory_command.%s" % name, 0x3A2AC, (ARGS, flag),
        {0x3D28C: POP(*pops), 0x3A4C0: Stub(ret=0, args=2, view=lambda m, a: (a[0] - ARGS, a[1])), 0x3A258: Stub(ret=0, args=3),
         0x3A464: Stub(ret=lambda m, a: (a[0] * 3 + a[1]) & M64, args=2), 0x680CC: PRINT,
         0x43968: Stub(ret=lines(*texts), args=2, view=lambda m, a: (a[1],)),
         0x683B8: Stub(ret=lambda m, a: 0x77 + len(cstr(m, a[0])), args=3, view=lambda m, a: (cstr(m, a[0]), a[1], a[2]))},
        note, budget=2_000_000)


modify("fill.0", 0x0402, [0x55, 0x9000_0000_1000_0000], note="two arguments: one unit is stored")
modify("fill.1", 0x0203, [3, 0x55, 0x9000_0000_1000_0000], note="three arguments: a popped count of units is stored, one unit on from the last")
modify("fill.2", 0x0803, [0, 0x55, 0x9000_0000_1000_0000], note="a count of zero stores nothing")
modify("fill.3", 0x0112, [0x66, 0x9000_0000_1000_0000], note="the argument count is the flag's low byte only: 0x12 pops a count, a value and the address")
modify("show.0", 0x0400, [0x9000_0000_1000_0000], texts=[b""], note="an empty line moves on, then no line ends it")
modify("show.1", 0x0200, [0x9000_0000_1000_0000], texts=[b"1f", b"", b"A0", b"9z", b"zz"], note="hex digits in either case store a number, anything else ends")
modify("show.2", 0x0100, [0x9000_0000_1000_0000], texts=[b"7fff", b"xyz"], note="a line starting with a letter past f ends")
modify("show.3", 0x0800, [0x9000_0000_1000_0000], texts=[b"/", b"0"], note="a line starting below zero ends")
modify("show.4", 0x0800, [0x9000_0000_1000_0000], texts=[b":"], note="a line starting just past nine ends")
modify("show.5", 0x0800, [0x9000_0000_1000_0000], texts=[b"`a"], note="a line starting just below a ends")
modify("show.6", 0x0800, [0x9000_0000_1000_0000], texts=[b"gg"], note="a line starting with g ends")
modify("show.7", 0x0800, [0x9000_0000_1000_0000], texts=[b"@"], note="a line starting just below A ends")
modify("show.8", 0x0800, [0x9000_0000_1000_0000], texts=[b"Gg"], note="a line starting with G ends")
modify("show.9", 0x0401, [0x9000_0000_1000_0000], texts=[b"fF", b"Ff", b"0"], note="one argument (the low byte 1) is the same as none")

# ---- 0x3a518: the display memory command
def keys(*v):
    return Stub(ret=list(v), args=1, view=lambda m, a: (a[0] - ARGS,))


def display(name, flag, pops, key, values=None, note=""):
    scn("display_memory_command.%s" % name, 0x3A518, (ARGS, flag),
        {0x3D28C: POP(*pops), 0x3A4C0: Stub(ret=0, args=2, view=lambda m, a: (a[0] - ARGS, a[1])),
         0x3A464: Stub(ret=values or (lambda m, a: (a[0] * 5 + a[1]) & M64), args=2), 0x5C3C4: keys(*key), 0x680CC: PRINT},
        note, budget=2_000_000)


ADDR = 0x9000_0000_1000_0000
display("bytes.0", 0x0100, [ADDR], [0], note="a single count of one: the address and one byte")
display("bytes.1", 0x0102, [20, ADDR], [0], note="twenty bytes: a line break after the sixteenth")
display("words.0", 0x0202, [9, ADDR], [0], note="halfwords, eight to a line")
display("words.1", 0x0402, [10, ADDR], [0], note="words, four to a line")
display("words.2", 0x0802, [5, ADDR], [0], note="doublewords, two to a line, the last line cut short")
display("words.3", 0x0302, [6, ADDR], [0], note="a size of 3 gives five to a line")
display("words.4", 0x1102, [3, ADDR], [0], note="a size past sixteen never completes a line, and ends with a newline")
display("count.0", 0x0402, [0, ADDR], [0], note="a count of zero shows nothing")
display("count.1", 0x0403, [4, ADDR, 0xFFFF], [0], note="a flag low byte of three or more still pops one count")
display("key.0", 0x0402, [10, ADDR], [0, 0, 1], note="the interrupt key ends it after two words, in the middle of a line")
display("key.1", 0x0402, [4, ADDR], [1], note="the key before the first word shows nothing")
display("key.2", 0x0402, [4, ADDR], [0, 0, 0, 1], note="the key after a full line: no trailing newline")
display("chars.0", 0x0002, [10, ADDR], [0], values=[0x41, 0x0A, 0x7F, 0x20, 0x1F, 0xFF, 0x7E, 0xFFFFFF80, 0x1_0000_0041, 0x61],
        note="size zero shows characters, eight to a line: printable as is, the rest as octal, the low 32 bits taken as signed")
display("chars.1", 0x0002, [3, ADDR], [0], values=[0x7E, 0x7F, 0x1F], note="the printable range ends at 126 and starts at 32")
