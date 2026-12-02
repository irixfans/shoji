"""Scenarios for the diag routines 0x2dee0, 0x53744, 0x588e0 and 0x58a40: the entries behind the access error table, the Hub
failure line, the failure LED blinker and the failure and result lines. Callees are stubs; the string copy and compare are
modelled in Python so the buffers they fill are seen through the calls that read them."""
import struct

from fuzz import FZ
from harness import M64, Scenario, Stub
from scenarios import GP, add, clock
from scenarios_ip27_diag_r4 import code_maker, stub

ENTRY_SP = 0xFFFFFFFF80F00000 - 0x1000
RETURN = 0xFFFFFFFFBFCFFFF0                     # the harness's return address: where 0x2de9c would have saved it
LED_REG = 0x9200000001400150


def cbytes(m, addr, limit=64):
    out = b""
    while len(out) < limit:
        c = m.model.read(addr + len(out), 1)
        if c == b"\0":
            break
        out += c
    return out


def copy_string(m, a):
    """0x3da24: up to a[2] bytes of the string at a[1] to a[0], stopping after the zero; gives the destination."""
    for i in range(a[2]):
        c = m.model.read(a[1] + i, 1)
        m.model.write(a[0] + i, c)
        if c == b"\0":
            break
    return a[0]


def compare3(m, a):
    """0x3726c: the first difference of at most a[2] bytes of two strings."""
    for i in range(a[2]):
        x, y = m.model.read(a[0] + i, 1)[0], m.model.read(a[1] + i, 1)[0]
        if x != y:
            return (x - y) & M64
        if x == 0:
            break
    return 0


def printf_text(m, a):
    """A printf stub's view: the format text with each %s read through and each %d as 32 bits."""
    fmt = cbytes(m, a[0], 256).decode("latin-1")
    out, k, i = [fmt], 1, 0
    while i < len(fmt):
        if fmt[i] == "%":
            j = i + 1
            while fmt[j] in "-0123456789":
                j += 1
            if fmt[j] == "s":
                out.append(cbytes(m, a[k]).decode("latin-1"))
            else:
                out.append(a[k] & 0xFFFFFFFF)
            k += 1
            i = j
        i += 1
    return tuple(out)


def copy_stub():
    return 0x3DA24, Stub(copy_string, 3, "fn_3da24", lambda m, a: (cbytes(m, a[1], a[2]).decode("latin-1"), a[2]))


def compare_stub():
    return 0x3726C, Stub(compare3, 3, "fn_3726c", lambda m, a: (cbytes(m, a[0], 3).decode("latin-1"), cbytes(m, a[1], 3).decode("latin-1"), a[2]))


def printf_stub(ret=7):
    return 0x57844, Stub(ret, 4, "fn_57844", printf_text)


NAME, TEXT = FZ + 0x100, FZ + 0x200


def strings(name, text=b""):
    return [(NAME, name + b"\0" * 8), (TEXT, text + b"\0" * 8)]


# 0x2dee0: each entry of the table, entered with the frame 0x2de9c would have made, in the state its caller leaves a1. SGI's entry
# jumps into 0x2de9c's tail, which calls 0x537d8; the rebuild hands the Rust 0x2de9c an error of the same case. A stub for 0x2de9c
# that logs the call 0x537d8 would get stands for it, with the table written out here.
CODES = {0: 0, -1: 202, -2: 201, -3: 201, -4: 150, -5: 150, -6: 203, -7: 200, -8: 204, -9: 200}


def code_of(err):
    return CODES.get(((err + 2**31) & 0xFFFFFFFF) - 2**31, 151)


for k, (a1, code) in enumerate(((0, 0), (0, 202), (0, 201), (0, 150), (0, 203), (0, 204), (200, 200))):
    add(Scenario("ip27_diag_r5.fn_2dee0.access_error_code_cases_entry_%d" % k, 0x2DEE0, regs={"gp": GP, "a1": a1}, entry=0x2DEE0 + 8 * k,
                 stubs={0x537D8: Stub(code_maker, 2, "fn_537d8"),
                        0x2DE9C: Stub(lambda m, a: code_maker(m, (0, code_of(a[0]))), 1, "fn_537d8", lambda m, a: (0, code_of(a[0])))},
                 init=[(ENTRY_SP, struct.pack(">Q", RETURN))], ret_bits=64,
                 note="each stub of the table gives 0x537d8 its case's code"))

# 0x53744: written only for a name that starts with "hub"; the slot and processor are 32-bit numbers.
for label, name, slot, cpu in (("hub_name", b"hubtest", 5, 1), ("hub_long_name", b"hub-long-name-over-fourteen", 0x1_0000_0003, 0xFFFFFFFE),
                               ("hub_exactly_three", b"hub", 0, 0), ("upper_case", b"HUBTEST", 5, 1), ("short_prefix", b"hu", 5, 1),
                               ("other_name", b"router_x", 5, 1), ("empty_name", b"", 1, 2), ("later_hub", b"xhub", 3, 3)):
    add(Scenario("ip27_diag_r5.fn_53744.print_hub_diag_failure_" + label, 0x53744, args=(NAME, slot, cpu), regs={"gp": GP}, ram=[(FZ, FZ + 0x1000)],
                 init=strings(name), stubs=dict([copy_stub(), compare_stub(), printf_stub()]), ret_bits=64,
                 note="the name copied and cut at 14 bytes, the prefix test, the 32-bit slot and processor"))

# 0x588e0: the LED register, the blink loop and its exits.
LED_VALUES = {"ones": 0xFFFFFFFFFFFFFFFF, "clear": 0x0, "bit21": 0x200000}


def led(label, code, flags, cpu, before, back, again=0x1234, link=((1,), (3,)), stop_after=0, budget=200000, note=""):
    def settle(m, a):
        """The LED write that ends a blink that would not stop on its own."""
        if m.model.calls.get(0x5AB14, 0) + 1 >= stop_after:
            m.stopped = m.done = True
            m.mu.emu_stop()
        return 0
    st = dict([stub(0x5AA80, [cpu], 0), stub(0x569A8, [0x37], 0), stub(0x3BC04, 0, 2), stub(0x39070, list(link[0]), 0), stub(0x39048, list(link[1]), 0),
               stub(0x5340, [0x55], 3), stub(0x38FE0, [0x66], 0)])
    st[0x5AD4C] = Stub(clock(100000), 0, "fn_5ad4c")
    st[0x5AB14] = Stub(settle if stop_after else 0, 1, "fn_5ab14")
    add(Scenario("ip27_diag_r5.fn_588e0.show_failure_leds_" + label, 0x588E0, args=(code, flags), regs={"gp": GP}, stubs=st, ret_bits=64, budget=budget,
                 dev={LED_REG: [before, back, again]}, note=note or "the processor's bit, bit 21, the blink loop's exit and the flags' tail"))


led("cpu0_set_21_blink_then_exit", 0xAB, 0, 0, LED_VALUES["ones"], LED_VALUES["clear"], link=((0, 1, 1), (2, 3)))
led("cpu1_bit21_already_set_return", 0xAB, 2, 1, LED_VALUES["ones"], LED_VALUES["bit21"])
led("cpu1_report_and_return", 0x5, 3, 1, LED_VALUES["clear"], LED_VALUES["clear"])
led("cpu0_report_and_disable", 0x5, 1, 0, LED_VALUES["bit21"], LED_VALUES["bit21"])
led("disable_only", 0x5, 0, 1, LED_VALUES["ones"], LED_VALUES["bit21"])
led("link_up_wrong_state", 0x1_8000_0001, 2, 0, LED_VALUES["ones"], LED_VALUES["clear"], link=((1, 1, 1), (0, 5, 3)))
led("high_code_sign_extends", 0x1_8000_0001, 6, 1, LED_VALUES["ones"], LED_VALUES["clear"], link=((0,), (0,)), stop_after=4,
    note="a code whose xor sets bit 31 is sign-extended into the next LED value")
led("blink_forever", 0x40, 4, 0, LED_VALUES["clear"], LED_VALUES["clear"], link=((1,), (3,)), stop_after=3,
    note="flag 4 never asks the link check; the loop is ended by the scenario after three LED writes")
led("blink_forever_report", 0x40, 5, 1, LED_VALUES["clear"], LED_VALUES["bit21"], link=((1,), (3,)), stop_after=2)

# 0x58a40: the failure line with the raw name and text, then the result line with both cut.
for label, name, code, text in (("short", b"bist", 5, b"link down"), ("long_name", b"a-name-longer-than-fourteen", 152, b"short"),
                                ("long_text", b"memtest", 0xC9, b"a text of well over twenty-six bytes long"), ("empty", b"", 0, b""),
                                ("negative_code", b"dma", M64 - 2, b"x" * 26), ("wide_code", b"hub", 0x1_0000_0096, b"y" * 27)):
    add(Scenario("ip27_diag_r5.fn_58a40.report_diag_failure_" + label, 0x58A40, args=(NAME, code, TEXT), regs={"gp": GP}, ram=[(FZ, FZ + 0x1000)],
                 init=strings(name, text), stubs=dict([copy_stub(), printf_stub(11)]), ret_bits=64,
                 note="the name cut at 14 bytes, the text at 26, the code as a 32-bit number, and the second printer's result"))
