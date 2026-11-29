"""Scenarios for package av: the coprocessor-0 readers and writers the move tables hold, and the writer dispatcher."""
from harness import Scenario
from scenarios import add

VALUES = (0, 0x8000000000000001, 0x123456789ABCDEF0, 0xFFFFFFFFFFFFFFFF)
READERS = (25, 26, 27, 28, 29, 31)
# Register 7 is left out: Unicorn's CPU raises an exception on a write to it, on SGI's bytes and the rebuild's alike.
WRITERS = [n for n in range(1, 24) if n != 7]

# Each reader on its own: the register's value comes back in v0, all 64 bits.
for n in READERS:
    for v in VALUES:
        add(Scenario("av.fn_%05x.read_cp0_%d_%016x" % (0x4144 + 8 * n, n, v), 0x4144 + 8 * n, cp0={(n, 0): v}, ret_bits=64,
                     reach=(("MF", n, 0),), note="dmfc0 of the register, nothing else touched"))

# Each writer on its own: a1 reaches the register, a0 is ignored.
for n in WRITERS:
    for v in VALUES[1:3]:
        add(Scenario("av.fn_%05x.write_cp0_%d_%016x" % (0x426C + 8 * n, n, v), 0x426C + 8 * n, args=(n ^ 0x5A, v), ret_bits=0,
                     reach=(("MT", n, 0, v),), note="dmtc0 a1 into the register; the register number in a0 is not read"))

# The dispatchers: each register number jumps to its table entry, which the harness stubs, so the CALL shows where the jump landed.
# Entry 0 is the dispatcher's own last two words and runs for real.
for n in range(32):
    v = 0x0F0F0F0F00000000 | n
    rd = (("MF", 0, 0),) if n == 0 else (("CALL", "fn_%05x" % (0x4144 + 8 * n)),)
    wr = (("MT", 0, 0, v),) if n == 0 else (("CALL", "fn_%05x" % (0x426C + 8 * n)),)
    add(Scenario("av.fn_0411c.read_through_table_%d" % n, 0x411C, args=(n,), cp0={(n, 0): v}, ret_bits=64, reach=rd,
                 note="the table jump lands on the reader for register %d" % n))
    add(Scenario("av.fn_04244.write_through_table_%d" % n, 0x4244, args=(n, v), ret_bits=64, reach=wr,
                 note="the table jump lands on the writer for register %d; v0 holds a0 << 3 on return" % n))
