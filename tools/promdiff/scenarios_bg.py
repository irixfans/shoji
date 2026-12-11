"""Seeded random scenarios for package bg: functions no slice runs (0x187b8, 0x1891c, 0x189b8).

Every callee is stubbed, so each scenario runs one routine and compares its stores, calls and returns with SGI's. The routines are SGI's bytes, so the status is `identical`; the scenarios show what each one reaches."""
from fuzz import fuzz
from harness import M64

CALLEES = {0x5AC1C: (0, "b"), 0x32CBC: (1, "b"), 0x1878C: (0, "g"), 0x57844: "printf",
           0x5B30: (1, "s"), 0x4034: (0, "s"), 0x4884: (2, "s"), 0x38: (6, "s")}


def reply_stub(rng):
    """0x32560 leaves one console byte at the buffer in its second argument; a letter, so the A and B paths run."""
    reply = rng.choice(b"aAbBcCz@")     # drawn once: the stock and rebuilt runs must read the same byte

    def run(m, args):
        m.model.write(args[1], bytes([reply]))
        return 0
    return run


fuzz("bg.fn_187b8.answer_and_dispatch", 0x187B8, 24, lambda r: (r.choice((0, 1, 2, 5)), r.choice((0, 1, 2))),
     {**CALLEES, 0x32560: ("callrng", 2, reply_stub)}, noise=True, ret_bits=64,
     note="flag zero, one and two, with console replies that are letters")
fuzz("bg.fn_1891c.set_or_show_flag_a", 0x1891C, 8, lambda r: (r.getrandbits(8), r.choice((0, 1))), {0x32CBC: (1, "b"), 0x57844: "printf"}, noise=True, ret_bits=64,
     note="show, and set from a zero and a nonzero pop")
fuzz("bg.fn_189b8.set_or_show_flag_b", 0x189B8, 8, lambda r: (r.getrandbits(8), r.choice((0, 1))), {0x32CBC: (1, "b"), 0x57844: "printf"}, noise=True, ret_bits=64,
     note="show, and set from a zero and a nonzero pop")
