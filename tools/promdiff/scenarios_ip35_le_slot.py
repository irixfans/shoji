"""The processor number the reset path reads raw from the interface register at `0x9200000001000020`.

Each scenario here is one the big-endian run already holds (SGI's code against the rebuild on a big-endian CPU), taken again with a
little-endian CPU (`run.py --only ^le_slot.`; a little-endian ELF is checked in `build-all.sh`). The register holds a small processor number, so a
little-endian load that skips the reversal reads it in bits 63:56 and indexes the progress table, the stack and the node register pair
from a processor number of 2^56 times too much. Only scenarios whose register value fits a byte are taken: a wider value is not a processor number.
The progress codes and node register stores are doublewords in SGI's order, a separate byte-order defect: those stores are opaque here, which
keeps their address, and so the processor number, compared.
"""
import dataclasses
import importlib

from scenarios_ip35 import ALL

CPUNUM = 0x9200000001000020
# The routines that load the register: the stack set-ups, the reset path, the node and slot readers.
FUNCTIONS = {0x1284, 0x1398, 0x1580, 0x1940, 0x5010, 0x518C, 0x525C, 0x6B530, 0x6B54C}
# The progress table and the node's register pair, which receive doublewords stored in SGI's order.
OPAQUE = ((0x90000000100000C0, 0x90000000100000C0 + 0x400), (0x9200000001000100, 0x9200000001000120))

for name in ("scenarios_ip35_cache_h1", "scenarios_ip35_reset1", "scenarios_ip35_reset_h1", "scenarios_ip35_misc_h2", "scenarios_ip35_x01"):
    importlib.import_module(name)

for _scn in list(ALL):
    _v = (_scn.dev or {}).get(CPUNUM)
    if _scn.function in FUNCTIONS and not _scn.entry and isinstance(_v, int) and _v < 0x100 and not _scn.patch and not _scn.name.startswith("le_"):
        ALL.append(dataclasses.replace(_scn, name="le_slot." + _scn.name, same_count=False, opaque=tuple(_scn.opaque) + OPAQUE))

# The soft reset handler's two entries of the node scenarios, on each processor: it waits a processor-number-times-longer delay before it reads the launch block.
for _scn in [x for x in ALL if x.name.startswith("le_node.soft_reset_") and x.name.endswith(".0")]:
    for _cpu in (1, 2, 3):
        ALL.append(dataclasses.replace(_scn, name="le_slot.%s.cpu%d" % (_scn.name[len("le_node."):-2], _cpu), dev={**_scn.dev, CPUNUM: _cpu},
                                       opaque=tuple(_scn.opaque) + OPAQUE))
