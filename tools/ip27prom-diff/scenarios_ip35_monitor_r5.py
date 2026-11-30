"""Package monitor-r5 of the IP35 PROM rebuild: ten debug monitor commands in ip35/prom/src/monitor.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; the buffers on the stack are logged as offsets, since the two frames differ in size.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

POOL = 0xC000_0000_1FC7_6FA8
ARGS = BUF + 0x40
REC = BUF + 0x400


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# Words a print takes after its format, by the format's pool offset; SGI's calls leave stale values in the rest.
WORDS = {12488: 0, 12496: 1, 12528: 1, 11592: 2, 11624: 0, 11656: 0, 11688: 2, 4384: 1, 11552: 2, 11848: 2, 12336: 1}


def fmt_view(m, a):
    """A print call: the format's pool offset and the words it uses."""
    return (a[0] - POOL,) + tuple(a[1:1 + WORDS.get(a[0] - POOL, 2)])


# ---- 0x293c8: pops one value and prints it with a format of the gp pointer's table
for i, v in enumerate((0, 1, 0x1234_5678_9ABC_DEF0, M64, 1 << 63)):
    add(Scenario(name="monitor_r5.print_popped_value_command.%d" % i, function=0x293C8, args=(ARGS,), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31496, dword(0x4000_0000_0000_1000 + 8 * i))],
                 stubs={0x3D28C: Stub(ret=v, args=1), 0x680CC: Stub(ret=0x77 + i, args=2)},
                 note="the value goes to the print routine with the format at +6608 of the gp table's pointer; its result is returned"))

# ---- 0x18c28: eight hex digits of the low word, high nibble first
for i, v in enumerate((0, 0xFFFFFFFF, 0x12345678, 0xDEADBEEF, 0x1_ABCD_EF12, 9, 10, 0x0A9F_09AF, 0x8000_0000, M64, 0xFEDC_BA98)):
    add(Scenario(name="monitor_r5.print_hex_word.%d" % i, function=0x18C28, args=(v,), ret_bits=0, stubs={0x3D2D4: Stub(ret=0, args=1)},
                 note="a character a nibble: digits for 0-9, lowercase letters for 10-15"))

# ---- 0x17204: set a field of the record at +8, or print it
for i, (set_, v, field) in enumerate([(1, 0x1234, 7), (1, 0x1_2345_6789, 7), (1, M64, 0), (0, 0, 5), (0, 0, 0x8000_0001), (0, 0, 0xFFFF_FFFF), (5, 0x55, 9)]):
    add(Scenario(name="monitor_r5.max_errors_command.%d" % i, function=0x17204, args=(ARGS, set_), ram=RAM, ret_bits=0,
                 init=[(ARGS + 8, dword(REC)), (REC, b"\xcc" * 16 + word(field) + b"\xcc" * 12)], out=[(REC, 32)],
                 stubs={0x3D28C: Stub(ret=v, args=1), 0x680CC: Stub(ret=0, args=2, view=fmt_view)},
                 note="set stores the popped value's low word at +16 of the record at +8; else the field is printed sign-extended"))

# ---- 0x1848c: the interrupt mask in Status bits 15:8, enable in bit 0
for i, (set_, pop, status) in enumerate([(0, 0, 0xFF01), (0, 0, 0x30_0000_FE00), (1, 0, [0xFFFF_FFFF_FFFF_FFFF, 0x0000]), (1, 5, [0x0000_00FF_00FF, 0x0501]),
                                         (1, 0xFF, [0x1234_5678, 0xFF01]), (1, 0x1FF, [0x34_8000_00FE, 0x1]), (1, M64, [0, 0]), (3, 1 << 63, [0xFF00, 0x8000_0001])]):
    add(Scenario(name="monitor_r5.interrupt_mask_command.%d" % i, function=0x1848C, args=(ARGS, set_), ret_bits=0,
                 stubs={0x3D28C: Stub(ret=pop, args=1), 0x3C40: Stub(ret=status, args=1), 0x3D68: Stub(ret=0, args=2),
                        0x680CC: Stub(ret=0, args=3, view=fmt_view)},
                 note="set rewrites bits 15:8 and 0 of Status from the popped value (bit 0 when it is nonzero); then the mask and bit 0 are printed"))

# ---- 0x15fac: the address, the entry text and the line
for i, (prem, addr, entry, n) in enumerate([(0, 0x1000, 0x55, 17), (1, 0x7F << 33 | 0x80, 0x8000_0000_0000_0001, 0), (1, M64, M64, 40), (0, 0, 0, 3)]):
    def frame(slot):
        def f(m, a):
            if slot == "start":
                m.state["buf"] = a[0]
                return 0
            return 0
        return f
    add(Scenario(name="monitor_r5.print_directory_line.%d" % i, function=0x15FAC, args=(prem, addr, entry), ret_bits=0,
                 stubs={0x675F4: Stub(ret=frame("start"), args=3, view=lambda m, a: (a[1] - POOL, a[2])),
                        0x675A0: Stub(ret=n, args=1, view=lambda m, a: (a[0] - m.state["buf"],)),
                        0x15B0C: Stub(ret=0, args=3, view=lambda m, a: (a[0] - m.state["buf"], a[1], a[2])),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - POOL, a[1] - m.state["buf"]))},
                 note="the buffer gets the address text, then the entry text after its length, then is printed"))

# ---- 0x1ab34: ECC checking
IGNORE = 0x9200_0000_017E_0000
OTHER = 0x9200_0000_017C_0000
for i, (set_, pop, ign, oth) in enumerate([(1, 0, 0, 0), (1, 0, 0xFF, 0xFF), (1, 1, 0, 0), (1, 1, M64, M64), (1, M64, 3, 2), (0, 0, 0, 5), (0, 0, 1, 5),
                                           (0, 0, 0xFE, 0), (0, 0, 0x1_0001, 0), (7, 0, 0xA0, 0xB0)]):
    add(Scenario(name="monitor_r5.ecc_checking_command.%d" % i, function=0x1AB34, args=(ARGS, set_), ret_bits=0, dev={IGNORE: ign, OTHER: oth},
                 stubs={0x3D28C: Stub(ret=pop, args=1), 0x680CC: Stub(ret=0, args=3, view=fmt_view)},
                 note="a zero pops sets bit 0 and bit 1 of the two registers (off), a nonzero one clears them; without a flag it says on or off"))

# ---- 0x16204: fill, copy, compare and sum
for i, (which, pops, cmp_ret, sum_ret) in enumerate([(0, [0x40, 0x41424344_FFFFFFF1, 0x2000], 0, 0), (0, [8, 0xFFFFFFFF_80000001, 0x1000], 0, 0), (1, [0x100, 0x3000, 0x2000], 0, 0),
                                                      (2, [0x10, 0x3000, 0x2000], M64, 0), (2, [0x10, 0x3000, 0x2000], 0x2008, 0), (2, [0x10, 0x3000, 0x2000], 0, 0),
                                                      (3, [0x1000, 0x2000], 0, 0xABC), (3, [0x1000, 0x2000], 0, M64), (4, [1, 2, 3], 0, 0), (9, [1, 2, 3], 0, 0)]):
    add(Scenario(name="monitor_r5.mem_cmd.%d" % i, function=0x16204, args=(ARGS, which), ret_bits=0,
                 stubs={0x3D28C: Stub(ret=pops, args=1), 0x58948: Stub(ret=0, args=3), 0x64BE8: Stub(ret=0, args=3), 0x161D0: Stub(ret=cmp_ret, args=3),
                        0x2F744: Stub(ret=sum_ret, args=2), 0x680CC: Stub(ret=0, args=2, view=fmt_view)},
                 note="three words are popped (two for the sum) in order: the length, the second address, the first"))


# ---- 0x16038: runs of equal directory entries
def directory(run, premium):
    def f(m, a, w):
        if a >> 56 == 0x92:
            return premium
        return ((((a & 0x3FFF_FFF0) >> 4) // run) * 0x11 + ((a >> 33) & 0x7F)) if w == 8 else 0
    return f


for i, (n, pops, run, premium, stops) in enumerate([
        (0, [0x1000], 3, 0, [0]), (1, [0x1000], 3, 1, [0]), (2, [128, 0x1000], 3, 0, [0]), (2, [1000, 0x1000], 3, 1, [0]), (2, [300, 0x7F], 2, 0, [0]),
        (2, [0, 0x2000], 1, 0, [0]), (3, [2048, 5 << 33 | 0x4000], 4, 1, [0]), (2, [1024, 0x80], 5, 0, [0, 0, 0, 1]), (2, [4096, 0x1_0000_0000 | 0x40], 7, 1, [0]),
        (2, [256, M64 & ~0x7FFFFFF], 1, 0, [0]), (2, [1, 0], 9, 0, [1])]):
    add(Scenario(name="monitor_r5.directory_runs_command.%d" % i, function=0x16038, args=(ARGS, n), ret_bits=0, dev_default=directory(run, premium), budget=2_000_000,
                 stubs={0x3D28C: Stub(ret=pops, args=1), 0x5C3C4: Stub(ret=stops, args=1, view=lambda m, a: (a[0] - ARGS,)),
                        0x15FAC: Stub(ret=0, args=3)},
                 note="a line for each run of equal entries from the address, a count of lines rounded up to 128 bytes, ended early when the pager says stop"))

# ---- 0x1a89c: the console CPU
CPU = 0x9200_0000_0100_0020
PLAT = 0x9000_0000_1400_0000
CPU_CASES = [
    (0, [], b"", [0x4000], 0, 5, 1), (0, [], b"", [0x4000], 3, 0x77, 1),
    (1, [], b"b", [0x4000, 0x4000], 0, 3, 4), (1, [], b"b", [0x4000, 0x8000, 0x8000], 0, 3, 4), (1, [], b"b", [0x4000, 0x1000, 0x8000], 0, 3, 4),
    (1, [], b"b", [0x4000, 0x1000, 0x2000], 0, 3, 4), (1, [], b"b", [0], 0, 3, 4), (1, [], b"b", [0xC000], 0, 3, 1),
    (1, [], b"A", [0x8000], 0, 3, 4), (1, [], b"d", [0x8000], 0, 3, 4), (1, [], b"E", [0x8000], 0, 3, 4), (1, [], b"e", [0x8000], 0, 3, 4),
    (1, [], b"@", [0x8000], 0, 3, 4), (1, [], b"`", [0x8000], 0, 3, 4), (1, [], b"z", [0x8000], 0, 3, 4), (1, [], b"{", [0x8000], 0, 3, 4),
    (1, [], b"c", [0x8000], 0, 3, 1), (1, [], b"", [0x8000], 0, 3, 4),
    (2, [3], b"C", [0x8000], 0, 3, 4), (2, [4], b"C", [0x8000], 0, 3, 4), (2, [3], b"C", [0x8000], 0, 3, 1), (2, [0x1_0000_0003], b"d", [0x8000], 0, 3, 4),
    (2, [0xFFFF_FFFF_8000_0000], b"a", [0x8000], 0, 0xFFFF_FFFF_8000_0000, 2), (2, [5], b"x", [0x8000], 0, 3, 4), (2, [3], b"x", [0x8000], 0, 3, 4),
    (2, [3], b"A", [0x4000, 0x4000], 0, 3, 4)]
for i, (n, pops, letter, plat, cpu, local, cpus) in enumerate(CPU_CASES):
    add(Scenario(name="monitor_r5.switch_cpu_command.%d" % i, function=0x1A89C, args=(ARGS, n), ret_bits=0, dev={CPU: cpu, PLAT: plat},
                 stubs={0x6B5D0: Stub(ret=local, args=0), 0x3C7A4: Stub(ret=lambda m, a, letter=letter: (m.model.write(a[1], letter + b"\0") or 0), args=2, view=lambda m, a: (a[0],)),
                        0x3D28C: Stub(ret=pops or [0], args=1), 0x647C8: Stub(ret=cpus, args=0), 0x5E70: Stub(ret=0x1234, args=1), 0x3B28: Stub(ret=GP, args=0),
                        0x4474: Stub(ret=0, args=0), 0x38: Stub(ret=0, args=6), 0x680CC: Stub(ret=0, args=3, view=fmt_view)},
                 note="no word says which CPU; a letter A-D (either case) hands the console over through the vector at 0x38, unless the node has one CPU or the platform refuses"))

# ---- 0x15840: the directory dump by bank
rnd = random.Random(0x15840)
DUMP_CASES = [
    (0, [], 5, 0x0000_0000_0000_5555, 0), (0, [], 0x7F, 0x0000_0000_0000_0151, 1), (0, [], 0x1_0002, 0x5, 1),
    (1, [0x40], 2, 0x0000_0000_0101_0101, 0), (1, [(3 << 33) | 0x4000_0040], 2, 0x0000_0000_0101_0101, 1),
    (2, [0x1000, 3 << 33 | 0x8000], 2, 0x0000_0000_0101_0101, 0), (2, [0x4000_0000, 4 << 33 | 0x100], 2, 0x0000_0000_0003_0201, 1),
    (3, [3, 0x1000, 5 << 33], 2, 0x0000_0000_0000_0210, 0), (3, [0xFFFF_FFFF, 0x7F0, 1 << 33 | 0x4000_0000], 2, 0x0000_0000_0505_0505, 1),
    (3, [0x2000_0000, 0xFF00, 0x7F << 33 | 0x1_0000_0000], 2, 0x0000_0000_0000_0000, 0), (2, [0, 7 << 33], 2, 0x0000_0000_0606_0606, 0),
    (2, [0x8000_0000, 2 << 33 | 0x7FFF_FFC0], 2, 0x0000_0000_0108_0307, 1), (2, [0x1_0000_0000, 2 << 33 | 0x1_0000_0040], 3, 0x0000_0000_0F0F_0F0F, 0),
    (3, [0x1000, 0x1000, 2 << 33], 2, 0x0000_0000_0201_0100, 1), (1, [0x1_0000_0040], 1, 0x0000_0000_0201_0100, 0),
    (2, [0x3FFF_FFFF, 0x3FFF_FF80], 2, 0x0000_0000_0000_0001, 0)]
for k in range(6):
    DUMP_CASES.append((rnd.choice((1, 2, 3)), [rnd.choice((0, 1, 0x1000, 0xC000_0000, 0x1_0000_0000)) for _ in range(3)], rnd.randrange(8),
                       rnd.getrandbits(32) & 0x0F0F_0F0F, rnd.randrange(2)))
for i, (n, pops, local, sizes, prem) in enumerate(DUMP_CASES):
    if n >= 1:
        pops = list(pops)
    nodes = {local} | {(p >> 33) & 0x7F for p in pops}
    dev = {}
    for nd in range(128):
        if nd in nodes:
            dev[0x9200_0000_01F8_0008 + (nd << 33)] = sizes
            dev[0x9200_0000_01FC_0000 + (nd << 33)] = prem
    add(Scenario(name="monitor_r5.dir_dump_cmd.%d" % i, function=0x15840, args=(ARGS, n), ret_bits=0, dev=dev,
                 stubs={0x6B5D0: Stub(ret=local, args=0), 0x3D28C: Stub(ret=pops or [0], args=1), 0x680CC: Stub(ret=0, args=1), 0x156EC: Stub(ret=0, args=0),
                        0x15218: Stub(ret=[0, 0, 1], args=3), 0x15480: Stub(ret=[0, 0, 1], args=3)},
                 note="each bank of the node whose size code is set is listed, a span at a time, cut to the count; the standard or premium lister is told the range"))
