"""Seeded random scenarios for package y: the start-up sequence at 0x514c4, every callee stubbed."""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64
from scenarios import in_frame, printf_view

POOL = 0xC00000001FC5DFE8
# Format offsets (from the pool) whose call passes arguments; the other calls leave the argument registers as the
# preceding code left them, which the stubs do not model, so only the format is compared there.
PASSED = {6528: 2, 6576: 2, 6608: 2, 6712: 4, 6760: 2, 6784: 2, 6824: 1, 6864: 2, 6976: 2, 7032: 1, 7104: 2, 7152: 2, 7272: 2,
          7352: 2, 7544: 1, 7664: 2, 7712: 1, 7776: 1, 7960: 2, 8016: 2, 8216: 2, 8320: 2, 8456: 1, 8776: 2, 8992: 1, 9032: 1,
          9120: 1, 3080: 3, 3144: 1, 144: 1, 216: 2, 264: 3, 320: 3, 1192: 1, 1224: 2, 27408: 2, 27496: 1, 28064: 1, 12496: 3, 12592: 3, 12704: 4, 12848: 4, 9744: 1, 9816: 3, 760: 3, 808: 1}


def known_printf(m, args):
    text = printf_view(m, args)[0]
    return in_frame(m, (text,) + tuple(args[1:1 + PASSED.get(args[0] - POOL, 0)]))

DISC0 = 0xA800000001B00000
DISC1 = DISC0 + (2 << 32)
RECP = FZ + 0x1000
WIN = [(FZ, FZ + 0x10000), (DISC0, DISC0 + 0x4000), (DISC1, DISC1 + 0x4000)]


def init(r, a):
    out = [(RECP, rand_bytes(r, 256))]
    for base in (DISC0, DISC1):
        out.append((base, rand_bytes(r, 2048)))
        out.append((base + 8, struct.pack(">I", r.choice((0, 1, 2, 3, 4)))))
        out.append((base + 24, struct.pack(">I", r.choice((0, 1, 2))) + struct.pack(">I", r.choice((0, 1, 2)))))
        out.append((base + 48, struct.pack(">h", r.choice((-1, 0, 1, 2)))))
        for i in range(4):
            out.append((base + 32 + 512 * i, bytes([r.choice((1, 1, 1, 2, 0))])))
            out.append((base + 34 + 512 * i, struct.pack(">h", r.choice((0, 0x10, 0x20, 0x7ff0)))))
    return out


def out_stub(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["n"] = m.state.get("n", 0) + 1
        h = mix(seed, k, 8)
        m.model.write(args[3], h.to_bytes(8, "big"))
        return (-1 & M64) if h % 5 == 0 else 0
    return stub


def three_stub(rng):
    seed = rng.getrandbits(32)

    def stub(m, args):
        k = m.state["m"] = m.state.get("m", 0) + 1
        h = mix(seed, k, 8)
        m.model.write(args[1], (h & 0xFFFF).to_bytes(2, "big"))
        m.model.write(args[2], ((h >> 16) & 0xFFFFFFFF).to_bytes(4, "big"))
        m.model.write(args[3], ((h >> 8) & 0xFFFF).to_bytes(2, "big"))
        return (-1 & M64) if h % 4 == 0 else 0
    return stub


Z1, Z2, Z3 = (1, "z"), (2, "z"), (3, "z")
CALLEES = {
    0x585A8: (0, "b"), 0x3F80: (0, "a"), 0x3F74: Z1, 0x57384: Z1, 0x5862C: (0, "z"), 0x5571C: Z1, 0x556D8: Z1,
    0x569CC: ("view", 8, known_printf), 0x57844: ("view", 8, known_printf), 0x5A1C: (0, "z"), 0x513B0: (1, "g"), 0x54ECC: Z3, 0x55918: Z1, 0x3AAC: (0, "z"),
    0x5AC1C: (0, "p", (0, 0, 0, 2)), 0x512D8: Z1, 0x51244: Z1, 0x51228: Z1, 0x549DC: Z3, 0x5AA80: (0, "s"), 0x511D4: Z2,
    0x50FF8: (2, "q", (RECP, RECP, 0)), 0x569A8: (0, "a"), 0x588E0: Z2, 0x50FC0: (1, "b"), 0x50D6C: Z2, 0x50A28: Z1, 0x50AD4: Z2,
    0x50910: Z1, 0x58B60: (5, "g"), 0x507F4: (2, "g"), 0x504F4: (1, "b"), 0x50340: (1, "s"), 0x50320: (2, "p", (0, RECP)),
    0x4FE4C: (2, "b"), 0x4FD54: Z2, 0x4F770: (3, "g"), 0x4F414: Z1, 0x4F118: Z1, 0x4010: (0, "s"), 0x4F0D0: (1, "g"),
    0x55590: (1, "g"), 0x4EFCC: Z2, 0x4EE80: (2, "g"), 0x581B4: Z3, 0x55104: (4, "z"), 0x57474: Z1, 0x4ED34: (2, "g"),
    0x4ECB0: Z3, 0x4EC64: Z2, 0x56548: (0, "b"), 0x5340: Z3, 0x4EBB8: Z1, 0x4E888: Z3, 0x4DEF0: (2, "g"), 0x57AFC: (3, "w"),
    0x4DD10: (1, "g"), 0x4D8A8: (0, "g"), 0x5A7A0: ("callrng", 4, out_stub), 0x5A854: (4, "z"), 0x4D6A4: (0, "g"), 0x59A0: (0, "z"),
    0x356C: (0, "z"), 0x34EC: (0, "z"), 0x3470: (0, "z"), 0x4D3BC: (0, "g"), 0x54E84: (0, "z"), 0x45BC: Z1, 0x4D320: Z1,
    0x4004: Z1, 0x58438: Z2, 0x3FEC: (0, "s"), 0x3FE0: Z1, 0x4D28C: Z3, 0x5A98: Z1, 0x4CFA8: Z1, 0x4CF50: Z2, 0x4CAEC: (4, "g"),
    0x5566C: (2, "b"), 0x54D88: Z2, 0x4C980: Z1, 0x4C81C: Z2, 0x4C61C: Z1, 0x4BCCC: Z2, 0x4BCC4: Z1, 0x4B778: Z1,
    0x4B70C: (1, "g"), 0x4B5FC: Z1, 0x4B438: (1, "g"), 0x4B33C: Z1, 0x4B1E8: Z1, 0x5AE34: (0, "a"), 0x5AE40: Z1,
    0x4AFD0: Z1, 0x4AF78: Z1, 0x4ADD4: Z1, 0x4ABB8: Z2, 0x4AA70: (1, "g"), 0x4A90C: Z2, 0x4A82C: Z1, 0x4A5E0: (2, "g"),
    0x4A308: (2, "g"), 0x4A008: (0, "z"), 0x49BC4: (0, "s"), 0x49A20: Z2, 0x4966C: Z1, 0x49634: (0, "z"), 0x492D0: Z2,
    0x491E8: Z2, 0x48B08: Z1, 0x4899C: Z1, 0x48634: Z1, 0x484C0: Z1, 0x482F0: (0, "z"), 0x58B30: (1, "p", (0, 0xC00000001FC74DB8)),
    0x47C9C: Z3, 0x4791C: (2, "b"), 0x478D0: (0, "g"), 0x479F8: ("callrng", 4, three_stub), 0x4793C: Z1, 0x548FC: (0, "z"),
    0x4D61C: (1, "p", (0, 1, 1, 1)), 0x5AD88: Z1, 0x10: (0, "z"),
}

fuzz("y.fn_514c4.startup_sequence", 0x514C4, 400, lambda r: (r.choice((0, 1, 2)), r.choice((0, 1, 2, 3))), CALLEES, ram=WIN,
     init=init, ret_bits=0, budget=600000, noise=False,
     note="every step on and off: the master and the option bits drawn at each test, each failing step, both nodes' blocks")
