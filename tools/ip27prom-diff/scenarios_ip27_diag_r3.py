"""Scenarios for the diag routines 0x2216c, 0x2d02c, 0x2d218, 0x2d2e8, 0x2dacc and 0x537d8: the Hub link vector diagnostic, the
array self test reader and check, the link check before a self test, a wrapper and a code builder. Callees are stubs, except
the bit-field reader 0x2cc84, which runs as SGI's code on the scan buffer a stub of 0x2cce0 fills."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios_nw06 import PF, pick, scripted

RECS = FZ + 0x2000
HUB_STATUS = 0x9200000001608008      # the register the PROM reads directly when the far side is the local Hub
HUB_REV = 0x9200000001600000


def hub_reads(rng):
    """0x53954: a stand-in that stores a status word through its fourth argument. The four reads of a port status (the local and far
    side before the loop and after it) return a count (bits 15:8) that grows by a drawn step between reads; other registers return
    a random word. One call in about eight fails, at a drawn position."""
    fail_at = rng.choice((0,) * 8 + (1, 2, 3, 4, 5, 20, 50, 65, 66, 67, 68, 69, 70, 71))
    counts = [rng.choice((0, 1, 100, 250))]
    for _ in range(3):
        counts.append(min(255, counts[-1] + rng.choice((0, 0, 0, 1, 3, 6, 10))))
    zero = [rng.randrange(7) == 0 for _ in range(4)]
    junk = rng.getrandbits(8)
    key = object()

    def stub(m, args):
        k = m.state[key] = m.state.get(key, 0) + 1
        if fail_at and k == fail_at:
            return M64 - 4
        reg = args[2]
        if reg & 0xFFFF in (8, 0x8008):
            n = m.state[(key, "st")] = m.state.get((key, "st"), -1) + 1
            v = 0 if zero[min(n, 3)] else (counts[min(n, 3)] << 8) | junk
        else:
            v = (k * 0x9E3779B1) & M64
        m.model.write(args[3], struct.pack(">Q", v))
        return 0
    return stub


def write_reads(rng):
    """0x5390c, the register write in the loop: succeeds, except in about a third of the scenarios at one drawn call."""
    fail_at = rng.choice((0,) * 8 + (1, 2, 17, 31, 32, 33))
    code = rng.choice((M64, 5))
    key = object()

    def stub(m, args):
        k = m.state[key] = m.state.get(key, 0) + 1
        return code if fail_at and k == fail_at else 0
    return stub


def records(r, a):
    return [(RECS, b"".join(rand_bytes(r, 32) + bytes([r.choice((0, 1, 1, 2))]) + rand_bytes(r, 479) for _ in range(4)))]


def hub_dev(r, a):
    c = r.choice((0, 3, 100))
    d = r.choice((0, 0, 5, 6, 7, 30))
    return {HUB_STATUS: [(c << 8) | 0x42, (c + d) << 8, ((c + d) << 8) | 3] if r.randrange(4) else [0, 0, 0]}


# 0x2216c: the diagnostic, with the far side the local Hub (peer 0) or a router (peer set), either record kind, and a read or
# a write failing at any position.
fuzz("ip27_diag_r3.fn_2216c.hub_link_vector_diag", 0x2216C, 240,
     lambda r: (r.choice((0, 1, 3, 2, 0, 1)), RECS, r.randrange(4), r.choice((0, 1, 3, 7, 12, 0x8001)), r.randrange(4),
                r.choice((0, 0, 0x42, 0x1234)), r.choice((0x10, 0x200, 0x9900))),
     {0x53954: ("callrng", 4, hub_reads), 0x5390C: ("callrng", 4, write_reads), 0x2DE9C: (1, "s"), 0x569A8: (0, "s"),
      0x5AA80: (0, "s"), 0x53744: (3, "z"), 0x58AC4: (1, "s"), 0x58A40: (3, "z"), 0x537D8: (2, "s"), 0x548B0: (2, "z"), 0x57844: PF},
     init=records, dev=hub_dev, ret_bits=64, out=[(RECS, 2048)], noise=False,
     note="no rise, a rise of 6 or more on the local side or the far side, a failed read or write at each position, "
          "the two record kinds, the local Hub or a router as the far side")


def scan_fill(vals):
    """0x2cce0: fills the scan buffer (its fourth argument) with a 12-bit field at bit 114 and a status at bit 126, and returns
    `ret`, a negative number now and then."""
    def draw(r):
        w1 = (r.getrandbits(50) << 14) | (r.choice((0x600, 0x600, 0x600, 0x5FF, r.getrandbits(12))) << 2) | r.choice(vals)
        return (r.choice((0, 0, 0, 0, -1, -7)), [(3, rand_bytes(r, 8) + struct.pack(">Q", w1))])
    return scripted(5, draw, lambda m, a: ("frame", a[0], a[1], a[2], a[4]))


# 0x2d2e8: the array self test check. Every mode, every hub revision nibble, a status of 2 or not, the result right or wrong.
fuzz("ip27_diag_r3.fn_2d2e8.run_hub_abist", 0x2D2E8, 80, lambda r: (r.randrange(4), r.choice((3, 3, 2, 1, 0, 5))),
     {0x2CCE0: scan_fill((2, 2, 2, 2, 0, 1, 3)), 0x569A8: (0, "s"), 0x5AA80: (0, "s"), 0x53744: (3, "z"), 0x58A40: (3, "z"),
      0x537D8: (2, "s"), 0x548B0: (2, "z"), 0x57844: PF},
     real=(0x2CC84,), dev=lambda r, a: {HUB_REV: r.choice((0x20, 0x30, 0x10, 0x00, 0xF0, 0x25, 0x37))}, ret_bits=64, noise=False,
     note="the failed scan read, a status other than 2, an unknown revision with and without the print, the right and wrong result")

# 0x2d02c: the array self test reader. The mode other than 3 takes the stack word nobody wrote, which the noise fills.
fuzz("ip27_diag_r3.fn_2d02c.print_abist_results", 0x2D02C, 80, lambda r: (r.randrange(4), r.choice((3, 3, 2, 1, 0, 5))),
     {0x2CCE0: scan_fill((0, 1, 2, 3)), 0x57844: PF}, real=(0x2CC84,), ret_bits=64, noise=True,
     note="mode 3 and the other modes with a stale stack word, a failed scan read, every status")

# 0x2d218: the link check before a self test: link down (never out of reset or failed after), and each scan step failing.
fuzz("ip27_diag_r3.fn_2d218.wait_link_reset_for_bist", 0x2D218, 50, lambda r: (r.randrange(4),),
     {0x2DF18: (0, "b"), 0x2DAB8: (0, "b"), 0x2CED0: (5, "g"), 0x2CE60: (3, "g"), 0x57844: PF}, ret_bits=64, noise=False,
     note="the link down with and without the reset bit, each of the three scan steps failing, all passing")

# 0x2dacc: runs the local link diagnostic with mode 1.
fuzz("ip27_diag_r3.fn_2dacc.local_link_diag_quiet", 0x2DACC, 6, lambda r: (), {0x50340: (1, "a")}, ret_bits=64, noise=True,
     note="the mode handed on and the result returned")

# 0x537d8: (class << 16, as a 32-bit shift) | code.
fuzz("ip27_diag_r3.fn_537d8.make_diag_code", 0x537D8, 30,
     lambda r: (r.choice((0, 0, 1, 0x7FFF, 0x8000, 0xFFFF, 0x1_0000, 0xFFFF_FFFF, r.getrandbits(64))), r.choice((0, 150, 206, r.getrandbits(64)))),
     {}, ret_bits=64, noise=False, note="a class with bit 15 set (the shift reaches the sign), wider than 16 bits, and a wide code")
