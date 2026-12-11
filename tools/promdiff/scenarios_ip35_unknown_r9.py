"""Package ip35-unknown-r9 of the IP35 PROM rebuild: fourteen routines of no common family, now in their subsystems: the router
counters and serial number commands, the bridge error dump, a symbol lookup and the dump command, a word list with a table
read, and the processor setting decoder (ip35/prom/src/unknown.rs); the symbol and address formatter (console.rs), the module
NIC and serial number prints and the bus transfer (nic.rs), the sector erase loop (flash.rs), a register byte read (hub.rs)
and a two-word pad (util.rs).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Callees
are stubs; locals live at different stack addresses on the two sides, so a stack address is logged as "stk".
"""
from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, CPU_NUM, GP, M64, RAM, dword, word

POOL = 0xC000_0000_1FC7_6FA8
NAMES = 0xC000_0000_1FC6_EFA8
CODE = 0xC000_0000_1FC0_0000
PLAT = 0x9000_0000_1400_0000
ARGS = BUF + 0x40


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def stk(x):
    return "stk" if STACK_TOP - STACK_SIZE <= x <= STACK_TOP else x


def pool_view(n):
    """A print: the format as a pool offset and the first n - 1 arguments (a stack address is "stk")."""
    return lambda m, a: (a[0] - POOL,) + tuple(stk(x) for x in a[1:n])


PRINT = lambda n: Stub(ret=0, args=n, view=pool_view(n))
POP = lambda *v: Stub(ret=list(v), args=1, view=lambda m, a: (a[0] - ARGS,))


def put(addr_arg, value):
    """A stub result that stores a doubleword at the pointer in argument `addr_arg` first."""
    def f(m, a):
        m.model.write(a[addr_arg], dword(value))
        return 0
    return f


# ---- 0x16b64 and 0x1e200: the platform check shared by the router commands
READS = [("idle", [0x1000]), ("nibble2", [0x2BEE]), ("p4_p4", [0x4000, 0x4BEE]), ("p4_8_8", [0x4BEE, 0x8000, 0x8000]),
         ("p4_2_8", [0x4000, 0x2000, 0x8BEE]), ("p4_2_4", [0x4BEE, 0x2000, 0x4000]), ("p4_1_1", [0x4000, 0x1000, 0x1000]),
         ("p4_f_8", [0x4000, 0xF000, 0x8000]), ("high_bits", [0xDEAD_BEEF_0000_4FFF, 0xAAAA_AAAA_AAAA_8000, 0x3_0000_8000])]
for tag, seq in READS[:7]:
    for i, route in enumerate((0x1234, M64)):
        add(Scenario(name="router_counters_command.%s.%d" % (tag, i), function=0x16B64, args=(ARGS,), ret_bits=0, dev={PLAT: seq},
                     stubs={0x3D28C: POP(route), 0x168D4: Stub(ret=0, args=1), 0x680CC: PRINT(2)},
                     note="a platform field other than 4 reports the router counters; 4 names the platform by the next reads (4, 8, else)"))
for tag, seq in READS[7:]:
    add(Scenario(name="router_counters_command.%s" % tag, function=0x16B64, args=(ARGS,), ret_bits=0, dev={PLAT: seq},
                 stubs={0x3D28C: POP(7), 0x168D4: Stub(ret=0, args=1), 0x680CC: PRINT(2)}, note="only bits 15:12 of each read count"))

for tag, seq in READS:
    for flag, popped in ((0, 5), (1, 0x8001), (M64, 0x12345678)):
        if flag != 1 and seq not in ([0x1000], [0x4000, 0x4BEE]):
            continue
        add(Scenario(name="router_serial_command.%s.%x" % (tag, flag & 0xF), function=0x1E200, args=(ARGS, flag), ret_bits=0, dev={PLAT: seq},
                     stubs={0x3D28C: POP(popped), 0x6B5D0: Stub(ret=3, args=0), 0x24EF0: Stub(ret=0, args=3, view=lambda m, a: (a[0], a[1])),
                            0x27B70: Stub(ret=0x1234, args=1), 0x680CC: PRINT(2)},
                     note="the popped node only with a flag; the read serial number is printed, a platform field of 4 names the platform"))
for i, (r, value) in enumerate(((0, 0xABC), (5, 0), (M64, 0), (0x100000000, 0), (0, M64))):
    add(Scenario(name="router_serial_command.read.%d" % i, function=0x1E200, args=(ARGS, 1), ret_bits=0, dev={PLAT: [0x1000]},
                 stubs={0x3D28C: POP(9), 0x6B5D0: Stub(ret=2, args=0),
                        0x24EF0: Stub(ret=lambda m, a: (m.model.write(a[2], dword(value)), r)[1], args=3, view=lambda m, a: (a[0], a[1])),
                        0x27B70: Stub(ret=0x4321, args=1), 0x680CC: PRINT(2)},
                 note="a zero result prints the value read, else the text of the result"))

# ---- 0x18288: the bridge error dump
HEAD = 0xA800_0000_0200_0000


def entry(kind, node):
    return bytes([0] * 32) + bytes([kind]) + b"\0" + (node & 0xFFFF).to_bytes(2, "big") + bytes(1024 - 36)


def config(node, magic, entries):
    rec = (node << 33) | HEAD
    data = word(magic) + word(0) + word(len(entries)) + bytes(1012)
    data = data[:8] + word(len(entries)) + data[12:]
    for e in entries:
        data += e
    return rec, data


def dump_scn(name, flags, node=0, magic=0x50434647, entries=(), popped=(0x1234,), changes=None, note=""):
    rec, data = config(node, magic, entries)

    def seen(m, a):
        if changes is not None:
            m.model.write(rec + 8, word(changes))
        return 0
    add(Scenario(name="dump_bridge_error_state.%s" % name, function=0x18288, args=(ARGS, flags), ret_bits=0,
                 ram=[(rec, rec + 0x2000)] + RAM, init=[(rec, data)],
                 stubs={0x6B5D0: Stub(ret=node, args=0), 0x18250: Stub(ret=0, args=0), 0x3D28C: POP(*popped), 0x680CC: PRINT(1),
                        0x18008: Stub(ret=seen, args=1)},
                 note=note))


for i, p in enumerate((0x1234, 0x8001, 0xFFFF, M64, 0x12345678)):
    dump_scn("popped.%d" % i, 1, popped=(p,), note="with bit 0 the popped node, sign-extended from 16 bits, is reported")
dump_scn("flag_high", 0x101, note="only bit 0 counts")
dump_scn("bad_magic", 0, magic=0x50434648, note="a record without the magic prints two lines")
dump_scn("empty", 0, entries=[], note="no entries: only the closing line")
dump_scn("types", 0, entries=[entry(1, 5), entry(2, 6), entry(1, 0xFFFF), entry(0, 7), entry(1, 0x8000)], note="type 1 entries with a node other than -1 are reported")
dump_scn("types_n1", 0, node=1, entries=[entry(1, 9), entry(1, 10)], note="the record of node 1 sits at a different address")
dump_scn("count_drops", 0, entries=[entry(1, 3), entry(1, 4), entry(1, 5)], changes=1, note="the count is read again after each report")
dump_scn("negative_count", 0, entries=[entry(1, 3)], changes=0xFFFFFFFF, note="a count that turns negative ends the walk")

# ---- 0x18b90: a word list with a table read
TABLE = 0xC000_0000_1FD3_9A18
LIST = BUF + 0x100
COUNT = BUF + 0x80
for i, (value, group, words) in enumerate([(5, 0, [1, 2, 3]), (2, 1, [1, 2, 3]), (3, 2, [1, 2, 3]), (1, 0, [1]), (9, 3, []), (0xFFFFFFFFFFFFFFFF, 1, [5, 0xFFFFFFFF]),
                                          (0x1_0000_0003, 0, [3, 4]), (7, 0, [7, 7]), (4, 31, [1, 2, 3, 4, 5, 6])]):
    add(Scenario(name="note_value_and_read_entry.%d" % i, function=0x18B90, args=(value, group, COUNT, LIST), ram=RAM,
                 init=[(COUNT, word(len(words))), (LIST, b"".join(word(w) for w in words))], out=[(COUNT, 4), (LIST, 64)],
                 note="the word is appended unless found (a 32-bit element equals the 64-bit value only sign-extended); the table doubleword at value + 32 * group"))
add(Scenario(name="note_value_and_read_entry.negative_count", function=0x18B90, args=(2, 0, COUNT, LIST + 16), ram=RAM,
             init=[(COUNT, word(0xFFFFFFFE)), (LIST, bytes(32))], out=[(COUNT, 4), (LIST, 32)], note="a negative count appends below the list"))

# ---- 0x18c8c: the symbol and address text
BUFFER = BUF + 0x300


def symbol(name, off):
    def f(m, a):
        m.model.write(a[1], dword(off))
        return name
    return f


for i, (name, off, omit) in enumerate([(0, 0, 0), (0, 0x40, 1), (NAMES + 0x1000, 0x1C, 0), (NAMES + 0x1000, 0x1C, 1), (NAMES + 0x2000, 0, 0),
                                       (NAMES + 0x2000, 0, 1), (NAMES + 0x2000, 0, 1 << 32), (NAMES + 0x2000, M64, 1), (NAMES + 0x2000, 8, M64)]):
    add(Scenario(name="format_symbol_address.%d" % i, function=0x18C8C, args=(0x1234_5678_9ABC + i, BUFFER, omit),
                 stubs={0x18AC0: Stub(ret=symbol(name, off), args=2, view=lambda m, a: (a[0],)),
                        0x675F4: Stub(ret=7, args=4, view=lambda m, a: (a[0], a[1] - NAMES, a[2] if a[1] - NAMES == 17840 else a[2] - NAMES) +
                                      ((a[3],) if a[1] - NAMES == 17848 else ()))},
                 note="no symbol: hexadecimal; a zero offset with the flag: the bare name; else the name and the offset; the buffer comes back"))

# ---- 0x1a684: the symbol of a record
BLOCK = lambda n: (((n << 33) + 0x9600_0000_0000_0000) & (2**64 - 1)) | 0x2000
STRUCT = lambda k: BUF + 0x1000 + 0x100 * k
STATIC_TABLE, STATIC_BASE, STATIC_COUNT = 0xC000_0000_1FD2_C5B0, 0xC000_0000_1FD3_3630, 0xC000_0000_1FD3_8A90


def symbol_scn(name, f0, nodes, ptrs, structs, results, note):
    init, ram, dev = [], list(RAM), {}
    for n, p in zip(nodes, ptrs):
        ram.append((BLOCK(n) & ~0xFFF, (BLOCK(n) & ~0xFFF) + 0x1000))
        init.append((BLOCK(n) + 0xD0, dword(p)))
    for k, (cnt, table, base) in structs.items():
        init.append((STRUCT(k) + 0x2C, word(cnt)))
        init.append((STRUCT(k) + 0x30, dword(table)))
        init.append((STRUCT(k) + 0x38, dword(base)))
    add(Scenario(name="find_symbol_for_record.%s" % name, function=0x1A684, args=(ARGS,), ret_bits=32, ram=ram, init=init,
                 stubs={0x3A20: Stub(ret=f0, args=0), 0x6B5D0: Stub(ret=nodes, args=0),
                        0x62C8: Stub(ret=results, args=4, view=lambda m, a: (stk(a[0]) if a[0] != ARGS else "arg", a[1], a[2], a[3] & 0xFFFFFFFF))},
                 note=note))


N = [1, 2, 3, 4, 5]
FULL = {k: (10 * (k + 1), 0x1000 * (k + 1), 0x100 * (k + 1)) for k in range(1, 6)}
symbol_scn("flag_clear", 0, N, [STRUCT(k) for k in N], FULL, [4], "without the flag in the floating-point status the PROM's own table is used")
symbol_scn("flag_other_bits", 0xFFFF_DFFF, N, [STRUCT(k) for k in N], FULL, [-1], "only bit 13 of the status counts")
symbol_scn("no_pointer", 0x2000, N, [0] * 5, {}, [6], "a zero pointer in the local block falls back")
symbol_scn("no_table", 0x2000, N, [STRUCT(1)] * 5, {1: (3, 0, 0x500)}, [9], "a zero table pointer falls back")
symbol_scn("found", 0x2000, N, [STRUCT(k) for k in N], FULL, [12], "the count, base and table come from the structures of the third, fourth and fifth calls")
symbol_scn("found_ones", 0x2000, [0, 0, 0, 0, 0], [STRUCT(1)] * 5, {1: (0x80000000, 0x1230, 0x4560)}, [0], "the loaded table gives the result as it is")
symbol_scn("not_found", 0x2000, N, [STRUCT(k) for k in N], FULL, [-1, 17], "-1 from the loaded table tries the PROM's table")
symbol_scn("flag_high_ptr", 0xFFFF_FFFF_FFFF_2000, [0x7F, 0x7F, 1, 1, 2], [STRUCT(1), STRUCT(1), STRUCT(1), STRUCT(2), STRUCT(3)],
           {1: (1, 0x11, 0x22), 2: (2, 0x33, 0x44), 3: (3, 0x55, 0x66)}, [2], "each field comes from its own call's node")

# ---- 0x1a7c8: the dump command
REC_VIEW = lambda m, a: (int.from_bytes(m.model.read(a[0] + 8, 8), "big"),)


def lookup(entry_addr, length, result):
    def f(m, a):
        m.model.write(a[0] + 8, dword(entry_addr))
        m.model.write(a[0] + 16, word(length))
        return result
    return f


def dump_words(name, args, popped, lookup_ret=None, keys=(0,), steps=(4,), note=""):
    stubs = {0x3D28C: POP(*popped), 0x5C3C4: Stub(ret=list(keys), args=1, view=lambda m, a: (a[0] - ARGS,)),
             0x1A664: Stub(ret=list(steps), args=1)}
    if lookup_ret is not None:
        stubs[0x1A684] = Stub(ret=lookup_ret, args=1, view=REC_VIEW)
    add(Scenario(name="dump_words_command.%s" % name, function=0x1A7C8, args=(ARGS, args), ret_bits=0, stubs=stubs, note=note))


dump_words("symbol_len", 1, [0x2000], lookup(0x1F00, 0x100, 0), keys=[0] * 8, steps=[16], note="no count: the words from the address to the end of the symbol")
dump_words("symbol_not_found", 0, [0x2000], lookup(0x1F00, 0x100, -1), keys=[0] * 20, steps=[4], note="not found: 12 words")
dump_words("symbol_short", 1, [0x2000], lookup(0x1000, 4, 0), keys=[0] * 20, steps=[4], note="a length below the offset gives 12")
dump_words("symbol_exact", 1, [0x2100], lookup(0x2000, 0x108, 5), keys=[0] * 20, steps=[4], note="a length that leaves one word")
dump_words("count_given", 2, [5, 0x3000], keys=[0] * 8, steps=[8], note="a popped count of 5 and steps of two words")
dump_words("count_many", 7, [3, 0x3000], keys=[0] * 8, steps=[4, 12], note="args of 2 or more pop the count")
dump_words("count_zero", 2, [0, 0x3000], keys=[0], steps=[4], note="a zero count prints nothing")
dump_words("count_negative", 2, [M64, 0x3000], lookup(0x2F00, 0x40, 0), keys=[0] * 20, steps=[4], note="a negative count is looked up")
dump_words("count_32bit_negative", 2, [0x1_FFFF_FFFF, 0x3000], lookup(0x2F00, 0x40, 0), keys=[0] * 20, steps=[4], note="the count is a 32-bit value")
dump_words("key_stops", 2, [9, 0x4000], keys=[0, 0, 1], steps=[4], note="the key check ends the run")
dump_words("steps_negative", 2, [3, 0x4000], keys=[0] * 5, steps=[M64 - 3, 4], note="a negative step adds words")

# ---- 0x1ad64: the module NIC
for i, (r, value, text) in enumerate(((0, 0x1234, 0), (0, M64, 0), (7, 0x55, 0), (-5 & M64, 0, 0x777), (-1 & M64, 0xAA, 0x888))):
    add(Scenario(name="print_module_nic.%d" % i, function=0x1AD64, ret_bits=0,
                 stubs={0x3AD4: Stub(ret=0xBEEF0000, args=0),
                        0x1AD48: Stub(ret=lambda m, a, r=r, value=value: (m.model.write(a[1], dword(value)), r)[1], args=3, view=lambda m, a: (a[0], a[2])),
                        0x1B4D8: Stub(ret=text, args=1), 0x680CC: PRINT(2)},
                 note="a result below zero prints the text of the code; else the value"))

# ---- 0x1d2c8: the bus transfer
IDS = BUF + 0x200
KINDS = [("no_bit10", 0x10), ("no_bit10_b", 0x30F), ("k400", 0x400), ("k400_f", 0x40F), ("k410", 0x410), ("k41f", 0x41F), ("k420", 0x420),
         ("k42f", 0x42F), ("k430", 0x430), ("k500", 0x500), ("high_bits", 0xFFFF_0000_0000_0420)]


def transfer(name, flags, a1=3, a2=7, claim=0x55, r502=0, r500=0, note="bus transfer"):
    add(Scenario(name="run_bus_transfer.%s" % name, function=0x1D2C8, args=(IDS, a1, a2, flags), ram=RAM,
                 init=[(IDS, dword(0x1111_2222_3333_4444) + dword(0x5555_6666_7777_8888))],
                 stubs={0x3AD4: Stub(ret=0xAA0000, args=0), 0x640F4: Stub(ret=claim, args=2), 0x63E18: Stub(ret=0, args=2),
                        0x502D8: Stub(ret=r502, args=4), 0x500A8: Stub(ret=r500, args=4)}, note=note))


for tag, flags in KINDS:
    transfer(tag, flags, note="bit 10 must be set; bits 7:4 pick the transfer")
transfer("claim_fails", 0x400, claim=-1 & M64)
transfer("claim_fails_nobit", 0x410, claim=-1 & M64)
transfer("shift", 0x410, a1=0x1_0003, a2=0x8000_0001, claim=0)
transfer("k400_first_fails", 0x400, r502=9)
transfer("k400_second_fails", 0x400, r500=0x2_0000_0001)
transfer("k410_fails", 0x410, r500=4)
transfer("k420_fails", 0x425, r500=M64)

# ---- 0x1e368: the serial number
for i, (pop, popped, node, r, value) in enumerate(((0, 0, 3, 0, 0x99), (1, 0x8001, 3, 0, 0xAB), (1, 0x12345, 3, 0, 0), (1, M64, 3, 0, M64), (0, 0, 0x7FFF8, 0, 1),
                                                   (1, 0x1234, 0, 1, 0), (0, 0, 9, M64, 0), (M64, 5, 2, 0, 7))):
    add(Scenario(name="print_serial_number.%d" % i, function=0x1E368, args=(ARGS, pop), ret_bits=0,
                 stubs={0x3D28C: POP(popped), 0x6B5D0: Stub(ret=node, args=0),
                        0x65F14: Stub(ret=lambda m, a, r=r, value=value: (m.model.write(a[1], dword(value)), r)[1], args=2, view=lambda m, a: (a[0],)),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - POOL,) if a[0] - POOL == 10176 else (a[0] - POOL, stk(a[1])))},
                 note="the node is popped with a flag, else the local one (sign-extended from 16 bits); a failed read prints the failure line"))

# ---- 0x1ed4c: the sector erase loop
for i, (mask, rets) in enumerate(((0, [0]), (1, [0]), (0b1010, [0]), (0b1010, [0, 5]), (0b111, [0, 0, 0]), (0x8000_0000, [0]), (0x1_0000_0000, [0]),
                                  (M64, [0] * 40), (0x8000_0001, [0, 0x1_0000_0000]), (0x1F0, [7]), (1 << 33 | 4, [0]))):
    add(Scenario(name="erase_sectors_in_mask.%d" % i, function=0x1ED4C, args=(ARGS, mask), ret_bits=64,
                 stubs={0x13034: Stub(ret=rets, args=2, view=lambda m, a: (a[0] - ARGS, a[1]))},
                 note="the low 32 bits of the mask, one call per set bit from bit 0, the first nonzero result ends the loop"))

# ---- 0x1f3a0: the processor setting decoder
REGS = 0x9200_0000_0200_0000
TABLES = BUF - 0xC0000
REC = BUF + 0x400
SLOTS = [(GP - 32648, dword(REGS)), (GP - 31576, dword(TABLES)), (GP - 32640, dword(0xC000_0000_1FD3_0000))]
ROW = lambda i, w0, w4, w8, b: (BUF + 0x76C8 + 16 * i, word(w0) + word(w4) + word(w8) + bytes(b) + b"\xEE")
CODES = [("type2", 0x2005, 0x35, 0), ("type4", 0x4003, 0x23, 1), ("type8", 0x80A7, 0xB7, 2), ("nibble", 0x1034, 4, 3), ("nibble7", 0x10F7, 7, 4),
         ("second", 0x103F, 3, 5), ("twice_f", 0x10FF, 15, 6), ("type8_low", 0x8F00, 0x10, 0), ("other_f", 0xF0AF, 15, 2)]
for tag, value, code, entry_i in CODES:
    for node in (0, 3):
        init = SLOTS + [(BUF + 0x75C8 + 4 * code, word(entry_i)), (REC, bytes([0xCC] * 0x44)),
                        ROW(entry_i, 0x81234567, 0xFEDC_BA98, 0x89AB_CDEF, (0x11, 0x22, 0x33))]
        add(Scenario(name="describe_processor_setting.%s.%d" % (tag, node), function=0x1F3A0, args=(node, REC), ram=RAM, regs={"gp": GP}, init=init,
                     dev={REGS + (node << 33): value}, out=[(REC, 0x44)],
                     note="the setting word picks a code by its bits 15:12 (2, 4, 8) or by its low nibble, then the next; the row fills the record"))
for tag, value, code in (("missing", 0x2005, 0x35), ("missing_nibble", 0x1034, 4)):
    add(Scenario(name="describe_processor_setting.%s" % tag, function=0x1F3A0, args=(1, REC), ram=RAM, regs={"gp": GP},
                 init=SLOTS + [(BUF + 0x75C8 + 4 * code, word(0xFFFFFFFF)), (REC, bytes([0xCC] * 0x44))], dev={REGS + (1 << 33): value},
                 out=[(REC, 0x44)], note="an index of -1 returns 0 and leaves the record alone"))
add(Scenario(name="describe_processor_setting.reads", function=0x1F3A0, args=(2, REC), ram=RAM, regs={"gp": GP},
             init=SLOTS + [(BUF + 0x75C8 + 4 * 0x2F, word(0)), (REC, bytes(0x44)), ROW(0, 1, 2, 3, (4, 5, 6))],
             dev={REGS + (2 << 33): [0x4FFF, 0x2FFF, 0x8F0F, 0x7777, 0x1FFF, 0x4FFF, 0x4FFF, 0x4FFF]}, out=[(REC, 0x44)],
             note="each read of the register is its own: the type read first, then the second, third and value reads"))

# ---- 0x3c688: a register byte through a global pointer
PTR = 0x9200_0000_0100_0000
for i, v in enumerate((0, 0xFF_0000_0000, 0x12_3456_789A, M64, 0xAB_CDEF_0123_4567, 0x1_0000_0000)):
    add(Scenario(name="read_register_byte.%d" % i, function=0x3C688, ram=RAM, regs={"gp": GP}, init=[(GP - 32480, dword(PTR))], dev={PTR: v},
                 note="bits 39:32 of the doubleword"))

# ---- 0x6b528: two nops that run on into 0x6b530
for i, v in enumerate((0, 5, 0xFFFF)):
    add(Scenario(name="pad_nops.%d" % i, function=0x6B528, dev={CPU_NUM: v}, note="the pad falls into the processor number read"))
