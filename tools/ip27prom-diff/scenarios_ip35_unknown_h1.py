"""Package ip35-unknown-h1 of the IP35 PROM rebuild: four routines of no common family, now in Rust in ip35/prom/src/unknown.rs:
a pool address that takes its high word from the caller's $v0 (0x1273c), a word read (0x18c84), the command that switches the
console to the second UART (0x294f4) and the status 0 case that rejoins the diagnostic code routine (0x34b18).

The Rust versions retire fewer instructions than SGI's in three of them, so these scenarios do not require the same count.
"""
from harness import SENTINEL, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

POOL = 0xC000_0000_1FC7_6FA8
REC = 0xC000_0000_1FC8_A958


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x1273c: the pool address, high word from the caller's $v0
for i, (v0, note) in enumerate([
        (0xC000, "the high word the address is meant to have"),
        (0, "a zero v0 gives the bare low part"),
        (0x1234_5678_9ABC_DEF0, "only the low 32 bits of v0 are shifted up"),
        (M64, "every bit set"),
        (0x8000_0000, "bit 31 of v0 reaches bit 63")]):
    add(Scenario(name="pool_address_with_caller_high.%d" % i, function=0x1273C, regs={2: v0}, note=note))

# ---- 0x18c84: a 32-bit word read, sign-extended
for i, (val, note) in enumerate([
        (0x1234_5678, "a positive word"),
        (0x8000_0000, "bit 31 set sign-extends"),
        (0xFFFF_FFFF, "all ones is -1"),
        (0, "zero"),
        (0x7FFF_FFFF, "the largest positive word")]):
    add(Scenario(name="read_word.%d" % i, function=0x18C84, args=(BUF + 0x100,), ram=RAM, init=[(BUF + 0x100, word(val)), (BUF + 0x104, word(0xDEAD_BEEF))],
                 note=note))

# ---- 0x294f4: the command that switches the console to the second UART
PRINT = lambda: Stub(ret=[0x1001, 0x1002], args=1, view=lambda m, a: (a[0] - POOL,))
for i, (ok, last, note) in enumerate([
        (1, 0x55, "the scratch register test passes: the switching line, the record call and a newline; the newline write's value comes back"),
        (1, 0, "a zero from the newline write comes back"),
        (1, 0xFFFF_FFFF_FFFF_FFFF, "a full-width value from the newline write"),
        (0, 0x55, "the test fails: the not-responding line, whose print result comes back"),
        (2, 0x66, "any nonzero test result counts as a pass"),
        (0, 0, "the test fails with a quiet newline stub")]):
    add(Scenario(name="switch_to_second_uart_command.%d" % i, function=0x294F4, ram=RAM, regs={"gp": GP},
                 init=[(GP - 31496, dword(POOL)), (GP - 31480, dword(REC))],
                 stubs={0x437C4: Stub(ret=ok, args=0), 0x680CC: PRINT(), 0x697BC: Stub(ret=0x99, args=1, view=lambda m, a: (a[0] - REC,)),
                        0x3C9AC: Stub(ret=last, args=1)}, note=note))

# ---- 0x34b18: the status 0 case, entered with the frame 0x34abc set up (saved return address at the stack pointer)
SP = STACK_TOP - 0x1000
for i, (a0, a1, note) in enumerate([
        (0, 0xFF, "the code goes to the report as 0 whatever $a1 held"),
        (0x123, 0x77, "other registers are not read"),
        (M64, M64, "all ones in both")]):
    add(Scenario(name="diag_code_zero_case.%d" % i, function=0x34B18, args=(a0, a1), init=[(SP, dword(SENTINEL))], ret_bits=64,
                 stubs={0x6280C: Stub(ret=0x4321, args=2)}, note=note))
