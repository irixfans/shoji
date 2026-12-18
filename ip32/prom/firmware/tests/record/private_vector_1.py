"""Run SGI's private vector 1 (the default variable table copy) under Unicorn and print what it leaves.

    tools/toolchain/ctr WORK python3 /src/ip32/prom/firmware/tests/record/private_vector_1.py \
        /w/firmware.bin > private_vector_1_stock.txt

The argument is the 4.18 firmware segment as the image file holds it (393212 bytes). The routine and
the memmove it calls run as SGI wrote them. Each block is one call: the buffer is filled with 0xaa,
then the call gives the return value and the words it copied, a pointer shown as the string it names.
The env_commands unit test replays the output.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import unicorn.mips_const as mc

from env_commands_stock import runtime_image
from uc import Fw

PRIVATE_VECTOR_1 = 0x8100B0EC
DST = 0x80600000
# No size ends inside a pointer: a partial pointer is bytes of an address, which differ with where each image keeps its strings.
SIZES = (0, 4, 11, 12, 100, 323, 324, 325, 1000, 0x80000000, 0xFFFFFFFF)


def run(seg, size):
    fw = Fw(0x81000000, runtime_image(seg), bss_end=0x81080000)
    fw.wb(DST, b"\xaa" * 400)
    fw.call(PRIVATE_VECTOR_1, (DST, size))
    ret = fw.mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF
    count = min(size, 324)
    assert ret == 324 - count
    data = bytes(fw.mu.mem_read(DST & 0x1FFFFFFF, 400))
    assert data[count:] == b"\xaa" * (400 - count), "wrote past the count"
    words = []
    for i in range(0, count - count % 4, 4):
        w = struct.unpack(">I", data[i:i + 4])[0]
        words.append("0" if w == 0 else "s:" + fw.cstr(w).decode())
    if count % 4:
        tail = data[count - count % 4:count]
        assert not any(tail), "a partial pointer"
        words.append("b:" + tail.hex())
    return "== size %x\nret %d\nwords %s\n" % (size, ret, " ".join(words) or "-")


def main():
    seg = open(sys.argv[1], "rb").read()
    assert len(seg) == 0x5FFFC, "not the 4.18 firmware segment"
    sys.stdout.write("".join(run(seg, n) for n in SIZES))


if __name__ == "__main__":
    main()
