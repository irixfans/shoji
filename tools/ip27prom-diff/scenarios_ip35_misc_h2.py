"""Package ip35-misc-h2 of the IP35 PROM rebuild: the log compaction (0x14108) and configuration record reader (0x1f4dc) in
environment.rs, the task list wait (0x1ee3c) in flash.rs, the processor slot programming (0x5f0e8) and the local-processor log
call (0x6582c) in boot.rs, and the restart and fatal-reset entries (0x525c, 0x5380, 0x5608) in reset.rs.

The Rust routines do not require SGI's instruction count; the assembly ones (0x6582c, 0x525c, 0x5380, 0x5608) do. Callees are
stubs and a buffer on the stack is logged by what it holds, never by its address.
"""
from harness import KSEG1, Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word

CPU_NUM = 0x9200000001000020
NODE_REG = 0x9200000001600000
FLASH = 0xC000_0000_1FC0_0000
LOW = FLASH + 0x6EFA8


def add(scn, count=False):
    scn.same_count = count
    ALL.append(scn)
    return scn


def cbytes(m, a, n):
    return bytes(m.model.read(a, n)).hex()


# ---- 0x1ee3c: sleep on the task list until its count word is zero
LIST = BUF + 0x200


def sleeper(left):
    """0x20864: the n-th sleep leaves the count word as the script says; the last empties it."""
    def f(m, a):
        n = m.state.get("sleeps", 0)
        m.state["sleeps"] = n + 1
        m.model.write(a[0], word(left[n] if n < len(left) else 0))
        return 0
    return f


for i, (first, left) in enumerate(((0, []), (1, []), (5, [3, 0]), (0x80000000, [0x80000000, 1, 0]), (0x100000000 | 1, [0]), (2, [2, 2, 2, 0]))):
    add(Scenario(name="misc_h2.wait_for_task_list_empty.%d" % i, function=0x1EE3C, args=(LIST,), ram=RAM, init=[(LIST, word(first))], out=[(LIST, 4)],
                 ret_bits=0, stubs={0x20864: Stub(ret=sleeper(left), args=2)},
                 note="no sleep for a zero count word; otherwise one sleep (list, 0) per look until the word is zero"))

# ---- 0x1f4dc: read the node's configuration text, then build the record from it
REC = BUF + 0x1000


def reader(text, result):
    def f(m, a):
        m.model.write(a[0], text + b"\0")
        return result
    return f


for i, (node, rec, result, build, text) in enumerate(((3, REC, 0, 0x55, b"a=1"), (0x7F, REC + 8, 0, 0, b""), (0, REC, 1, 7, b"x"), (9, REC, M64, 7, b"y"),
                                                      (0x12345, REC, 0, M64, b"long text 0123456789"), (1, REC, 0x100000000, 7, b"z"), (2, REC, 0, 1, b"\xff" * 5))):
    add(Scenario(name="misc_h2.read_config_record.%d" % i, function=0x1F4DC, args=(node, rec), ram=RAM,
                 stubs={0x1DC54: Stub(ret=reader(text, result), args=4, view=lambda m, a: (a[1], a[2], a[3])),
                        0x1DB94: Stub(ret=build, args=2, view=lambda m, a: (bytes(m.model.read(a[0], 24)).split(b"\0")[0], a[1]))},
                 note="a read result of 0 builds the record and returns that result; any other read result returns 0 without building"))

# ---- 0x6582c: log with the local byte as a 16-bit number; the arguments after fmt go through by address
for i, (local, level, fmt, rest) in enumerate(((0x12, 3, 0x1000, (1, 2, 3, 4, 5, 6)), (0x7FFF, 0x1_0000_0002, 0x2000, (0,) * 6), (0x8000, M64, 0x3000, (M64,) * 6),
                                               (0x1_2345, 0, 0, (9, 8, 7, 6, 5, 4)), (0xFFFF_FFFF_FFFF_8001, 7, 0x4000, (0x11, 0x22, 0x33, 0x44, 0x55, 0x66)))):
    add(Scenario(name="misc_h2.log_entry_for_local_cpu.%d" % i, function=0x6582C, args=(level, fmt) + rest, ret_bits=0, ram=RAM,
                 stubs={0x6B5D0: Stub(ret=local, args=0),
                        0x62418: Stub(ret=0, args=4, view=lambda m, a: (a[0], a[1], a[2], cbytes(m, a[3], 48)))},
                 note="the log routine gets the local byte sign-extended from 16 bits, level as a word, fmt and the arguments after fmt in memory"), count=True)

# ---- 0x5f0e8: program the slot's registers (when 0x68f64 says so) and wait
SLOT_REGS = {}


def step(results):
    """A register access whose n-th call returns the n-th result (the last repeated)."""
    def f(m, a):
        n = m.state.get("steps", 0)
        m.state["steps"] = n + 1
        return results[min(n, len(results) - 1)]
    return f


def read_reg(result, value):
    def f(m, a):
        m.model.write(a[3], dword(value))
        return result
    return f


for i, (cpu, flag, rd, wr1, wr2, wait) in enumerate((
        (0, 0, 0, 0, 0, 0x5A), (5, 0, 0, 0, 0, M64), (0, 1, 0, 0, 0, 1), (1, 1, 0, 0, 0, 2), (2, 1, 0, 0, 0, 3), (7, 1, 0, 0, 0, 4), (0x13, 1, 0, 0, 0, 5),
        (0xFFFFFFFF, 1, 0, 0, 0, 6), (3, 1, -1, 0, 0, 7), (4, 1, 0, -5, 0, 8), (6, 1, 0, 0, -9, 9), (3, 1, 2, 1, 0, 10), (1, 1, 0, 0, M64, 11))):
    stubs = {0x68F64: Stub(ret=flag, args=0), 0x5875C: Stub(ret=read_reg(rd, 0xABCD_0000_0000 + i), args=4, view=lambda m, a: (a[0], a[1], a[2])),
             0x58714: Stub(ret=step([wr1, wr2]), args=4), 0x647C8: Stub(ret=0x30 + i, args=0), 0x68FE0: Stub(args=0),
             0x5860C: Stub(ret=wait, args=3, view=lambda m, a: (a[0], a[1], cbytes(m, a[2], 8)))}
    add(Scenario(name="misc_h2.program_processor_slot_and_wait.%d" % i, function=0x5F0E8, args=(cpu,), ram=RAM, stubs=stubs,
                 note="0x68f64 nonzero: the slot register read, written with bit 28 set, the flag count written, and -1 for any failure; zero: only the wait"))

# ---- 0x14108: compact the log
OBJ = BUF + 0x2000
START, END = 0x40000, 0x40000 + 64 * 3


def log_object(bits=5, side=0, start=START, end=END, cursor=0, dst=0x80000):
    w = {152: bits, 160: side, 164: start, 168: end, 172: dst, 176: 0x90000, 180: cursor}
    return [(OBJ + o, word(v)) for o, v in w.items()]


def entry_reader(kinds, fail_at=-1, ret=0):
    """0x13d8c: reads the next entry: its kind goes to bits 31:28 of the word at +184."""
    def f(m, a):
        n = m.state.get("reads", 0)
        m.state["reads"] = n + 1
        if n == fail_at:
            return ret
        m.model.write(a[0] + 184, word(kinds[n % len(kinds)] << 28 | n))
        return 0
    return f


def walker(results):
    """0x13ac0: steps the cursor on by one entry and returns the n-th result."""
    def f(m, a):
        n = m.state.get("walks", 0)
        m.state["walks"] = n + 1
        cur = int.from_bytes(bytes(m.model.read(a[0] + 180, 4)), "big")
        m.model.write(a[0] + 180, word(cur + 64))
        return results[min(n, len(results) - 1)]
    return f


def header_reader(result, count):
    def f(m, a):
        m.model.write(a[2], bytes(16) + b"PLOI" + word(1) + word(count) + word(0))
        return result
    return f


def case(name, init=None, kinds=(1, 2, 3, 1), erase=0, read_fail=(-1, 0), copy=(0,), walk=(0,), head=(0, 0x21), write=0, rescan=7, note=""):
    stubs = {0x1ED4C: Stub(ret=erase, args=2), 0x13D8C: Stub(ret=entry_reader(kinds, *read_fail), args=2),
             0x13AC0: Stub(ret=walker(walk), args=2),
             0x1ED30: Stub(ret=step_copy(copy), args=4, view=lambda m, a: (a[1], cbytes(m, a[2], 4), a[3])),
             0x1EDD0: Stub(ret=0x1234, args=1), 0x680CC: Stub(ret=0, args=2), 0x33190: Stub(ret=0x4321, args=1),
             0x1320C: Stub(ret=header_reader(*head), args=3, view=lambda m, a: (a[0], a[1])),
             0x13160: Stub(ret=write, args=3, view=lambda m, a: (a[0], a[1], cbytes(m, a[2], 28))),
             0x131D4: Stub(args=1), 0x142D8: Stub(ret=rescan, args=1)}
    add(Scenario(name="misc_h2.compact_log." + name, function=0x14108, args=(OBJ,), ram=RAM, init=init or log_object(), out=[(OBJ + 160, 32)],
                 stubs=stubs, real=(0x58948,), note=note))


def step_copy(results):
    def f(m, a):
        n = m.state.get("copies", 0)
        m.state["copies"] = n + 1
        return results[min(n, len(results) - 1)]
    return f


case("three_entries", note="entries of kind 1 and 2 are copied, kind 3 is skipped, then the header with count plus one is written")
case("empty", init=log_object(end=START), note="nothing to copy: header read, written and the windows swapped")
case("erase_fails", erase=-3, note="the erase failure prints the log error text and gives -1")
case("erase_error_big", erase=-0x7FFFFFFF, note="any negative erase result gives -1")
case("read_fails", read_fail=(1, -4), note="a failed entry read ends in the error report")
case("copy_fails", copy=(0, -2), note="a failed copy prints the flash error text first")
case("walk_end_5", walk=(0, -5), note="-5 from the walk ends the copying and goes on")
case("walk_end_11", walk=(-11,), note="-11 ends the copying and goes on")
case("walk_fails", walk=(0, -3), note="any other negative walk result fails")
case("header_fails", head=(-6, 0), note="a failed header read fails")
case("write_fails", write=-8, note="a failed header write fails")
case("rescan_fails", rescan=-2, note="a failed rescan is reported and gives -1")
case("rescan_ok_large", rescan=123, note="a good rescan result is returned as it is")
case("side_one", init=log_object(bits=9, side=1), note="the other window: erase mask 1 << (bits - side + 1), header index 1 - side")
case("side_big", init=log_object(bits=0x1F, side=0, cursor=64), note="a mask shift of 32 wraps to 0 as 32 bits, a cursor start to be overwritten")
case("first_end_equal", init=log_object(start=0x1000, end=0x1000), kinds=(1,), note="start equal to end: no entry is read")

# ---- 0x525c: the restart after the boot stack set-up
STATUS = (12, 0)
for i, (cpu, node, f6, f0, local) in enumerate((
        (0, 0, 0, 0, 0), (1, 3, 0xFFFFFFFFFFFFFFFF, 0xFFFFFFFFFFFFFFFF, 0x7F), (3, 0x7F, 0x10, 0x40002, 0x100), (0x1F, 0x1234, 0x40, 0x5, 0x1_0000_0001),
        (0x20, 0xFF, 0xAB, 0x4_0000, 0))):
    add(Scenario(name="misc_h2.restart_with_cleared_caches.%d" % i, function=0x525C, ret_bits=0, dev={CPU_NUM: cpu, NODE_REG: node << 32 | 0x1234},
                 regs={"f6": f6, "f0": f0}, fout=(0, 6),
                 stubs={0x5C54: Stub(args=0), 0x2EF0: Stub(args=0), 0x2F80: Stub(args=0), 0x2FFC: Stub(args=0), 0x5DD8: Stub(args=1),
                        0x6B5D0: Stub(ret=local, args=0), 0x3AC8: Stub(args=1), 0x68F48: Stub(args=2)},
                 reach=(("CALL",),), note="bit 4 of $f6 set, the cache tag clears, the node to 0x5dd8, sp from the slot, the node and slot calls, two bits of $f0 cleared"), count=True)

# ---- 0x5380: Status bits for the floating-point registers, then on into 0x5390
for i, status in enumerate((0, 0x30, 0xFFFFFFFF, 0x24000000, 0x1000FF01)):
    add(Scenario(name="misc_h2.enable_float_registers_in_status.%d" % i, function=0x5380, ret_bits=0, cp0={STATUS: status},
                 regs={"at": 1, "a0": 2, "a1": 3, "a2": 4, "v0": 5, "v1": 6}, fout=tuple(n for n in range(6, 30) if n != 26),
                 note="Status or 0x24000000, then the register parking of 0x5390 runs as SGI's"), count=True)

# ---- 0x5608: the fatal-reset entry
for i, (level, cpu, line, text) in enumerate(((0, 0, 253, 0x1111), (1, 1, 253, 0x2222), (2, 5, 7, 0x3333), (3, 2, 0, 0x4444), (-4 & M64, 0x20, 1, 0x5555),
                                              (0x100, 0, 2, 0), (0x7FFFFFFF, 3, 3, 3))):
    add(Scenario(name="misc_h2.fatal_reset_entry.%d" % i, function=0x5608, args=(level, line, text), ret_bits=0, dev={CPU_NUM: cpu}, regs={"ra": 0x1234560},
                 cp0={STATUS: 0x30},
                 stubs={0x6B600: Stub(args=0), 0x5010: Stub(args=0), 0x518C: Stub(args=0), 0x525C: Stub(args=0),
                        0x43D70: Stub(stop=True, args=4, name="report")},
                 reach=(("CALL",),), note="level 0, 1 and 2 pick the cache, boot or restart set-up; any other level is negated; then the report with the arguments and the caller"), count=True)
