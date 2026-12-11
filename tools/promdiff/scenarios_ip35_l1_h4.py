"""Package ip35-l1-h4 of the IP35 PROM rebuild: the monitor prompt (0x43d70) in ip35/prom/src/l1.rs and the CPU disable
walk (0x59764) in ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; locals live at different stack addresses on the two sides, so a stack address is logged as "stk".
The string helpers 0x675a0, 0x62f48, 0x57264, 0x675c8 and 0x438c8 are stubs written here, so the line edits run on both sides alike.
"""
import struct

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

KSEG = 0x9600000000000000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def norm(m, a):
    return tuple("stk" if STACK_TOP - STACK_SIZE <= x <= STACK_TOP else x for x in a)


def view(n):
    return lambda m, a: norm(m, a[:n])


def cstr(m, a):
    out = bytearray()
    while len(out) < 4096:
        b = bytes(m.model.read(a + len(out), 1))
        if b == b"\0":
            break
        out += b
    return bytes(out)


def node_window(node):
    """The node's block at 0x2000 and the record area after it, for node `node` (0..3)."""
    nb = KSEG + (node << 33)
    return (nb + 0x2000, nb + 0x6000)


# ---- 0x59764: the CPU disable walk
TBL = BUF + 0x3000
BOARD = BUF + 0x6000
SLOT1 = BUF + 0x6100
SLOT2 = BUF + 0x6200
T1 = BUF + 0x5000
T2 = BUF + 0x5800
MSGS = BUF + 0x2000
NAMES = BUF + 0x2800
NODE1_RAM = [(T1 + (1 << 33) - 0x1000, T1 + (1 << 33) + 0x1000), (T2 + (1 << 33) - 0x1000, T2 + (1 << 33) + 0x1000)]


def entry(live=1, node=0, flags=0x40000000, kind=5, tag=0x77):
    e = bytearray(0x400)
    e[0x20] = live
    e[0x22:0x24] = half(node)
    e[0x24:0x28] = word(flags)
    e[0x28] = kind
    e[0x2E:0x30] = half(tag)
    return bytes(e)


def disable(boards, slots, entries, count=None, fail=False, name="x", note="", kind=5, head_word=0x4000):
    nodes = sorted({struct.unpack(">h", e[0x22:0x24])[0] for e in entries})
    init = [(GP - 28888, dword(MSGS)), (GP - 28872, dword(NAMES)),
            (GP - 32680, dword(T1)), (GP - 32536, dword(T2)), (T1 + 0x108, dword(0x12345678AB)), (T1 + (1 << 33) + 0x108, dword(0x99887766CD)),
            (T1 + 0x50, b"\xEE" * 16), (T2 + 0x50, b"\xEE" * 16), (T1 + (1 << 33) + 0x50, b"\xEE" * 16), (T2 + (1 << 33) + 0x50, b"\xEE" * 16),
            (BOARD, b"\0" * 16), (SLOT1, b"\0" * 16), (SLOT2, b"\0" * 16)]
    for k, e in enumerate(entries):
        init.append((TBL + 0x400 * k, e))
    init.append((TBL + 8, word(len(entries) if count is None else count)))
    ram = RAM + [node_window(n) for n in (0, 1)] + NODE1_RAM
    for n in (0, 1):
        nb = KSEG + (n << 33)
        init += [(nb + 0x2048, dword(0x4000)), (nb + 0x4014, word(head_word if head_word else 0))]
    init += [(BOARD + 9, bytes([boards or 0])), (SLOT1 + 2, bytes([slots[0] or 0])), (SLOT2 + 2, bytes([slots[1] or 0]))]
    def nxt(m, a):
        k = m.state.get("slot", 0)
        m.state["slot"] = k + 1
        return [SLOT2, 0][k % 2]

    def first(m, a):
        m.state["slot"] = 0
        return SLOT1 if slots[0] is not None else 0

    add(Scenario(name="klconfig.disable_cpus_after_exception.%s" % name, function=0x59764, args=(TBL, kind), ram=ram, regs={"gp": GP}, init=init,
                 out=[(BOARD, 16), (SLOT1, 16), (SLOT2, 16), (T1 + 0x50, 16), (T2 + 0x50, 16), (T1 + (1 << 33) + 0x50, 16), (T2 + (1 << 33) + 0x50, 16)],
                 stubs={0x6B934: Stub(ret=lambda m, a: (m.model.write(a[1], dword(0x1234)), 1 if fail else 0)[1], args=2, view=lambda m, a: (a[1] - a[0],)),
                        0x6B99C: Stub(ret=0, args=1), 0x5442C: Stub(ret=BOARD if boards is not None else 0, args=2),
                        0x5F778: Stub(ret=first, args=2, view=lambda m, a: (a[0] == BOARD, a[1])),
                        0x58A88: Stub(ret=nxt, args=3, view=lambda m, a: (a[0] == BOARD, a[1], a[2])),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: a[:2] if a[0] == MSGS + 32056 else a[:1]),
                        0x69728: Stub(ret=0x5555, args=1), 0x675F4: Stub(ret=0, args=5, view=lambda m, a: norm(m, a[:1]) + a[1:5]),
                        0x64300: Stub(ret=0, args=6, view=lambda m, a: norm(m, a[:6])), 0x5B8C0: Stub(ret=0, args=2)},
                 note=note))


disable(0x01, (0x01, 0x01), [entry()], name="ok", note="a live matching entry: both slots cleared and marked, two lines, the tables zeroed, four 0x64300 calls and the node walk")
disable(0x01, (0x01, 0x01), [entry()], name="fail", fail=True, note="the catch point is reached: one line and -1", )
disable(0x01, (0x01, 0x01), [entry()], count=0, name="empty", note="no entries")
disable(0x03, (0x01, 0x01), [entry()], name="board_bit1", note="board bit 1 set: the slots are still rewritten but nothing printed")
disable(0x00, (0x01, 0x01), [entry()], name="board_bit0", note="board bit 0 clear")
disable(0x01, (0x03, 0x01), [entry()], name="slot_bit1", note="a slot with bit 1 set is kept and blocks the report")
disable(0x01, (0x00, 0x01), [entry()], name="slot_bit0", note="a slot with bit 0 clear blocks the report")
disable(0x01, (None, 0), [entry()], name="no_slots", note="no slots: only the board flags decide")
disable(None, (0x01, 0x01), [entry()], name="no_board", note="no board record")
disable(0x01, (0x01, 0x01), [entry()], name="no_head", head_word=0, note="the node block has no list head: 0x5442c gets 0")
disable(0x01, (0x01, 0x01), [entry(live=2), entry(kind=6), entry(flags=0x3FFFFFFF), entry(node=1, tag=0x1234)], name="mixed",
            note="entries that are not live, of another kind or without bit 30 are passed over; the fourth is on node 1")
disable(0x01, (0x01, 0x01), [entry(node=-1 & 0xFFFF)], name="neg_node", note="a negative node number")


# ---- 0x43d70: the monitor prompt
S = BUF + 0x7000          # the string pool base the global pointer table holds at -29056
TABLE = BUF + 0x8000      # the table the table slot -29000 names (alt = TABLE + 496)
CELL = BUF + 0x7800       # the doubleword the slot -32480 names
OWN = BUF + 0x4000        # a doubleword the node's record may point at
PRINT = BUF + 0x7C00      # the slot -28984's value
ALT = TABLE + 496
RING = BUF + 0x4400


def splice(m, a):
    p, off, n, s = a[0], a[1], a[2], a[3]
    off = struct.unpack(">i", word(off & 0xFFFFFFFF))[0]
    n = struct.unpack(">i", word(n & 0xFFFFFFFF))[0]
    at = p + off
    tail = cstr(m, at + n)
    txt = cstr(m, s)
    m.model.write(at, txt + tail + b"\0")
    return p


def find_sub(m, a):
    hay, needle = cstr(m, a[0]), cstr(m, a[1])
    k = hay.find(needle)
    return 0 if k < 0 else a[0] + k


def find_byte(m, a):
    s = cstr(m, a[0])
    c = a[1] & 0xFF
    k = s.find(bytes([c]))
    return 0 if k < 0 else a[0] + k


def strcpy(m, a):
    m.model.write(a[0], cstr(m, a[1]) + b"\0")
    return a[0]


PRINT_ARGS = {1092: 1, 11024: 2, 11040: 3, 11064: 2, 11096: 2, 11128: 2, 11152: 1, 11244: 2}
FMT_ARGS = {11024: 3, 11184: 3, 11200: 7}


def pv(m, a):
    return norm(m, a[:PRINT_ARGS.get(a[0] - S, 1)])


def fv(m, a):
    return (a[0] if a[0] < BUF else "stk",) + norm(m, a[1:FMT_ARGS.get(a[1] - S, 3)])


def lines_stub(lines):
    def f(m, a):
        k = m.model.calls.get(0x43968, 1) - 1
        text, ret = lines[min(k, len(lines) - 1)]
        m.model.write(a[0], text + b"\0")
        return ret
    return f


def stop_after(n):
    def f(m, a):
        if m.model.calls.get(0x4382C, 1) >= n:
            m.stopped = m.done = True
            m.mu.emu_stop()
        return 0
    return f


def prompt(name, code, lines, node=3, slice_=2, owner=0, f0=(0, 0, 0), here=(ALT,), env=(b"x", 0), cmp=(1, 1), errs=0, shift=0, arg0=0, third=0x1111,
           fourth=0x2222, stop=1, ring=0, note="", edits=None, regs=None):
    nb = KSEG + (node << 33)
    off = 0x3000
    rec = nb | (off + slice_ * 0x40)
    ram = RAM + [node_window(n) for n in range(4)]
    init = [(GP - 29056, dword(S)), (GP - 29000, dword(TABLE)), (GP - 32480, dword(CELL)), (GP - 28984, dword(PRINT)), (CELL, dword(shift << 46)),
            (nb + 0x2088, dword(off)), (nb + 0x20A8, dword(0x40)), (rec + 0x20, dword(OWN if owner else 0)), (OWN, b"\xEE" * 8),
            (S + 11236, b"!!\0"), (S + 11240, b"!$\0"), (S + 11244, b"%s\n\0")]
    f0s = list(f0)

    def getf0(m, a):
        k = m.model.calls.get(0x3A20, 1) - 1
        return f0s[min(k, len(f0s) - 1)]

    def lookup(m, a):
        k = m.model.calls.get(0x697EC, 1) - 1
        if k == 0:
            m.model.write(a[2], env[0] + b"\0")
            return 0
        m.model.write(a[2], b"ENVTEXT\0")
        return edits[min(k - 1, len(edits) - 1)] if edits else 0

    def here_(m, a):
        k = m.model.calls.get(0x697BC, 1) - 1
        return here[min(k, len(here) - 1)]

    def cmpf(m, a):
        k = m.model.calls.get(0x667F0, 1) - 1
        return cmp[min(k, len(cmp) - 1)]

    def errf(m, a):
        k = m.model.calls.get(0x439B8, 1) - 1
        return errs if not isinstance(errs, (list, tuple)) else errs[min(k, len(errs) - 1)]

    def session(m, a):
        if ring:
            m.model.write(a[0] + 32, dword(RING))
        return 0

    stubs = {0x6B54C: Stub(ret=0, args=1), 0x6B5D0: Stub(ret=node, args=0), 0x6B530: Stub(ret=slice_, args=0),
             0x697EC: Stub(ret=lookup, args=5, view=lambda m, a: (a[0], cstr(m, a[1]) if STACK_TOP - STACK_SIZE <= a[1] <= STACK_TOP else a[1],
                                                                  "stk" if STACK_TOP - STACK_SIZE <= a[2] <= STACK_TOP else a[2], a[3], a[4])),
             0x667F0: Stub(ret=cmpf, args=2, view=lambda m, a: (a[0], "stk")),
             0x3A20: Stub(ret=getf0, args=0), 0x3A14: Stub(ret=0, args=1),
             0x6813C: Stub(ret=0, args=4, view=lambda m, a: ("stk", a[1], a[2], a[3])),
             0x697BC: Stub(ret=here_, args=1), 0x3AD4: Stub(ret=BUF + 0x4800, args=0), 0x68E30: Stub(ret=0, args=2),
             0x5764: Stub(ret=0, args=1, view=view(1)), 0x43CE4: Stub(ret=session, args=1, view=view(1)),
             0x680CC: Stub(ret=0, args=4, view=pv), 0x43C94: Stub(ret=1, args=1), 0x43C78: Stub(ret=0, args=0),
             0x43B98: Stub(ret=0, args=3), 0x675F4: Stub(ret=0, args=7, view=fv), 0x43B78: Stub(ret=0x5A5A, args=0),
             0x439B8: Stub(ret=errf, args=2), 0x675A0: Stub(ret=lambda m, a: len(cstr(m, a[0])), args=1, view=view(1)),
             0x43988: Stub(ret=0, args=1, view=view(1)), 0x43968: Stub(ret=lines_stub(lines), args=2, view=view(2)),
             0x438C8: Stub(ret=splice, args=4, view=view(4)), 0x62F48: Stub(ret=find_sub, args=2, view=view(2)),
             0x57264: Stub(ret=find_byte, args=2, view=view(2)), 0x675C8: Stub(ret=strcpy, args=2, view=view(2)),
             0x4382C: Stub(ret=stop_after(stop), args=3, view=view(3)), 0x63E18: Stub(ret=0, args=2),
             0x43D44: Stub(ret=0, args=2), 0x43D1C: Stub(ret=0, args=1)}
    add(Scenario(name="l1.run_monitor_prompt.%s" % name, function=0x43D70, args=(arg0, code, third, fourth), ram=ram + [(BUF + 0x4800, BUF + 0x4900)],
                 regs={"gp": GP}, init=init, out=[(OWN, 8), (BUF + 0x4800, 8)], ret_bits=0, stubs=stubs, note=note))


prompt("fc_owner", 0xFC, [(b"ls", 1)], owner=1, node=3, shift=1, note="stop code 0xfc with an owned record: no report, the owner's register written twice with the node shifted")
prompt("fc_owner2", 0xFC, [(b"ls", 1)], owner=1, node=-5 & 0xFFFF, slice_=1, shift=3, arg0=6, note="a negative node number shifted by 3")
prompt("fc_free", 0xFC, [(b"ls -l", 1)], owner=0, note="0xfc with no owner: reported as a plain stop with the full text")
prompt("f7", 0xF7, [(b"ls", 1)], here=(ALT + 8, ALT + 8), note="0xf7 prints one more line")
for c in (0xF8, 0xF9, 0xFA, 0xFB):
    prompt("f%x" % c, c, [(b"go", 1)], f0=(1 << 58, 0, 1 << 18), cmp=(0, 1), arg0=c, note="a register stop code with bit 58 set and bit 18 set in $f0")
prompt("fd", 0xFD, [(b"go", 1)], cmp=(1, 0), note="0xfd: short report, no stop line")
prompt("zero", 0, [(b"go", 1)], arg0=1, note="code 0")
prompt("other", 0x10, [(b"go", 1)], arg0=2, errs=1, note="another code: the long report, errors present")
prompt("d1", 0xD1, [(b"go", 1)], note="0xd1 runs the field unit analysis for the node")
prompt("d2", 0xD2, [(b"go", 1)], note="0xd2 runs the analysis for the unit")
prompt("alt", 0xF8, [(b"go", 1)], here=(ALT, ALT, ALT), note="the parked table entry is the standard one: its key byte is cleared and no node prefix is printed")
prompt("alt2", 0xFC, [(b"go", 1)], owner=1, here=(ALT, ALT), note="owned 0xfc on the standard entry")
prompt("reread", 0xF8, [(b"", 0), (b"go", 1)], stop=1, note="a line that does not complete: the prompt is shown again")
prompt("reread2", 0xFC, [(b"", 0), (b"go", 1)], owner=1, stop=1, note="owned: no prompt text, the read repeats")
prompt("ring", 0xF8, [(b"go", 1)], f0=(0, 0, 1 << 18), ring=1, errs=1, note="a debug hook that leaves a record: the text shows it and the command points at it")
prompt("two", 0xF8, [(b"ls -l /tmp", 1), (b"echo hi", 1)], stop=2, note="the first line is kept and the second command gets it")
prompt("bang", 0xF8, [(b"ls -l /tmp", 1), (b"!! now", 1)], stop=2, note="the previous line replaces the first marker")
prompt("bang2", 0xF8, [(b"ls -l /tmp", 1), (b"x !$ y", 1)], stop=2, note="the second marker takes the previous line's last word")
prompt("bang3", 0xF8, [(b"ls", 1), (b"!!!!!!!!!!" * 15 + b"!!", 1)], stop=2, note="the line would grow past 191 bytes: the marker stays")
prompt("tab", 0xF8, [(b"ls /a\tb", 1), (b"!$ c !$", 1)], stop=2, note="a word after a tab, replaced twice")
prompt("caret", 0xF8, [(b"cp one two", 1), (b"^one^three", 1)], stop=2, note="the text after the first caret replaces the text between the carets")
prompt("caret2", 0xF8, [(b"cp one two", 1), (b"^zzz^three", 1)], stop=2, note="the old text is not there")
prompt("caret3", 0xF8, [(b"cp one two", 1), (b"^one", 1)], stop=2, note="only one caret")
prompt("caret4", 0xF8, [(b"cp one two", 1), (b"^one^" + b"q" * 190, 1)], stop=2, note="the new text is too long")
prompt("tick", 0xF8, [(b"cp one two", 1), (b"ls `NAME` x", 1)], stop=2, edits=[0], note="a name between backquotes is replaced with its value")
prompt("tick2", 0xF8, [(b"cp one two", 1), (b"ls `NAME` x", 1)], stop=2, edits=[-1 & M64], note="the value is not found: the name is removed")
prompt("tick3", 0xF8, [(b"cp one two", 1), (b"ls `NAME`", 1)], stop=2, edits=[0], here=(ALT,), note="a name at the end of the line")
prompt("tick4", 0xF8, [(b"cp one two", 1), (b"ls `NAME", 1)], stop=2, note="an unclosed backquote")
prompt("tick5", 0xF8, [(b"cp one two", 1), (b"`A` `B` `C`", 1)], stop=2, edits=[0, -1 & M64, 0], note="several names")
prompt("tick6", 0xF8, [(b"x" * 100, 1), (b"`A` `B`" + b"y" * 100, 1)], stop=2, edits=[0], note="the value would make the line too long")
prompt("empty", 0xF8, [(b"", 1)], stop=1, note="an empty line is not kept")
prompt("env_cmp", 0xF8, [(b"go", 1)], cmp=(1, 1), env=(b"zz", 0), note="the mode text matches neither name")
