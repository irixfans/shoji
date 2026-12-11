"""Package ip27-monitor-h7: the POD monitor loop (0x3866c).

Every callee is a stub; the string and line routines it uses on the typed line (find, splice, copy, length) run as small Python models, so each scenario follows
a line through its edits to the parser. A scripted line reader gives the typed lines and ends the run at the call after the last one, which is the next prompt.
Code 0xfc without the debug record reads address 0x20 through the zero register, which the harness does not model, so no scenario takes it. The texts the line edits look for come from SGI's data through the gp slots at run time: nothing of SGI's is written here.

The loop is Rust (package ip27-monitor-h8), so the views fold frame addresses: its frame differs from SGI's apart from the three words read unwritten."""
import struct

from fuzz import ENTRY_SP, FZ
from harness import M64, Scenario, Stub
from scenarios import GP, NODE_RAM, NODE_WIN, add, in_frame
from scenarios_nw06 import run_index

FRAME = ENTRY_SP - 2320          # the loop's stack pointer: SGI's frame is 2,320 bytes
NODE, CPU, SLOT = 2, 1, 5
REC_BASE = NODE_RAM + (NODE << 32)
REC_INFO = REC_BASE + 0x2000     # the node's processor table: base at +0x88, stride at +0xa8
REC = REC_BASE + 0x3000          # this processor's record, at base + CPU * stride
LAUNCH = FZ + 0x1000             # what the record's +0x20 word points at
HOME_DELTA = 0xF0


def be(v, n=8):
    return (v & ((1 << (8 * n)) - 1)).to_bytes(n, "big")


def gp_word(m, slot):
    return int.from_bytes(m.model.read(GP + slot, 8), "big")


def cstr(m, a):
    out = b""
    while True:
        c = bytes(m.model.read(a + len(out), 1))
        if c == b"\0":
            return out
        out += c


def strlen(m, a):
    return len(cstr(m, a[0]))


def find_text(m, a):
    at = cstr(m, a[0]).find(cstr(m, a[1]))
    return 0 if at < 0 else a[0] + at


def find_char(m, a):
    at = cstr(m, a[0]).find(bytes([a[1] & 0xFF]))
    return 0 if at < 0 else a[0] + at


def splice(m, a):
    dst, at, n, src = a[0], a[1] & 0xFFFFFFFF, a[2] & 0xFFFFFFFF, a[3]
    s = cstr(m, dst)
    m.model.write(dst, s[:at] + cstr(m, src) + s[at + n:] + b"\0")
    return 0


def copy(m, a):
    m.model.write(a[0], cstr(m, a[1]) + b"\0")
    return a[0]


def fmt(m, a):
    m.model.write(a[0], b"<%x>" % (a[1] & 0xFFFF))
    return a[0]


def fmt_view(m, a):
    """The format text and the arguments it consumes. `%C` takes none: SGI's code passes two arguments to the slot prefix's three conversions."""
    text = cstr(m, a[0])
    n = text.replace(b"%%", b"").count(b"%") - text.count(b"%C")
    return in_frame(m, (text.decode("latin-1"),) + tuple(a[1:1 + n]))


def text_view(m, a):
    return (cstr(m, a[0]).decode("latin-1"),) + tuple(a[1:])


def env_lookup(vals):
    """0x58b60: the variable's value from `vals` (key: the name's text), else -1."""
    def f(m, a):
        v = vals.get(cstr(m, a[1]))
        if v is None:
            return -1 & M64
        m.model.write(a[2], v + b"\0")
        return 0
    return f


def run_view(m, a):
    """What the parser is handed: the line, the width, whether the list's base is a frame address, and the debug record's bytes."""
    dbg = bytes(m.model.read(int.from_bytes(m.model.read(a[0] + 8, 8), "big"), 40))
    base = int.from_bytes(m.model.read(a[0], 8), "big")
    return (cstr(m, a[1]).decode("latin-1"), a[2] & M64, "frame" if in_frame(m, (base,))[0] == "frame" else base, dbg[:8] + dbg[12:16] + dbg[16:24], dbg[24:40])


def reader(texts):
    """0x37f90: call k stores texts[k] (a function of the machine, so it can use SGI's token texts) and answers 1, or 0 for an empty text; the call after the last ends the run."""
    def fac():
        st = [None, 0]

        def f(m, a):
            k = run_index(m, st)
            if k >= len(texts):
                m.stopped = m.done = True
                m.mu.emu_stop()
                return 0
            t = texts[k](m) if callable(texts[k]) else texts[k]
            m.model.write(a[0], t + b"\0")
            return 1 if t else 0
        return f
    return fac()


def tok(slot):
    return lambda m: cstr(m, gp_word(m, -31216) + slot)


BANG, LAST = tok(0x2d84), tok(0x2d88)


def scenario(name, args, texts, f0=0, launch=0, env=None, fp3_home=False, errors=0, reach=(), note="", parse=0, prefix="ip27_monitor_h7"):
    home = lambda m, a: gp_word(m, -31176) + HOME_DELTA if fp3_home else 0
    stubs = {
        0x5AB14: Stub(0, 1, "set_led"), 0x3F80: Stub(f0, 0, "get_f0"), 0x3F74: Stub(0, 1, "set_f0"),
        0x5AC1C: Stub(NODE, 0, "node_number"), 0x5AA80: Stub(CPU, 0, "cpu_number"), 0x569A8: Stub(SLOT, 0, "slot_nibble"),
        0x57894: Stub(0, 5, "console_select", in_frame), 0x58B30: Stub(home, 1, "set_fp3_if_nonzero"), 0x54D8: Stub(0, 1, "dump_parked_regs", in_frame),
        0x381B8: Stub(0, 1, "debug_register_setup", in_frame), 0x57844: Stub(0, 8, "console_printf", fmt_view),
        0x38148: Stub(0, 1, "diagnostic_code_known"), 0x3812C: Stub(0, 0, "wait_object"), 0x3810C: Stub(0x1234, 0, "read_fp3_pointer_word"),
        0x37FE0: Stub(errors, 2, "count_errors"), 0x54E20: Stub(strlen, 1, "string_length", in_frame), 0x37FB0: Stub(0, 1, "write_console_string", text_view),
        0x37F90: Stub(reader(texts), 2, "read_console_line", in_frame), 0x37EF0: Stub(splice, 4, "splice_string", in_frame),
        0x41E5C: Stub(find_text, 2, "find_text", in_frame), 0x5566C: Stub(find_char, 2, "find_char", in_frame), 0x4CF50: Stub(copy, 2, "copy_cstr", in_frame),
        0x58B60: Stub(env_lookup(env or {}), 5, "env_lookup", in_frame), 0x581B4: Stub(fmt, 8, "format_string", lambda m, a: in_frame(m, a[:1]) + fmt_view(m, a[1:])),
        0x37E54: Stub(parse, 3, "parse_and_run_command", run_view), 0x385B4: Stub(0, 2, "run_node_analysis"), 0x381F0: Stub(0, 1, "print_node_fault_header"),
    }
    init = [(FRAME + 0x150, be(0x1111111111111111)), (FRAME + 0x160, be(0x2222222222222222)), (FRAME + 0x320, be(0x30303030, 4)),
            (REC_INFO + 0x88, be(REC - CPU * 0x100)), (REC_INFO + 0xA8, be(0x100)), (REC + 0x20, be(launch))]
    if launch:
        init.append((launch, be(0)))
    add(Scenario(prefix + ".fn_3866c.pod_monitor_loop." + name, 0x3866C, args=args, ram=[(FZ, FZ + 0x10000)] + NODE_WIN, init=init, regs={"gp": GP}, ret_bits=0,
                 stubs=stubs, out=[(launch, 2)] if launch else [], reach=reach, note=note, budget=400000))


DEBUG = 0x800 | 0x40000          # the status word of a processor with the node record and the debug trap enabled
LINES = [b"go", b"", b"x y"]
# The stop reports: an ordinary code, a code that prints the exception line, and the codes that run no report.
scenario("code_0x20", (3, 0x20, 0x55AA, 0x77), LINES, reach=(("CALL", "wait_object"),), note="an ordinary code: the stop is reported with the node prefix and the loop reads lines; an empty line prompts again")
scenario("code_0xf9", (3, 0xF9, 0x55AA, 0x77), LINES, fp3_home=True, errors=1, note="a code in the exception range prints the register line; the processor is at home, so no node prefix; the prompt shows the error count")
scenario("code_0xfd", (0, 0xFD, 0x55AA, 0x77), LINES, note="the codes 0xfd, 0, 0xd1 and 0xd2 print no stop text and select the other console spec")
scenario("code_0", (7, 0, 0x55AA, 0x77), [b"a"], fp3_home=True, note="code 0 shows nothing, with the processor at home")
scenario("code_0xd1", (3, 0xD1, 0x55AA, 0x77), LINES, reach=(("CALL", "run_node_analysis"),), note="0xd1 runs the node analysis before the report")
scenario("code_0xd2", (3, 0xD2, 0x55AA, 0x77), LINES, reach=(("CALL", "print_node_fault_header"),), note="0xd2 prints the fault header")
# A node record whose launch word is set: code 0xfc skips the report and the prompt; any other code reports and then stores through the launch address.
scenario("debug_0xfc_idle", (3, 0xFC, 0x55AA, 0x77), LINES, f0=DEBUG, note="debug on, record launch word zero: reported like any code")
scenario("debug_0xfc_launched", (3, 0xFC, 0x55AA, 0x77), LINES, f0=DEBUG, launch=LAUNCH, reach=(("CALL", "debug_register_setup"),), note="debug on and a launch word: no report, no prompt, the launch handshake stores, lines still run")
scenario("debug_0x20_launched", (3, 0x20, 0x55AA, 0x77), LINES, f0=DEBUG, launch=LAUNCH, note="debug on, another code with a launch word: reported, then the handshake stores")
# Line editing: a repeat, a repeat of the last word, a substitution, a variable, and the edits that do not fit or find nothing.
scenario("repeat_and_last_word", (3, 0x20, 0x55AA, 0x77), [b"one two", lambda m: BANG(m) + b" x", lambda m: b"y " + LAST(m)], reach=(("CALL", "splice_string"),), note="the bang text takes the previous line, the last-word text its last word; the changed line is shown")
scenario("substitute", (3, 0x20, 0x55AA, 0x77), [b"one two", b"^one^1", b"^zz^2", b"^x"], reach=(("CALL", "splice_string"),), note="^old^new rewrites the previous line; an unknown old text and a missing second mark change nothing")
scenario("variable", (3, 0x20, 0x55AA, 0x77), [b"echo `a` `b` `c", b"`a`"], env={b"a": b"AAA", b"b": b"B" * 200}, reach=(("CALL", "env_lookup"),), note="a backquoted name is looked up; a failed or too long value becomes empty; an unclosed quote stays")
scenario("too_long", (3, 0x20, 0x55AA, 0x77), [b"w" * 100, lambda m: BANG(m) + BANG(m) + b"z"], note="a repeat that would not fit in 192 bytes is left alone")
