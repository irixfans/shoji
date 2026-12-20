"""Package ip35-misc-h3 of the IP35 PROM rebuild: the decompressor's output flush (0x2f420), the diagnostic code for a status
(0x34abc, with its end 0x34b04 as a function of its own), the cache tag clear command (0x38a8c), the memory module printers
(0x55180, 0x5573c) and the partition fence routine (0x5ab38), in ip35/prom/src/{decompress,diag,cache,memory,partition}.rs.

None of them is on the stock boot path, so no scenario requires SGI's instruction count; every callee that is not the code under
test is a stub (the byte search of 0x38a8c runs as SGI's code), and a print routine's arguments are logged as far as its format
takes them, since SGI leaves its own address in the registers after.
"""
from harness import STACK_TOP, SENTINEL, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

WINDOW = 0xC000_0000_1FC0_0000
FLASH_DATA = 0xC000_0000_1FD6_86A8      # the decompressor's state block, in the flash window
STATE = 0x1686A8                        # the same block as an offset into the image


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def slots(*pairs):
    return [(GP + off, dword(WINDOW + target)) for off, target in pairs]


# ---- 0x2f420: hand the bytes held in the window to the sink and empty it
WIN = BUF + 0x200
SINK = 0x3C9AC
for i, (held, out_len, data) in enumerate(((0, 7, b""), (1, 0, b"A"), (5, 100, b"hello"), (3, 0xFFFFFFFE, b"\x00\xff\x80"),
                                           (16, 0x7FFFFFF0, bytes(range(1, 17))), (0, 0xFFFFFFFF, b"zz"))):
    add(Scenario(name="misc_h3.flush_output.%d" % i, function=0x2F420, ram=RAM, ret_bits=0,
                 patch=[(STATE + 23344, dword(WIN)), (STATE + 23352, word(held)), (STATE + 23384, dword(WINDOW + SINK)), (STATE + 23392, word(out_len))],
                 init=[(WIN, data)], out=[(FLASH_DATA + 23352, 4), (FLASH_DATA + 23392, 4)],
                 stubs={0x2F6AC: Stub(ret=0, args=2, view=lambda m, a: (a[0], a[1])), SINK: Stub(ret=0, args=1, view=lambda m, a: a[:1])},
                 note="nothing held: nothing happens; else the checksum, each held byte to the sink, the count added to the output length, none held"))

# ---- 0x34abc and its end 0x34b04: the diagnostic code for a status (SGI's version jumps to the case stubs, which run as SGI's code)
CASES = (0x34B04, 0x34B18, 0x34B20, 0x34B28, 0x34B30, 0x34B38, 0x34B40, 0x34B48)
SP = STACK_TOP - 0x1000
for i, status in enumerate((0, -1, -2, -3, -4, -5, -6, -7, -8, -9, 1, -10, 100, M64 - 99, 0x8000_0000, 0x7FFF_FFFF, 1 << 63, (1 << 63) - 1)):
    add(Scenario(name="misc_h3.diag_code_for_status.%d" % i, function=0x34ABC, args=(status & M64,), ret_bits=64,
                 real=CASES, stubs={0x6280C: Stub(ret=lambda m, a: 0x7000 | a[1], args=2)},
                 note="the code for the status goes to the report with no group; any status outside 0 to -9 gives 151"))
for i, (a0, a1) in enumerate(((0x12, 0), (M64, 151), (0, M64), (0x1234, 0x1_0000_0096))):
    add(Scenario(name="misc_h3.diag_code_rejoin.%d" % i, function=0x34B04, args=(a0, a1), init=[(SP, dword(SENTINEL))], ret_bits=64,
                 stubs={0x6280C: Stub(ret=0x4000 + i, args=2)},
                 note="the code in $a1 goes to the report with the first argument cleared, then the frame the caller set up is left"))

# ---- 0x38a8c: clear cache tags by the letters of the argument
DEV = BUF + 0x3000
POPB, STRCPY, REFUSE, FIND, SCACHE, ICACHE, DCACHE, PRINT = 0x3D28C, 0x675C8, 0x3A100, 0x57264, 0x3A200, 0x3A300, 0x3A400, 0x680CC
CLEAR = slots((-31000, POPB), (-30992, STRCPY), (-31016, REFUSE), (-30984, FIND), (-31240, SCACHE), (-31192, ICACHE), (-31216, DCACHE),
              (-31392, PRINT)) + [(GP - 31400, dword(WINDOW + 0x6EFA8))]


def text_writer(text, dst):
    def f(m, a):
        m.model.write(a[dst], text + b"\0")
        return 0
    return f


for i, (flag, text, refuse) in enumerate(((0, b"s", 0), (1, b"s", 0), (1, b"i", 0), (1, b"d", 0), (1, b"id", 0), (1, b"sid", 0), (1, b"x", 0),
                                          (1, b"", 0), (1, b"di", 0), (0, b"s", 1), (1, b"ixd", 0), (0, b"i", 0))):
    add(Scenario(name="misc_h3.clear_cache_tags_command.%d" % i, function=0x38A8C, args=(DEV, flag), ram=RAM, regs={"gp": GP}, init=CLEAR, ret_bits=0,
                 real=(FIND,),
                 stubs={POPB: Stub(ret=text_writer(text, 1), args=2, view=lambda m, a: (a[0],)),
                        STRCPY: Stub(ret=text_writer(text, 0), args=2, view=lambda m, a: (a[1],)),
                        REFUSE: Stub(ret=refuse, args=2, view=lambda m, a: (a[0], a[1])),
                        SCACHE: Stub(ret=0, args=0), ICACHE: Stub(ret=0, args=0), DCACHE: Stub(ret=0, args=0),
                        PRINT: Stub(ret=0, args=1, view=lambda m, a: a[:1])},
                 note="s alone clears the secondary cache; else i and d each clear theirs; no letter prints the message; a refused mode does nothing"))


# ---- 0x55180 and 0x5573c: the memory modules a failed address can lie in
def printer(counts):
    """A print routine whose argument count follows its text: `counts` maps the text's offset in the pool to the arguments it takes."""
    def view(m, a):
        base = WINDOW + 0x76FA8          # the pool slot's value (the little-endian run stores the slot in the CPU's order, so it is not read back)
        return tuple(a[:counts.get(a[0] - base, 1)])
    return Stub(ret=0, args=4, view=view)


NODEREG = BUF + 0x400
BANKS = [(GP - 32104, dword(NODEREG)), (GP - 28904, dword(WINDOW + 0x8A2F8)), (GP - 28952, dword(WINDOW + 0x6EFA8)),
         (GP - 28944, dword(WINDOW + 0x76FA8))]
N1REG = (BUF + 0x4000 + (1 << 33)) & M64
LINES = {18472: 4, 18640: 4}
for i, (node, bank, premium, mask, mask2, mask3, swap) in enumerate((
        (0, 0, 0, M64, 0, 0, 0), (0, 0, 1, M64, 0, 0, 1 << 3), (0, 2, 0, 0xF, 0x1, 0x2, 0), (0, 2, 1, 0xFF, 0xF0, 0xF, 1 << 11),
        (0, 5, 1, 1, M64, M64, 0), (0, M64 - 2, 0, M64, 0, 0, 1 << 59), (0, 1, 1, 0x80, 0x1, 0x100, 1 << 3), (0, 0, 0, 0, M64, M64, 0),
        (1, 4, 1, M64, 0, 0, 1 << 19))):
    reg = NODEREG if node == 0 else N1REG
    add(Scenario(name="misc_h3.print_dimm_location.%d" % i, function=0x55180, args=(node, bank & M64, premium, mask, mask2, mask3),
                 ram=RAM + [(N1REG - 8, N1REG + 0x100)], regs={"gp": GP}, init=BANKS + [(reg + 8, dword(swap))], ret_bits=0,
                 stubs={0x680CC: printer(LINES)},
                 note="the table by the bank register's bit, each entry whose mask meets the walk's mask; a kind of 2 or 3 changes the mask"))
for i, (node, bank, kind, mask, premium, swap) in enumerate((
        (0, 0, 0, M64, 0, 0), (0, 0, 1, M64, 1, 1 << 3), (0, 2, 0, 0xF, 1, 0), (0, 2, 1, 0xFF, 1, 1 << 11), (0, 3, 5, 1, 0, 0),
        (0, M64 - 2, 1, M64, 1, 1 << 59), (0, 1, 2, 0x80, 1, 1 << 3), (0, 0, 0, 0, 1, 0), (1, 4, 1, M64, 1, 1 << 19), (0, 0x7FFFFFFF, 1, M64, 1, 0))):
    reg = NODEREG if node == 0 else N1REG
    add(Scenario(name="misc_h3.print_dimm_location_short.%d" % i, function=0x5573C, args=(node, bank & M64, kind, mask, premium),
                 ram=RAM + [(N1REG - 8, N1REG + 0x100)], regs={"gp": GP}, init=BANKS + [(reg + 8, dword(swap))], ret_bits=0,
                 stubs={0x680CC: printer(LINES)},
                 note="the three or five entry table by the bank register's bit; the module is the bank plus the kind unless a premium part shows its own number"))

# ---- 0x5ab38: erect the partition fences
TBL = BUF + 0x1000
FENCE = BUF + 0x8000
FENCE1 = (FENCE + (1 << 33)) & M64
IPT, CHECK, P67, P68 = 0x5306C, 0x528DC, 0x67D4C, 0x680CC
FENCES = [(GP - 31992, dword(FENCE)), (GP - 28888, dword(WINDOW + 0x76FA8)), (GP - 28872, dword(WINDOW + 0x6EFA8))]
FMT = {23936: 4, 23856: 2, 24000: 3, 24072: 3}


def table(entries, master, count=None):
    """The table image: the entry count at +8, the master entry's index at +28, then 1,024-byte entries as (offset, bytes) lists."""
    image = bytearray(0x400 * len(entries))
    image[8:12] = (len(entries) if count is None else count).to_bytes(4, "big")
    image[28:32] = master.to_bytes(4, "big")
    for n, fields in enumerate(entries):
        for off, data in fields:
            image[n * 0x400 + off:n * 0x400 + off + len(data)] = data
    return bytes(image)


def hub(node, flags, part, bit1, kind=1):
    return [(32, bytes([kind])), (34, node.to_bytes(2, "big")), (36, flags.to_bytes(4, "big")), (40, bytes([part])), (51, bytes([2 if bit1 else 0]))]


def router(part, ports, name=0x1122334455667788):
    return [(32, bytes([2])), (40, name.to_bytes(8, "big")), (193, bytes([part]))] + [(67 + 16 * j, bytes([2 if ports >> j & 1 else 0])) for j in range(8)]


def fences(name, entries, master, lookups, checks, count=None):
    add(Scenario(name="misc_h3.erect_fences.%s" % name, function=0x5AB38, args=(TBL,), ram=RAM + [(FENCE1, FENCE1 + 0x100)], regs={"gp": GP},
                 init=FENCES + [(TBL, table(entries, master, count))], out=[(FENCE + 16, 8), (FENCE1 + 16, 8)], ret_bits=0,
                 stubs={IPT: Stub(ret=lookups, args=4, view=lambda m, a: (a[0] - TBL, a[1], a[2], a[3])),
                        CHECK: Stub(ret=checks, args=5, view=lambda m, a: tuple(a[:5])),
                        P67: Stub(ret=0, args=4, view=lambda m, a: tuple(a[:next_count(m, a)])),
                        P68: Stub(ret=0, args=4, view=lambda m, a: tuple(a[:next_count(m, a)]))},
                 note="hubs of the master's partition get their fence register set (cleared by bit 1 at +51); routers of it are looked up and checked"))


def next_count(m, a):
    base = WINDOW + 0x76FA8          # the pool slot's value, which the little-endian run stores in the CPU's order
    return FMT.get(a[0] - base, 1)


fences("hubs", [hub(0, 0, 3, 0), hub(1, 0, 3, 1), hub(0, 0x10000000, 3, 0), hub(1, 0, 4, 0), hub(0, 0, 3, 0, kind=3)], 0, [0], [0])
fences("empty", [hub(0, 0, 3, 0)], 0, [0], [0], count=0)
fences("routers_found", [hub(0, 0, 3, 0), router(3, 0x00), router(3, 0xA5), router(3, 0xFF), router(4, 0x0F)], 0, [0x1000, 0x2000, 0x3000], [0, 1, 1, 0, 1, 0])
fences("router_missing", [hub(0, 0, 3, 0), router(3, 0x81), router(3, 0x7E)], 0, [M64, 0x500], [1, 1, 0, 1])
fences("checks", [hub(0, 0, 3, 0), router(3, 0x3C)], 0, [0x42], [1, 0])
fences("checks_second", [hub(0, 0, 3, 0), router(3, 0x3C)], 0, [0x42], [0, 1])
fences("master_elsewhere", [hub(0, 0, 9, 0), hub(1, 0, 7, 1), router(7, 0x11), router(9, 0x22)], 1, [0x77, 0x88], [1, 1, 1, 1])
fences("negative_partition", [hub(0, 0, 0x85, 0), router(0x85, 0x04), router(5, 0x08)], 0, [0x99, 0x98], [1, 1])
