"""Seeded scenarios for the node I2C controller set-up (0x2334), the PCF8584 read (0x39954) and transfer (0x5435c), the module id reader (0x582e8), the two slave 0x20 byte routines (0x39bac, 0x39c14)
and the IP31 node board builder (0x39ff0). Every callee is stubbed; the controller's status reads come from the harness's seeded device model."""
import random
import struct

from fuzz import FZ, fuzz, mix, rand_bytes
from harness import Scenario, Stub, M64
from scenarios import GP, NODE_WIN, add, in_frame
from scenarios_nw06 import scripted, seq

LOCAL = 0x9200000001000000
PI_CPU_NUM = LOCAL + 0x20
I2C = 0x9200000001220000
NODE_I2C = 0x9200000001A20000
RX = FZ + 0x1000
CNT = FZ + 0x2000
NID = FZ + 0x3000

# 0x2334: a wait unless the Hub's CPU number is 0, then the controller's five writes, a wait unless it is 1. Instruction counts differ (SGI builds each address
# with a chain of shifts), so these run with --any-count.
for cpu in (0, 1, 2, 5):
    add(Scenario("ip27i2c_h1.fn_02334.init_node_i2c_controller_cpu_%d" % cpu, 0x2334, dev={PI_CPU_NUM: cpu}, ret_bits=0,
                 note="the CPU number 0, 1 and others: each wait taken or skipped, five writes to S1 and S0 in the datasheet's order"))


def clock(rng):
    """0x5ad4c: microseconds that advance by a fixed step on each call, so every poll ends."""
    step = rng.choice((1, 3, 40))
    return lambda m, a: step * (m.state.__setitem__("clk", m.state.get("clk", 0) + 1) or m.state["clk"])


def poll_args(r):
    return (r.choice((0, 1, 2)), r.choice((0x20, 0x50, 0x7F, 0xFF)), RX, r.choice((0, 1, 2, 3, 5, -1 & M64)), CNT, r.choice((-1, -1, 0, 2, 5)) & M64,
            r.choice((0, 3, 50, 5000)), r.choice((0, 1)))


def poll_init(r, a):
    return [(RX, rand_bytes(r, 16)), (CNT, rand_bytes(r, 4))]


# 0x39954: bus busy, a bus error before and during the transfer, no acknowledge, each timeout, one byte, several bytes and a length-prefixed read.
fuzz("ip27i2c_h1.fn_39954.i2c_read", 0x39954, 160, poll_args, {0x3978C: (6, "g"), 0x5AD4C: ("callrng", 0, clock)}, init=poll_init, ret_bits=64, out=((RX, 16), (CNT, 4)),
     note="the idle check failing, the bus busy, an error status, no acknowledge, the address, byte and stop timeouts, one byte, several, and a first-byte length")

NIDS = (0, 1, 7, -1, 0x1234)


def nid_init(r, a):
    return [(NID, struct.pack(">h", r.choice(NIDS))), (RX, rand_bytes(r, 8))]


def write_ret(r):
    return (r.choice((0, 0, 0, -2, -3, -10, 5)), [])


def read_ret(r):
    return (r.choice((0, 0, 0, -2, -6, 3)), [(2, bytes([r.getrandbits(8)]))])


# 0x39bac: the lock, the write of one byte to slave 0x20, the unlock; the status passes through.
fuzz("ip27i2c_h1.fn_39bac.i2c_write_slave20_byte", 0x39BAC, 12, lambda r: (NID, r.choice((0, 1, 0x55, 0xFF, 0x1234))),
     {0x546B0: (2, "z"), 0x556D8: (1, "z"), 0x3958C: scripted(7, write_ret)}, init=nid_init, ret_bits=64, noise=False,
     note="every status, the node number a halfword read at the pointer")

# 0x39c14: the same for a read; the byte lands at the caller's pointer even when the read failed.
fuzz("ip27i2c_h1.fn_39c14.i2c_read_slave20_byte", 0x39C14, 12, lambda r: (NID, RX + 0x100),
     {0x546B0: (2, "z"), 0x556D8: (1, "z"), 0x39954: scripted(8, read_ret)}, init=nid_init, ret_bits=64, out=((RX + 0x100, 1),), noise=False,
     note="every status; the byte copied out each time")

# 0x39ff0: the board record is new or not, the flag words choose each branch, the node's memory text picks the board name.
REC = FZ + 0x4000
TXT = FZ + 0x5000


def board_init(r, a):
    return [(REC, rand_bytes(r, 0xC0)), (TXT, rand_bytes(r, 0x100)), (FZ + 0x6000, rand_bytes(r, 0x100))]


def rec_answer(r):
    return (r.choice((REC, REC, 0)), [])


def entry_answer(r):
    return (r.choice((0, FZ + 0x6000)), [])


fuzz("ip27i2c_h1.fn_39ff0.build_node_board", 0x39FF0, 40, lambda r: (NODE_WIN[0][0] + r.choice((0, 0x200000000)), 0, r.choice((0, 1, 2))),
     {0x4629C: scripted(1, rec_answer), 0x39FDC: (1, "z"), 0x5485C: (1, "s"), 0x461FC: (1, "s"), 0x58B60: (5, "z"), 0x55590: (1, "s"),
      0x45F18: (4, "z"), 0x45D04: (3, "z"), 0x45AD8: (3, "z"), 0x474A8: scripted(3, entry_answer), 0x459EC: (3, "b"), 0x4CF50: (2, "z"),
      0x458EC: (2, "s"), 0x57844: "printf"},
     init=board_init, ret_bits=64, out=((REC, 0xC0),),
     note="no record (the message and 0), the flag words, the IP31 or default name copy, a memory entry with and without an offset")

# 0x5435c: random lengths and status bytes (a busy byte, a finished one, no acknowledge, a bus error), with time to spare.
TX = FZ + 0x4000
STATUS = (0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0x10)
for i in range(60):
    r = random.Random("i2c_transfer/%d" % i)
    nasid = r.choice((0, 1, 2))
    status = [r.choice(STATUS[2:8] if i % 2 else STATUS) for _ in range(40)] + [0]
    add(Scenario("ip27i2c_h1.fn_5435c.i2c_transfer.s%d" % i, 0x5435C,
                 args=(nasid, r.choice((0x20, 0x50, 0x57)), TX, r.choice((0, 1, 2, 4)), CNT, RX, r.choice((0, 1, 2, 3, 5)), CNT + 8), sp_args=(r.choice((-1, -1, 0, 2)) & M64, 1_000_000, r.choice((0, 1))),
                 ram=[(FZ, FZ + 0x10000)], init=[(TX, rand_bytes(r, 8)), (RX, rand_bytes(r, 16)), (CNT, rand_bytes(r, 16))], regs={"gp": GP},
                 dev={NODE_I2C + (nasid << 32) + 8: status}, dev_default=lambda m, a, w, s=i: mix(s, a, w) & 7,
                 stubs={0x3978C: Stub(r.choice((-4, 0, 1, 1, 1, 1)) & M64, 6), 0x5AD4C: Stub(10, 0)}, ret_bits=32, out=[(RX, 16), (CNT, 4), (CNT + 8, 4)],
                 note="the bus wait's result, each byte sent and received, a first-byte length, no acknowledge and a bus error"))
add(Scenario("ip27i2c_h1.fn_5435c.i2c_transfer_late_grant", 0x5435C, args=(0, 0x57, TX, 1, CNT, RX, 1, CNT + 8), sp_args=(M64, 1_000_000, 0), ram=[(FZ, FZ + 0x10000)], init=[(TX, b"\x05")],
             regs={"gp": GP}, dev={NODE_I2C + 8: [0, 0x80, 0], NODE_I2C: 0x37}, stubs={0x3978C: Stub(1, 6), 0x5AD4C: Stub([10, 1_000_020], 0)}, ret_bits=32, out=[(RX, 1), (CNT + 8, 4)],
             expect_divergence="SGI counts the bus wait against the transfer and writes the STOP inside a byte; the rebuild allows for both"))

# 0x582e8: sixteen transfers of one byte; a failed one is where the rebuild departs.
def id_reader(name, results, **kw):
    def transfer(m, a):
        k = m.model.calls["id"] = m.model.calls.get("id", -1) + 1
        res = results[k] if k < len(results) else 0
        if res >= 0:
            m.model.write(a[5], bytes([0x30 + k]))
        return res & M64
    add(Scenario("ip27i2c_h1.fn_582e8.read_module_id_bytes_" + name, 0x582E8, args=(1, RX), ram=[(FZ, FZ + 0x10000)], regs={"gp": GP},
                 stubs={0x546B0: Stub(0, 2), 0x556D8: Stub(0, 1), 0x5435C: Stub(transfer, 8, "fn_5435c", in_frame)}, ret_bits=0, out=[(RX, 16)], **kw))


id_reader("all_read", ())
id_reader("one_lost", (0, 0, 0, 0, 0, -4), expect_divergence="SGI stores the previous byte again after a failed transfer; the rebuild repeats the transfer")
