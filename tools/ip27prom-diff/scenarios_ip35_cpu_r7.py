"""Package ip35-cpu-r7 of the IP35 PROM rebuild: the floating-point register writers at 0x4060 to 0x40d8 (ip35/prom/src/cpu.rs).
All are SGI's instructions, so the instruction count is the same.
"""
from scenarios_ip35 import M64, Scenario, add

VALUES = (0, 1, M64, 1 << 63, 0x123456789ABCDEF0, 0xFFFFFFFF80000000)

# Each writer sets its register from the second argument; the first is ignored, and the other registers are compared too.
for n in range(16, 32):
    fn = 0x4060 + 8 * (n - 16)
    for i, v in enumerate(VALUES):
        add(Scenario(name="cpu_r7.set_f%d.%d" % (n, i), function=fn, args=(0x1234 * (i & 1), v), ret_bits=0, fout=tuple(range(32)),
                     note="$f%d written from the second argument as a doubleword; no other register changes" % n))
