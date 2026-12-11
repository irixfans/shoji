"""Package cpu-r5 of the IP35 PROM rebuild: the floating-point register readers at 0x3f38 to 0x3fb0 (ip35/prom/src/cpu.rs).
All are SGI's instructions, so the instruction count is the same.
"""
from scenarios_ip35 import M64, Scenario, add


def fp_value(n):
    return (0x0101010101010101 * (n + 1) + 0x123456789) & M64


FP_ALL = {"f%d" % n: fp_value(n) for n in range(32)}

for n in range(16, 32):
    fn = 0x3F38 + 8 * (n - 16)
    for i, v in enumerate((0, 1, M64, 1 << 63, 0x123456789ABCDEF0, 0xFFFFFFFF80000000)):
        add(Scenario(name="cpu_r5.get_f%d.%d" % (n, i), function=fn, regs=dict(FP_ALL, **{"f%d" % n: v}),
                     note="$f%d returned as a doubleword; the neighbouring registers hold other values" % n))
