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

# ---- package r: the cache clear, the uncached-alias jumps, the jump to a program, and the node helpers of the run past the copy

NODE_RAM = 0x9600000000000000
NODE_WIN = [(NODE_RAM, NODE_RAM + 0x40000), (NODE_RAM + 0x200000000, NODE_RAM + 0x200040000)]
for size in (0x1000, 0x80, 0x100):
    add(Scenario(
        "r.fn_03aac.invalidate_secondary_cache_%x" % size, 0x3AAC, regs={"gp": GP}, stubs={0x3070: Stub(size, 0, "fn_03070")},
        ret_bits=0, note="the index-invalidate loop over both ways for a secondary cache of this size"))
for fn, a, b in ((0x59A0, 61, 2), (0x5A1C, 60, 3)):
    add(Scenario(
        "r.fn_%05x.enter_uncached" % fn, fn, regs={"gp": GP}, stubs={0x57F0: Stub(0, 5, "fn_057f0")},
        ret_bits=0, note="the body runs through the uncached alias and returns through the mapped one"))
for flags in range(8):
    for stack in (0, BUF + 0x800):
        add(Scenario(
            "r.fn_045f8.jump_to_program_flags%d_stack%d" % (flags, 1 if stack else 0), 0x45F8,
            args=(ptr(PUTC), 0x1234, 0x5678, flags, stack), ram=RAM, regs={"gp": GP},
            stubs={0x3470: Stub(0, 0, "fn_03470"), 0x34EC: Stub(0, 0, "fn_034ec"), 0x356C: Stub(0, 0, "fn_0356c"),
                   PUTC: Stub(0x77, 2, "entry")}, note="each cache clean-up flag; the stack pointer replaced when given"))
for addr in (0, 0x123456, 0x9600000312345678, M64):
    add(Scenario("r.fn_3e4c0.window_offset_%x" % addr, 0x3E4C0, args=(addr,), note="low 20 bits or the window"))
add(Scenario("r.fn_3e758.reset_command_words", 0x3E758, args=(BUF,), ram=RAM, ret_bits=0, out=[(BUF, 0x100)],
             init=[(BUF, bytes(range(256)))], note="seven words cleared, then the two command words set"))
add(Scenario("r.fn_3e78c.pulse_command_words", 0x3E78C, args=(BUF,), ram=RAM, ret_bits=0, out=[(BUF, 0x100)],
             init=[(BUF, bytes(range(256)))], stubs={0x5AD88: Stub(0, 1, "fn_5ad88")}, note="the command words pulsed with a 2 microsecond wait"))
for index in (0, 1, 3):
    add(Scenario("r.fn_3e87c.fill_letters_%d" % index, 0x3E87C, args=(BUF, index), ram=BIG, ret_bits=0,
                 out=[(BUF + (index << 11), 1024)], note="126 doublewords of four letters, the first letter stepping 0, 4, 8"))
for count in (0, 1, 3, -1 & M64, 0x40000000):
    add(Scenario("r.fn_3e8f4.clear_blocks_%x" % count, 0x3E8F4, args=(BUF, count), ram=BIG, ret_bits=0,
                 init=[(BUF, bytes([0xAA]) * 0x4000)], out=[(BUF, 0x4000)], note="the count in kilobytes; a count whose doubleword count is not positive clears nothing"))
for serial in (0, 0x123456789ABC, M64):
    add(Scenario("r.fn_3e34c.scramble_serial_%x" % serial, 0x3E34C, args=(serial, BUF + 0x10), ram=RAM, ret_bits=0,
                 out=[(BUF + 0x10, 8)], note="eight bytes of the biased serial in SGI's order"))
for word, part, want in ((0, 0xD000, 0), (1, 0xD000, 1), (1, 0x1234, 0)):
    add(Scenario("r.fn_50fc0.widget_is_plain_if_enabled_%d_%x" % (word, part), 0x50FC0, args=(8,), regs={"gp": GP},
                 dev={0x9000000010000090: word}, stubs={0x3722C: Stub(want, 1, "fn_3722c")}, note="the machine word gates the part test"))
for index in (0, 3, 100):
    add(Scenario(
        "r.fn_511d4.init_table_entry_%d" % index, 0x511D4, args=(2, index), ram=NODE_WIN, regs={"gp": GP}, ret_bits=0,
        init=[(NODE_RAM + 0x200002000 + 168, struct.pack(">Q", 0x240)), (NODE_RAM + 0x200002000 + 136, struct.pack(">Q", 0x8000))],
        out=[(NODE_RAM + 0x200008000 + index * 0x240, 48)], note="the entry at start plus index times stride gets the tag, zero, ones, zero"))
for ret in (0, 5, -1 & M64):
    add(Scenario("r.fn_51228.run_46494_%x" % ret, 0x51228, args=(1, 2, 3, 4), stubs={0x46494: Stub(ret, 4, "fn_46494")},
                 note="the result of the callee is returned"))


def heap_node(nasid, limits, nexts, magic=0xBEEDBABE, k3_limit=0, k3_next=0):
    """A node's table in its RAM window: the root word at +0x2048, the root, the descriptor table and a fourth descriptor."""
    w = NODE_RAM + (nasid << 32)
    root, table = 0x10000, 0x10100
    init = [(w + 0x2048, struct.pack(">Q", root)), (w + root, struct.pack(">Q", magic)), (w + root + 12, struct.pack(">I", table - root))]
    for k in range(3):
        init.append((w + table + 12 * k + 4, struct.pack(">II", limits[k] & 0xFFFFFFFF, nexts[k] & 0xFFFFFFFF)))
    d3 = 0x10200
    init.append((w + table + 16, struct.pack(">I", d3 - 16)))        # the fourth descriptor's place is read from word 16
    init.append((w + d3 + 4, struct.pack(">II", k3_limit & 0xFFFFFFFF, k3_next & 0xFFFFFFFF)))
    return init, w, table


for name, kind, size, limits, nexts in (
        ("kind0_fits", 0, 20, (0x1000, 0x2000, 0x3000), (0x100, 0x200, 0x300)),
        ("kind1_fits", 1, 192, (0x1000, 0x2000, 0x3000), (0x100, 0x200, 0x300)),
        ("kind2_fits", 2, 33, (0x1000, 0x2000, 0x3000), (0x100, 0x200, 0x300)),
        ("kind1_full", 1, 192, (0x1000, 0x2000, 0x3000), (0x100, 0x1F40, 0x300)),
        ("kind1_exact", 1, 0x10 + 8 * 3, (0x1000, 0x400, 0x3000), (0x100, 0x3E8, 0x300)),
        ("kind4_unknown", 4, 8, (0x1000, 0x2000, 0x3000), (0x100, 0x200, 0x300)),
        ("kind0_negative_next", 0, 8, (0x1000, 0x2000, 0x3000), (-0x10, 0x200, 0x300))):
    init, w, table = heap_node(2, limits, nexts)
    add(Scenario("r.fn_41b8c.heap_alloc_" + name, 0x41B8C, args=(2, kind, size), ram=NODE_WIN, init=init, regs={"gp": GP},
                 out=[(w + table, 64)], note="the next-free word of a heap moves by the rounded size and a header; full or unknown fails"))
init, w, table = heap_node(2, (0x1000, 0x2000, 0x3000), (0x100, 0x200, 0x300), k3_limit=0x5000, k3_next=0x400)
for size in (8, 100):
    add(Scenario("r.fn_41b8c.heap_alloc_kind3_%d" % size, 0x41B8C, args=(2, 3, size), ram=NODE_WIN, init=init, regs={"gp": GP},
                 out=[(w + 0x10200, 16)], note="heap 3 sits where word 16 of the table says"))
init, w, table = heap_node(2, (0x1000, 0x2000, 0x3000), (0x100, 0x200, 0x300), magic=0xBEEDBAB0)
add(Scenario("r.fn_41b8c.heap_alloc_bad_magic", 0x41B8C, args=(2, 0, 8), ram=NODE_WIN, init=init, regs={"gp": GP}, stubs={0x57844: printf_stub("fn_57844")},
             note="the wrong magic prints the node and fails"))
init, w, table = heap_node(0, (0x1000, 0x2000, 0x3000), (0x100, 0x200, 0x300))
add(Scenario("r.fn_41b8c.heap_alloc_local_node", 0x41B8C, args=(M64, 0, 8), ram=NODE_WIN, init=init, regs={"gp": GP},
             stubs={0x5AC1C: Stub(0, 0, "fn_5ac1c")}, out=[(w + table, 64)], note="-1 means the node the code runs on"))
init, w, table = heap_node(2, (0x1000, 0x2000, 0x3000), (0x100, 0x200, 0x300))
REC2 = BUF + 0x100
for count in (0, 3):
    add(Scenario("r.fn_41d20.add_board_entry_count%d" % count, 0x41D20, args=(2, REC2), ram=NODE_WIN + RAM, init=init + [(REC2 + 23, bytes([count])), (REC2 + 10, struct.pack(">H", 0x00C0)), (w + 0x10400, bytes([0xCC]) * 64)],
                 regs={"gp": GP}, stubs={0x41B8C: Stub(0x10400, 3, "fn_41b8c")}, out=[(REC2, 64), (w + 0x10400, 64)], note="the room's offset goes in the table, the count rises, the entry starts with fixed fields"))
add(Scenario("r.fn_41d20.add_board_entry_full", 0x41D20, args=(2, REC2), ram=NODE_WIN + RAM, regs={"gp": GP}, stubs={0x41B8C: Stub(M64, 3, "fn_41b8c")},
             out=[(REC2, 64)], note="a full heap returns 0 and writes nothing"))
for name, entry, probe, second in (("probe", 0x10400, 1, 0x10500), ("no_probe", 0x10400, 0, 0x10500), ("second_fails", 0x10400, 1, M64), ("no_entry", 0, 0, 0)):
    init, w, table = heap_node(2, (0x1000, 0x2000, 0x3000), (0x100, 0x200, 0x300))
    add(Scenario("r.fn_41efc.make_board_entry_" + name, 0x41EFC, args=(0x9200000200000000, REC2, 3, 0x2A, probe), ram=NODE_WIN + RAM,
                 init=[(REC2 + 32, struct.pack(">h", 2)), (w + 0x10400, bytes([0xCC]) * 64)], regs={"gp": GP},
                 dev_default=lambda m, a, wd: 0x5B if a == 0x9200000200000000 + (3 << 12) + 0x20008 else 0,
                 stubs={0x41D20: Stub(NODE_RAM + 0x200000000 + entry if entry else 0, 2, "fn_41d20"),
                        0x41B8C: Stub(second, 3, "fn_41b8c"), 0x57844: printf_stub("fn_57844")},
                 out=[(w + 0x10400, 64)], note="the entry's fields, the optional register read, the second block"))

# ---- package r, second slice: the node's heap tables, board lists and Hub register reads

R12B14 = 0x12B14
for ret, word in ((-3 & M64, 0x80000000), (0, 0x80000000), (0, 0xE0000000), (0, 0x40000000), (0, 0xA0000000), (1, 0x60000000 | 0x80000000)):
    add(Scenario("r.fn_127dc.record_mode_%x_%x" % (ret & 0xFFFF, word), 0x127DC, args=(BUF,), ram=RAM, init=[(BUF + 136, struct.pack(">I", word))],
                 stubs={R12B14: Stub(ret, 1, "fn_12b14")}, note="a negative error from the record check, the missing top bit, and each mode"))
for kind in (0, 1, 2, 3, 9):
    add(Scenario("r.fn_46360.heap_size_%d" % kind, 0x46360, args=(kind,), regs={"gp": GP}, stubs={0x57844: printf_stub("fn_57844")},
                 note="each heap's size; another kind prints it and gives -1"))
for name, off in (("ok", 0x10400), ("full", M64)):
    add(Scenario("r.fn_4629c.new_board_record_" + name, 0x4629C, args=(2,), ram=NODE_WIN, init=[(NODE_RAM + 0x200010400, bytes([0xCC]) * 160)],
                 regs={"gp": GP}, stubs={0x41B8C: Stub(off, 3, "fn_41b8c")}, out=[(NODE_RAM + 0x200010400, 160)],
                 note="the defaults of a board record, the 24 cleared words after it, and the 0 returned when the heap is full"))
for limit in (0x400000, 0x1000000):
    w = NODE_RAM + (2 << 32)
    add(Scenario("r.fn_463d0.start_node_table_%x" % limit, 0x463D0, args=(2,), ram=NODE_WIN, ret_bits=0, regs={"gp": GP},
                 init=[(w + 0x2000 + 72, struct.pack(">Q", 0x10000)), (w + 0x2000 + 88, struct.pack(">Q", limit))],
                 out=[(w + 0x10000, 128), (w + limit - 0x1000, 0x1000)] if limit < 0x30000 else [(w + 0x10000, 128)],
                 note="the magic, the table offsets and the heap 3 descriptor at the end of the node's memory"))


def node_for_46494(limit):
    w = NODE_RAM + (2 << 32)
    return w, [(w + 0x2000 + 72, struct.pack(">Q", 0x10000)), (w + 0x2000 + 88, struct.pack(">Q", limit)), (w + 0x2000 + 92, struct.pack(">I", 0x400)),
               (w + 0x10000 + 12, struct.pack(">I", 0x100)), (w + 0x10000 + 0x100 + 16, struct.pack(">I", 0x2000)), (w + 0x10000 + 0x100 + 24, struct.pack(">I", 0x6000))]


for name, limit, sizes in (("fits", 0x100000, (2112, 25344, 17160)), ("negative_size", 0x100000, (-1, 25344, 17160)),
                           ("second_overflows", 0x10100, (2112, 25344, 17160)), ("all_overflow", 0x10000, (2112, 25344, 17160))):
    w, init = node_for_46494(limit)
    n = [0]

    def size_stub(machine, args, sizes=sizes):
        return sizes[args[0] % 3] & M64

    add(Scenario("r.fn_46494.init_node_heaps_" + name, 0x46494, args=(2,), ram=NODE_WIN, init=init, ret_bits=0, regs={"gp": GP},
                 stubs={0x569CC: printf_stub("fn_569cc"), 0x57844: printf_stub("fn_57844"), 0x4667C: Stub(0, 2, "fn_4667c"), 0x463D0: Stub(0, 1, "fn_463d0"), 0x46360: Stub(size_stub, 1, "fn_46360"),
                        0x5AC1C: Stub(2, 0, "fn_5ac1c")},
                 out=[(w + 0x10000 + 0x100, 48), (w + 0x10000 + 0x180, 32)], note="three heaps one after another, the overflow line, then the midpoint and the heap 3 descriptor"))
add(Scenario("r.fn_46494.init_node_heaps_local", 0x46494, args=(M64,), ram=NODE_WIN, init=node_for_46494(0x100000)[1], ret_bits=0, regs={"gp": GP},
             stubs={0x569CC: printf_stub("fn_569cc"), 0x57844: printf_stub("fn_57844"), 0x4667C: Stub(0, 2, "fn_4667c"), 0x463D0: Stub(0, 1, "fn_463d0"), 0x46360: Stub(1000, 1, "fn_46360"),
                    0x5AC1C: Stub(2, 0, "fn_5ac1c")},
             out=[(NODE_RAM + (2 << 32) + 0x10100, 48)], note="-1 means the node the code runs on"))


def board_record(rec_addr, nasid, offsets):
    init = [(rec_addr + 23, bytes([len(offsets)]))]
    for i, o in enumerate(offsets):
        init.append((rec_addr + 36 + 4 * i, struct.pack(">I", o)))
    return init


REC3 = NODE_RAM + (2 << 32) + 0x20000
ENT = [0x20400, 0x20500, 0x20600, 0x20700]
ents = [NODE_RAM + (2 << 32) + o for o in ENT]
kinds = (5, 7, 5, 9)
for name, frm, kind in (("first_of_kind", 0, 5), ("after_first", ents[0], 5), ("after_middle", ents[1], 5), ("after_last", ents[3], 5), ("none_left", ents[2], 5),
                        ("kind_absent", 0, 11), ("unknown_from", NODE_RAM + 0x1234, 5)):
    init = board_record(REC3, 2, ENT)
    for e, k in zip(ENT, kinds):
        init.append((NODE_RAM + (2 << 32) + e, bytes([k])))
    add(Scenario("r.fn_474a8.next_board_entry_" + name, 0x474A8, args=(REC3, frm, kind), ram=NODE_WIN, init=init, regs={"gp": GP},
                 stubs={0x57844: printf_stub("fn_57844")}, note="the first entry of the kind, the next after a given entry, none left, an entry not in the list"))
add(Scenario("r.fn_474a8.next_board_entry_empty", 0x474A8, args=(REC3, 0, 5), ram=NODE_WIN, init=board_record(REC3, 2, []), regs={"gp": GP},
             note="an empty list gives 0"))
add(Scenario("r.fn_474a8.next_board_entry_empty_from", 0x474A8, args=(REC3, ents[0], 5), ram=NODE_WIN, init=board_record(REC3, 2, []), regs={"gp": GP},
             stubs={0x57844: printf_stub("fn_57844")}, note="a from-entry in an empty list prints and gives 0"))
w2 = NODE_RAM + (2 << 32)
for reg408, w396 in ((0, 0), (0, 0x1234), (1 << 13, 0x1000), (1 << 13, 0x1234), (0x5 << 13, 0x1800), (0x40 << 13, 0x20000), (0x40 << 13, 0x24000), (1 << 40, 0x123456)):
    add(Scenario("r.fn_475d0.node_memory_shape_%x_%x" % (reg408 >> 13, w396), 0x475D0, args=(2, BUF, BUF + 8), ram=NODE_WIN + RAM, ret_bits=0,
                 init=[(w2 + 0x2000 + 408, struct.pack(">Q", reg408)), (w2 + 0x2000 + 396, struct.pack(">I", w396))], out=[(BUF, 16)],
                 note="the bit length of the shifted register selects the power of two the size is rounded by"))
for a0, a1, a2 in ((0x0000000300000000, 0x12, 0x34), (0x0000000100000000, 0xFF, 0x1FF), (0x0000000200000000, 0x80, 0x01), (0x0000000000000000, 0, 0)):
    add(Scenario("r.fn_40264.read_block_flag_%x_%x_%x" % (a0 >> 32, a1, a2), 0x40264, args=(a0, a1, a2), dev_default=lambda m, a, w: 0x0099AABB if True else 0,
                 reach=(("DR",),), note="the register address built from the node, block and widget; bit 7 of byte 2 of the word"))
    add(Scenario("r.fn_40264.read_block_flag_clear_%x_%x_%x" % (a0 >> 32, a1, a2), 0x40264, args=(a0, a1, a2), dev_default=lambda m, a, w: 0x00110000,
                 reach=(("DR",),), note="the flag clear"))
for a0, a1, a2, a3 in ((0x300000000, 0x12, 1, 0x34), (0x100000000, 0xFF, 0, 0x1FF), (0x200000000, 0x80, 1, 0x01), (0, 0, 0, 0)):
    add(Scenario("r.fn_402e8.read_block_word_%x_%x_%x_%x" % (a0 >> 32, a1, a2, a3), 0x402E8, args=(a0, a1, a2, a3), dev_default=lambda m, a, w: 0x8899AABB,
                 reach=(("DR",),), note="the address built from node, block, a high bit and widget; the word at +8"))
for name, used, limit_end, ret in (("fits", 0x100, 0x100000, 0x777), ("does_not_fit", 0xFFFF00, 0x100000, 0x777)):
    add(Scenario("r.fn_40510.node_alloc_checked_" + name, 0x40510, args=(2, 0x40), ram=NODE_WIN, ret_bits=64,
                 init=[(w2 + 0x2000 + 72, struct.pack(">Q", 0x20000)), (w2 + 0x2000 + 88, struct.pack(">Q", limit_end)),
                       (w2 + (((0x20000 + limit_end - 3065) & ~7) + 16), struct.pack(">I", used))] if limit_end + 0x20000 < 0x40000 else
                      [(w2 + 0x2000 + 72, struct.pack(">Q", 0x20000)), (w2 + 0x2000 + 88, struct.pack(">Q", 0x10000)),
                       (w2 + (((0x30000 - 3065) & ~7) + 16), struct.pack(">I", used))],
                 stubs={0x39F0C: Stub(ret, 2, "fn_39f0c")}, note="the allocator word plus the length is below the end of memory or not"))
add(Scenario("r.fn_3f7cc.drain_hub_requests_idle", 0x3F7CC, args=(2,), dev_default=lambda m, a, w: 0x30030 if a == 0x9200000201C003A8 else 0, ret_bits=0, regs={"gp": GP},
             stubs={0x5AD88: Stub(0, 1, "fn_5ad88"), 0x57844: printf_stub("fn_57844")}, reach=(("DR",),), note="bits 7:4 and 19:16 equal: nothing to do"))
for name, after_equal in (("cleared", True), ("still_pending", False)):
    def status(m, a, w, after_equal=after_equal):
        if a == 0x9200000201C003A8:
            m.q_reads = getattr(m, "q_reads", 0) + 1
            if m.q_reads == 1:
                return (0b101 << 36) | 0x20 | 0x30000
            return 0x30030 if after_equal else 0x20020
        if 0x9200000201C00400 <= a < 0x9200000201C00400 + 0x200:
            return 0x1234500
        return 0xA5
    add(Scenario("r.fn_3f7cc.drain_hub_requests_" + name, 0x3F7CC, args=(2,), dev_default=status, ret_bits=0, regs={"gp": GP},
                 stubs={0x5AD88: Stub(0, 1, "fn_5ad88"), 0x57844: printf_stub("fn_57844")}, reach=(("DR",),),
                 note="two pending requests read their targets 100 microseconds apart, then the flags are checked again"))

# ---- package s: the flash layer's verify, program, poll and identify routines and the promlog's variable writer

FDEV = 0x9200000002000000                       # a flash chip's window: not RAM, so every access is a device request
CTX = BUF                                       # the flash context
NAMEB, VALB, SRCB = BUF + 0x400, BUF + 0x500, BUF + 0x600


def pat(a):
    return (a * 31 + 7) & 0xFF


def fctx(kind, scrambled=0, hook=0, extra=()):
    """A flash context: base pointer, bus kind, hook, scrambled flag."""
    return [(CTX, struct.pack(">Q", FDEV)), (CTX + 8, struct.pack(">I", kind)), (CTX + 16, struct.pack(">Q", hook)),
            (CTX + 88, struct.pack(">I", scrambled))] + list(extra)


def flash_dev(kind, cur=None):
    """Device reads for a bus of this kind: the byte at a device address is pat(address) or what `cur` says."""
    get = cur or pat

    def rd(m, ea, w):
        if kind in (0, 3):
            a = ea
            return int.from_bytes(bytes(get(a + i) for i in range(w)), "big")
        if kind == 1:
            return 0xA500 | get(ea)
        return int.from_bytes(bytes(get(ea + i) for i in range(w)), "big")
    return rd


def src_for(kind, off, n, flip=None):
    """The source bytes a verify of `n` bytes at `off` matches, with byte `flip` changed."""
    out = bytearray()
    for j in range(n):
        out.append(pat(FDEV + (2 * (off + j) if kind == 1 else off + j)))
    if flip is not None and flip < n:
        out[flip] ^= 0x40
    return bytes(out)


for kind in (0, 1, 2, 3, 4):
    for off, n, flip in ((0, 1, None), (0, 8, None), (3, 13, None), (5, 11, 4), (13, 20, None), (13, 20, 19), (7, 9, 0), (0, 0, None), (2, 5, 2)):
        add(Scenario(
            "s.fn_09c4c.verify_kind%d_off%d_len%d_flip%s" % (kind, off, n, flip), 0x9C4C, args=(CTX, off, SRCB + 1, n), ram=RAM,
            init=fctx(kind) + [(SRCB, bytes([0x99]) + src_for(kind, off, n, flip) + bytes([0x77] * 4))], dev_default=flash_dev(kind),
            reach=(("DR",),) if n and kind < 4 else (), note="the device words compared with the source bytes, a difference giving -4"))
for kind, n in ((0, -1 & M64), (0, 0x100000000), (2, -1 & M64), (1, 0x100000001), (3, 0x7FFFFFFF)):
    add(Scenario("s.fn_09c4c.verify_kind%d_len%x" % (kind, n), 0x9C4C, args=(CTX, 4, SRCB, n), ram=RAM,
                 init=fctx(kind) + [(SRCB, bytes([0x55] * 64))], dev_default=flash_dev(kind),
                 note="a length that is negative or wraps in 32 bits"))

PROG_STUBS = {0xA6DC: Stub(0, 3, "fn_0a6dc"), 0xA164: Stub(0, 3, "fn_0a164")}


def prog_cur(erased, equal, base_kind):
    """The current content of the part: erased (0xff) except where `equal` names logical positions already holding the source."""
    def get(a):
        return 0xFF
    return get


for kind in (0, 1, 2, 3):
    for idx, n, mode in ((0, 4, "erased"), (3, 5, "erased"), (2, 6, "equal"), (1, 4, "toggle"), (0, 1, "erased"), (4, 0, "erased")):
        if kind == 2 and (n % 2 or idx % 2):
            n += n % 2
            idx -= idx % 2
        src = bytes((0x12 + 17 * j) & 0xFF for j in range(max(n, 1)))
        if kind == 2:
            src = bytes(((0x31 + 5 * j) | 0x80 if j % 2 == 0 else (0x10 + j)) & 0xFF for j in range(max(n, 1)))

        def cur(a, mode=mode, src=src, idx=idx, kind=kind):
            j = ((a - FDEV) // (2 if kind == 1 else 1)) - idx
            if mode == "equal" and 0 <= j < len(src) and j % 2 == 0:
                return src[j]
            if mode == "toggle" and 0 <= j < len(src) and j == 1:
                return 0x00
            return 0xFF
        add(Scenario(
            "s.fn_09e64.program_kind%d_idx%d_len%d_%s" % (kind, idx, n, mode), 0x9E64, args=(CTX, idx, SRCB + 2, n), ram=RAM,
            init=fctx(kind) + [(SRCB, bytes([0xEE, 0xEF]) + src)], dev_default=flash_dev(kind, cur), stubs=PROG_STUBS,
            reach=(("CALL", "fn_0a164"),) if (n and mode != "toggle" and kind < 3) else (),
            note="erased bytes are programmed with the unlock sequence and polled; equal ones skipped; a bit to set again gives -3"))
for kind in (0, 1, 2):
    for pr in (-2, -5):
        add(Scenario("s.fn_09e64.program_kind%d_poll_fails_%d" % (kind, pr & 0xFF), 0x9E64, args=(CTX, 0, SRCB, 4), ram=RAM,
                     init=fctx(kind) + [(SRCB, bytes([0x12, 0x34, 0x56, 0x78]))], dev_default=flash_dev(kind, lambda a: 0xFF),
                     stubs={0xA6DC: Stub(0, 3, "fn_0a6dc"), 0xA164: Stub([0, pr & M64], 3, "fn_0a164")},
                     reach=(("CALL", "fn_0a164"),), note="the second byte's poll fails: its error is returned"))
add(Scenario("s.fn_09e64.program_kind2_odd_source", 0x9E64, args=(CTX, 0, SRCB + 1, 4), ram=RAM, init=fctx(2) + [(SRCB, bytes(16))],
             dev_default=flash_dev(2), stubs=PROG_STUBS, note="an odd source address gives -7"))
add(Scenario("s.fn_09e64.program_kind2_odd_length", 0x9E64, args=(CTX, 0, SRCB, 3), ram=RAM, init=fctx(2) + [(SRCB, bytes(16))],
             dev_default=flash_dev(2), stubs=PROG_STUBS, note="an odd length gives -7"))
for n in (-1 & M64,):
    for kind in (0, 1, 2):
        add(Scenario("s.fn_09e64.program_kind%d_len%x" % (kind, n), 0x9E64, args=(CTX, 0, SRCB, n), ram=RAM, init=fctx(kind) + [(SRCB, bytes(16))],
                     dev_default=flash_dev(kind), stubs=PROG_STUBS, note="a length that is not positive programs nothing"))

HOOK = ptr(PUTC)
for kind in (0, 1, 2, 3):
    for scr in (0, 1):
        for name, seq in (("match_first", [0x5A]), ("flag_then_match", [0x10 ^ 0x20 if not scr else 0x04 | 0x08, 0x5A]),
                          ("flag_then_mismatch", [0x24 if scr else 0x24, 0x77]), ("waits_then_match", [0x11, 0x13, 0x5A])):
            for hook, hret in ((0, None), (HOOK, [0]), (HOOK, [0, 1]), (HOOK, [1])):
                if hook and len(hret) == 2 and name == "match_first":
                    continue
                words = {}
                a = FDEV + 0x42

                def mk(seq=list(seq), kind=kind):
                    def rd(m, ea, w):
                        s = m.state.setdefault("seq", list(seq))
                        v = s[0] if len(s) == 1 else s.pop(0)
                        if kind == 0:
                            return v << 8 if w == 4 else v
                        return (0xC300 | v) if kind == 1 and w == 2 else v
                    return rd
                add(Scenario(
                    "s.fn_0a164.poll_kind%d_scr%d_%s_hook%d" % (kind, scr, name, len(hret) if hret else 0), 0xA164, args=(CTX, 0x42, 0x5A), ram=RAM,
                    init=fctx(kind, scr, hook), dev_default=mk(), stubs={PUTC: Stub(hret or 0, 1, "hook")} if hook else {},
                    budget=20000, reach=(("DR",),) if kind < 3 and not (hook and hret == [1]) else (),
                    note="the byte read back equals the wanted one, or the timeout flag is set, or the hook cancels"))

for ra, rb in ((0, 0), (-3 & M64, 0), (0, -4 & M64), (-3 & M64, -4 & M64)):
    add(Scenario("s.fn_1be24.program_then_verify_%x_%x" % (ra & 0xFF, rb & 0xFF), 0x1BE24, args=(CTX, 5, SRCB, 9),
                 stubs={0x9E64: Stub(ra, 4, "fn_09e64"), 0x9C4C: Stub(rb, 4, "fn_09c4c")}, reach=(("CALL", "fn_09e64"),),
                 note="the programmer's error is returned, else the verifier's, else 0"))

IDS = [(1, 0x22DA), (32, 0xD7), (4, 0x22DA), (173, 213), (32, 241), (1, 213), (1, 173), (1, 5), (7, 7), (32, 1), (4, 1), (173, 1), (1, 0xD7), (0, 0)]
for kind in (0, 1, 2, 3):
    for scr in (0, 1):
        for a, b in IDS:
            if kind == 0 and (a > 255 or b > 255):
                continue
            if kind == 0:
                ra, rb = (int(f"{a:08b}"[::-1], 2), int(f"{b:08b}"[::-1], 2)) if scr else (a, b)
                dev = {FDEV: (ra << 24) | (rb << 16)}
            else:
                dev = {FDEV: a, FDEV + 2: b}
            add(Scenario("s.fn_0a888.identify_kind%d_scr%d_%x_%x" % (kind, scr, a, b), 0xA888, args=(CTX, BUF + 0x300, BUF + 0x308), ram=RAM,
                         init=fctx(kind, scr) + [(BUF + 0x300, bytes([0x9A] * 16))], dev=dev, out=[(BUF, 0x120), (BUF + 0x300, 16)],
                         stubs={0xADAC: Stub(0, 1, "fn_0adac"), 0xA6DC: Stub(0, 3, "fn_0a6dc")},
                         note="the autoselect codes: known parts return 0 (some set kind 2), others -6; a scrambled bus is bit-reversed"))
for rets, label in (([0], "first"), ([5, 0], "second"), ([5, 7], "neither")):
    add(Scenario("s.fn_2ad8c.identify_either_bus_" + label, 0x2AD8C, args=(CTX, BUF + 0x300, BUF + 0x308), ram=RAM, init=fctx(0, 3),
                 out=[(CTX, 0x60)], stubs={0xA888: Stub(rets, 3, "fn_0a888")}, reach=(("CALL", "fn_0a888"),),
                 note="the scrambled flag is cleared, then set for the second try, and cleared again when both fail"))

def in_frame(m, args):
    """The call's arguments with every pointer into the caller's stack frame replaced by a mark (the frames differ by design)."""
    return tuple("frame" if isinstance(a, int) and 0xFFFFFFFF80EF0000 <= a < 0xFFFFFFFF80F00000 else a for a in args)


def frame_printf(m, args):
    return in_frame(m, printf_view(m, args))


def fstub(ret, n, name):
    return Stub(ret, n, name, in_frame)


HDR = lambda valid, kind, nlen, vlen, stamp=0: (valid << 31) | (kind << 29) | (stamp << 28) | (nlen << 24) | (vlen << 16)
for r0, hdr, nm, vl, r1, r2, label in (
        (-4 & M64, HDR(1, 0, 3, 5), NAMEB, VALB, 0, 0, "bad_cursor"),
        (0, HDR(0, 0, 3, 5), NAMEB, VALB, 0, 0, "not_valid"),
        (0, HDR(1, 3, 3, 5), NAMEB, VALB, 0, 0, "end_marker"),
        (0, HDR(1, 0, 3, 5), NAMEB, VALB, 0, 0, "both"),
        (0, HDR(1, 1, 15, 127), NAMEB, VALB, 0, 0, "longest"),
        (0, HDR(1, 2, 3, 5), 0, VALB, 0, 0, "value_only"),
        (0, HDR(1, 2, 3, 5), NAMEB, 0, 0, 0, "name_only"),
        (0, HDR(1, 2, 3, 5), 0, 0, 0, 0, "neither"),
        (0, HDR(1, 0, 3, 5), NAMEB, VALB, -1 & M64, 0, "name_read_fails"),
        (0, HDR(1, 0, 3, 5), NAMEB, VALB, 0, -2 & M64, "value_read_fails")):
    add(Scenario("s.fn_16194.read_log_entry_" + label, 0x16194, args=(CTX, nm, vl), ram=RAM, regs={"gp": GP},
                 init=fctx(0, 0, 0, [(CTX + 132, struct.pack(">I", 0x1040)), (CTX + 136, struct.pack(">I", hdr)), (NAMEB, bytes([0x77] * 32)), (VALB, bytes([0x66] * 160))]),
                 out=[(NAMEB, 32), (VALB, 160)],
                 stubs={0x12B14: Stub(r0, 1, "fn_12b14"), 0x2AC3C: Stub([r1, r2] if nm else [r2], 4, "fn_2ac3c"), 0x1C09C: Stub(0x9000000010004000, 1, "fn_1c09c"),
                        0x57844: printf_stub("fn_57844")},
                 note="the entry's name and value read through 0x2ac3c, each ended with a zero; errors print and give -1"))

for pos, kind, here, steps, matches in (
        (0x100, 0, 0, [0], [0]), (0x1500, 0, 0, [0], [0]), (0x1500, 2, 0, [0], [0]), (0x1500, 98, 0, [0], [0]), (0x3000, 0, 0, [0], [0]),
        (0x1500, 0, 3, [0], [0]), (0x1500, 0, 99, [0], [0]), (0x1500, 5, 99, [0, 0], [1, 0]), (0x1500, 98, 5, [0], [1, 1, 0]),
        (0x1500, 5, 5, [0], [1, 0]), (0x1500, 5, 6, [0, 0], [1, 0]), (0x1500, 5, 6, [-3 & M64], [0]), (0x1500, 98, 5, [0, -7 & M64], [1, 1])):
    add(Scenario("s.fn_16320.find_log_entry_pos%x_kind%d_here%d_%d_%d" % (pos, kind, here, len(steps), len(matches)), 0x16320, args=(CTX, NAMEB, kind), ram=RAM,
                 init=fctx(0, 0, 0, [(CTX + 116, struct.pack(">I", 0x100)), (CTX + 124, struct.pack(">I", 0x1000)), (CTX + 128, struct.pack(">I", 0x2000)),
                                      (CTX + 132, struct.pack(">I", pos))]),
                 out=[(CTX + 116, 32)], stubs={0x127DC: Stub(here, 1, "fn_127dc"), 0x12820: Stub(steps, 2, "fn_12820"), 0x16194: Stub(0, 3, "fn_16194", view=lambda m, a: (a[0], "buffer", a[2])),
                                               0x4791C: Stub(matches, 2, "fn_4791c", view=lambda m, a: ("buffer", a[1]))},
                 note="the cursor wraps to bank 0 from the second bank; the loop steps until the name matches"))

for pos, bank0, r12, hdr, last in ((0x1040, 0x100, 0, HDR(1, 0, 3, 5), 0), (0x1040, 0x100, -3 & M64, HDR(1, 0, 3, 5), 0), (0x1040, 0x100, 0, HDR(1, 3, 3, 5), 0), (0x40, 0x100, 5, HDR(1, 1, 3, 5), 7)):
    add(Scenario("s.fn_1257c.rewind_log_%x_%x" % (r12 & 0xFF, hdr >> 29), 0x1257C, args=(CTX,), ram=RAM,
                 init=fctx(0, 0, 0, [(CTX + 116, struct.pack(">I", bank0)), (CTX + 132, struct.pack(">I", pos)), (CTX + 136, struct.pack(">I", hdr))]),
                 out=[(CTX + 128, 16)], stubs={0x12B14: Stub(r12, 1, "fn_12b14"), 0x12820: Stub(last, 2, "fn_12820")},
                 note="the cursor to the start of bank 0, then the first live entry unless the log is empty"))

for flags in range(8):
    for skip, count, steps, reads, label in ((2, 3, 0, 0, "clean"), (0, 2, 0, 0, "zero_skip"), (None, 2, 0, 0, "no_skip")):
        add(Scenario("s.fn_125e8.list_log_flags%d_%s" % (flags, label), 0x125E8, args=(CTX, flags, 0), ram=RAM, regs={"gp": GP},
                     init=fctx(0), stubs={0x32CBC: Stub([count, skip if skip is not None else 5, 3][:3], 1, "fn_32cbc"), 0x5AC1C: Stub(1, 0, "fn_5ac1c"),
                                         0x1BC5C: fstub(0, 3, "fn_1bc5c"), 0x1257C: fstub(0, 1, "fn_1257c"), 0x1642C: fstub(0, 2, "fn_1642c"),
                                         0x1240C: fstub(0, 2, "fn_1240c"), 0x16194: fstub(0, 3, "fn_16194"), 0x32D30: fstub([1, 1, 0], 2, "fn_32d30"),
                                         0x57844: Stub(0, 8, "fn_57844", frame_printf), 0x12820: fstub(0, 2, "fn_12820"), 0x164C4: Stub(0x9000000010004000, 1, "fn_164c4")},
                     reach=(("CALL", "fn_1bc5c"),), note="flags choose the count, the skip and the node; the loop prints each entry"))
for open_r, rewind_r, skip_r, entry_r, test, step_r, label in (
        (-1 & M64, 0, 0, 0, 1, 0, "open_fails"), (0, -5 & M64, 0, 0, 1, 0, "rewind_empty"), (0, -9 & M64, 0, 0, 1, 0, "rewind_error"),
        (0, 0, -5 & M64, 0, 1, 0, "skip_runs_out"), (0, 0, 0, -5 & M64, 1, 0, "first_entry_empty"), (0, 0, 0, -4 & M64, 1, 0, "first_entry_error"),
        (0, 0, 0, 0, 0, 0, "mask_stops"), (0, 0, 0, 0, 1, -5 & M64, "step_runs_out"), (0, 0, 0, 0, 1, -6 & M64, "step_error")):
    add(Scenario("s.fn_125e8.list_log_" + label, 0x125E8, args=(CTX, 2 | 1, 0), ram=RAM, regs={"gp": GP}, init=fctx(0),
                 stubs={0x32CBC: Stub([3, 2], 1, "fn_32cbc"), 0x5AC1C: Stub(1, 0, "fn_5ac1c"), 0x1BC5C: fstub(open_r, 3, "fn_1bc5c"),
                        0x1257C: fstub(rewind_r, 1, "fn_1257c"), 0x1642C: fstub(skip_r, 2, "fn_1642c"), 0x1240C: fstub(skip_r, 2, "fn_1240c"),
                        0x16194: fstub(entry_r, 3, "fn_16194"), 0x32D30: fstub(test, 2, "fn_32d30"), 0x57844: Stub(0, 8, "fn_57844", frame_printf),
                        0x12820: fstub(step_r, 2, "fn_12820"), 0x164C4: Stub(0x9000000010004000, 1, "fn_164c4")},
                 note="each stop of the list: an error other than -5 is printed"))

for pos, hi, lo0, r1257, hdrs, r12820 in (
        (0x100, 0x1000, 0x100, 0, [HDR(1, 0, 3, 5)], [0]), (0x0F80, 0x1000, 0x100, 0, [HDR(1, 0, 3, 5), HDR(1, 1, 4, 9), HDR(0, 1, 4, 9), HDR(1, 2, 2, 2), HDR(1, 3, 0, 0)], [0, 0, 0, 0, 0]),
        (0x0F80, 0x1000, 0x100, -2 & M64, [HDR(1, 0, 3, 5)], [0]), (0x0FFC, 0x1000, 0x100, 0, [HDR(1, 3, 0, 0)], [0]),
        (0x0FFC, 0x1000, 0x100, 0, [HDR(1, 0, 15, 127), HDR(1, 3, 0, 0)], [0, 0]), (0x0FFC, 0x1000, 0x100, 0, [HDR(1, 0, 3, 5)], [-4 & M64]),
        (0x0FFC, 0x1000, 0x100, 0, [-6 & M64], [0])):
    stub12b = [0 if isinstance(h, int) and h > 0 else h for h in hdrs]
    state = {}
    add(Scenario("s.fn_12ec8.make_room_pos%x_%d" % (pos, len(hdrs)), 0x12EC8, args=(CTX, NAMEB, VALB), ram=RAM,
                 init=fctx(0, 0, 0, [(CTX + 116, struct.pack(">I", lo0)), (CTX + 120, struct.pack(">I", hi)), (CTX + 124, struct.pack(">I", 0x1100)),
                                      (CTX + 128, struct.pack(">I", 0x2000)), (CTX + 132, struct.pack(">I", pos)), (NAMEB, b"abc\0"), (VALB, b"hello\0")]),
                 out=[(CTX + 128, 16)], stubs={0x1257C: Stub(r1257, 1, "fn_1257c"), 0x54E20: Stub(strlen_stub, 1, "fn_54e20"),
                                               0x12B14: Stub(lambda m, a: (m.model.write(CTX + 136, struct.pack(">I", hdrs[min(m.state.setdefault("n", 0), len(hdrs) - 1)] & 0xFFFFFFFF)) or m.state.__setitem__("n", m.state["n"] + 1) or 0) if hdrs[0] >= 0 else -6 & M64, 1, "fn_12b14"),
                                               0x12820: Stub(r12820, 2, "fn_12820")},
                 note="the cursor moves to bank 0 and the log is walked to its end to see whether the entry fits"))

for name, value, kind, write, rets in (("check", "v", 1, 0, [0, 0, 0]), ("write", "vv", 2, 1, [0, 0, 0]), ("long_name", "v", 0, 1, [0, 0, 0]),
                                       ("fail1_write", "v", 0, 1, [-3 & M64]), ("fail2_check", "v", 0, 0, [0, -3 & M64]), ("fail3_check_other", "v", 3, 0, [0, 0, -4 & M64]),
                                       ("fail3_write", "v", 3, 1, [0, 0, -4 & M64])):
    for nlen in (3, 16, 15):
        for vlen in (5, 128, 127):
            if (nlen, vlen) not in ((3, 5), (16, 5), (15, 127), (3, 128)):
                continue
            add(Scenario("s.fn_130c0.write_log_entry_%s_n%d_v%d" % (name, nlen, vlen), 0x130C0, args=(CTX, NAMEB, VALB, kind, write), ram=RAM, regs={"gp": GP},
                         init=fctx(0, 0, 0, [(CTX + 108, struct.pack(">I", 0x3)), (CTX + 132, struct.pack(">I", 0x1000)), (CTX + 136, struct.pack(">I", 0xDEADBEEF)),
                                              (NAMEB, b"n" * nlen + b"\0"), (VALB, b"v" * vlen + b"\0")]),
                         out=[(CTX + 128, 16)],
                         stubs={0x54E20: Stub(strlen_stub, 1, "fn_54e20"), 0x1BE24: Stub(rets, 4, "fn_1be24"), 0x5C10: Stub(rets, 4, "fn_05c10"),
                                0x1C09C: Stub(0x9000000010004000, 1, "fn_1c09c"), 0x57844: printf_stub("fn_57844")},
                         note="the header word of the entry, and the three writes or checks through the write or check routine"))

for r1642, r16320, c1, c2, r13010, r12ec8, r12c94, c3, label in (
        (-4 & M64, 0, 0, 0, 0, 0, 0, 0, "lookup_error"), (0, 0, 0, 1, 0, 0, 0, 0, "found_in_place_ok"), (0, 0, 0, 0, 0, 0, 0, 0, "found_needs_rewrite"),
        (0, 0, -3 & M64, 0, 0, 0, 0, 0, "found_check_fails"), (0, -5 & M64, 0, 0, 0, 0, 0, 0, "name_missing"), (0, -6 & M64, 0, 0, 0, 0, 0, 0, "name_error"),
        (-5 & M64, 0, 0, 0, 0, 0, 0, 0, "empty_log"), (-5 & M64, 0, 0, 0, -3 & M64, 0, 0, 0, "empty_log_clean_fails"), (-5 & M64, 0, 0, 0, 0, -8 & M64, 0, 0, "full_bank"),
        (-5 & M64, 0, 0, 0, 0, -8 & M64, -2 & M64, 0, "full_bank_swap_fails"), (-5 & M64, 0, 0, 0, 0, -9 & M64, 0, 0, "no_room"), (-5 & M64, 0, 0, 0, 0, 0, 0, 0, "append")):
    add(Scenario("s.fn_132e8.set_log_variable_" + label, 0x132E8, args=(CTX, NAMEB, VALB), ram=RAM, init=fctx(0),
                 stubs={0x1642C: Stub(r1642, 2, "fn_1642c"), 0x16320: Stub(r16320, 3, "fn_16320"), 0x130C0: Stub([c1, c2, c3], 5, "fn_130c0"),
                        0x13010: Stub(r13010, 1, "fn_13010"), 0x12EC8: Stub(r12ec8, 3, "fn_12ec8"), 0x12C94: Stub(r12c94, 1, "fn_12c94")},
                 note="a variable that is found is rewritten in place or appended; a full bank is compacted first"))

# ---- package t: the identity chip read, the letter-pattern check and the request block set-up

for word, rets, label in ((BUF + 0x40, [0], "ok"), (0, [0], "ok_no_word"), (BUF + 0x40, [5, 0], "second_try"), (BUF + 0x40, [5, 6], "both_fail"), (BUF + 0x40, [-1 & M64, -1 & M64], "negative")):
    add(Scenario("t.fn_3e3d8.read_identity_" + label + ("_word" if word else ""), 0x3E3D8, args=(0x1234, word, BUF + 0x80), ram=RAM, regs={"gp": GP},
                 init=[(BUF + 0x40, b"\xAA" * 8)], out=[(BUF + 0x40, 8)],
                 stubs={0x3E07C: Stub(rets, 3, "fn_3e07c"), 0x57844: printf_stub("fn_57844")}, reach=(("CALL", "fn_3e07c"),),
                 note="the word set to 0x200000, the chip read until it answers or twice"))


def ded8(families, give_up_at=None):
    def f(m, args):
        n = m.model.calls.get(0x3DED8, 1) - 1
        if give_up_at is not None and n >= give_up_at:
            return -9 & M64
        fam = families[min(n, len(families) - 1)]
        m.model.write(args[2], bytes([fam]))
        m.model.write(args[3], bytes([0x77]))
        return 0
    return f


def ddf0(reply, errat=None):
    def f(m, args):
        n = m.model.calls.get(0x3DDF0, 1) - 1
        if errat is not None and n == errat:
            return -4 & M64
        return reply[n % 14]
    return f


def dd68(good_first, good_second):
    def f(m, args):
        n = m.model.calls.get(0x3DD68, 1) - 1
        which = good_first if n < 13 else good_second
        if n % 13 == 12:
            m.model.write(args[1], struct.pack(">H", 0xB001 if which else 0x1234))
        return 0
    return f


REPLY = [141, 10, 1, 2, 3, 4, 5, 0x66, 0x77, 0x88, 0x99, 0xA1, 0xB2, 0xC3]
SER_STUBS = lambda fam, reply, r054=0, r5c=(0, 0, 0), errat=None, ok1=True, ok2=True, extra=None: {
    0x3E054: Stub(r054, 3, "fn_3e054", in_frame), 0x3DED8: Stub(ded8(fam), 4, "fn_3ded8", in_frame),
    0x3DE5C: Stub(list(r5c), 2, "fn_3de5c", in_frame), 0x3DDF0: Stub(ddf0(reply, errat), 1, "fn_3ddf0", in_frame),
    0x3DD68: Stub(dd68(ok1, ok2), 2, "fn_3dd68", in_frame), 0x57844: Stub(0, 8, "fn_57844", frame_printf)}
for fam in (0, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 136, 137, 138, 144, 145, 146, 255):
    add(Scenario("t.fn_3e07c.read_serial_family%d" % fam, 0x3E07C, args=(0x9000000010005BC8, 0x55, BUF + 0x100), ram=RAM, regs={"gp": GP},
                 init=[(BUF + 0x100, bytes([0xEE] * 8))], out=[(BUF + 0x100, 8)], stubs=SER_STUBS([fam, 4], REPLY), reach=(("CALL", "fn_3dd68"),),
                 note="a family code the routine does not know is skipped, one it knows is read"))
add(Scenario("t.fn_3e07c.read_serial_no_buffer", 0x3E07C, args=(0x9000000010005BC8, 0x55, 0), ram=RAM, regs={"gp": GP}, stubs=SER_STUBS([4], REPLY),
             reach=(("CALL", "fn_57844"),), note="no output buffer prints a line and gives 6"))
for r054 in (-3 & M64, 2, 0x7FFF):
    add(Scenario("t.fn_3e07c.read_serial_probe_%x" % (r054 & 0xFFFF), 0x3E07C, args=(0x9000000010005BC8, 0x55, BUF + 0x100), ram=RAM, regs={"gp": GP},
                 stubs=SER_STUBS([4], REPLY, r054=r054), note="a probe error is passed on; a positive one prints two lines and gives 4"))
add(Scenario("t.fn_3e07c.read_serial_ded8_error", 0x3E07C, args=(0x9000000010005BC8, 0x55, BUF + 0x100), ram=RAM, regs={"gp": GP},
             stubs={**SER_STUBS([4], REPLY), 0x3DED8: Stub(-9 & M64, 4, "fn_3ded8", in_frame)}, note="an error from the identifier read is returned"))
for which in range(3):
    r5c = [0, 0, 0]
    r5c[which] = -2 & M64
    add(Scenario("t.fn_3e07c.read_serial_command_%d_fails" % which, 0x3E07C, args=(0x9000000010005BC8, 0x55, BUF + 0x100), ram=RAM, regs={"gp": GP},
                 stubs=SER_STUBS([4], REPLY, r5c=r5c), note="an error from the read command is returned"))
for errat in (0, 7, 13):
    add(Scenario("t.fn_3e07c.read_serial_byte_%d_fails" % errat, 0x3E07C, args=(0x9000000010005BC8, 0x55, BUF + 0x100), ram=RAM, regs={"gp": GP},
                 stubs=SER_STUBS([4], REPLY, errat=errat), note="an error from a byte read is returned"))
for name, reply, ok1, ok2 in (("bad_first_byte", [140] + REPLY[1:], True, True), ("bad_second_byte", REPLY[:1] + [11] + REPLY[2:], True, True),
                              ("bad_crc", REPLY, False, True), ("bad_second_crc", REPLY, True, False)):
    add(Scenario("t.fn_3e07c.read_serial_" + name, 0x3E07C, args=(0x9000000010005BC8, 0x55, BUF + 0x100), ram=RAM, regs={"gp": GP}, budget=2000000,
                 init=[(BUF + 0x100, bytes([0xEE] * 8))], out=[(BUF + 0x100, 8)],
                 stubs={**SER_STUBS([4, 4], reply, ok1=ok1, ok2=ok2), 0x3DED8: Stub(ded8([4, 4, 10], 2), 4, "fn_3ded8", in_frame)},
                 note="a reply that fails a check sends the routine to read the next chip; the next one is good only when the stub says"))

LET = BUF + 0x2000
LET_WIN = [(BUF, BUF + 0x20000)]


def letters(index, words, base=LET):
    """The 126 doublewords at base + index * 2048 + 1024: the letters of 0x3e87c's pattern, with `low` for the low half."""
    out = bytearray()
    k = 0
    for i in range(126):
        x = 0 if k == 12 else k
        low = words.get(i, 0xC0C0C0C0)
        hi = (((x + 65) << 24) | ((x + 66) << 16) | ((x + 67) << 8) | (x + 68)) & 0xFFFFFFFF
        if i in words and words[i] is None:
            hi ^= 0x01000000
            low = 0xC0C0C0C0
        out += struct.pack(">II", hi, low if low is not None else 0xC0C0C0C0)
        k = x + 4
    return base + index * 2048 + 1024, bytes(out)


for index in (0, 1, 3):
    for name, bad in (("clean", {}), ("low_bits_ignored", {3: 0xC1C1C1C1, 9: 0xFEFEFEFE}), ("one_bad", {5: 0x40404040}), ("bad_letter", {7: None}),
                      ("four_bad", {1: 0x40404040, 2: 0x40404040, 60: 0x40404040, 125: 0x40404040}), ("many_bad", {i: 0x40404040 for i in range(0, 126, 3)}),
                      ("last_bad", {125: 0x40404040})):
        for verbose in (0, 1):
            for go_on in (0, 1):
                if index != 1 and (name not in ("clean", "one_bad", "many_bad") or (verbose, go_on) not in ((0, 1), (1, 0), (1, 1))):
                    continue
                addr, data = letters(index, bad)
                add(Scenario("t.fn_3e4d8.check_letters_i%d_%s_v%d_g%d" % (index, name, verbose, go_on), 0x3E4D8, args=(verbose, go_on, LET, index, 0xABCD), ram=LET_WIN,
                             init=[(addr, data)], regs={"gp": GP}, stubs={0x57844: Stub(0, 8, "fn_57844", printf_view)},
                             note="the letters compared under the mask; the scan stops after four bad words, or the first when not going on"))

for rec, addr, reg in ((0x9600000200000000 + 0x1000, 0x123456, 0x5A), (0x9600000000000000 + 0x2000, 0x7654321FF, 0xF3), (0x9600000100000000 + 0x40, 0, 0x10)):
    for ret in (0x1A23456, 0x1A00000, 0x01A0000012345678):
        node = (rec >> 32) & 0xFF
        add(Scenario("t.fn_3e6c8.setup_request_block_%x_%x" % (node, ret & 0xFFFF), 0x3E6C8, args=(rec, addr), ram=[(rec & ~0xFFF, (rec & ~0xFFF) + 0x1000)], ret_bits=0,
                     init=[(rec + 28, bytes([0x99] * 224))], out=[(rec + 28, 224)], dev={0x9200000001C00020 + (node << 32): reg},
                     stubs={0x3E4C0: Stub(ret, 1, "fn_3e4c0")}, reach=(("DR",),),
                     note="the words of the request block from the address and the Hub register's low nibble"))

# ---- package u: hand assembly

for taglo, taghi, label in ((0xDEAD, 0xBEEF, "tag_way0_differs"), (0, 0, "reads_zero")):
    add(Scenario("u.fn_035f4.test_secondary_cache_" + label, 0x35F4, args=(BUF + 0x700,), ram=RAM, regs={"gp": GP}, out=[(BUF + 0x700, 80)],
                 stubs={0x3070: Stub(0x200, 0, "fn_03070")}, cp0={(28, 0): taglo, (29, 0): taghi}, budget=400000, reach=(("CALL", "fn_03070"),),
                 note="the tag pattern is stored and read back: a tag that does not read back stops the test with 18 and the registers"))

# ---- package t, continued: the board entries

REC, ENT = BUF + 0x100, BUF + 0x1000
BOARD_RAM = RAM + NODE_WIN


def io_id(base, slot):
    return (base + ((slot << 12) & 0xFFFFFFFF) + 0x20008) & M64


for base, slot, ty, ent, heap, idv in ((0x9200000200000000, 3, 7, ENT, 0x1234, 0x1A2B3C4D), (0x9200000000000000, 0, 255, ENT, 0xFFFFFFFF, 0x55),
                                       (0x92000001FF000000, 0x15, 1, 0, 0, 0), (0x9200000300000000, 0x7FFFF, 2, ENT, -1 & M64, 0xFFFFFF80)):
    add(Scenario("t.fn_3ed94.new_board_entry_%x_%x_%x" % (base >> 24 & 0xFFFF, slot, ent & 1), 0x3ED94, args=(base, REC, slot, ty), ram=RAM, regs={"gp": GP},
                 init=[(REC + 32, struct.pack(">h", 5)), (ENT, bytes([0xAB] * 192))], out=[(ENT, 192)],
                 dev={io_id(base, slot): idv}, stubs={0x41D20: Stub(ent, 2, "fn_41d20"), 0x41B8C: Stub(heap, 3, "fn_41b8c"), 0x57844: printf_stub("fn_57844")},
                 reach=(("CALL", "fn_41d20"),), note="the fields of a new board entry; no entry or no heap prints a line"))


def board_pages(match, hi):
    """Node 0's page registers and root so that the entry lookup of 0x3f1a8 finds a live node with the high byte `hi` or does not."""
    w = NODE_RAM
    init = [(w + 0x2000 + 72, struct.pack(">Q", 0x10000)), (w + 0x10000 + 16, struct.pack(">I", 0x10200)), (w + 0x20200, struct.pack(">Q", 1 if match != "empty" else 0)),
            (w + 0x20200 + 34, bytes([hi if match == "match" else hi ^ 1]))]
    return init


for match, base, slot, heap in (("match", 0x9200000200000000, 3, 0x77), ("other", 0x9200000200000000, 3, 0x77), ("empty", 0x9200000500000000, 9, 0x77), ("match", 0x92000001AB000000, 0x21, -1 & M64)):
    for ent in (ENT, 0):
        if ent == 0 and match != "match":
            continue
        add(Scenario("t.fn_3f1a8.new_board_entry_pair_%s_%x_%d" % (match, (base >> 24) & 0xFF, 1 if ent else 0), 0x3F1A8, args=(base, REC, slot), ram=BOARD_RAM, regs={"gp": GP},
                     init=board_pages(match, (base >> 24) & 0xFF) + [(REC + 32, struct.pack(">h", 5)), (REC + 9, b"\x01"), (ENT, bytes([0xAB] * 192))],
                     out=[(ENT, 192), (REC + 9, 1)], dev={io_id(base, slot): 0x9ABC},
                     stubs={0x41D20: Stub(ent, 2, "fn_41d20"), 0x5AC1C: Stub(0, 0, "fn_5ac1c"), 0x41B8C: Stub(heap, 3, "fn_41b8c"), 0x569CC: Stub(0, 8, "fn_569cc", printf_view),
                            0x57844: printf_stub("fn_57844")}, reach=(("CALL", "fn_41d20"),),
                     note="the twin entries; the table lookup decides which line is printed and whether bit 4 of the record's byte 9 is set"))

MW, OPTW = 0x9000000010000090, 0x90000000100000A8
N2 = NODE_RAM + 0x200000000

for mw in (0, 1):
    for sel in (0, 1, 2, 5, -1 & M64):
        for case in ("good", "no_record", "bad_kind", "empty_list"):
            if mw == 0 and (sel != 0 or case != "good"):
                continue
            if case != "good" and sel not in (0, 5):
                continue
            rec = N2 + 0x30000
            ent = N2 + 0x31000
            init = [(N2 + 0x2000 + 72, struct.pack(">Q", 0x10000)), (N2 + 0x10000 + 20, struct.pack(">I", 0x8000 if case != "no_record" else 0)),
                    (rec + 23, bytes([2])), (rec + 36, struct.pack(">III", 0x1000, 0x1100, 0x31000 - 0x200000000 & 0xFFFFFFFF if False else 0x31000)),
                    (rec + 36, struct.pack(">I", 0 if case == "empty_list" else 0x1000)), (ent, bytes([26 if case != "bad_kind" else 7])), (ent + 56, bytes(16))]
            add(Scenario("t.fn_3f4e4.file_identity_mw%d_sel%x_%s" % (mw, sel & 0xFF, case), 0x3F4E4, args=(0x9200000200000000, sel), ram=BOARD_RAM + [(N2, N2 + 0x40000)], regs={"gp": GP}, ret_bits=0,
                         init=init + [(rec + 36 + 8, struct.pack(">I", 0x31000))], dev={MW: mw}, out=[(ent + 56, 16)],
                         stubs={0x3E3D8: Stub(lambda m, a, sel=sel: (m.model.write(a[2], bytes([1, 2, 3, 4, 5, 6])) or (0 if sel < 4 else 9)), 3, "fn_3e3d8", in_frame),
                                0x45884: Stub(0 if case == "no_record" else rec, 2, "fn_45884"), 0x3E34C: Stub(0, 2, "fn_3e34c", in_frame), 0x57844: printf_stub("fn_57844")},
                         reach=(("CALL", "fn_3e3d8"),) if mw else (), note="the serial of the node's first board from the identity chip; a missing record or kind prints a line"))

for mw, optw, r50, case in ((0, 0, 0, "flag_clear"), (0, 1, 0, "flag_set"), (1, 0, 0, "mw_no_widget"), (1, 0, 5, "mw_widget_flag_clear"), (1, 1, 5, "mw_widget_flag_set"), (0, 0, 0, "no_record")):
    for x in (0x9200000200000000 + 0xAB000000, 0x9200000000000000):
        add(Scenario("t.fn_41410.new_board_record_%s_%x" % (case, (x >> 32) & 0xFF), 0x41410, args=(x,), ram=RAM, regs={"gp": GP},
                     init=[(REC, bytes([0xCC] * 32))], out=[(REC, 32)], dev={MW: mw, OPTW: optw},
                     stubs={0x4629C: Stub(0 if case == "no_record" else REC, 1, "fn_4629c"), 0x50FC0: Stub(r50, 1, "fn_50fc0"), 0x5485C: Stub(0x5A, 1, "fn_5485c"),
                            0x41B68: Stub(0x77, 1, "fn_41b68"), 0x419CC: Stub(0x6E, 2, "fn_419cc"), 0x458EC: Stub(-3 & M64, 2, "fn_458ec"), 0x57844: printf_stub("fn_57844")},
                     reach=(("DR",),) if case != "no_record" else (), note="the board number from the registers or the option flag, then the record handed to 0x458ec"))

# ---- package v: the board record list and the memory range, log variable wrappers

N2 = NODE_RAM + 0x200000000
LIST_RAM = RAM + NODE_WIN
chain = [(N2 + 0x1000, bytes([0, 0, 0, 0, 0, 1]) + bytes(2) + bytes(8)), (N2 + 0x2000, bytes([0, 0, 0, 0, 0, 2])), (N2 + 0x3000, bytes([0, 0, 0, 0, 0, 3]))]
CH_INIT = [(N2 + 0x1000, struct.pack(">I", 0x2000)), (N2 + 0x1005, b"\x01"), (N2 + 0x2000, struct.pack(">I", 0x3000)), (N2 + 0x2005, b"\x02"), (N2 + 0x3000, struct.pack(">I", 0)), (N2 + 0x3005, b"\x03")]
for head, kind in ((0, 1), (N2 + 0x1000, 1), (N2 + 0x1000, 2), (N2 + 0x1000, 3), (N2 + 0x1000, 9), (N2 + 0x3000, 3), (N2 + 0x2000, 1)):
    add(Scenario("v.fn_45884.find_in_list_%x_%d" % (head & 0xFFFF, kind), 0x45884, args=(head, kind), ram=LIST_RAM, init=CH_INIT, ret_bits=64,
                 note="the list is walked through each node's own window until a record of the kind is found"))
for nasid, kindb, head, chainlen in ((2, 1, 0, 0), (2, 1, 0x20000, 1), (2, 1, 0x20000, 3), (2, 2, 0x20000, 2), (0, 1, 0x20000, 2), (2, 1, 0x20000, 0)):
    w = NODE_RAM + (nasid << 32)
    init = [(w + 0x2000 + 72, struct.pack(">Q", 0x10000)), (w + 0x10000 + 20, struct.pack(">I", head))]
    for i in range(chainlen):
        init.append((w + 0x20000 + i * 0x100, struct.pack(">I", 0x20000 + (i + 1) * 0x100 if i + 1 < chainlen else 0)))
    init += [(REC + 4, bytes([kindb])), (REC + 150, struct.pack(">h", 2))]
    out = [(w + 0x10000 + 16, 8)] + [(w + 0x20000 + i * 0x100, 4) for i in range(max(chainlen, 1))]
    add(Scenario("v.fn_458ec.append_to_list_n%d_k%d_h%x_c%d" % (nasid, kindb, head, chainlen), 0x458EC, args=(nasid, REC + 0x80000000 * 0 + 0), ram=RAM + NODE_WIN, init=init + [(REC, bytes(64))],
                 out=out, ret_bits=64, note="the record's low 32 bits at the end of the node's chain, or at the table when it is empty; a record of kind 2 gives its own node"))

for io, r1, r2, flag in ((0, 0, 0, 0), (1, 0, 0, 0x55), (0, -2 & M64, 0, 1), (1, 0, -7 & M64, 1), (0, 5, 5, 0)):
    for node in (0, 2):
        add(Scenario("v.fn_54f1c.clear_prom_ranges_io%d_%d_%d_n%d" % (io, r1 & 0xFF, r2 & 0xFF, node), 0x54F1C, args=(flag,), regs={"gp": GP}, ret_bits=64,
                     dev_default=lambda m, a, w, io=io: (0x10000000 if io else 0), stubs={0x5AC1C: Stub(node, 0, "fn_5ac1c"), 0x47668: Stub([r1, r2], 5, "fn_47668"),
                                                                                         0x569CC: Stub(0, 8, "fn_569cc", printf_view)}, reach=(("CALL", "fn_47668"),),
                     note="the PROM's two ranges cleared in the node's RAM; the first failure gives -1"))
LOGC = BUF + 0x800
for flags in (0, 4, 8, 12):
    for r_open, r_find, r_find2, r_del, label in ((0, 0, 0, 0, "ok"), (-4 & M64, 0, 0, 0, "open_fails"), (0, -5 & M64, 0, 0, "name_not_found"), (0, 0, -5 & M64, 0, "second_not_found"),
                                                   (0, 0, 0, -9 & M64, "delete_fails")):
        add(Scenario("v.fn_55030.unset_variable_f%d_%s" % (flags, label), 0x55030, args=(3, NAMEB, flags), ram=RAM, regs={"gp": GP}, init=[(NAMEB, b"abc\0")],
                     stubs={0x1BC5C: Stub(r_open, 3, "fn_1bc5c", in_frame), 0x1642C: Stub(r_find, 2, "fn_1642c", in_frame), 0x16320: Stub(r_find2, 3, "fn_16320", in_frame),
                            0x13010: Stub(r_del, 1, "fn_13010", in_frame), 0x164C4: Stub(0x9000000010004000, 1, "fn_164c4"), 0x57844: Stub(0, 8, "fn_57844", frame_printf)},
                     reach=(("CALL", "fn_1bc5c"),), note="the variable is found and deleted; an error is printed when bit 2 of the flags is set"))
for flags in (0, 4):
    for r_open, special, r_a, r_b, label in ((0, 99, 0, 0, "plain_ok"), (0, 99, -3 & M64, 0, "plain_fails"), (0, 0, 0, 0, "first_special"), (0, 1, 0, -6 & M64, "second_special_fails"),
                                              (0, 2, 0, 0, "third_special"), (-4 & M64, 99, 0, 0, "open_fails")):
        def cmp(m, a, special=special):
            n = m.model.calls.get(0x4791C, 1) - 1
            return 0 if n == special else 1
        add(Scenario("v.fn_55104.set_variable_f%d_%s" % (flags, label), 0x55104, args=(3, NAMEB, VALB, flags), ram=RAM, regs={"gp": GP}, init=[(NAMEB, b"abc\0"), (VALB, b"v\0")],
                     stubs={0x546B0: Stub(0, 2, "fn_546b0"), 0x556D8: Stub(0, 1, "fn_556d8"), 0x1BC5C: Stub(r_open, 3, "fn_1bc5c", in_frame),
                            0x4791C: Stub(cmp, 2, "fn_4791c"), 0x13434: Stub(r_a, 3, "fn_13434", in_frame), 0x132E8: Stub(r_b if special == 1 else r_a, 3, "fn_132e8", in_frame),
                            0x164C4: Stub(0x9000000010004000, 1, "fn_164c4"), 0x57844: Stub(0, 8, "fn_57844", frame_printf)},
                     reach=(("CALL", "fn_546b0"),), note="the variable is set under the PROM's lock, special names through 0x13434; an error is printed when bit 2 is set"))


for size, shift in ((0x40000, 0), (0x100000, 1), (0x2000000, 5), (0, 3), (0xFFFFF000, 20)):
    for flags in (0, 1):
        def shape(m, args, size=size, shift=shift):
            m.model.write(args[1], struct.pack(">II", size, shift))
            return 0
        add(Scenario("v.fn_51244.file_memory_shape_%x_%d_f%d" % (size, shift, flags), 0x51244, args=(2,), regs={"gp": GP}, ret_bits=0,
                     dev_default=lambda m, a, w, flags=flags: flags, stubs={0x475D0: Stub(shape, 3, "fn_475d0", in_frame)}, reach=(("DW",),) if flags else (),
                     note="the memory shape filed in three globals, the first two only when their enable words are set"))
for nasid in (0, 2, 0x7F):
    add(Scenario("v.fn_512d8.fill_page_registers_%x" % nasid, 0x512D8, args=(nasid,), regs={"gp": GP}, ret_bits=0, ram=[(NODE_RAM + (nasid << 32), NODE_RAM + (nasid << 32) + 0x4000)],
                 out=[(NODE_RAM + (nasid << 32) + 0x2000, 0x1C0)], init=[(NODE_RAM + (nasid << 32) + 0x2000, bytes([0x5A] * 0x1C0))],
                 note="the page's registers filled with the layout constants and the global"))
for io, r1, r2, r3, flag in ((0, 0, 0, 0, 0), (1, 0, 0, 0, 3), (0, -2 & M64, 0, 0, 1), (0, 0, -3 & M64, 0, 1), (1, 0, 0, -4 & M64, 0)):
    for node in (0, 2):
        add(Scenario("v.fn_513b0.clear_load_ranges_io%d_%d_%d_%d_n%d" % (io, r1 & 0xFF, r2 & 0xFF, r3 & 0xFF, node), 0x513B0, args=(flag,), regs={"gp": GP}, ret_bits=64,
                     dev_default=lambda m, a, w, io=io: (0x10000000 if io else 0), stubs={0x5AC1C: Stub(node, 0, "fn_5ac1c"), 0x47668: Stub([r1, r2, r3], 5, "fn_47668")},
                     reach=(("CALL", "fn_47668"),), note="three ranges cleared in the node's RAM; the first failure gives -1"))

import scenarios_w  # noqa: E402,F401  (seeded random scenarios of package w)
import scenarios_x  # noqa: E402,F401  (and of package x)
import scenarios_y  # noqa: E402,F401  (and of package y)
import scenarios_z  # noqa: E402,F401  (and of package z)
import scenarios_aa  # noqa: E402,F401  (and of package aa)
import scenarios_ab  # noqa: E402,F401  (and of package ab)
import scenarios_ac  # noqa: E402,F401  (and of package ac)
import scenarios_ad  # noqa: E402,F401  (and of package ad)
import scenarios_ae  # noqa: E402,F401  (and of package ae)
import scenarios_af  # noqa: E402,F401  (and of package af)
import scenarios_ag  # noqa: E402,F401  (and of package ag)
import scenarios_ah  # noqa: E402,F401  (and of package ah)
import scenarios_ai  # noqa: E402,F401  (and of package ai)
import scenarios_aj  # noqa: E402,F401  (and of package aj)
import scenarios_ak  # noqa: E402,F401  (and of package ak)
import scenarios_al  # noqa: E402,F401  (and of package al)
import scenarios_am  # noqa: E402,F401  (and of package am)
import scenarios_an  # noqa: E402,F401  (and of package an)
import scenarios_ao  # noqa: E402,F401  (and of package ao)
import scenarios_ap  # noqa: E402,F401  (and of package ap)
import scenarios_aq  # noqa: E402,F401  (and of package aq)
import scenarios_ar  # noqa: E402,F401  (and of package ar)
import scenarios_as  # noqa: E402,F401  (and of package as)
import scenarios_at  # noqa: E402,F401  (and of package at)
import scenarios_au  # noqa: E402,F401  (and of package au)
import scenarios_av  # noqa: E402,F401  (and of package av)
import scenarios_aw  # noqa: E402,F401  (and of package aw)
import scenarios_ax  # noqa: E402,F401  (and of package ax)
import scenarios_ay  # noqa: E402,F401  (and of package ay)
import scenarios_az  # noqa: E402,F401  (and of package az)
import scenarios_ba  # noqa: E402,F401  (and of package ba)
import scenarios_bb  # noqa: E402,F401  (and of package bb)
import scenarios_bc  # noqa: E402,F401  (and of package bc)
import scenarios_bd  # noqa: E402,F401  (and of package bd)
import scenarios_be  # noqa: E402,F401  (and of package be)
import scenarios_bf  # noqa: E402,F401  (and of package bf)
import scenarios_bg  # noqa: E402,F401  (and of package bg)
import scenarios_ip27_error_report_1  # noqa: E402,F401  (and of the error_report rebuild)
import scenarios_ip27_error_report_r3  # noqa: E402,F401  (and of package ip27-error_report-r3)
import scenarios_ip27_error_report_h2  # noqa: E402,F401  (and of package ip27-error_report-h2)
import scenarios_ip27_hub_h1  # noqa: E402,F401  (and of package ip27-hub-h1)
import scenarios_nw01  # noqa: E402,F401  (and of package nw01)
import scenarios_nw02  # noqa: E402,F401  (and of package cpu-new-02)
import scenarios_nw03  # noqa: E402,F401  (and of package nw03)
import scenarios_nw04  # noqa: E402,F401  (and of package cpu-new-04)
import scenarios_ip27_reset_1  # noqa: E402,F401  (and of package ip27-reset-1)
import scenarios_nw05  # noqa: E402,F401  (and of package nw05)
import scenarios_nw06  # noqa: E402,F401  (and of package nw06)
import scenarios_ip27_klconfig_1  # noqa: E402,F401  (and of the klconfig routines)
import scenarios_ip27_klconfig_r3  # noqa: E402,F401  (and of more klconfig routines)
import scenarios_ip27_klconfig_r4  # noqa: E402,F401  (and of the klconfig routines 0x4211c to 0x43e00)
import scenarios_ip27_klconfig_r5  # noqa: E402,F401  (and of 0x42d2c, 0x50a28, 0x54924)
import scenarios_ip27_router_1  # noqa: E402,F401  (and of package ip27-router-1)
import scenarios_ip27_flash_cache_1  # noqa: E402,F401  (and of package ip27-flash-cache-1)
import scenarios_ip27_console_i2c_1  # noqa: E402,F401  (and of package ip27-console-i2c-1)
import scenarios_ip27_misc_1  # noqa: E402,F401  (and of package ip27-misc-1)
import scenarios_ip27_monitor_1  # noqa: E402,F401  (and of package ip27-monitor-1)
import scenarios_ip27_monitor_r3  # noqa: E402,F401
import scenarios_ip27_diag_1  # noqa: E402,F401  (and of package ip27-diag-1)
import scenarios_ip27_unknown_r3  # noqa: E402,F401  (and of package ip27-unknown-r3)
import scenarios_ip27_router_r3  # noqa: E402,F401  (and of package ip27-router-r3)
import scenarios_ip27_router_r4  # noqa: E402,F401  (and of package ip27-router-r4)
import scenarios_ip27_router_r5  # noqa: E402,F401  (and of package ip27-router-r5)
import scenarios_ip27_diag_r3  # noqa: E402,F401  (and of package ip27-diag-r3)
import scenarios_ip27_diag_r4  # noqa: E402,F401  (and of package ip27-diag-r4)
import scenarios_ip27_unknown1_r7  # noqa: E402,F401  (and of package ip27-unknown1-r7)
import scenarios_ip27_diag_r5  # noqa: E402,F401  (and of package ip27-diag-r5)
import scenarios_ip27_cpu_r3  # noqa: E402,F401  (and of package ip27-cpu-r3)
import scenarios_ip27_monitor_r4  # noqa: E402,F401  (and of package ip27-monitor-r4)
import scenarios_ip27_reset_r3  # noqa: E402,F401  (and of package ip27-reset-r3)
import scenarios_ip27_error_report_r4  # noqa: E402,F401  (and of package ip27-error_report-r4)
import scenarios_ip27_flash_r4  # noqa: E402,F401  (and of package ip27-flash-r4)
import scenarios_ip27_unknown_r4  # noqa: E402,F401  (and of package ip27-unknown-r4)
import scenarios_ip27_monitor_r5  # noqa: E402,F401  (and of package ip27-monitor-r5)
import scenarios_ip27_monitor_r6  # noqa: E402,F401  (and of package ip27-monitor-r6)
import scenarios_ip27_unknown_r5  # noqa: E402,F401  (and of package ip27-unknown-r5)
import scenarios_ip27_leaf_r5  # noqa: E402,F401  (and of package ip27-leaf-r5)
import scenarios_ip27_leaf_r6  # noqa: E402,F401  (and of package ip27-leaf-r6)
import scenarios_ip27_leaf_r7  # noqa: E402,F401  (and of package ip27-leaf-r7)
import scenarios_ip27_unknown2_r6  # noqa: E402,F401  (and of package ip27-unknown2-r6)

# Functions whose scenarios the mutation test works through: each immediate of the rebuilt function is changed in turn.
MUTATION_FUNCTIONS = (0x4244, 0x45884, 0x458EC, 0x54F1C, 0x55030, 0x55104, 0x51244, 0x512D8, 0x513B0, 0x3E3D8, 0x3E07C, 0x3E4D8, 0x3E6C8, 0x9C4C, 0x9E64, 0xA164, 0xA888, 0x16194, 0x16320, 0x1257C, 0x125E8, 0x12EC8, 0x130C0, 0x132E8, 0x2AD8C, 0x5EA8, 0x6430, 0x1B008, 0x371AC, 0x37314, 0x585A8, 0x46A90, 0x37FE0, 0x2A840, 0x4D61C, 0xFED8, 0x2BA34, 0x47668, 0x41B8C, 0x41D20, 0x3E87C, 0x3E34C, 0x511D4, 0x46494, 0x474A8, 0x475D0, 0x4629C, 0x463D0, 0x3F7CC,
                      0x456C4, 0x459EC, 0x45AD8, 0x45D04, 0x45F18, 0x40594, 0x40E84, 0x43274, 0x3F900, 0x406BC, 0x50AD4, 0x50D6C, 0x50FF8,
                      0x47308, 0x23504, 0x23664, 0x50910, 0x23740, 0x47174, 0x507F4, 0x50340, 0x504F4, 0x4FE4C, 0x514C4, 0x1FF64, 0x4EFCC, 0x4FD54, 0x54D88,
                      0x46790, 0x46B84, 0x46F64, 0x470A0, 0x4F118, 0x4F414, 0x4B438, 0x4B5FC, 0x4B70C, 0x4B778,
                      0x4C61C, 0x4C980, 0x4D320, 0x4D3BC, 0x4D6A4, 0x4EBB8, 0x25B38, 0x25BD0, 0x4E888, 0x4DD10, 0x4CAEC,
                      0x2AC04, 0x326D0, 0x326E8, 0x3CDB4, 0x44C94, 0x46DC0, 0x478D0, 0x4B33C,
                      0x4D8A8, 0x4DEF0,
                      0x2A9A0, 0x2AA0C, 0x393CC, 0x3BB24, 0x3BB8C, 0x3D138, 0x3D2A8,
                      0x29EF4, 0x2A0F4, 0x2A144, 0x2A614, 0x2A674, 0x2A718, 0x39508, 0x3952C, 0x3A5AC,
                      0x3A2D0, 0x3B844,
                      0x3AF0, 0x3C40, 0x3C88, 0x3CD4, 0x3D74, 0x3E68, 0x3E8C, 0x3FF8,
                      0x436C,
                      0x4494,
                      0x3A2D0, 0x3B844, 0x45E0, 0x47A8,
                      0x5B30, 0x5E98, 0x6598, 0x97EC, 0x9800,
                      0x16524, 0x16544, 0x16564, 0x16584, 0x165C0, 0x165E0, 0x16600, 0x16620, 0x16640, 0x16660, 0x16A34, 0x16A6C, 0x18E78, 0x1D984, 0x1EA9C, 0x200AC, 0x238DC, 0x25D84, 0x26268, 0x262BC, 0x2702C, 0x280F8, 0x2812C, 0x28820)
# The seeded random scenarios of package w are many; the first eight of each function are enough to notice a changed constant.
MUTATION_SCENARIOS = [s for s in ALL if s.function in MUTATION_FUNCTIONS and not (".fuzz" in s.name and int(s.name.rsplit(".fuzz", 1)[1]) >= 8)]
import scenarios_ip27_error_report_r5  # noqa: E402,F401  (and of package ip27-error_report-r5)
import scenarios_ip27_router_r6  # noqa: E402,F401  (and of package ip27-router-r6)
import scenarios_ip27_router_r7  # noqa: E402,F401  (and of package ip27-router-r7)
import scenarios_ip27_error_report_r6  # noqa: E402,F401  (and of package ip27-error_report-r6)
import scenarios_ip27_unknown_r6  # noqa: E402,F401  (and of package ip27-unknown-r6)
import scenarios_ip27_error_report_r7  # noqa: E402,F401  (and of package ip27-error_report-r7)
import scenarios_ip27_unknown2_r7  # noqa: E402,F401  (and of package ip27-unknown2-r7)
import scenarios_ip27_unknown3_r7  # noqa: E402,F401  (and of package ip27-unknown3-r7)
import scenarios_ip27_monitor_r7  # noqa: E402,F401  (and of package ip27-monitor-r7)
import scenarios_ip27_unknown_h1  # noqa: E402,F401  (and of package ip27-unknown-h1)
import scenarios_ip27_router_h1  # noqa: E402,F401  (and of package ip27-router-h1)
import scenarios_ip27_router_h3  # noqa: E402,F401  (and of package ip27-router-h3)
import scenarios_ip27_monitor_h1  # noqa: E402,F401  (and of package ip27-monitor-h1)
import scenarios_ip27_i2c_h1  # noqa: E402,F401  (and of package ip27-i2c-h1)
import scenarios_ip27_memory_h1  # noqa: E402,F401  (and of package ip27-memory-h1)
import scenarios_ip27_router_h2  # noqa: E402,F401  (and of package ip27-router-h2)
import scenarios_ip27_monitor_h2  # noqa: E402,F401  (and of package ip27-monitor-h2)
import scenarios_ip27_unknown_h2  # noqa: E402,F401  (and of package ip27-unknown-h2)
import scenarios_ip27_klconfig_h2  # noqa: E402,F401  (and of package ip27-klconfig-h2)
import scenarios_ip27_hub_h2  # noqa: E402,F401  (and of package ip27-hub-h2)
import scenarios_ip27_environment_h2  # noqa: E402,F401  (and of package ip27-environment-h2)
import scenarios_ip27_monitor_h3  # noqa: E402,F401  (and of package ip27-monitor-h3)
import scenarios_ip27_console_h3  # noqa: E402,F401  (and of package ip27-console-h3)
import scenarios_ip27_hub_h3  # noqa: E402,F401  (and of package ip27-hub-h3)
