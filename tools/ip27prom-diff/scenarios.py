"""One scenario per work package, each driving paths the stock boot never takes (the packages' "Unverified" lists).

Inputs are synthetic: addresses, widths and values come from the specs and the rebuild's source, and nothing of SGI's
is copied here (strings and tables stay in the user's payload and are read from it by flash offset). A scenario's
`reach` events prove the stock run took the intended path. Callee arities are the argument registers each stub logs.
"""
import random
import struct

from harness import Scenario, Stub

BUF = 0xFFFFFFFF80100000                       # a RAM window for inputs and outputs
RAM = [(BUF, BUF + 0x10000)]
LOCAL = 0x9200000001000000                     # node 0's hub registers through uncached I/O space: processor interface
NI = 0x9200000001600000                        # ... and the network interface
FLASH_PTR = 0xFFFFFFFFBFC00000                 # kseg1 alias of flash offset 0
GP = 0xC00000001FCE5028                        # the global pointer once the PROM has set it: the string pool slots hang off it
PUTC = 0xDF000                                 # a flash offset used as a function pointer the function calls


def cstr(machine, addr):
    n = 0
    while machine.model.read(addr + n, 1) != b"\0":
        n += 1
    return n


def strlen_stub(machine, args):
    return cstr(machine, args[0])


def printf_view(machine, args):
    """A printf-style stub logs its format text and only as many arguments as the format consumes."""
    fmt, n = args[0], 0
    text = b""
    while True:
        c = machine.model.read(fmt + len(text), 1)
        if c == b"\0":
            break
        text += c
    i = 0
    while i < len(text):
        if text[i:i + 1] == b"%":
            if text[i + 1:i + 2] == b"%":
                i += 1
            else:
                n += 1
        i += 1
    return (text.decode("latin-1"),) + tuple(args[1:1 + n])


def printf_stub(name="printf"):
    return Stub(0, 8, name, printf_view)


def ptr(off):
    return FLASH_PTR + off


ALL = []


def add(scn):
    ALL.append(scn)
    return scn


# ---- package a (flash 0x00000-0x01a58): the reset code, hand assembly

PI_CPU_NUM = LOCAL + 0x20
MACHINE_TYPE = 0x9000000010000090              # flash word: 0 is not an Origin 200
NMI_PROM, NMI_OS = 0x2420, 0x2510              # where the NMI path ends, inside the unrebuilt fn_02334
for epc, want in ((0xFFFFFFFFBFC01234, NMI_PROM), (0xC00000001FC12345, NMI_PROM), (0xC000000011C00080, NMI_PROM),
                  (0xFFFFFFFF80001000, NMI_OS)):
    for cpu in (0, 1):
        add(Scenario(
            "a.fn_00800.nmi_path_epc_%x_slice_%d" % (epc & 0xFFFFFFFF, cpu), 0x800,
            cp0={(12, 0): 0x00580004, (30, 0): epc}, dev={PI_CPU_NUM: cpu, MACHINE_TYPE: 1 - cpu}, budget=400000,
            stubs={NMI_PROM: Stub(0, 0, "nmi_hit_prom"), NMI_OS: Stub(0, 0, "nmi_hit_os")},
            reach=(("CALL", "nmi_hit_prom" if want == NMI_PROM else "nmi_hit_os"),),
            note="Status.SR and Status.NMI set at reset: the NMI path, then ErrorEPC picks the handler"))

# ---- package b (flash 0x01cd8-0x034ec)

add(Scenario(
    "b.fn_0296c.handler_in_f2", 0x296C, regs={"f2": ptr(PUTC)}, cp0={(12, 0): 0, (13, 0): 8, (14, 0): 0x1000, (8, 0): 0x2000},
    stubs={PUTC: Stub(0, 0, "f2_handler")}, reach=(("CALL", "f2_handler"),),
    note="a handler address in f2: the exception entry clears f2 and jumps to it"))
add(Scenario(
    "b.fn_0296c.no_handler_f1_zero", 0x296C, cp0={(12, 0): 0, (13, 0): 8, (14, 0): 0x1000, (8, 0): 0x2000},
    dev={NI + 0x108: 0}, stubs={0x2788: Stub(0, 2, "error_reporter", stop=True), 0x50C8: Stub(0, 0), 0x5914: Stub(0, 0)},
    reach=(("CALL", "error_reporter"),), note="f1 clear: the entry reports through fn_02788 after setting bit 53 of NI_SCRATCH_REG1"))
add(Scenario(
    "b.fn_0296c.no_handler_f1_set", 0x296C, regs={"f1": 0x1234}, cp0={(12, 0): 0, (13, 0): 8, (14, 0): 0x1000, (8, 0): 0x2000},
    stubs={0x5AEA4: Stub(0, 2, "longjmp")}, reach=(("CALL", "longjmp"),),
    note="f1 set: EXL cleared and a jump through fn_05aea4 with f1 as its argument"))

# ---- package c (flash 0x034ec-0x06674)

CONFIG_FLAGS = 0x9000000010000000 + 0xA8
FLAGS_RAM = [(0x9000000010000000, 0x9000000010001000)]
for ret in (4, 5):
    add(Scenario(
        "c.fn_05ea8.flag_set_ret_%d" % ret, 0x5EA8, ram=FLAGS_RAM, init=[(CONFIG_FLAGS, struct.pack(">I", 1))],
        stubs={0x569A8: Stub(ret, 0)}, ret_bits=32, reach=(("CALL", "fn_569a8"),),
        note="bit 0 of the configuration flags set: the slot check calls fn_569a8 and compares its result with 5"))

for value, base, digits in ((-255, 16, 4), (-1, 10, 0), (-(1 << 63), 10, 0)):
    add(Scenario(
        "c.fn_06430.negative_%d_base_%d" % (value, base), 0x6430, args=(BUF, value & ((1 << 64) - 1), base, digits),
        ram=RAM, out=[(BUF, 40)], real=(0x63AC,), ret_bits=0, reach=(("W", BUF),), note="a negative value: a minus sign, then fn_063ac"))

for width, maxlen in ((12, 0), (-12, 0), (3, 0), (8, 4)):
    add(Scenario(
        "c.fn_06220.null_string_width_%d_max_%d" % (width, maxlen), 0x6220,
        args=(ptr(PUTC), 0x1234, 0, width & ((1 << 64) - 1), maxlen, 0x20), ram=RAM, ret_bits=0,
        stubs={PUTC: Stub(0, 2, "putc"), 0x54E20: Stub(strlen_stub, 1)}, reach=(("CALL", "putc"),),
        note="a null string pointer: the routine prints SGI's placeholder text, padded"))

# ---- package d (flash 0x0a630-0x0adcc and others): the node flash layer

def flash_pattern(machine, addr, width):
    """A reproducible byte pattern: each byte of the chip is a function of its address."""
    v = 0
    for i in range(width):
        v = v << 8 | ((addr + i) * 0x9E + (addr + i >> 3) * 0x35) & 0xFF
    return v


CHIP = 0x9200000020000000
CTX = BUF
for width, off, ln in ((1, 3, 13), (1, 0, 8), (2, 5, 9), (2, 0xFF, 1), (3, 3, 21), (0, 1, 16), (1, 6, 0), (2, 8, -4)):
    add(Scenario(
        "d.fn_2ac3c.bus_width_%d_off_%d_len_%d" % (width, off, ln), 0x2AC3C,
        args=(CTX, off, BUF + 0x200, ln & ((1 << 64) - 1)), ram=RAM,
        init=[(CTX, struct.pack(">Q", CHIP)), (CTX + 8, struct.pack(">I", width))],
        dev_default=flash_pattern, out=[(BUF + 0x200, 32)], reach=(("DR",),) if ln > 0 else (),
        note="flash read on a halfword or byte bus, or the odd kind 3, unaligned and with a zero or negative length"))

# ---- package e (flash 0x1878c-0x1bb4c): the one-wire part's text helpers

TXT = BUF + 0x1000
for n in (0, -3, 5):
    add(Scenario(
        "e.fn_1b008.append_hex_n_%d" % n, 0x1B008, args=(TXT, TXT + 0x100, n & ((1 << 64) - 1)), ram=RAM,
        init=[(TXT, b"id="), (TXT + 0x100, bytes(range(0xA0, 0xB0)))], out=[(TXT, 32)], ret_bits=0,
        stubs={0x54E20: Stub(strlen_stub, 1)}, reach=(("CALL", "fn_54e20"),),
        note="a count of zero or below appends nothing but the terminator"))
for n, text in ((0, b""), (12, b"a:b;c\xff d\x01\x80~ "), (4, b"    "), (6, b"\x01\x02ab\x7f\x80")):
    add(Scenario(
        "e.fn_1b088.append_text_n_%d_%s" % (n, text.hex()[:8]), 0x1B088, args=(TXT, TXT + 0x100, n), ram=RAM,
        init=[(TXT, b"p="), (TXT + 0x100, text)], out=[(TXT, 32), (TXT + 0x100, 16)], ret_bits=0,
        stubs={0x54E20: Stub(strlen_stub, 1)}, reach=(("CALL", "fn_54e20"),),
        note="the rewrites of ':', ';' and 0xff, the dropped spaces and the lone space for an empty result"))

# ---- package f (flash 0x25c88-0x2716c): console formatting and the IOC3 UART

IOC3 = 0x9200000008600000
for polls_before_data in (3, 999, 1000):
    lsr = [0] * polls_before_data + [1]
    add(Scenario(
        "f.fn_27074.uart_read_data_ready_after_%d_polls" % polls_before_data, 0x27074, args=(IOC3, 1, BUF),
        regs={"gp": GP}, dev={IOC3 + 0x20175: lsr, IOC3 + 0x20170: 0x41},
        stubs={0x5AD88: Stub(0, 1), 0x57844: printf_stub("fn_57844")}, budget=2_000_000, reach=(("DR", IOC3 + 0x20170),),
        note="the poll loop at its limit of 1000 reads: data ready on the last read, or the timeout message; then the data byte"))
add(Scenario(
    "f.fn_27074.uart_a_timeout", 0x27074, args=(IOC3, 0, BUF), regs={"gp": GP},
    dev={IOC3 + 0x2017D: 0, IOC3 + 0x20178: 0x42}, stubs={0x5AD88: Stub(0, 1), 0x57844: printf_stub("fn_57844")},
    budget=2_000_000, reach=(("CALL", "fn_57844"),), note="port selector zero: the other register pair, and the timeout"))

# ---- package g (flash 0x2716c-0x27ddc): IOC3 console probe

for name, ident, second_init, rec_init, ff10 in (
        ("non_ioc3", 0x00031234, 0, 0, 1), ("ioc3_rec_filled", 0x000310A9, 0, 7, 1),
        ("ioc3_second_filled", 0x000310A9, 5, 0, 1), ("ioc3_probe_fails", 0x000310A9, 0, 0, 0)):
    cfg = 0x9200000008022000
    add(Scenario(
        "g.fn_27bdc." + name, 0x27BDC, args=(0x08000000, 0, 2, BUF + 0x400, BUF + 0x500, 0x11, 0x22), ram=RAM,
        init=[(BUF + 0x500, struct.pack(">Q", second_init)), (BUF + 0x400, struct.pack(">Q", rec_init))],
        dev={cfg: ident}, out=[(BUF + 0x400, 64), (BUF + 0x500, 64)], ret_bits=0,
        stubs={0x3F6B8: Stub(0, 4), 0x3FF10: Stub(ff10, 5), 0x27B28: Stub(0x1234, 2)},
        reach=(("DR", cfg),), note="a non-IOC3 identity, an already filled record, or fn_3ff10 failing"))


# ---- package h (flash 0x371ac-0x3e07c): Bridge and console search

WIN = 0x9200000008000000
ID_SGI = 36 << 1 | 1
PIC0, PIC1, BRIDGE, XBRIDGE = 0xD102, 0xD112, 0xC002, 0xD002
for name, ids in (("pic0", [PIC0 << 12 | ID_SGI]), ("pic1_second_read", [0x1234 << 12 | ID_SGI, PIC1 << 12 | ID_SGI]),
                  ("pic1_wrong_maker", [PIC1 << 12 | 2 << 1, PIC1 << 12 | 2 << 1]), ("xbridge", [XBRIDGE << 12 | ID_SGI])):
    add(Scenario(
        "h.fn_371ac.quiesce_" + name, 0x371AC, args=(WIN,), dev={WIN + 4: ids}, ret_bits=0,
        reach=(("DW", WIN + (0x108 if name.startswith("pic") and name != "pic1_wrong_maker" else 0x10C)),),
        note="the PIC branch (two doubleword stores) against the Bridge branch (two word stores)"))
for name, ident in (("lsb_clear", BRIDGE << 12 | 0), ("unknown_part", 0x9999 << 12 | 1), ("both_bad", 0x9999 << 12),
                    ("valid", PIC1 << 12 | 1)):
    add(Scenario(
        "h.fn_37314.id_check_" + name, 0x37314, args=(WIN, ptr(0x70000)), dev={WIN + 4: ident},
        stubs={0x57844: printf_stub("fn_57844")}, ret_bits=64, reach=(("DR", WIN + 4),),
        note="the two complaint messages and their -1 result"))

# ---- package i (flash 0x3e7cc-0x41efc): PCI slot probing

SERIAL = 0x9200000008600000
for name, status, found in (("failed_nic", 5, (0, 0)), ("status_one_first_part", 1, (1, 0)), ("status_zero_second_part", 0, (0, 1)),
                            ("status_zero_no_part", 0, (0, 0))):
    for bit in (0, 1 << 21):
        add(Scenario(
            "i.fn_3f410.%s_gpio_%s" % (name, "set" if bit else "clear"), 0x3F410, args=(SERIAL,),
            dev={SERIAL + 0x30: bit},
            stubs={0x4667C: Stub(0, 1), 0x41990: Stub(status, 1),
                   0x41E5C: Stub([found[0], found[1]], 2, view=lambda m, a: (a[1],))},
            reach=(("DW", SERIAL + 0x34),),
            note="the NIC read failing, and each part-number search hitting"))

# ---- package j (flash 0x4421c-0x474a8): the memory fill the PROM uses

for off, ln in ((3, 9), (1, 20), (0, 31), (5, 45), (7, 8), (0, 7), (0, 32), (4, 100), (6, 70)):
    add(Scenario(
        "j.fn_47364.fill_at_%d_len_%d" % (off, ln), 0x47364, args=(BUF + 0x100 + off, 0x1AB, ln), ram=RAM,
        out=[(BUF + 0x100, 160)], reach=(("W", BUF + 0x100 + off),),
        note="alignment, doubleword and 32-byte block paths in every combination, the store order included"))

# ---- package k (flash 0x5399c-0x54e84): memmove

SRC = BUF + 0x2000
for name, dst, src, n in (("overlap_down_aligned", BUF + 0x2010, SRC, 200), ("overlap_down_odd", BUF + 0x2009, SRC + 1, 77),
                          ("down_misaligned", BUF + 0x2013, SRC + 5, 40), ("up_misaligned", BUF + 0x2000, SRC + 0x13, 90),
                          ("down_zero", BUF + 0x2008, SRC, 0), ("up_aligned_blocks", BUF + 0x1000, SRC + 8, 140)):
    add(Scenario(
        "k.fn_549dc.move_" + name, 0x549DC, args=(dst, src, n), ram=RAM,
        init=[(SRC - 0x10, bytes((i * 7 + 3) & 0xFF for i in range(320)))], out=[(BUF + 0x1000, 0x1200)],
        reach=(("W",),) if n else (), note="downward and misaligned copies: the order and width of every store"))

# ---- package l (flash 0x55590-0x57e78): the node link and console

def slot_regs(values):
    """Device values keyed by the gp-table slot that holds the register's address (the PROM finds most
    registers that way); an int, or a list that is consumed with its last entry repeated."""
    def dev(machine, addr, width):
        table = machine.state.get("slots")
        if table is None:
            table = machine.state["slots"] = {pool(machine, off): v for off, v in values.items()}
        v = table.get(addr, 0)
        if isinstance(v, list):
            return v.pop(0) if len(v) > 1 else v[0]
        return v
    return dev


def pool(machine, off):
    return int.from_bytes(machine.model.read(GP + off, 8), "big")


for rev in (1, 2):
    add(Scenario(
        "l.fn_5706c.ni_reset_revision_%d" % rev, 0x5706C, regs={"gp": GP}, dev_default=slot_regs({-30624: rev << 4}), ret_bits=0,
        reach=(("DW",),), note="revision 2 of the network interface writes another port parameter"))

# ---- package m (flash 0x57e78-0x595cc): node start-up helpers

IIO_SCRATCH = 0x9200000001400150
for cpu in range(5):
    for bits in (0, 1 << 22 | 1 << 23):
        add(Scenario(
            "m.fn_585a8.console_master_cpu_%d_scratch_%x" % (cpu, bits), 0x585A8, regs={"gp": GP},
            stubs={0x5AA80: Stub(cpu, 0)}, dev_default=lambda m, a, w, b=bits: b if a == IIO_SCRATCH else 0,
            reach=(("CALL", "fn_5aa80"),),
            note="CPU numbers 1 and 3 test their own scratch bit; any other number is not a console master"))

# ---- package n (flash 0x5aa30-0x5af80): indicators, the real-time counter, jump buffers

RT_COUNT = 0x9200000001030100


def ticking(step):
    def dev(machine, addr, width):
        if addr == RT_COUNT:
            machine.state["n"] = machine.state.get("n", 0) + step
            return machine.state["n"]
        return 0
    return dev


for us, step in ((1, 1), (100, 7), (0, 3), (5000, 400)):
    add(Scenario(
        "n.fn_5ad88.delay_%d_us_step_%d" % (us, step), 0x5AD88, args=(us,), dev_default=ticking(step), budget=2_000_000,
        reach=(("DR", RT_COUNT),), note="the counter reads until start + a0 * 10 / 8 ticks have passed"))
add(Scenario(
    "n.fn_5aee4.arm_with_flag_set", 0x5AEE4, args=(BUF, BUF + 0x100), ram=RAM, patch=[(0x74CD4, b"\0\0\0\1")],
    regs={"f1": 0x55}, out=[(BUF, 128), (BUF + 0x100, 8)], note="the flag word the image holds at 0 is set: arming does nothing"))


# ---- functions the second slice and the main routine add: skipped (after proving the path on SGI's bytes)
# ---- unless the ELF rebuilds them

SLOT = {"cpu_num": -30912, "status_a": -29720, "status_b": -29728}
CLEAN_STATUS = 0x480041 << 25 | 1 << 63
for name, cpu, status, arm in (("cpu_b_dirty_status", 1, 0xC002008C00000000, 0), ("cpu_a_dirty_status", 0, 0xC002008C00000000, 0),
                               ("cpu_b_clean_status", 1, CLEAN_STATUS, 0), ("cpu_a_clean_status", 0, CLEAN_STATUS, 0),
                               ("cpu_b_fault_caught", 1, 0, 1)):
    add(Scenario(
        "l2.fn_56548.pi_error_ack_" + name, 0x56548, regs={"gp": GP}, ret_bits=64,
        dev_default=slot_regs({SLOT["cpu_num"]: cpu, SLOT["status_a"]: status if cpu == 0 else 0, SLOT["status_b"]: status if cpu else 0}),
        stubs={0x5AEE4: Stub(arm, 0), 0x5AF4C: Stub(0, 0)},
        reach=(("DR",), ("CALL", "fn_5aee4")) if "clean" not in name else (("DR",),),
        note="processor B, and a clean error status that returns before arming the fault catcher"))

for at in (0, 8, 16, 24, None):
    a, b = BUF, BUF + 0x400
    words = [0x1111111111111111 * (i + 1) for i in range(8)]
    other = list(words)
    if at is not None:
        other[at // 8] ^= 0xDEAD
    add(Scenario(
        "c2.fn_056e0.compare_blocks_mismatch_%s" % at, 0x56E0, args=(a, b, 64, BUF + 0x800), ram=RAM,
        init=[(a, struct.pack(">8Q", *words)), (b, struct.pack(">8Q", *other))],
        dev={0x9200000001200078: 0x1234, 0x9200000001200058: 0x5678}, out=[(BUF + 0x800, 56)],
        reach=(("DR", 0x9200000001200078),) if at is not None else (),
        note="a difference in the first 32 bytes: the report words, two read-to-clear registers, and -1"))

# ---- the BASEIO loader and the main routine (slice 4 and the main-routine branches)

HDR_RAM = [(0xA800000001300000, 0xA800000001310000), (0xA800000001900000, 0xA800000001910000), (BUF, BUF + 0x10000)]


def win_view(machine, args):
    return (int.from_bytes(machine.model.read(args[0], 8), "big"), int.from_bytes(machine.model.read(args[0] + 8, 4), "big"))


def loader_stubs(over):
    s = {0x5AC1C: Stub(0, 0), 0x478D0: Stub(8, 0), 0x5AEE4: Stub(0, 0), 0x5AF4C: Stub(0, 1), 0x2AD8C: Stub(0, 3, view=win_view),
         0x2AC3C: Stub(0, 4, view=lambda m, a: win_view(m, a) + a[1:2] + a[3:4]), 0x2AC04: Stub(0, 1), 0x2AA8C: Stub(0, 1),
         0x2AA0C: Stub(1, 2), 0x2A9A0: Stub(0, 2), 0x2A840: Stub(0, 2), 0x4791C: Stub(1, 2), 0x2A718: Stub(0, 5),
         0x2A674: Stub(0, 5), 0x3AAC: Stub(0, 0), 0x569CC: Stub(0, 8, view=printf_view), 0x57844: printf_stub("fn_57844"),
         0x58AC4: Stub(0, 1), 0x58A40: Stub(0, 3)}
    s.update(over)
    return s


BUS_ERROR_MESSAGE = ("the 'Bus error trying to access BASEIO PROM' message goes through fn_569cc (the log routine) in the rebuild "
                     "and through fn_57844 (printf) in SGI's code: a finding against the rebuild")
NAME = BUF + 0x300
for name, flags, over in (
        ("flash_load_only", 3, {}),
        ("flash_checksum_mismatch", 1, {0x2A840: Stub(5, 2)}),
        ("flash_window_fails_twice", 1, {0x2AD8C: Stub(-1, 3, view=win_view)}),
        ("flash_bus_error_retries_internal", 5, {0x5AEE4: Stub([1, 0], 0)}),
        ("flash_partition_unset", 1, {0x478D0: Stub(-1, 0)})):
    add(Scenario(
        "s4b.fn_47c9c.load_baseio_" + name, 0x47C9C, args=(NAME, flags, 0x77), regs={"gp": GP}, ram=HDR_RAM,
        init=[(NAME, b"sash\0")], stubs=loader_stubs(over), ret_bits=64, reach=(("CALL", "fn_5aee4"),) if flags & 1 and "unset" not in name else (),
        dev_default=lambda m, a, w: 0, budget=400000, expect_divergence=BUS_ERROR_MESSAGE if "bus_error" in name else "",
        note="the flash path: window behind the Bridge, bus-error guard, checksum, and the retry from the PROM's own copy"))


def clock(step):
    """A real-time counter read: each call returns a larger value."""
    def ret(machine, args):
        machine.state["rt"] = machine.state.get("rt", 0) + step
        return machine.state["rt"]
    return ret


def main_stubs(over):
    s = {0x5AB14: Stub(0, 1), 0x5AC1C: Stub(0, 0), 0x58B60: Stub(0, 5), 0x58B30: Stub(0, 1), 0x5AD4C: Stub(clock(1000), 0),
         0x45BC: Stub(0, 1), 0x588E0: Stub(0, 2, stop=True), 0x58AC4: Stub(0, 1), 0x58A40: Stub(0, 3), 0x5878C: Stub(0, 0),
         0x5862C: Stub(0, 0), 0x585A8: Stub(1, 0), 0x58520: Stub(0, 1), 0x5847C: Stub(0, 2), 0x4004: Stub(0, 1),
         0x4010: Stub(BUF + 0x2000, 0, quiet=True), 0x58438: Stub(0, 2), 0x583B8: Stub(0, 3), 0x582E8: Stub(0, 1), 0x5820C: Stub(0, 2),
         0x581B4: Stub(0, 4), 0x580E8: Stub(0, 0), 0x3F80: Stub(0, 0, quiet=True), 0x57E78: Stub(0, 0), 0x57AFC: Stub(0, 3),
         0x57A7C: Stub(0, 1), 0x57894: Stub(0, 5), 0x57844: printf_stub("fn_57844"), 0x57558: Stub(0, 4), 0x3F74: Stub(0, 1),
         0x57474: Stub(0, 1), 0x3FA4: Stub(0, 1), 0x5AE40: Stub(0, 1), 0x5AE34: Stub(0, 0), 0x573DC: Stub(0, 1),
         0x57384: Stub(0, 1), 0x572D8: Stub(0, 0), 0x57288: Stub(0, 0), 0x5714C: Stub(0, 3), 0x5706C: Stub(0, 1),
         0x56E5C: Stub(0, 1), 0x56D68: Stub(0, 1, stop=True), 0x45F8: Stub(0, 5, stop=True), 0x55738: Stub(0, 4, stop=True)}
    s.update(over)
    return s


def printed(text):
    return lambda e: e[0] == "CALL" and e[1] == "fn_57844" and e[2].startswith(text)


def iio_bit(bit):
    return lambda e: e[:3] == ("DW", IIO_SCRATCH, 8) and e[3] >> bit & 1


REACH_MAIN = {"disable_io_and_dip_menu": (printed("DIP switches"), iio_bit(34), ("CALL", "fn_57558")),
              "dip_menu_skipped": (("CALL", "fn_57474"),), "disable_io_missing": (("CALL", "fn_57474"),),
              "rt_clock_stuck": (("CALL", "fn_588e0", 135, 4),)}
MAIN_RAM = [(0xA800000000104000 - 0x2000, 0xA800000000104000 + 0x2000), (BUF, BUF + 0x20000)]
for name, flags, over, note in (
        ("disable_io_and_dip_menu", 0, {}, "DisableIO found, and boot flag bit 17 clear: the DIP-switch menu"),
        ("dip_menu_skipped", 0x20000, {}, "boot flag bit 17 set: no DIP-switch menu"),
        ("disable_io_missing", 0x20000, {0x58B60: Stub(-1, 5)}, "DisableIO and the module variables not found"),
        ("rt_clock_stuck", 0, {0x5AD4C: Stub(7, 0)}, "the real-time counter does not advance across the spin: error 135")):
    add(Scenario(
        "m.fn_58c3c.main_routine_" + name, 0x58C3C, regs={"gp": GP}, ram=MAIN_RAM, budget=600000, ret_bits=0,
        stubs=main_stubs({**over, 0x3F80: Stub(flags, 0, quiet=True)}), dev_default=lambda m, a, w: 0,
        reach=REACH_MAIN[name], note=note))


def looked_up(off):
    """The environment lookup (fn_58b60) was asked for the variable whose name is at flash offset `off`."""
    return lambda e: e[:2] == ("CALL", "fn_58b60") and e[3] == 0xC00000001FC00000 + off


# The module variable the main routine reads depends on the machine word at flash 0x90 (zero: LastModule), and
# a processor that is not the console master takes the slave branches.
for name, word, master, want, note in (
        ("last_module", 0, 1, looked_up(0x5E170), "machine word zero: the module number comes from LastModule"),
        ("origin200_module", 1, 1, looked_up(0x5E160), "machine word set: the module number comes from Origin200Module"),
        ("slave_last_module", 0, 0, ("CALL", "fn_045f8"), "not the console master, machine word zero: the slave runs to the jump into the RAM copy"),
        ("slave_origin200_module", 1, 0, ("CALL", "fn_045f8"), "not the console master, machine word set: the slave runs to the jump into the RAM copy")):
    add(Scenario(
        "m.fn_58c3c.main_routine_" + name, 0x58C3C, regs={"gp": GP}, ram=MAIN_RAM, budget=600000, ret_bits=0,
        stubs=main_stubs({0x3F80: Stub(0x20000, 0, quiet=True), 0x585A8: Stub(master, 0), 0x411C: Stub(0, 1), 0x56548: Stub(0, 0), 0x55918: Stub(0, 1), 0x5571C: Stub(0, 1), 0x556D8: Stub(0, 1),
               0x569CC: Stub(0, 1, view=lambda m, a: printf_view(m, a[:1])[:1]), 0x57384: Stub(0, 1), 0x35F4: Stub(0, 1), 0x548B0: Stub(0, 2), 0x356C: Stub(0, 1),
               0x5AA80: Stub(0, 0), 0x54888: Stub(0, 1), 0x3070: Stub(0, 0), 0x59A0: Stub(0, 0), 0x5A1C: Stub(0, 0), 0x54E84: Stub(0, 1)}),
        dev_default=lambda m, a, w, word=word: word if a == 0x9000000010000090 else 0, reach=(want if callable(want) else want,), note=note))


def reg_reads(values, ret=0):
    """A register-read helper (fn_53954): the next scripted doubleword is stored through its fourth argument."""
    def stub(machine, args):
        n = machine.state["reads"] = machine.state.get("reads", -1) + 1
        v = values[min(n, len(values) - 1)]
        if v is not None:
            machine.model.write(args[3], struct.pack(">Q", v))
        return ret(n) if callable(ret) else ret
    return Stub(stub, 4, view=lambda m, a: a[:3])


for name, first, second, slotword in (("nibble_zero_flag_set", 0x0, 0x0, 1), ("nibble_other", 0x2, 0x0, 1),
                                      ("nibble_one", 0x1, 0x0, 1), ("nibble_one_second_one", 0x1, 0x1, 1),
                                      ("read_fails", 0x0, 0x0, 1)):
    add(Scenario(
        "l.fn_56e5c.chip_war_" + name, 0x56E5C, args=(8,), regs={"gp": GP}, ret_bits=0,
        stubs={0x53954: reg_reads([first, 0x3000, second], ret=-1 if name == "read_fails" else 0), 0x5390C: Stub(0, 4),
               0x45BC: Stub(0, 1), 0x57844: printf_stub("fn_57844")},
        dev_default=slot_regs({-30880: slotword, -30328: 0x1234, -29816: 0, -30336: 0}),
        reach=(("CALL", "fn_53954"),), note="the routine the main routine calls with 8 for a slot that is not marked NoPFwar: the status nibble decides"))


# ---- seeded random inputs for the pure memory routines: every alignment, length and overlap the generator reaches

rnd = random.Random(27)
for i in range(30):
    off, ln = rnd.randrange(16), rnd.randrange(200)
    add(Scenario(
        "j.fn_47364.random_%d" % i, 0x47364, args=(BUF + 0x100 + off, rnd.randrange(256), ln), ram=RAM, out=[(BUF + 0x100, 400)],
        reach=(("W",),) if ln else (), note="a random alignment and length"))
for i in range(30):
    n, src, dst = rnd.randrange(150), SRC + rnd.randrange(64), SRC + rnd.randrange(64)
    add(Scenario(
        "k.fn_549dc.random_%d" % i, 0x549DC, args=(dst, src, n), ram=RAM,
        init=[(SRC, bytes(rnd.randrange(256) for _ in range(400)))], out=[(SRC, 400)],
        reach=(("W",),) if n else (), note="a random overlap, alignment and length"))
for i in range(30):
    n = rnd.randrange(-2, 40)
    text = bytes(rnd.choice([0, 1, 0x20, 0x3A, 0x3B, 0x41, 0x7F, 0x80, 0xFF, 0x5A]) for _ in range(40))
    add(Scenario(
        "e.fn_1b088.random_%d" % i, 0x1B088, args=(TXT, TXT + 0x100, n & ((1 << 64) - 1)), ram=RAM,
        init=[(TXT, b"x="), (TXT + 0x100, text)], out=[(TXT, 64), (TXT + 0x100, 48)], ret_bits=0,
        stubs={0x54E20: Stub(strlen_stub, 1)}, reach=(("CALL", "fn_54e20"),), note="a random text with the characters it rewrites"))

# ---- package p: the helpers slice 2 runs that no earlier package took

MD = 0x9200000001A00000                        # node 0's memory-and-directory registers
M64 = (1 << 64) - 1
for kind in (-3, -1, 0, 4, 10, 11, 40):
    add(Scenario(
        "p.fn_282e0.bank_type_name_%d" % kind, 0x282E0, args=(kind & M64,), regs={"gp": GP},
        note="a type inside the table of names, and one each side of it"))
for i in range(24):
    v = rnd.getrandbits(24) | (rnd.randrange(4) << 32) | ((rnd.getrandbits(8) << 40) if i % 3 else 0)
    add(Scenario("p.fn_46a90.swap_size_fields_%d" % i, 0x46A90, args=(v,), note="bits 33:32 zero or not, random size fields"))
for i, (r0, r1, r2, r3) in enumerate((
        (0, 0, 0, 0), (1 << 63, 0, 0, 0), (1 << 62, 0, 0, 0), (1 << 61, 0, 0, 0), (1 << 60, 0, 0, 0), (0, 1 << 63, 0, 0),
        (0, 1 << 62, 0, 0), (0, 1 << 61, 0, 0), (0, 0, 1 << 63, 0), (0, 0, 1 << 62, 0), (0, 0, 0, 0x2AA), (0, 0, 0, 0x155),
        (M64, M64, M64, M64))):
    add(Scenario(
        "p.fn_37fe0.count_errors_registers_%d" % i, 0x37FE0, args=(0, 0), regs={"gp": GP},
        dev={MD + 0x50: r0, MD + 0x70: r1, MD + 0x60: r2, MD + 0x80: r3}, reach=(("DR", MD + 0x50),),
        note="each flag bit, the bits beside them, and all set"))
    add(Scenario(
        "p.fn_37fe0.count_errors_record_%d" % i, 0x37FE0, args=(0, BUF), ram=RAM, regs={"gp": GP},
        init=[(BUF, struct.pack(">8Q", 0, r0, 0, r1, 0, r2, 0, r3))], note="the same words from a record, no register read"))
for i in range(6):
    byte = (0x00, 0x01, 0x03, 0x06, 0x08, 0x0C, 0x0F, 0x10)[i]
    add(Scenario(
        "p.fn_3296c.check_status_byte_%02x" % byte, 0x3296C, ram=RAM, regs={"gp": GP}, init=[(BUF + 5, bytes([byte]))],
        stubs={0x3FEC: Stub(BUF, 0, quiet=True), 0x328AC: Stub(0, 1, "fn_328ac")}, note="no error bits, then each message"))
for cpu in (0, 1):
    for bit in (0, 5, 63, 64, 65, 127):
        for name, fn in (("clear", 0x53698), ("set", 0x53870)):
            add(Scenario(
                "p.fn_%x.interrupt_mask_%s_cpu_%d_bit_%d" % (fn, name, cpu, bit), fn, args=(bit,), regs={"gp": GP}, ret_bits=0, stubs={0x5AA80: Stub(cpu, 0)},
                dev={LOCAL + 0xA8: 0x1111111111111111, LOCAL + 0xB0: 0x2222222222222222, LOCAL + 0xB8: 0x3333333333333333,
                     LOCAL + 0xC0: 0x4444444444444444}, reach=(("DR",),), note="both processors, both register pairs"))
for name, reads, want in (("third_read_matches", [0, 0, 0x400, 0x400], 1024), ("bits_differ", [0x400 | 0x4000, 0], 1024),
                          ("never", [0], 1024)):
    add(Scenario(
        "p.fn_537e4.wait_register_13_" + name, 0x537E4, args=(0x4400, want), regs={"gp": GP}, stubs={0x411C: Stub(reads, 1)},
        note="the match, a match whose bits 13:10 differ from the wanted value, and 64 misses"))
add(Scenario(
    "p.fn_5a908.timer_base_word", 0x5A908, regs={"gp": GP}, dev={0x9000000010000078: 195_000_000}, reach=(("DR",),),
    note="the clock rate in the flash window sets the timer base"))
for i in range(16):
    off, ln = (i * 3) % 16, (0, 1, 5, 9, 1023, 1024, 1025, 2100, 3000, 7, 2048, 2049, 4097, 8, 64, 100)[i]
    add(Scenario(
        "p.fn_2a840.byte_sum_%d" % i, 0x2A840, args=(BUF + 0x100 + off, ln), ram=RAM, regs={"gp": GP}, real=(0x3EBC,),
        init=[(BUF + 0x100, bytes(rnd.randrange(256) for _ in range(5000)))], note="every head alignment, whole blocks, a tail"))
FLAG = BUF + 0x40
for name, probes, pairs, alias, want_note in (
        ("first_probe_negative", [-1], [], 0, "a negative first probe returns 0"),
        ("largest_class_alias", [1, 1], [0], 1, "the first offset passes and the alias check reports 1: class 6"),
        ("largest_class_no_alias", [1, 1], [0], 0, "the first offset passes and the alias check does not: class 7"),
        ("third_offset", [1, 0, 0, 1], [1, 1, 0], 0, "two offsets fail the pattern pair, the third passes: class 5"),
        ("flag_differs_then_none", [0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0], [0, 0, 0, 0, 0], 0, "every second probe differs: class 2"),
        ("pairs_always_fail", [1], [1, 1, 1, 1, 1], 0, "no offset takes the pattern pair: class 2")):
    add(Scenario(
        "p.fn_28460.probe_bank_class_" + name, 0x28460, args=(0x9600000100000000, FLAG), ram=RAM, out=[(FLAG, 4)], regs={"gp": GP},
        stubs={0x28290: Stub(probes, 1), 0x2826C: Stub(pairs or [1], 2), 0x2812C: Stub(alias, 1)}, note=want_note))
for name, rec_none, expected in (("quiet", 0, 0), ("errors", 1, 1)):
    for fn, nargs in ((0x2AF60, 1), (0x2AFD4, 2)):
        add(Scenario(
            "p.fn_%x.report_errors_%s" % (fn, name), fn, args=(0x0000000300000123, 0x77)[:nargs], regs={"gp": GP},
            stubs={0x37FE0: Stub(expected, 2), 0x57844: printf_stub("fn_57844"), 0x2B3E0: Stub(0, 2), 0x2B948: Stub(0, 2)},
            note="no error flag, then flags set: the line, the clears, -1"))

for name, deadline, link, state in (("not_due", 5000, 0, 0), ("due_no_link", 1000, 0, 0), ("due_link_other_state", 1000, 1, 2),
                                   ("due_link_state_3", 1000, 1, 3)):
    add(Scenario(
        "p.fn_4d61c.poll_link_" + name, 0x4D61C, args=(BUF,), ram=RAM, regs={"gp": GP}, out=[(BUF, 8)],
        init=[(BUF, struct.pack(">Q", deadline))],
        stubs={0x5AD4C: Stub(2000, 0), 0x39070: Stub(link, 0), 0x3812C: Stub(state, 0), 0x57844: printf_stub("fn_57844")},
        note="the deadline test and the 250,000 microsecond step; the link line only when the state is 3"))

for i, (a, b) in enumerate(((BUF, BUF + 0x40), (BUF + 0x10, BUF + 0x10))):
    add(Scenario(
        "p.fn_4791c.str_compare_unbounded_%d" % i, 0x4791C, args=(a, b), stubs={0x3726C: Stub(-1, 3)}, ret_bits=64,
        note="the length argument is 0x7fffffff"))
for part in (0, 0xD000, 0x1234, 0xFFFF, 0xD001):
    add(Scenario(
        "p.fn_3722c.widget_part_is_plain_%x" % part, 0x3722C, args=(8,), stubs={0x45334: Stub((part << 12) | 0x5A5, 2)},
        note="part 0 and 0xd000 are plain; any other is not"))
for len_ in (0, 1, 8, 0x1234, 0xFFFFFFF9):
    add(Scenario(
        "p.fn_39f0c.directory_bump_%x" % len_, 0x39F0C, args=(3, len_), ret_bits=64,
        dev_default=lambda m, a, w: {0x9600000300002048: 0x4000, 0x9600000300002058: 0x1000}.get(a, 0x77), reach=(("DR",),),
        note="the allocator word at the sum of two limits: rounding and the stored result"))
add(Scenario(
    "p.fn_54888.copy_status_block", 0x54888, args=(BUF,), regs={"gp": GP}, stubs={0x549DC: Stub(7, 3)}, ret_bits=64,
    note="16 bytes to the status block"))
add(Scenario(
    "p.fn_54d54.copy_table_to_node", 0x54D54, regs={"gp": GP}, stubs={0x5AC1C: Stub(2, 0), 0x549DC: Stub(0, 3)}, ret_bits=64,
    note="the node number goes in bits 39:32 of the destination"))
for name, entry in (("with_entry", ptr(PUTC)), ("without_entry", 0)):
    add(Scenario(
        "p.fn_54e84.call_table_entry_6_" + name, 0x54E84, args=(0xA, 5, 6, 7), ram=RAM, init=[(BUF + 0x30, struct.pack(">Q", entry))],
        stubs={0x3F98: Stub(BUF, 0, quiet=True), PUTC: Stub(0x99, 4)}, ret_bits=64,
        note="the routine of word 6 of the table runs with the caller's argument registers, or nothing"))

# ---- package q: the memory pattern tests and the routines that drive them

BIG = [(BUF, BUF + 0x40000)]                   # room for a range that spans two 64 KB blocks
REC = BUF + 0x30000                            # the error record the caller supplies


def no_args(machine, args):
    return ()


def q_stubs(deadline=0):
    """The catcher, the error report, the deadline poll and the 'too many errors' print, with frame addresses left out."""
    return {0x5AEE4: Stub(0, 2, "fn_5aee4", no_args), 0x5AF4C: Stub(0, 1, "fn_5af4c", no_args), 0x2B948: Stub(0, 2, "fn_2b948"),
            0x2B050: Stub(0, 3, "fn_2b050"), 0x4D61C: Stub(deadline, 1, "fn_4d61c", no_args), 0xFEA4: Stub(0, 0, "fn_0fea4")}


def series_bytes(first, step, words, mask=M64):
    return b"".join(struct.pack(">Q", (first + i * step) & mask) for i in range(words))


Q_PI_MARK = LOCAL + 0x20
Q_SIZES = ((0x100, "small"), (0x10040, "two_blocks"), (0x28, "odd_length"), (0x10, "one_pair"))
for size, tag in Q_SIZES:
    words = size // 8
    good = series_bytes(0x1111, 0x0101, words + 2)
    add(Scenario(
        "q.fn_0fed8.verify_series_%s" % tag, 0xFED8, args=(BUF, BUF + size, 0x1111, 0x0101, 0xFFFF, REC, 5), ram=BIG, regs={"gp": GP},
        init=[(BUF, good)], stubs=q_stubs(), out=[(REC, 40)],
        note="a clean range: whole 64 KB blocks, one deadline poll per block, an odd length rounded up"))
    add(Scenario(
        "q.fn_10234.fill_series_%s" % tag, 0x10234, args=(BUF, BUF + size, 0x1111, 0x0101, 1 << 63, REC), ram=BIG, regs={"gp": GP},
        stubs=q_stubs(), out=[(BUF, size + 16), (REC, 40)], note="the series stored with the high bit set; the last pair of an odd length"))
    for name, bad in (("word0", 0), ("word1", 1), ("last", words - 1)):
        data = bytearray(series_bytes(0x1111, 0x0101, words + 2))
        data[bad * 8:bad * 8 + 8] = struct.pack(">Q", 0xBAD0)
        add(Scenario(
            "q.fn_0fed8.verify_series_%s_bad_%s" % (tag, name), 0xFED8, args=(BUF, BUF + size, 0x1111, 0x0101, 0xFFFF, REC, 5),
            ram=BIG, regs={"gp": GP}, init=[(BUF, bytes(data))], stubs=q_stubs(), out=[(REC, 40)], reach=(("CALL", "fn_2b050"),),
            note="one bad word, first, second of a pair and last: the record, the marker write, the report"))
add(Scenario(
    "q.fn_0fed8.verify_series_errors_reach_max", 0xFED8, args=(BUF, BUF + 0x100, 0x1111, 0x0101, 0xFFFF, REC, 2), ram=BIG, regs={"gp": GP},
    init=[(BUF, bytes(0x100))], stubs=q_stubs(), out=[(REC, 40)], reach=(("CALL", "fn_0fea4"),),
    note="every word wrong with a limit of two errors: the second prints and returns -1"))
add(Scenario(
    "q.fn_0fed8.verify_series_deadline_after_error", 0xFED8, args=(BUF, BUF + 0x100, 0x1111, 0x0101, 0xFFFF, REC, 9), ram=BIG, regs={"gp": GP},
    init=[(BUF, bytes(0x100))], stubs=q_stubs(deadline=1), out=[(REC, 40)], reach=(("CALL", "fn_4d61c"),),
    note="a bad word, then the deadline poll reports it has passed: -1"))
add(Scenario(
    "q.fn_0fed8.verify_series_deadline_after_block", 0xFED8, args=(BUF, BUF + 0x100, 0x1111, 0x0101, 0xFFFF, REC, 9), ram=BIG, regs={"gp": GP},
    init=[(BUF, series_bytes(0x1111, 0x0101, 40))], stubs=q_stubs(deadline=1), reach=(("CALL", "fn_4d61c"),),
    note="a clean block, then the deadline poll reports it has passed: -1"))
add(Scenario(
    "q.fn_0fed8.verify_series_empty", 0xFED8, args=(BUF + 0x40, BUF + 0x40, 0x1111, 0x0101, 0xFFFF, REC, 9), ram=BIG, regs={"gp": GP},
    stubs=q_stubs(), note="an empty range"))
add(Scenario(
    "q.fn_10234.fill_series_empty", 0x10234, args=(BUF + 0x40, BUF + 0x40, 0x1111, 0x0101, 0, REC), ram=BIG, regs={"gp": GP}, stubs=q_stubs(),
    note="an empty range"))
add(Scenario(
    "q.fn_10234.fill_series_deadline", 0x10234, args=(BUF, BUF + 0x100, 0x1111, 0x0101, 0, REC), ram=BIG, regs={"gp": GP},
    stubs=q_stubs(deadline=1), out=[(BUF, 0x100)], note="the deadline poll after the first block reports it has passed"))
for size, tag in Q_SIZES:
    good = b"".join(struct.pack(">Q", 0x5555 if i % 2 == 0 else 0xAAAA) for i in range(size // 8 + 4))
    add(Scenario(
        "q.fn_103c0.verify_alternating_%s" % tag, 0x103C0, args=(BUF, BUF + size, 0x5555, 0xAAAA, 0xFFFF, REC, 5), ram=BIG, regs={"gp": GP},
        init=[(BUF, good)], stubs=q_stubs(), out=[(REC, 40)], note="a clean range"))
    add(Scenario(
        "q.fn_1088c.fill_alternating_%s" % tag, 0x1088C, args=(BUF, BUF + size, 0x5555, 0xAAAA, 1 << 63, REC), ram=BIG, regs={"gp": GP},
        stubs=q_stubs(), out=[(BUF, size + 32), (REC, 40)], note="even and odd doublewords of each 32 bytes, the high bit set"))
    for k in (0, 1, 2, 3):
        data = bytearray(good)
        data[k * 8:k * 8 + 8] = struct.pack(">Q", 0xBAD0)
        add(Scenario(
            "q.fn_103c0.verify_alternating_%s_bad_word%d" % (tag, k), 0x103C0, args=(BUF, BUF + size, 0x5555, 0xAAAA, 0xFFFF, REC, 5),
            ram=BIG, regs={"gp": GP}, init=[(BUF, bytes(data))], stubs=q_stubs(), out=[(REC, 40)], reach=(("CALL", "fn_2b050"),),
            note="each doubleword of the first group wrong in turn"))
add(Scenario(
    "q.fn_103c0.verify_alternating_errors_reach_max", 0x103C0, args=(BUF, BUF + 0x100, 0x5555, 0xAAAA, 0xFFFF, REC, 3), ram=BIG,
    regs={"gp": GP}, init=[(BUF, bytes(0x100))], stubs=q_stubs(), out=[(REC, 40)], reach=(("CALL", "fn_0fea4"),),
    note="every word wrong with a limit of three errors"))
add(Scenario(
    "q.fn_103c0.verify_alternating_deadline_after_error", 0x103C0, args=(BUF, BUF + 0x100, 0x5555, 0xAAAA, 0xFFFF, REC, 9), ram=BIG,
    regs={"gp": GP}, init=[(BUF, bytes(0x100))], stubs=q_stubs(deadline=1), out=[(REC, 40)], reach=(("CALL", "fn_4d61c"),),
    note="a bad word, then the deadline has passed"))
add(Scenario(
    "q.fn_1088c.fill_alternating_deadline", 0x1088C, args=(BUF, BUF + 0x100, 0x5555, 0xAAAA, 0, REC), ram=BIG, regs={"gp": GP},
    stubs=q_stubs(deadline=1), out=[(BUF, 0x100)], note="the deadline poll after the first block reports it has passed"))

# The drivers run their steps in order and stop at the first that fails; the callees are stubs.
QD_STEPS = {0x10A34: 7, 0x1088C: 6, 0x103C0: 7, 0x10234: 6, 0xFED8: 7}


def failing_at(k):
    """Stubs for every pattern routine that share one count of calls (kept on the machine, so each run starts at 0)
    and fail the k-th (None: none do)."""
    def stub(arity, name):
        def ret(machine, args):
            n = getattr(machine, "q_calls", 0)
            machine.q_calls = n + 1
            return -1 if n == k else 0
        return Stub(ret, arity, name)
    return {off: stub(n, "fn_%05x" % off) for off, n in QD_STEPS.items()}


def driver_stubs(k, with_rec=False):
    st = failing_at(k)
    st[0x569CC] = printf_stub("fn_569cc")
    st[0x2B948] = Stub(0, 2, "fn_2b948")
    return st


for wide in (0, 1):
    for mode, calls in ((0, 6), (1, 13), (2, 0), (7, 13)):
        for k in ([None] + list(range(calls)) if mode in (0, 1) else [None]):
            add(Scenario(
                "q.fn_10d78.test_directory_wide%d_mode%d_%s" % (wide, mode, "ok" if k is None else "fail_%d" % k), 0x10D78,
                args=(wide, 0x9000000100000000, 0x9000000100010000, mode, REC, 4), regs={"gp": GP}, stubs=driver_stubs(k),
                note="each pass in order with the masks for the word width; the first failure stops the run and the node's state is read last"))
for mode, calls in ((0, 6), (1, 13), (2, 0)):
    for k in ([None] + list(range(calls)) if mode in (0, 1) else [None]):
        add(Scenario(
            "q.fn_2ba34.test_memory_mode%d_%s" % (mode, "ok" if k is None else "fail_%d" % k), 0x2BA34,
            args=(0x9600000100000000, 0x9600000100010000, mode, REC, 4), regs={"gp": GP}, stubs=driver_stubs(k),
            note="each pass in order with SGI's table of patterns; the first failure stops the run"))
for ret in (-5, 0, 7):
    add(Scenario(
        "q.fn_2be74.test_directory_of_%d" % ret, 0x2BE74, args=(1, 0x9600000100002000, 0x9600000100012000, 0, REC, 4), regs={"gp": GP},
        stubs={0x10D78: Stub(ret, 6, "fn_10d78")}, note="the directory range of the memory; a negative result becomes -1, anything else 0"))
def setup_stubs(node, rets):
    return {0x5AC1C: Stub(node, 0, "fn_5ac1c"), 0x5571C: Stub(0, 1, "fn_5571c"), 0x556D8: Stub(0, 1, "fn_556d8"),
            0x569CC: printf_stub("fn_569cc"), 0x4D28C: Stub(0, 3, "fn_4d28c"), 0x47364: Stub(0, 3, "fn_47364"),
            0x2BE74: Stub(rets[0], 6, "fn_2be74", lambda m, a: (a[0], a[1], a[2], a[3], a[5])),
            0x2BA34: Stub(rets[1], 5, "fn_2ba34", lambda m, a: (a[0], a[1], a[2], a[4])), 0x2B948: Stub(0, 2, "fn_2b948"),
            0x3AAC: Stub(0, 0, "fn_03aac")}


for name, config, node, mode, dest, rets in (
        ("local_clear_bit", 0x1E4FA80F000004, 0, 0, 0x9600000000200000, (0, 0)),
        ("local_bit_set", 0x1E4FA80F000004 | 0x20000000, 0, 0, 0x9600000000200000, (0, 0)),
        ("remote_page_zero", 0x1E4FA80F000004, 2, 0, 0x9600000200000000, (0, 0)),
        ("remote_not_page_zero", 0x1E4FA80F000004, 2, 0, 0x9600000200100000, (0, 0)),
        ("mode_2", 0x1E4FA80F000004, 0, 2, 0x9600000000200000, (0, 0)),
        ("mode_1", 0x1E4FA80F000004, 0, 1, 0x9600000000200000, (0, 0)),
        ("directory_fails", 0x1E4FA80F000004, 0, 0, 0x9600000000200000, (-1, 0)),
        ("memory_fails", 0x1E4FA80F000004, 0, 0, 0x9600000000200000, (0, -1)),
        ("uncached_alias", 0x1E4FA80F000004, 0, 2, 0xA800000000200000, (0, 0))):
    add(Scenario(
        "q.fn_47668.prepare_destination_" + name, 0x47668, args=(BUF, dest, 0x1234, 1, mode), regs={"gp": GP}, ram=RAM,
        dev_default=lambda m, a, w, c=config: c if a & 0xFFFFFFFF == 0x01A00018 else 0, stubs=setup_stubs(node, rets), out=[(BUF, 8)],
        note="memory-controller bit 29 set around the tests and restored; a remote node skips its first page; either test failing returns -1"))

# Functions whose scenarios the mutation test works through: each immediate of the rebuilt function is changed in turn.
MUTATION_FUNCTIONS = (0x5EA8, 0x6430, 0x1B008, 0x371AC, 0x37314, 0x585A8, 0x46A90, 0x37FE0, 0x2A840, 0x4D61C, 0xFED8, 0x2BA34, 0x47668)
MUTATION_SCENARIOS = [s for s in ALL if s.function in MUTATION_FUNCTIONS]
