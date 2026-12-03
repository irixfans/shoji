"""Scenarios for 0x16728, 0x2c394, 0x2cb8c, 0x2cce0, 0x2d168 and 0x43530: the memory configuration command, the memory disable
variables, the scan engine's ready wait and chain read, the logic self test results and the crossbar port credits. Callees are
stubs; the bit-field reader 0x2cc84 runs as SGI's code on the scan buffer a stub fills."""
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import M64
from scenarios import cstr
from scenarios_bc import strchr_stub
from scenarios_nw06 import scripted

WIN = 0xC000_0000_1FC0_0000
ACC = 0x2CCE0
SCAN = WIN + ACC
NEG = (M64 - 4) & M64
LIST = FZ + 0x2000
DIGITS = "01234567"


# ---- 0x2cb8c: the status read repeats until bit 0 is set, or fails ----
def status_stub(rets, bits):
    """The access routine answers `rets` in order and stores `bits` in the buffer, the last of each again after that."""
    seen = [0]

    def draw(r):
        i = min(seen[0], len(rets) - 1), min(seen[0], len(bits) - 1)
        seen[0] += 1
        return rets[i[0]], [(1, struct.pack(">Q", bits[i[1]]))]
    return scripted(3, draw, lambda m, a: (a[0], a[2]))


CASES = (([0], [1]), ([0], [3 | 1 << 40]), ([0, 0, 0, 0], [0, 2, 4, 1]), ([NEG], [1]), ([0, 0, NEG], [0, 0, 1]), ([0, NEG], [M64 & ~1]),
         ([0] * 9, [0] * 8 + [0x8000_0001]))
for k, (rets, bits) in enumerate(CASES):
    fuzz("ip27_memory_h1.fn_2cb8c.wait_scan_ready.case%d" % k, 0x2CB8C, 1, lambda r: (SCAN, r.getrandbits(8)),
         {ACC: status_stub(rets, bits)}, noise=False,
         note="ready at once, after a few reads, a failed read first or later, bit 0 clear in a word of other bits")


# ---- 0x2cce0: the chain read, a doubleword at a time, last word first, each reversed ----
REV = ("call", 1, lambda m, a: (a[0] ^ 0x5A5A_1234_8765_A5A5) & M64)


def chain_view(m, a):
    word = int.from_bytes(bytes(m.model.read(a[1], 8)), "big") if a[0] in (2, 5) else None
    return (a[0], word, a[2])


PEER = 0x2CC84        # an address for the access routine that is not the function under test
PEER_PTR = WIN + PEER


def chain_stubs(fail_at, tag):
    """The wait and the access routine share one call count, so a scenario fails at a chosen call; operation 1 hands back a word."""
    key = object()

    def count(m):
        k = m.state[key] = m.state.get(key, 0) + 1
        return k

    def wait(m, a):
        return NEG if count(m) == fail_at else 0

    def acc(m, a):
        k = count(m)
        if k == fail_at:
            return NEG
        if a[0] == 1:
            m.model.write(a[1], struct.pack(">Q", mix(tag, k, 8)))
        return 0
    return {0x2CB8C: ("callrng", 2, lambda r: wait), PEER: ("callrngview", 3, lambda r: acc, chain_view), 0x2CBE8: REV}


BUF = FZ + 0x100
for bits in (0, 1, 63, 64, 65, 110, 127, 128, 130, 191, 192, 195, 0xFFFF_FFFF_FFFF_FFF0, 0x1_0000_0041):
    fuzz("ip27_memory_h1.fn_2cce0.read_scan_chain.bits%x" % (bits & 0xFFFFFFFFF), 0x2CCE0, 1,
         lambda r, b=bits: (PEER_PTR, r.getrandbits(8), r.choice((1, 2, 3)), BUF, b), chain_stubs(0, bits & 0xFFFFFFFF),
         init=lambda r, a: [(BUF + 8 * i, bytes([0xA5]) * 8) for i in range(5)], out=[(BUF, 40)], noise=False,
         note="word counts from none to four, a partial last word, a count past 32 bits, a chain number from 1 to 3")
for fail in range(1, 8):
    fuzz("ip27_memory_h1.fn_2cce0.read_scan_chain.fail%d" % fail, 0x2CCE0, 1,
         lambda r: (PEER_PTR, r.getrandbits(8), 2, BUF, 130), chain_stubs(fail, 77),
         init=lambda r, a: [(BUF + 8 * i, bytes([0xA5]) * 8) for i in range(5)], out=[(BUF, 40)], noise=False,
         note="each of the wait and access calls failing in the first word (1 to 6) and the second word's wait (7)")
fuzz("ip27_memory_h1.fn_2cce0.read_scan_chain.fail_last_word", 0x2CCE0, 1,
     lambda r: (PEER_PTR, 3, 1, BUF, 190), chain_stubs(17, 5), init=lambda r, a: [(BUF + 8 * i, bytes([0xA5]) * 8) for i in range(5)],
     out=[(BUF, 40)], noise=False, note="the last read of the last word fails")


# ---- 0x2d168: the logic self test result, decoded from a chain of 191 bits ----
def lbist_fill():
    return scripted(5, lambda r: (r.choice((0, 0, 0, 0, -1, -7)), [(3, rand_bytes(r, 24))]), lambda m, a: ("frame", a[0], a[1], a[2], a[4]))


fuzz("ip27_memory_h1.fn_2d168.print_lbist_results", 0x2D168, 40, lambda r: (r.randrange(4), r.choice((3, 3, 2, 1, 0, 5))),
     {ACC: lbist_fill(), 0x57844: "printf"}, real=(0x2CC84,), ret_bits=64, noise=True,
     note="mode 3 and the other modes with a stale stack word, a failed scan read, every status")


# ---- 0x43530: the port's credit field ----
REC = FZ + 0x800
BLOCK = FZ + 0x1000


def credit_record(r, a):
    count = r.choice((0, 1, 2, 5, 15, 0x3F, 0x10, 0xFFFF_FFFF, r.getrandbits(32)))
    return [(BLOCK, rand_bytes(r, 600)), (REC, rand_bytes(r, 4) + struct.pack(">I", count) + rand_bytes(r, 8))]


def table_stub(r):
    found = r.choice((0, REC, REC, REC))
    return lambda m, a: found


fuzz("ip27_memory_h1.fn_43530.set_port_link_credits", 0x43530, 24,
     lambda r: (BLOCK, r.choice((0, 1, 7, 8, 9, 15, M64)), r.choice((0, 1, 0x12345678, M64, 3))),
     {0x434D8: ("callrng", 1, table_stub), 0x57844: "printf"}, init=credit_record, out=[(BLOCK, 600)], ret_bits=0, noise=False,
     note="a key the code table has, with a count that spills past bit 21, and one it lacks")


# ---- 0x16728: the memory command ----
CONFIG_REG = 0x9200_0000_01A0_0018


def env_stub(rng):
    """0x58b60: the size codes, the reasons and the disabled banks of a node, as eight-digit texts."""
    script = []
    for _ in range(6):
        sizes = "".join(rng.choice("00123456") for _ in range(8))
        reasons = "".join(rng.choice("0012444") for _ in range(8))
        banks = "".join(sorted(rng.sample(DIGITS, rng.choice((0, 1, 2, 3, 5, 8)))))
        script.append((sizes, reasons, banks))

    def stub(m, a):
        k = m.state["env"] = m.state.get("env", 0) + 1
        m.model.write(a[2], script[((k - 1) // 3) % len(script)][(k - 1) % 3].encode() + b"\0")
        return 0
    return stub


def pointer_stub(m, a):
    return WIN + 0x60E00 + 16 * (a[0] % 7)


def node_stub(r):
    node = r.choice((0, 1, 2, 3, 0xFFFF, 0x1_0002))
    return lambda m, a: node


def config_value(r, a):
    word = sum(r.choice((0, 0, 1, 2, 3, 4, 5, 6, 7)) << (3 * i) for i in range(8)) | (r.choice((0, 0, 1, 2, 3)) << 32)
    return {(CONFIG_REG + (n << 32)) & M64: word for n in (0, 1, 2, 3, -1)}


for has_node in (0, 1):
    fuzz("ip27_memory_h1.fn_16728.memory_config_command.node%d" % has_node, 0x16728, 30, lambda r, h=has_node: (FZ + 0x10, h),
         {0x32CBC: ("callrng", 1, node_stub), 0x5AC1C: ("callrng", 0, node_stub), 0x46A90: ("call", 1, lambda m, a: a[0]),
          0x58B60: ("callrng", 5, env_stub), 0x5566C: ("call", 2, strchr_stub), 0x58AC4: ("call", 1, pointer_stub), 0x57844: "printf"},
         dev=config_value, ret_bits=0, noise=True,
         note="every bank listed or not, with and without a size code, each reason, the node from the word (16 bits, signed) or the running one")


# ---- 0x2c394: add or remove banks of the memory disable variables ----
def disable_init(r, a):
    text = "".join(r.choice("0123456701289a") for _ in range(r.choice((0, 1, 2, 3, 4, 8, 9, 12))))
    return [(LIST, text.encode() + b"\0")]


def bzero(m, a):
    m.model.write(a[0], bytes(a[1]))
    return a[0]


def sprintf(m, a):
    m.model.write(a[0], b"msg%d\0" % (a[2] & 0xFFFF))
    return 1


def text_at(m, addr, n):
    return bytes(m.model.read(addr, n)).split(b"\0")[0]


def env_stub_mask(rng):
    """0x58b60 for 0x2c394: the size and reason texts, then the mask variable (a failure now and then)."""
    inner = env_stub(rng)
    seed = rng.getrandbits(32)

    def stub(m, a):
        inner(m, a)
        k = m.state["env"]
        return NEG if k % 3 == 0 and mix(seed, k, 1) & 3 == 0 else 0
    return stub


STUBS = {0x46A90: ("call", 1, lambda m, a: a[0]), 0x4667C: ("call", 2, bzero), 0x54E20: ("call", 1, lambda m, a: cstr(m, a[0])),
         0x58B60: ("callrng", 5, env_stub_mask), 0x5566C: ("call", 2, strchr_stub),
         0x55104: ("view", 4, lambda m, a: (a[0], a[1], text_at(m, a[2], 9), a[3])), 0x55030: ("view", 3, lambda m, a: tuple(a[:3])),
         0x581B4: ("call", 3, sprintf),
         0x55220: ("view", 6, lambda m, a: (a[0], a[1], text_at(m, a[2], 9), text_at(m, a[3], 40), a[4], a[5])),
         0x57558: scripted(4, lambda r: (0, [(0, r.choice((b"n", b"N", b"y", b"", b"x", b"nope")) + b"\0")]), lambda m, a: (a[1], a[2])),
         0x57844: "printf"}

fuzz("ip27_memory_h1.fn_2c394.apply_memory_disable_variables", 0x2C394, 160,
     lambda r: (r.choice((0, 1, 2)), LIST, r.choice((0, 0, 1))), STUBS, init=disable_init,
     dev=lambda r, a: {(0x9200_0000_01A0_0018 + (a[0] << 32)) & M64: sum(r.choice((0, 0, 1, 2, 5, 7)) << (3 * i) for i in range(8))},
     ret_bits=64, noise=False,
     note="adding and removing, a list of digits and other characters from none to twelve long, the variable set or not, bank 0 "
          "and bank 1 named with each size code, every answer to the prompt")
