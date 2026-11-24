"""Run SGI's environment monitor commands under Unicorn and print what each one does.

    tools/toolchain/ctr WORK python3 /src/windo2/prom/firmware/tests/record/env_commands_stock.py \
        /w/firmware.bin > env_commands_stock.txt

The argument is the 4.18 firmware segment as the image file holds it (393212 bytes; its sha256 is in
firmware-modules.json). The routines of the command module and the environment store run as SGI wrote
them. Calls that leave the module are stubbed: the flash writer, the printf, the arcs open, ioctl and
close, the CPU clock and Ethernet address text, the console selector and the boot-variable defaults.
Each stub records its arguments. The two env.c assertion routines run as SGI wrote them, with the
assertion stub under them. The output is one block per dialogue step, which the env_commands unit
tests replay.
"""
import struct
import sys
import os

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE

from uc import Fw, se

RESETENV = 0x8100AEC8
SETENV = 0x8100B138
UNSETENV = 0x8100B2C4
PRINTENV = 0x8100B3B4
FLASH_WRITE = 0x810396F0
PRINTF = 0x810442DC
SELECT_CONSOLE = 0x81016D30
CPUFREQ_STRING = 0x81003314
EADDR_TO_STRING = 0x81002D68
ARCS_OPEN = 0x8100E900
ARCS_IOCTL = 0x81016EBC
ARCS_CLOSE = 0x8100F0B8
CHECK_BOOT = 0x810172D8
ASSERT_FAIL = 0x81003F5C
ASSERT_843 = 0x8100B4C4
ASSERT_853 = 0x8100B4F8

TABLE = 0x81072438
TABLE_COUNT = TABLE + 1132
BODY_BYTES = 940

ARGV = 0x80601000
ARG_STRINGS = 0x80602000
ENV_SEG = 0x80600000
CPUFREQ_TEXT = 0x80600800
ENV_SEG_LEN = 0x3F0

# Stub switches, set per step.
FLASH_RC = [0]
OPEN_RC = [0]
IOCTL_RC = [0]
EV = {"print": [], "call": [], "arcs": [], "flash": []}
FD = 7


def reg(uc, n):
    return uc.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF


def set_v0(uc, v):
    # A returned pointer is sign-extended, as the routine's own kseg0 addresses are.
    uc.reg_write(mc.UC_MIPS_REG_2, se(v & 0xFFFFFFFF))


def word(fw, a):
    return struct.unpack(">I", bytes(fw.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]


def cbytes(fw, a, limit=4096):
    out = bytearray()
    while len(out) < limit:
        c = bytes(fw.mu.mem_read((a + len(out)) & 0x1FFFFFFF, 1))
        if c == b"\0":
            break
        out += c
    return bytes(out)


def body_items(body):
    """The strings of a packed body, up to the empty string that ends the list."""
    items, pos = [], 0
    while pos < len(body):
        end = body.find(b"\0", pos)
        if end < 0 or end == pos:
            break
        items.append(body[pos:end].decode("latin-1"))
        pos = end + 1
    return items


def escape(s):
    return s.replace("\\", "\\\\").replace("\n", "\\n")


def format_s(fmt, args):
    out, i, k = "", 0, 0
    while i < len(fmt):
        if fmt[i] == "%" and i + 1 < len(fmt) and fmt[i + 1] == "s":
            out += args[k]
            k += 1
            i += 2
        else:
            out += fmt[i]
            i += 1
    return out


def install_stubs(fw):
    def stub(addr, fn):
        fw.w32(addr, 0x03E00008)  # jr ra
        fw.w32(addr + 4, 0)       # nop
        # Jumps leave the PC sign-extended in MIPS64, so the hook is keyed on that address.
        fw.mu.hook_add(UC_HOOK_CODE, lambda uc, a, s, u: fn(uc), begin=se(addr), end=se(addr))

    def flash(uc):
        body = bytes(uc.mem_read(reg(uc, 6) & 0x1FFFFFFF, BODY_BYTES))
        EV["flash"].append("|".join(body_items(body)) or "-")
        set_v0(uc, FLASH_RC[0])

    def printf(uc):
        fmt = cbytes(fw, reg(uc, 4)).decode("latin-1")
        n = fmt.count("%s")
        args = [cbytes(fw, reg(uc, 5 + k)).decode("latin-1") for k in range(n)]
        EV["print"].append(format_s(fmt, args))
        set_v0(uc, 0)

    def select_console(uc):
        EV["call"].append("select_console %d" % reg(uc, 4))
        set_v0(uc, 0)

    def cpufreq(uc):
        EV["call"].append("cpufreq_string")
        fw.wb(CPUFREQ_TEXT, b"180\0")
        set_v0(uc, CPUFREQ_TEXT)

    def eaddr(uc):
        EV["call"].append("eaddr_to_string")
        fw.wb(reg(uc, 4), b"08:00:69:e1:02:a0\0")
        set_v0(uc, 0)

    def arcs_open(uc):
        path = cbytes(fw, reg(uc, 4)).decode("latin-1")
        mode = reg(uc, 5)
        rc = OPEN_RC[0]
        if rc == 0:
            fw.w32(reg(uc, 6), FD)
        EV["arcs"].append("open %s mode %d -> %d" % (path, mode, rc))
        set_v0(uc, rc)

    def arcs_ioctl(uc):
        rc = IOCTL_RC[0]
        EV["arcs"].append("ioctl fd %d req 0x%x arg %d -> %d" % (reg(uc, 4), reg(uc, 5), reg(uc, 6), rc))
        set_v0(uc, rc)

    def arcs_close(uc):
        EV["arcs"].append("close fd %d -> 0" % reg(uc, 4))
        set_v0(uc, 0)

    def check_boot(uc):
        EV["call"].append("check_boot_variables")
        set_v0(uc, 0)

    def assert_fail(uc):
        expr = cbytes(fw, reg(uc, 4)).decode("latin-1")
        file = cbytes(fw, reg(uc, 5)).decode("latin-1")
        EV["call"].append("assert_fail %s %s %d" % (expr, file, reg(uc, 6)))
        set_v0(uc, 0)

    stub(FLASH_WRITE, flash)
    stub(PRINTF, printf)
    stub(SELECT_CONSOLE, select_console)
    stub(CPUFREQ_STRING, cpufreq)
    stub(EADDR_TO_STRING, eaddr)
    stub(ARCS_OPEN, arcs_open)
    stub(ARCS_IOCTL, arcs_ioctl)
    stub(ARCS_CLOSE, arcs_close)
    stub(CHECK_BOOT, check_boot)
    stub(ASSERT_FAIL, assert_fail)


def runtime_image(seg):
    """The firmware segment at its run-time addresses, from the chunk map in firmware/build.rs."""
    mem = bytearray(0x80000)
    for lo, hi, shift in [(0x81000000, 0x81048E70, 0), (0x81048E70, 0x81054100, 8), (0x81054100, 0x8105FFE0, 0x10)]:
        src = lo - 0x81000000 + shift
        mem[lo - 0x81000000:hi - 0x81000000] = seg[src:src + (hi - lo)]
    return bytes(mem)


def table_items(fw):
    count = word(fw, TABLE_COUNT)
    return [cbytes(fw, word(fw, TABLE + 4 * i)).decode("latin-1") for i in range(count)]


def new_machine(seg):
    fw = Fw(0x81000000, runtime_image(seg), bss_end=0x81080000)
    install_stubs(fw)
    # The env segment as env_init leaves it: name env, version v1.0, an empty body.
    seg_bytes = bytearray(ENV_SEG_LEN)
    seg_bytes[8:12] = b"SHDR"
    seg_bytes[12:16] = struct.pack(">I", ENV_SEG_LEN)
    seg_bytes[16:20] = bytes([3, 4, 0, 0])
    seg_bytes[20:23] = b"env"
    seg_bytes[0x34:0x38] = b"v1.0"
    fw.wb(ENV_SEG, bytes(seg_bytes))
    fw.w32(0x81060A30, ENV_SEG)
    return fw


def run_step(fw, label, addr, argv, flash_rc=0, open_rc=0, ioctl_rc=0):
    for k in EV:
        EV[k].clear()
    FLASH_RC[0], OPEN_RC[0], IOCTL_RC[0] = flash_rc, open_rc, ioctl_rc
    off = ARG_STRINGS
    ptrs = []
    for s in argv:
        ptrs.append(off)
        fw.wb(off, s.encode("latin-1") + b"\0")
        off += len(s) + 1
    ptrs.append(0)
    fw.wb(ARGV, b"".join(struct.pack(">I", p) for p in ptrs))
    fw.call(addr, (len(argv), ARGV, 0, 0))
    ret = reg(fw.mu, 2)
    if ret & 0x80000000:
        ret -= 1 << 32
    lines = ["== %s" % label, "ret %d" % ret]
    lines += ["print %s" % escape(s) for s in EV["print"]]
    lines += ["call %s" % s for s in EV["call"]]
    lines += ["arcs %s" % s for s in EV["arcs"]]
    lines += ["flash %s" % s for s in EV["flash"]]
    items = table_items(fw)
    lines.append("table %s" % ("|".join(items) if items else "-"))
    return "\n".join(lines)


def main():
    seg = open(sys.argv[1], "rb").read()
    assert len(seg) == 0x5FFFC, "not the 4.18 firmware segment"
    fw = new_machine(seg)
    steps = []
    # resetenv on an empty table: the defaults come from check_boot_variables, not here.
    steps.append(run_step(fw, "resetenv", RESETENV, ["resetenv"]))
    steps.append(run_step(fw, "setenv AutoLoad Yes", SETENV, ["setenv", "AutoLoad", "Yes"]))
    steps.append(run_step(fw, "setenv console g", SETENV, ["setenv", "console", "g"]))
    steps.append(run_step(fw, "setenv -f diskless 1", SETENV, ["setenv", "-f", "diskless", "1"]))
    steps.append(run_step(fw, "setenv -p monitor h", SETENV, ["setenv", "-p", "monitor", "h"]))
    steps.append(run_step(fw, "setenv -x a b", SETENV, ["setenv", "-x", "a", "b"]))
    steps.append(run_step(fw, "setenv dbaud 9600", SETENV, ["setenv", "dbaud", "9600"]))
    steps.append(run_step(fw, "setenv rbaud 19200 open fails", SETENV, ["setenv", "rbaud", "19200"], open_rc=1))
    steps.append(run_step(fw, "setenv cpufreq 999 (read-only)", SETENV, ["setenv", "cpufreq", "999"]))
    steps.append(run_step(fw, "setenv AutoLoad (argc 2)", SETENV, ["setenv", "AutoLoad"]))
    steps.append(run_step(fw, "setenv a b c d e", SETENV, ["setenv", "a", "b", "c", "d", "e"]))
    steps.append(run_step(fw, "setenv diskless 2 flash fails", SETENV, ["setenv", "diskless", "2"], flash_rc=1))
    steps.append(run_step(fw, "printenv", PRINTENV, ["printenv"]))
    steps.append(run_step(fw, "printenv AutoLoad passwd_key missing", PRINTENV,
                          ["printenv", "AutoLoad", "passwd_key", "missing"]))
    steps.append(run_step(fw, "setenv passwd_key secret", SETENV, ["setenv", "passwd_key", "secret"]))
    steps.append(run_step(fw, "setenv netpasswd_key hush", SETENV, ["setenv", "netpasswd_key", "hush"]))
    steps.append(run_step(fw, "printenv (all)", PRINTENV, ["printenv"]))
    steps.append(run_step(fw, "unsetenv AutoLoad", UNSETENV, ["unsetenv", "AutoLoad"]))
    steps.append(run_step(fw, "unsetenv console extra (argc 3)", UNSETENV, ["unsetenv", "console", "extra"]))
    steps.append(run_step(fw, "unsetenv cpufreq (read-only)", UNSETENV, ["unsetenv", "cpufreq"]))
    steps.append(run_step(fw, "unsetenv monitor (flash fails)", UNSETENV, ["unsetenv", "monitor"], flash_rc=1))
    steps.append(run_step(fw, "resetenv keeps the password keys", RESETENV, ["resetenv"]))
    steps.append(run_step(fw, "printenv after resetenv", PRINTENV, ["printenv"]))
    steps.append(run_step(fw, "setenv -f cpufreq 999 (flag, read-only)", SETENV,
                          ["setenv", "-f", "cpufreq", "999"]))
    steps.append(run_step(fw, "setenv -p cpufreq 999 (keep flag, read-only)", SETENV,
                          ["setenv", "-p", "cpufreq", "999"]))
    steps.append(run_step(fw, "printenv passwd_key (named, hidden)", PRINTENV, ["printenv", "passwd_key"]))
    steps.append(run_step(fw, "printenv netpasswd_key (named, hidden)", PRINTENV, ["printenv", "netpasswd_key"]))
    steps.append(run_step(fw, "assert env.c line 843", ASSERT_843, []))
    steps.append(run_step(fw, "assert env.c line 853", ASSERT_853, []))
    print("\n".join(steps))


if __name__ == "__main__":
    main()
