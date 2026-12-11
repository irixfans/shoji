"""Package cpu-2 of the IP35 PROM rebuild: coprocessor 0 writes for registers 28 to 31 and the floating-point register reads
at 0x3e90 to 0x3f30 (ip35/prom/src/cpu.rs). All are SGI's instructions, so the instruction count is the same.
"""
from scenarios_ip35 import M64, Scenario, add

VALUES = (0, 1, 0x12345678, 0x80000000, 0xFFFFFFFF, 0x1_89ABCDEF, M64)

for r, fn in ((28, 0x3E70), (29, 0x3E78), (30, 0x3E80), (31, 0x3E88)):
    for i, v in enumerate(VALUES):
        add(Scenario(name="cpu1.write_cp0_%d.%d" % (r, i), function=fn, args=(0x1234 * (i & 1), v), ret_bits=0,
                     note="coprocessor 0 register %d written from the second argument as a doubleword; the first is ignored" % r))


def fp_value(n, i):
    return (0x0101010101010101 * (n + 1) + 0x123456789 * i) & M64 if i else (1 << 63) | n


FP_ALL = {"f%d" % n: fp_value(n, 1) for n in range(32)}

# Each reader returns its register whole; one value pattern with the sign bit set and one without.
for n in range(1, 16):
    fn = 0x3EC0 + 8 * (n - 1)
    for i, v in enumerate((0, 1, M64, 1 << 63, 0x123456789ABCDEF0, 0xFFFFFFFF80000000)):
        add(Scenario(name="cpu1.get_f%d.%d" % (n, i), function=fn, regs=dict(FP_ALL, **{"f%d" % n: v}),
                     note="$f%d returned as a doubleword; the neighbouring registers hold other values" % n))

# The by-number reader: the jump into the table of eight-byte entries, over the whole range including the entries that are not in this package.
for n in range(32):
    add(Scenario(name="cpu1.read_fp_register_by_number.%d" % n, function=0x3E90, args=(n,), regs=FP_ALL, real=tuple(0x3EC0 + 8 * k for k in range(31)),
                 note="a PC-relative jump into the table of `jr ra; dmfc1` entries; $f%d returned" % n))
