#!/usr/bin/env python3
"""usage: fixpe.py IMAGE [--dll]

Brings the header of an image LINK32 2.42 wrote closer to what the NT 4.0 loaders see in
images from the linker that shipped with NT 4.0, which the old linker cannot write:
characteristics without the byte-reversed bits, operating system version 4.0, a virtual
size in every section, an exception directory sized to its entries, and the checksum.
"""
import struct
import sys

import pefile

EXECUTABLE, MACHINE_32BIT, DEBUG_STRIPPED, DLL = 0x0002, 0x0100, 0x0200, 0x2000


def main(path, dll):
    pe = pefile.PE(path)
    pe.FILE_HEADER.Characteristics = EXECUTABLE | MACHINE_32BIT | DEBUG_STRIPPED | (DLL if dll else 0)
    oh = pe.OPTIONAL_HEADER
    oh.MajorOperatingSystemVersion, oh.MinorOperatingSystemVersion = 4, 0
    for s in pe.sections:
        s.Misc_VirtualSize = s.SizeOfRawData
    ed = oh.DATA_DIRECTORY[3]
    if ed.Size:
        data = pe.get_data(ed.VirtualAddress, ed.Size)
        begins = [struct.unpack_from('<I', data, 20 * i)[0] for i in range(len(data) // 20)]
        n = len([b for b in begins if b])
        if begins[:n] != sorted(begins[:n]):
            sys.exit('fixpe: .pdata is not sorted by address')
        ed.Size = 20 * n
    oh.CheckSum = pe.generate_checksum()
    pe.write(path)


if __name__ == '__main__':
    main(sys.argv[1], '--dll' in sys.argv[2:])
