"""Seeded scenarios for the CPU disable command (0x2c988) of the CPU PROM. The string library routines run as SGI's code; every other callee is a stub."""
from fuzz import FZ, fuzz
from scenarios_nw06 import seq, writer, wview

P = "printf"
ARGS = FZ + 0x4000
FLAGWORD = FZ + 0x4100
LIB = (0x47364, 0x4667C, 0x4CF50, 0x5566C, 0x54E20, 0x549DC)


def be(v, n=8):
    return (v & ((1 << (8 * n)) - 1)).to_bytes(n, "big")


def disable_init(word):
    return lambda r, a: [(ARGS + 8, be(FLAGWORD)), (FLAGWORD, be(word, 4))]


def disable(name, flags, text, popped=0x8005, node=0x8005, word=0):
    """`text` is the popped letter list; None takes the default list (bit 0 of `flags` clear)."""
    stubs = {0x32CBC: seq(1, [popped]), 0x5AC1C: seq(0, [node]), 0x2C8D8: writer(2, 1, 4, [0]), 0x2C2D4: (2, "z"), 0x2C790: (4, "z"),
             0x2C394: wview(3, 1, 8, [0]), 0x57844: P}
    if text is not None:
        stubs[0x32560] = writer(2, 1, 32, [0], text=[text])
    fuzz("ip27_monitor_h3.fn_2c988.cpu_disable_command." + name, 0x2C988, 1, lambda r, f=flags: (ARGS, f), stubs, real=LIB, ret_bits=0, init=disable_init(word),
         note="the popped letters pick CPU A, CPU B or a memory bank 0 to 7; the local node is refused unless the word it checks is set")


disable("local_refused", 1, b"a", popped=5, node=5)
disable("local_word_set", 1, b"a", popped=5, node=5, word=1)
disable("cpu_a", 1, b"a")
disable("cpu_a_upper", 3, b"A")
disable("cpu_b", 5, b"b")
disable("cpu_b_upper_temporary", 7, b"B")
disable("both_cpus", 1, b"ab")
disable("bank_only", 1, b"x5")
disable("bank_zero_and_a", 5, b"a0")
disable("bank_seven_last", 3, b"7")
disable("no_letters", 1, b"zz")
disable("empty", 1, b"")
disable("default_list", 0, None)
disable("default_list_temporary", 2, None, popped=0x1234, node=7)
disable("negative_node", 1, b"b3", popped=0x18005, node=0x18005, word=2)
