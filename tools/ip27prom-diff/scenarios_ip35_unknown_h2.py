"""Package ip35-unknown-h2 of the IP35 PROM rebuild: twelve routines of no common family, now in Rust or assembly in
ip35/prom/src/unknown.rs: the status cases of the diagnostic code routine (0x34b20 to 0x34b48), the two UART receive-byte reads
(0x3cb90, 0x3cdd8), three runs of nop padding (0x6b5f8, 0x6b85c, 0x6b8b4) and the flag-free variant of the $f1 swap (0x6b97c).

All twelve keep SGI's instruction count.
"""
from harness import SENTINEL, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, CONFIG, GP, M64, RAM, dword

ARGS_VIEW = lambda m, a: tuple(a)


def add(scn):
    scn.same_count = True
    ALL.append(scn)
    return scn


# ---- 0x34b20 to 0x34b48: the cases of 0x34abc, entered with its frame set up (return address at the stack pointer)
SP = STACK_TOP - 0x1000
for fn, code in ((0x34B20, 202), (0x34B28, 201), (0x34B30, 150), (0x34B38, 203), (0x34B40, 204)):
    for i, (a0, a1) in enumerate([(0, 0xFF), (0x123, 0), (M64, M64), (0x55, code)]):
        add(Scenario(name="diag_code_case_%x.%d" % (fn, i), function=fn, args=(a0, a1), init=[(SP, dword(SENTINEL))], ret_bits=64,
                     stubs={0x6280C: Stub(ret=0x4321 + i, args=2)},
                     note="the code goes to the report as %d whatever $a1 held, with the first argument cleared" % code))
for i, a1 in enumerate((200, 0, 151, M64, 0x1_0000_0096)):
    add(Scenario(name="diag_code_200_case.%d" % i, function=0x34B48, args=(0x77, a1), init=[(SP, dword(SENTINEL))], ret_bits=64,
                 stubs={0x6280C: Stub(ret=0x5000 + i, args=2)}, note="$a1 goes to the report as the caller left it"))

# ---- 0x3cb90, 0x3cdd8: the byte at the address a table callback gives
LOC = BUF + 0x300
for name, fn, slot, cb in (("read_uart_byte", 0x3CB90, -30488, 0x3AB0), ("read_uart_byte_b", 0x3CDD8, -30432, 0x3A8C)):
    for i, (byte, around) in enumerate([(0x41, 0), (0, 0xFF), (0x80, 0x11), (0xFF, 0), (0x7F, 0xFF), (0x01, 0x80)]):
        add(Scenario(name="h2.%s.%d" % (name, i), function=fn, ram=RAM, regs={"gp": GP},
                     init=[(GP + slot, dword(0xC000_0000_1FC0_0000 + cb)), (LOC - 1, bytes([around, byte, around]))],
                     stubs={cb: Stub(ret=LOC, args=0)},
                     note="one byte is read, zero-extended, and its neighbours are left alone"))

# ---- 0x6b5f8, 0x6b85c, 0x6b8b4: nop padding that runs on into the next function
for i, (bus, rt) in enumerate([(200_000_000, 1_250_000), (7, 9), (0, 5)]):
    add(Scenario(name="h2.pad_6b5f8.%d" % i, function=0x6B5F8, ret_bits=0, dev={CONFIG + 0x18: bus, CONFIG + 0x20: rt},
                 note="the pad falls into the counter start"))
for i, v in enumerate((0, 0xFFFF_FFFF_8000_1234, M64)):
    add(Scenario(name="h2.pad_6b85c.%d" % i, function=0x6B85C, cp0={(14, 0): v}, note="the pad falls into the EPC read"))
for i, v in enumerate((BUF, BUF + 0x100)):
    add(Scenario(name="h2.pad_6b8b4.%d" % i, function=0x6B8B4, args=(v,), ram=RAM, out=[(v, 88)],
                 note="the pad falls into the register save, which returns zero"))

# ---- 0x6b97c: $f1 stored at *old when non-null, set to 1, then the register save with $a0 = 1
for i, (a0, a1, f1) in enumerate([(0x1234, 0, 0xAAAA), (0x1234, BUF + 0x100, 0xBBBB), (0, BUF + 0x100, M64), (M64, 0, 0), (7, BUF + 0x108, 1)]):
    add(Scenario(name="h2.swap_f1_to_one.%d" % i, function=0x6B97C, args=(a0, a1), ram=RAM, regs={"f1": f1}, fout=(1,), out=[(BUF + 0x100, 16)],
                 init=[(BUF + 0x100, b"\xEE" * 16)], stubs={0x6B8C0: Stub(ret=0x77 + i, args=1)},
                 note="$f1 stored unless the pointer is null, set to 1, and the save routine called with 1"))
