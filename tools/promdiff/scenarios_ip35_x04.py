"""Package x04 of the IP35 PROM rebuild: the coprocessor 0 accessors reached by number (docs/research/specs/spec-ip35prom-x04.md).

Every routine is a read or write of one register, so a scenario scripts the register and compares the read value or the write event.
"""
from scenarios_ip35 import M64, Scenario, add

VALUES = (0, 1, M64, 1 << 63, 0x1234567890ABCDEF, 0xFFFFFFFF80000000)
READ_REGS = (16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 31)

for r in READ_REGS:
    fn = 0x3CE8 + 8 * (r - 16)
    for i, v in enumerate(VALUES):
        add(Scenario(name="x04.read_cp0_%d.%d" % (r, i), function=fn, cp0={(r, 0): v}, note="coprocessor 0 register %d read as a doubleword" % r))

for r, fn in ((1, 0x3D98), (2, 0x3DA0), (3, 0x3DA8), (4, 0x3DB0)):
    for i, v in enumerate(VALUES):
        add(Scenario(name="x04.write_cp0_%d.%d" % (r, i), function=fn, args=(r, v), ret_bits=0, note="coprocessor 0 register %d written from the second argument" % r))

# The dispatcher: entry 0 is its own tail; entries 1 to 4 are rebuilt, the rest are SGI's bytes on both sides.
for n in (0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 13, 14, 15, 16, 17, 18, 19, 20, 25, 26, 27, 28, 29):
    for i, v in enumerate((0, M64, 0x1234567890ABCDEF)):
        add(Scenario(name="x04.write_by_number.%d.%d" % (n, i), function=0x3D68, args=(n, v), ret_bits=0,
                     note="register %d written through the PC-relative jump into the table" % n))
