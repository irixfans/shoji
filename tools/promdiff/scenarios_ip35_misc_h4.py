"""Package ip35-misc-h4 of the IP35 PROM rebuild: the processor restart command (0x1e8a8, boot.rs), the remote PROM update (0x1ef10,
flash.rs), the memory bank disable list (0x336dc, environment.rs) and the console line editor (0x67dc8, console.rs).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees are stubs;
a pointer into the routine's own frame is logged as a mark and a buffer on it by what it holds at the call.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

FLASH = 0xC000_0000_1FC0_0000
LOW = FLASH + 0x6EFA8
POOL = FLASH + 0x76FA8
R = random.Random(0x35484)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def mark(x):
    return "stack" if isinstance(x, int) and STACK_TOP - STACK_SIZE <= x < STACK_TOP else x


def cstr(m, a, n=64):
    return bytes(m.model.read(a, n)).split(b"\0")[0]


def pview(formats, base):
    """A print's format offset in its pool and as many arguments as that format takes."""
    return lambda m, a: (a[0] - base,) + tuple(mark(x) for x in a[1:1 + formats.get(a[0] - base, 0)])


def slots(table):
    return [(GP + k, dword(v)) for k, v in table.items()]


# ---- 0x67dc8: the console line editor. The key source gives a script, then repeats the last key.
LINE, DFLT = BUF + 0x400, BUF + 0x800
EOT = -1 & M64
PRINT = {LOW + 11244: 1}


def editor(name, keys, n=12, wait=0, dflt=DFLT, text=b"dflt\0", note=""):
    add(Scenario(name="misc_h4.read_edited_line.%s" % name, function=0x67DC8, args=(LINE, n, wait, dflt), ram=RAM, regs={"gp": GP},
                 init=[(DFLT, text), (DFLT + 0x40, b"\0"), (LINE, bytes(range(1, 49)))], out=[(LINE, 48)],
                 stubs={0x144B8: Stub(ret=[k & M64 for k in keys], args=1, view=lambda m, a: (a[0],)),
                        0x3C9AC: Stub(ret=0, args=1),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - LOW, a[1])),
                        0x675C8: Stub(ret=lambda m, a: m.model.write(a[0], cstr(m, a[1]) + b"\0") or 0, args=2)},
                 note=note))


S = [ord(c) for c in "abc"]
editor("plain", S + [13], note="a typed line ends on return and echoes")
editor("rubout", [8, 127, 97, 98, 8, 127, 127, 99, 10], note="backspace and delete: at the start they ring, later they erase one character")
editor("kill_reprint", S + [21, 21, 100, 101, 18, 18, 13], note="^U on a line and on an empty one; ^R on a line and echoing it")
editor("tabs", [9, 97, 9, 9, 98, 13], note="tabs pad to a multiple of 8 and ring when the line is full")
editor("full_and_bell", [97] * 14 + [0, 11, 200, 126, 127, 13], n=6, note="a full line, controls, high keys and the highest printable one")
editor("continue", [97, 92, 13, 98, 92, 10, 99, 13], note="a backslash before return becomes a newline and the line goes on")
editor("default_taken", [13], dflt=DFLT + 1, text=b"xdflt\0", note="an empty line with a default of text prints and copies it")
editor("default_empty", [13], text=b"\0", note="an empty line with an empty default echoes a newline and gives the buffer")
editor("default_null", [13], dflt=0, note="the null default is the text in the pool")
editor("timeout", [EOT], wait=5_000_000, note="a timeout before the first key takes the default")
editor("interrupt", S + [3], note="^C empties the buffer and gives 0")

# ---- 0x1e8a8: restart the processors of a list
ARGS, MODE = BUF + 0x100, BUF + 0x180
WIN = 0x9000_0000_1000_0000
END = 0x1234_5678_9ABC
LIMIT = 0x4000
MESSAGES = {9464: 0, 9576: 1, 9736: 1, 10008: 0, 10040: 0, 10088: 0, 10128: 1}
ONE_SLOTS = {-32712: END, -32704: LIMIT, -32696: 0x7A7A_0000, -32688: BUF + 0x1C0, -32680: WIN, -31608: POOL}


def restart(name, ids, mode, local, sp=0x8000, scratch=(1,), prompt=(0,), rewrite=(0,), regs=(0, 1), keep=0, note=""):
    dev = {}
    for i in ids[:32]:
        for off in (0x50, 0x58, 0x200050, 0x200058):
            dev[(WIN + off + ((i & 0xFFFF) << 33)) & M64] = regs[(i + off) % len(regs)]
    popped = [i & M64 for i in ids] + [END]
    add(Scenario(name="misc_h4.restart_cpus.%s" % name, function=0x1E8A8, args=(ARGS,), ram=RAM, regs={"gp": GP}, dev=dev, ret_bits=0,
                 init=slots(ONE_SLOTS) + [(ARGS + 8, dword(MODE)), (MODE, word(mode)), (BUF + 0x1C0, dword(keep))],
                 stubs={0x3D28C: Stub(ret=popped, args=1, view=lambda m, a: (a[0],)),
                        0x6B5D0: Stub(ret=local, args=0), 0x3B18: Stub(ret=sp, args=0),
                        0x201EC: Stub(ret=list(scratch), args=1),
                        0x1F528: Stub(ret=[p & M64 for p in prompt], args=2, view=lambda m, a: (a[0], mark(a[1]))),
                        0x1F32C: Stub(ret=0, args=2, view=lambda m, a: (a[0], mark(a[1]))),
                        0x1E624: Stub(ret=[r & M64 for r in rewrite], args=3,
                                      view=lambda m, a: (mark(a[0]), a[1], a[2])),
                        0x680CC: Stub(ret=0, args=2, view=pview(MESSAGES, POOL))},
                 note=note))


restart("empty_list", [], 1, 4, note="no processors: the request is built and nothing is restarted")
restart("sp_low", [], 0, 4, sp=0x1000, note="mode 0 with the stack below its limit stops with the message")
restart("self_listed", [3, 5, 7], 0, 5, note="mode 0 and this processor in the list stops with the message")
restart("self_ok_mode1", [3, 5], 1, 5, note="mode 1 lets this processor be listed")
restart("scratch_fails", [2, 6, 9], 1, 4, scratch=(1, 0), note="a listed processor whose scratch register does not answer stops with its number")
restart("prompt_fails", [2, 6, 9], 1, 4, prompt=(0, -1), note="a failing settings prompt stops the restart")
restart("restart_mode0", [2, 6], 0, 4, regs=(0, 1), note="mode 0: the request registers that are nonzero are cleared")
restart("restart_mode2", [2, 6, 1], 2, 4, regs=(1, 1, 0), keep=2, note="mode 2 uses the other request base; the kept register of this processor stays")
restart("restart_local", [4, 6], 1, 4, regs=(0, 1, 1), keep=1, note="this processor's own register keeps its value when it is the kept one")
restart("rewrite_two", [2, 6], 1, 4, rewrite=(2,), note="a rewrite that answers 2 stops with its own message")
restart("rewrite_other", [2, 6], 1, 4, rewrite=(0, 9), note="any other rewrite failure stops with the generic message")
restart("many", list(range(1, 36)), 1, 40, rewrite=(0,), note="more than 32 listed processors: the extra ones are dropped")

# ---- 0x1ef10: erase and reprogram a remote node's PROM
FSLOTS = {-32752: 0x9000_0000_2000_0000, -32744: BUF + 0x2000, -32736: BUF + 0x2008, -32728: 0x0000_0001_0000_0000,
          -32720: 0x9000_0000_3000_0000, -31616: 0x7B7B_0001, -31608: POOL, -31592: 0, -31584: 0, -32672: BUF + 0x3000,
          -32664: 0x9000_0000_4000_0000, -32656: 0x9000_0000_5000_0000}
PRINTS = {8968: 2, 9016: 3, 9064: 1, 9120: 1, 9168: 2, 9208: 1, 9232: 1, 9256: 2, 9304: 2, 9336: 1, 9368: 1}
IMAGE = bytes(R.getrandbits(8) for _ in range(0x10200))


def calls(key):
    def count(m):
        st = m.state
        st[key] = st.get(key, 0) + 1
        return st[key]
    return count


def update(name, node, total, chip=0, erase=0, fail_at=0, fail=-4, local=7, log=(0,), counter=0x30000, owner=0xABCD, note=""):
    win = ((node & 0xFFFF) - ((node & 0x8000) << 1)) << 33
    win &= M64
    base = (win + FSLOTS[-32752]) & M64
    slot = dict(FSLOTS)
    slot[-31584], slot[-31592] = 0x100, 0x100 + total

    def chip_stub(m, a):
        m.model.write(a[1], word(0x1234)), m.model.write(a[2], word(0x5678))
        return chip & M64

    def program(m, a):
        return (fail if fail_at and calls("prog")(m) == fail_at else 0) & M64

    def copy(m, a):
        data = IMAGE[a[1] & 0xFFFFFF:][:a[2]] if a[1] < 0x1_0000_0000 else bytes(m.model.read(a[1], a[2]))
        m.model.write(a[0], data)
        return a[0]

    stubs = {0x1EDEC: Stub(ret=chip_stub, args=3, view=lambda m, a: (mark(a[0]),)),
             0x1EDD0: Stub(ret=lambda m, a: 0x70000 + (a[0] & 0xFF), args=1),
             0x680CC: Stub(ret=lambda m, a: 0x99, args=4, view=pview(PRINTS, POOL)),
             0x6B54C: Stub(ret=0, args=1), 0x6B594: Stub(ret=0, args=3), 0x1ED4C: Stub(ret=erase & M64, args=2, view=lambda m, a: (mark(a[0]), a[1])),
             0x6B73C: Stub(ret=counter, args=0), 0x64BE8: Stub(ret=copy, args=3, view=lambda m, a: (mark(a[0]), a[1] if a[1] < 1 << 32 else mark(a[1]), a[2])),
             0x1ED30: Stub(ret=program, args=4, view=lambda m, a: (mark(a[0]), a[1], bytes(m.model.read(a[2], min(a[3], 256))), a[3])),
             0x6B5D0: Stub(ret=local, args=0),
             0x3336C: Stub(ret=list(log), args=3, view=lambda m, a: (int.from_bytes(m.model.read(a[0], 8), "big"), int.from_bytes(m.model.read(a[0] + 8, 8), "big") >> 32,
                                                                       int.from_bytes(m.model.read(a[0] + 16, 8), "big"), int.from_bytes(m.model.read(a[0] + 24, 8), "big"),
                                                                       int.from_bytes(m.model.read(a[0] + 32, 8), "big"), a[1], a[2])) }
    add(Scenario(name="misc_h4.update_remote_prom.%s" % name, function=0x1EF10, args=(owner, ARGS), ram=RAM + [(BUF + 0x2000, BUF + 0x3400)], regs={"gp": GP},
                 dev={base + 8: 0xFEED_0000_0000_0003}, budget=3_000_000,
                 init=slots(slot) + [(ARGS, node.to_bytes(2, "big")), (ARGS + 8, bytes(range(80))), (BUF + 0x2000, word(0xA5)), (BUF + 0x2008, word(0x1)),
                                     (BUF + 0x3000, IMAGE[:0x1_0300])],
                 stubs=stubs, note=note))


update("small", 3, 200, note="a short image: one chunk with the 80 bytes replaced, then the log reopened")
update("two_chunks", 5, 300, local=5, note="two chunks; the node is this processor's, so its window comes from slot -32664")
update("no_chip", 0, 100, chip=-6, local=1, note="chip kind -6 prints its extra line and goes on")
update("chip_error", 9, 100, chip=-3, note="a chip error stops with the error text")
update("erase_error", 0x8001, 100, erase=-9, note="a negative node and an erase failure stop with the error text")
update("program_error", 4, 700, fail_at=2, fail=-4, note="the second chunk fails to program")
update("log_retry", 6, 256, log=(-2, 0), counter=0x70000, note="a log open that answers -2 is retried with mode 13")
update("log_fail", 6, 64, log=(5, 0), note="the log result is returned")
update("progress", 2, 0x10100, note="a 64 KB image prints the progress line at 0x10000 and at the end", counter=0x20000)
update("zero_total", 2, 0, note="an empty image programs nothing")

# ---- 0x336dc: the memory bank disable list
MBASE = BUF + 0x600
NAMES = {LOW + 11384: b"DisableMemSz", LOW + 11416: b"MemDisReason", LOW + 1704: b"DisableMemMask", LOW + 11432: b"SwapBank"}
MPRINT = {11448: 0, 11544: 0, 11568: 2}


def banks(name, text, enable, mask=None, lanes=b"\x04\x04\x04\x04\x00\x00\x00\x00", answer=b"y", sizes=b"00000000", reasons=b"00000000", note=""):
    def lookup(m, a):
        if a[1] == LOW + 1704:
            if mask is None:
                return -1 & M64
            m.model.write(a[2], mask + b"\0")
        else:
            m.model.write(a[2], (sizes if a[1] == LOW + 11384 else reasons) + b"\0")
        return 0

    def strlen(m, a):
        return len(cstr(m, a[0], 200))

    def find(m, a):
        s = bytes(m.model.read(a[0], 16)).split(b"\0")[0]
        return a[0] + s.index(bytes([a[1]])) if bytes([a[1] & 0xFF]) in s else 0

    def clear(m, a):
        m.model.write(a[0], bytes(a[1]))

    def tag(m, a):
        return bytes(m.model.read(a[2], 16)).split(b"\0")[0]

    add(Scenario(name="misc_h4.set_disabled_memory_banks.%s" % name, function=0x336DC, args=(5, MBASE, enable), ram=RAM, regs={"gp": GP},
                 init=[(MBASE, text + b"\0")], out=[(MBASE, 16)],
                 stubs={0x64198: Stub(ret=lambda m, a: clear(m, a) or 0, args=2, view=lambda m, a: (a[1],)),
                        0x697EC: Stub(ret=lookup, args=5, view=lambda m, a: (a[0], a[1] - LOW, a[3], a[4])),
                        0x56E2C: Stub(ret=lambda m, a: m.model.write(a[1], lanes) or 0, args=2, view=lambda m, a: (a[0],)),
                        0x675A0: Stub(ret=strlen, args=1, quiet=True), 0x57264: Stub(ret=find, args=2, quiet=True),
                        0x64F90: Stub(ret=0, args=4, view=lambda m, a: (a[0], a[1] - LOW, tag(m, a), a[3])),
                        0x65108: Stub(ret=0, args=3, view=lambda m, a: (a[0], a[1] - LOW, a[2])),
                        0x675F4: Stub(ret=lambda m, a: m.model.write(a[0], b"note%d\0" % (a[2] - LOW)) or 0, args=3, view=lambda m, a: (a[1] - LOW, a[2] - LOW)),
                        0x64300: Stub(ret=0x4242, args=6, view=lambda m, a: (a[0], a[1] - LOW, tag(m, (0, 0, a[2])), cstr(m, a[3]), a[4], a[5])),
                        0x67DC8: Stub(ret=lambda m, a: m.model.write(a[0], answer + b"\0") or 0, args=4, view=lambda m, a: (a[1], a[2], a[3] - LOW)),
                        0x680CC: Stub(ret=lambda m, a: 7, args=3, view=lambda m, a: (a[0] - LOW, tag(m, (0, 0, a[1])), a[2] - LOW) if a[0] - LOW == 11568 else (a[0] - LOW,))},
                 note=note))


banks("disable_new", b"01", 0, mask=b"7", note="digits not yet in the mask are appended, with their sizes and reasons recorded")
banks("disable_dupe", b"7701", 0, mask=b"7", note="a bank already in the mask is not added twice")
banks("disable_no_mask", b"23", 0, mask=None, note="with no mask variable the list is the banks named, in order")
banks("disable_skip", b"2x9 3", 0, mask=None, note="characters other than the digits 0 to 7 are skipped")
banks("long_list", b"0123456701", 0, mask=b"", note="more than eight characters count as eight")
banks("enable_remove", b"0", 1, mask=b"01", note="enabling bank 0 removes it from the mask and drops the swap setting")
banks("enable_keep0", b"1", 1, mask=b"012", note="enabling another bank leaves bank 0 in the mask and the swap setting alone")
banks("enable_no_mask", b"0", 1, mask=None, note="with no mask variable nothing is removed; bank 0 absent drops the swap setting")
banks("prompt_yes", b"0123", 0, mask=b"", lanes=b"\x04\x04\x04\x04", answer=b"y", note="disabling every bank asks, and a yes goes on")
banks("prompt_no", b"0123", 0, mask=b"", lanes=b"\x04\x04\x04\x04", answer=b"N", note="an answer of N cancels with a message and gives 0")
banks("prompt_small", b"0", 0, mask=b"", lanes=b"\x04\x00\x00\x00", answer=b"n", note="banks 1 to 3 with no size count as out of use, so bank 0 alone asks")
banks("no_prompt", b"23", 0, mask=b"01", lanes=b"\x04\x04\x04\x04", note="a disable that leaves a bank 1 to 3 in use does not ask")
banks("no_prompt_one", b"123", 0, mask=b"", lanes=b"\x04\x04\x04\x04", note="a mask with no bank 0 does not ask")
banks("prompt_gap", b"0", 0, mask=b"123", lanes=b"\x04\x04\x04\x04", answer=b"n", note="the banks 1 to 3 in the mask, bank 0 added: asks")
banks("prompt_bank2", b"01", 0, mask=b"3", lanes=b"\x04\x04\x04\x04", note="bank 2 in use stops the prompt")
