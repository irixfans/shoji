"""Seeded random scenarios for package ag: the memory bank tests."""
from fuzz import FZ, fuzz, mix
from harness import M64
from scenarios import in_frame, printf_view
from scenarios_aa import sprintf_stub
from scenarios_ac import bzero_stub
from scenarios_y import known_printf

LIST = FZ + 0x2000


def bank_stub(rng):
    """0x55e9c: a base and a size in the two pointers, the size often 256 MB, sometimes zero."""
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["b"] = m.state.get("b", 0) + 1
        h = mix(seed, k, 8)
        size = (0x10000000, 0x10000000, 0x4000000, 0x8000000, 0, 0x20000000)[h % 6]
        m.model.write(args[2], ((h >> 8) & 0xFFFFFF0000000).to_bytes(8, "big"))
        m.model.write(args[3], size.to_bytes(8, "big"))
        return 0
    return stub


def test_stub(rng):
    seed = rng.getrandbits(32)

    def stub(m, a):
        k = m.state["t"] = m.state.get("t", 0) + 1
        return (-1 & M64) if mix(seed, k, 4) % 5 == 0 else 0
    return stub


def sprintf_view(m, a):
    text = printf_view(m, a[1:])
    m.model.write(a[0], b"bank\0")
    return in_frame(m, (text[0],) + tuple(text[1:]))


fuzz("ag.fn_4caec.test_banks", 0x4CAEC, 120, lambda r: (r.choice((0, 2)), r.choice((0, 1)), LIST, r.choice((0, 1, 3))),
     {0x57844: ("view", 8, lambda m, a: in_frame(m, printf_view(m, a))), 0x581B4: ("view", 8, sprintf_view), 0x54E20: ("call", 1, lambda m, a: len(m.model.read(a[0], 16).split(b"\0")[0])),
      0x5566C: (2, "b"), 0x3F80: (0, "a"), 0x55E9C: ("callrng", 4, bank_stub), 0x47668: ("callrng", 5, test_stub), 0x5485C: (1, "a"),
      0x5AC1C: (0, "p", (0, 2)), 0x58438: (2, "z"), 0x46DC0: (1, "a"), 0x54ECC: (5, "z")},
     dev=lambda r, a: {0x9000000030000070 + (a[0] << 32): r.choice((180, 195, 200, 195)) * 1000000 + r.randrange(1000)},
     init=lambda r, a: [(LIST, r.choice((b"", b"3", b"146"))+ b"\0")], ret_bits=64, noise=False,
     note="each bank listed or not, the local node's bank, every size, a 256 MB bank on the clocks that need the special case, failing tests")
