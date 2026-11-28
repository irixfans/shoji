#!/usr/bin/env python3
"""usage: mkdisplayres.py OUT.res   The one resource a display driver DLL must carry: RT_RCDATA 1, nine WORDs of
machine-dependent screen metrics (thumb height and width, icon and cursor compression, kanji window height,
cxBorder, cyBorder). user32 reads it at logon and faults in csrss when it is missing. RC.EXE crashes under Wine,
so the .res is written directly; CVTRES turns it into a MIPS object."""
import struct
import sys

data = struct.pack("<9H", 17, 17, 2, 2, 1, 1, 0, 1, 1)
empty = struct.pack("<IIHHHHIHHII", 0, 32, 0xFFFF, 0, 0xFFFF, 0, 0, 0, 0, 0, 0)
head = struct.pack("<IIHHHHIHHII", len(data), 32, 0xFFFF, 10, 0xFFFF, 1, 0, 0x30, 0x409, 0, 0)
open(sys.argv[1], "wb").write(empty + head + data + b"\0" * (-len(data) % 4))
