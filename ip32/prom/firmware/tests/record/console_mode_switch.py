"""Run SGI's console mode switch under Unicorn and print what it asks of the console.

    tools/toolchain/ctr WORK python3 /src/ip32/prom/firmware/tests/record/console_mode_switch.py \
        /w/firmware.bin > console_mode_switch_stock.txt

The argument is the 4.18 firmware segment as the image file holds it (393212 bytes). The routine
runs as SGI wrote it; the display query, the register save, the ioctl and the write it calls are
stubbed and logged. The routine also stores the resume stub's address into the saved registers and
the resume target next to them, which are read back after each run. The libc_stdio console unit test
replays the output.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE

from env_commands_stock import runtime_image
from uc import Fw, se

MODE_SWITCH = 0x81043560
IS_DISPLAY = 0x8103A7F0
SETJMP = 0x810464C0
IOCTL = 0x81016EBC
WRITE = 0x8100EF64
JUMP_BUFFER = 0x81072DA0
RESUME_TARGET = JUMP_BUFFER + 0x34
RESUME_STUB = 0x810472C0
RESUME = 0x81000578


def reg(uc, n):
    return uc.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF


def set_v0(uc, v):
    uc.reg_write(mc.UC_MIPS_REG_2, se(v & 0xFFFFFFFF))


def word(fw, a):
    return struct.unpack(">I", bytes(fw.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]


def run(seg, label, display, mode, quiet):
    fw = Fw(0x81000000, runtime_image(seg), bss_end=0x81080000)
    log = []

    def stub(addr, fn):
        fw.w32(addr, 0x03E00008)
        fw.w32(addr + 4, 0)
        fw.mu.hook_add(UC_HOOK_CODE, lambda uc, a, s, u: fn(uc), begin=se(addr), end=se(addr))

    def is_display(uc):
        assert reg(uc, 4) == 1
        log.append("query_terminal")
        set_v0(uc, display)

    def setjmp(uc):
        assert reg(uc, 4) == JUMP_BUFFER
        log.append("save_context")
        set_v0(uc, 0)

    def ioctl(uc):
        fd, request, arg = reg(uc, 4), reg(uc, 5), reg(uc, 6)
        assert fd == 1
        if request == 0x6702:
            log.append("set_caption " + (fw.cstr(arg).decode() if arg else "none"))
        elif request == 0x6701:
            assert arg == JUMP_BUFFER
            log.append("set_jump_buffer")
        else:
            raise SystemExit("ioctl %#x" % request)
        set_v0(uc, 0)

    def write(uc):
        fd, buf, count = reg(uc, 4), reg(uc, 5), reg(uc, 6)
        assert fd == 1
        log.append("write " + bytes(fw.mu.mem_read(buf & 0x1FFFFFFF, count)).hex())
        set_v0(uc, 0)

    stub(IS_DISPLAY, is_display)
    stub(SETJMP, setjmp)
    stub(IOCTL, ioctl)
    stub(WRITE, write)
    fw.call(MODE_SWITCH, (RESUME, mode, quiet))
    if display:
        assert word(fw, JUMP_BUFFER) == RESUME_STUB, "the saved return address is not the resume stub"
        log.append("resume_target %08x" % word(fw, RESUME_TARGET))
    else:
        assert word(fw, JUMP_BUFFER) == 0 and word(fw, RESUME_TARGET) == 0
    return "== %s\n%s\n" % (label, "\n".join(log))


def main():
    seg = open(sys.argv[1], "rb").read()
    assert len(seg) == 0x5FFFC, "not the 4.18 firmware segment"
    out = [run(seg, "plain", 0, 0, 0)]
    for mode in range(4):
        for quiet in (0, 1):
            out.append(run(seg, "terminal mode %d quiet %d" % (mode, quiet), 1, mode, quiet))
    sys.stdout.write("".join(out))


if __name__ == "__main__":
    main()
