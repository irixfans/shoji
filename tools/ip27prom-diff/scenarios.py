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

# Functions whose scenarios the mutation test works through: each immediate of the rebuilt function is changed in turn.
MUTATION_FUNCTIONS = (0x5EA8, 0x6430, 0x1B008, 0x371AC, 0x37314, 0x585A8)
MUTATION_SCENARIOS = [s for s in ALL if s.function in MUTATION_FUNCTIONS]
