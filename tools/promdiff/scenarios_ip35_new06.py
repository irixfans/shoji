"""Package new-06 of the IP35 PROM rebuild: the coprocessor 0 write routines for registers 25 to 27 (docs/research/specs/spec-ip35prom-new-06.md).

The 17 routines of the package before them (0x3dd0-0x3e50) keep the x05 scenarios; only these three are new code.
"""
from scenarios_ip35 import M64, Scenario, add

for r, name in ((25, "perfcnt"), (26, "ecc"), (27, "cacheerr")):
    fn = 0x3DB8 + (r - 5) * 8
    for i, (junk, v) in enumerate([(0, 0), (M64, 1), (0x1234, 0x12345678), (7, 0x80000000), (0, 0xFFFFFFFF), (M64, 0x1_89ABCDEF), (5, M64)]):
        add(Scenario(name="new06.write_%s.%d" % (name, i), function=fn, args=(junk, v), ret_bits=0,
                     note="coprocessor 0 register %d written from the second argument as a doubleword; the first is ignored" % r))
