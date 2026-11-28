#!/usr/bin/env python3
"""Instructions stage two executes in either byte order, counted under Unicorn: from the thunk to the firmware's entry,
and where the progress dots on UART A fall, with the longest silent stretch of the step at the design's 195 MHz and one
instruction per cycle.

    dualcount.py FLASH.bin [be|le]...        FLASH.bin is a dual-order image made by dualpack.py

Run it where `unicorn` is installed (the toolchain image). Words are counted at translation-block granularity, the way
QEMU's `-icount` counts them, so the BE figure of a real image matches the pc-trace capture's.
"""
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dualpack as dp  # noqa: E402
import pack  # noqa: E402


def firmware_chunk(flash):
    """The staging chunk of the image's `firmware` segment, as post1 puts it in RAM."""
    for off in range(0, len(flash) - 0x40, 0x100):
        if flash[off + 8:off + 12] == b"SHDR" and flash[off + 0x14:off + 0x1C] == b"firmware":
            n = struct.unpack(">I", flash[off + 12:off + 16])[0]
            seg = flash[off:off + n]
            _, length = struct.unpack(">II", seg[0x40:0x48])
            return seg[:length]
    raise SystemExit("dualcount: no firmware segment")


CLOCK_HZ = 195_000_000
# MACE UART A's transmit register as a physical address, per byte order (byte lane 7 big-endian, 0 little-endian); the line
# status register five registers on reads transmitter-empty.
UART_THR = {False: 0x1F390007, True: 0x1F390000}


def count(chunk, little):
    """(total instructions, the instruction count at each byte stage two sent to UART A)."""
    from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN, UC_MODE_LITTLE_ENDIAN, UC_HOOK_BLOCK, UC_HOOK_MEM_WRITE
    from unicorn import mips_const as mc
    mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | (UC_MODE_LITTLE_ENDIAN if little else UC_MODE_BIG_ENDIAN))
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    mu.mem_map(0x1000000, 0x400000)
    mu.mem_write(0x1000000 + 0x80000, chunk)
    mu.mem_map(0x1F390000, 0x1000)
    mu.mem_write(0x1F390500, b"\x20" * 8)
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
    total, dots = [0], []
    mu.hook_add(UC_HOOK_BLOCK, lambda uc, addr, size, ud: total.__setitem__(0, total[0] + size // 4))
    mu.hook_add(UC_HOOK_MEM_WRITE, lambda uc, access, addr, size, value, ud: dots.append(total[0]) if addr & 0x1FFFFFFF == UART_THR[little] else None)
    mu.emu_start(0xFFFFFFFF81000000 + 0x80000 + dp.THUNK, 0xFFFFFFFF81000000, count=400_000_000)
    return total[0], dots[1:]                               # the first write is the divisor latch, at the transmit register's address


def longest_silence(total, dots):
    """The longest stretch, in instructions, of the step with no byte on the console: start to the first dot, between dots,
    and the last dot to the firmware's entry."""
    marks = [0, *dots, total]
    return max(b - a for a, b in zip(marks, marks[1:]))


def main(argv):
    flash = Path(argv[1]).read_bytes()
    chunk = firmware_chunk(flash)
    for order in argv[2:] or ["be", "le"]:
        total, dots = count(chunk, order == "le")
        gap = longest_silence(total, dots)
        print(f"{order}: {total} instructions from the thunk to the firmware's entry; {len(dots)} dots on UART A, the longest silence "
              f"{gap} instructions ({gap * 1000 / CLOCK_HZ:.1f} ms at {CLOCK_HZ // 1_000_000} MHz)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
