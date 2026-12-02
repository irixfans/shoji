"""Package ip35-cpu-r6 of the IP35 PROM rebuild: the floating-point register writers at 0x3fb8 to 0x4058 (ip35/prom/src/cpu.rs).
All are SGI's instructions, so the instruction count is the same.
"""
from scenarios_ip35 import M64, Scenario, add

VALUES = (0, 1, M64, 1 << 63, 0x123456789ABCDEF0, 0xFFFFFFFF80000000)

# Each writer sets its register from the second argument; the first is ignored, and the other registers are compared too.
for n in range(1, 16):
    fn = 0x3FE8 + 8 * (n - 1)
    for i, v in enumerate(VALUES):
        add(Scenario(name="cpu_r6.set_f%d.%d" % (n, i), function=fn, args=(0x1234 * (i & 1), v), ret_bits=0, fout=tuple(range(32)),
                     note="$f%d written from the second argument as a doubleword; no other register changes" % n))

# The by-number writer: the jump into the table of eight-byte entries, over the whole range including $f0 and the entries after this package.
for n in range(32):
    add(Scenario(name="cpu_r6.write_fp_register_by_number.%d" % n, function=0x3FB8, args=(n, 0x8000000000000000 | n), ret_bits=0, fout=tuple(range(32)),
                 real=tuple(0x3FE8 + 8 * k for k in range(31)),
                 note="a PC-relative jump into the table of `jr ra; dmtc1` entries; $f%d written" % n))
