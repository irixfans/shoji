#!/usr/bin/env python3
"""usage: exports.py IMAGE   Prints the export names of a PE image, one per line, with "data" after
the ones that are variables."""
import sys

import pefile

pe = pefile.PE(sys.argv[1], fast_load=True)
pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_EXPORT']])
# a data export lies outside the executable sections
code = [(sec.VirtualAddress, sec.VirtualAddress + sec.Misc_VirtualSize)
        for sec in pe.sections if sec.Characteristics & 0x20000000]
for s in pe.DIRECTORY_ENTRY_EXPORT.symbols:
    if s.name:
        data = not any(a <= s.address < b for a, b in code)
        print(s.name.decode() + (' data' if data else ''))
