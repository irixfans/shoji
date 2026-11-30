"""Scenarios for the diag routines 0x1d2ac, 0x2dab8 and 0x21828: the remote scratch register test, the link-in-reset bit and
the router link vector diagnostic. Every callee is stubbed, so each scenario runs one routine on SGI's bytes and on the rebuild."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64, Scenario
from scenarios import GP, add
from scenarios_w import catcher

NI = 0x9200000001600000
RECS = FZ + 0x2000
LOCAL_PORT_ERROR = 0x9200000001608008


# 0x2dab8: bit 28 of the network-interface status.
for v in (0, 1 << 28, 0xFFFFFFFFEFFFFFFF, 0xFFFFFFFFFFFFFFFF, 0x0000000010000000 | (1 << 63)):
    add(Scenario("ip27_diag_1.fn_2dab8.link_in_reset_%x" % v, 0x2DAB8, regs={"gp": GP}, dev={NI: v}, ret_bits=64,
                 note="bit 28 of the status doubleword, shifted arithmetically and masked"))


# 0x1d2ac: two write and read-back tests of a remote scratch register.
def scratch_reads(r, a):
    addr = (a[0] << 32) + 0x9200000001A10000 + 56
    junk = r.getrandbits(48) << 16
    first = r.choice((0x5555, 0x5555, 0x5555, 0x5554, 0xAAAA, 0))
    second = r.choice((0xAAAA, 0xAAAA, 0xAAAA, 0xAAAB, 0x5555, 0))
    return {addr: [first | (junk if r.randrange(2) else 0), second | (junk if r.randrange(2) else 0)]}


fuzz("ip27_diag_1.fn_1d2ac.test_remote_access", 0x1D2AC, 40, lambda r: (r.choice((0, 1, 2, 5, 17, 255)),),
     {0x5AEE4: ("callrng", 2, catcher), 0x5AF4C: (1, "z"), 0x57844: "printf"}, dev=scratch_reads, ret_bits=64, noise=False,
     note="a fault, each readback right and wrong, the high bits of the doubleword set")


# 0x21828: the router link vector diagnostic. 0x53954 reads a router register through a stand-in that follows the port
# word, then a status word whose error count (bits 15:8) grows by a scripted step on each read of the same register.
def router_reads(rng):
    seed = rng.getrandbits(32)
    fail_at = rng.choice((0,) * 10 + (1, 2, 3, 4, 30, 67, 68, 69, 70))
    errs = [rng.choice((M64, 5, 7)) if k + 1 == fail_at else 0 for k in range(120)]
    port_word = rng.getrandbits(64)
    steps = [rng.choice((0, 0, 1, 5, 6, 7, 30, 250)) for _ in range(40)]
    base = rng.choice((0, 1, 2, 100, 250))
    zero = [rng.randrange(8) == 0 for _ in range(40)]
    junk = rng.getrandbits(8)

    key = object()

    def stub(m, args):
        k = m.state[key] = m.state.get(key, 0) + 1
        if errs[min(k, len(errs)) - 1]:
            return errs[min(k, len(errs)) - 1]
        reg = args[2]
        if reg == 0:
            v = port_word
        elif reg == 32:
            v = (seed * 7 + k) & M64
        else:
            n = m.state[(key, reg)] = m.state.get((key, reg), -1) + 1
            c = min(255, base + sum(steps[(reg * 3 + i) % len(steps)] for i in range(n)))
            v = 0 if zero[n % len(zero)] else (c << 8) | junk
        m.model.write(args[3], struct.pack(">Q", v))
        return 0
    return stub


def router_recs(r, a):
    return [(RECS, b"".join(rand_bytes(r, 32) + bytes([r.choice((0, 1, 1, 2))]) + rand_bytes(r, 479) for _ in range(4)))]


def router_dev(r, a):
    c = r.choice((0, 3, 100))
    d = r.choice((0, 0, 5, 6, 7, 30))
    return {LOCAL_PORT_ERROR: [(c << 8) | 0x42, ((c + d) << 8) | 0x42, (c << 8)] if r.randrange(5) else [0, 0, 0]}


fuzz("ip27_diag_1.fn_21828.router_link_vector_diag", 0x21828, 200,
     lambda r: (r.choice((0, 1, 3, 2, 0, 1)), RECS, r.randrange(4), r.choice((0, 1, 3, 7, 12, 0x8001)), r.randrange(4),
                r.choice((0, 0, 0x42, 0x1234)), r.choice((0x10, 0x200, 0x9900))),
     {0x53954: ("callrng", 4, router_reads), 0x2DE9C: (1, "s"), 0x58AC4: (1, "s"), 0x537D8: (2, "s"), 0x58A40: (3, "z"),
      0x548B0: (2, "z")},
     init=router_recs, dev=router_dev, ret_bits=64, out=[(RECS, 2048)], noise=False,
     note="no step, a step of 6 or more in the port's count, in the peer's count, a read failing at each position, "
          "the local peer, the two record kinds, the flags of the same record and of another")
