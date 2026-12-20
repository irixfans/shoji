"""The table halfwords SGI's code reads from flash with a raw `lhu` (`run.py --only ^le_flash.`; a little-endian ELF is checked in `build-all.sh`).

A little-endian load of a halfword in QEMU's flash gets the stored bytes least significant first, so a raw `lhu` reads 0x8911 for the table's
entry 1, which SGI's order holds as 0x1189. These are the big-endian run's scenarios of the rebuilt routines, taken again on a little-endian CPU.
"""
import dataclasses

from scenarios_ip35 import ALL

for _scn in [x for x in ALL if x.name.startswith("c.crc16_step.")]:
    ALL.append(dataclasses.replace(_scn, name="le_flash." + _scn.name, same_count=False))
