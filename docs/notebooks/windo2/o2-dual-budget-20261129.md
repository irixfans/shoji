# dual-unpack-budget check, 2026-11-29

Shoji `main` 8db02707, PROM 4.18 unpack sha256 11230c35, QEMU o2 branch `o2-2416` 7c422cb2fc8 (`build-fast`), dual image
built as `PROM_DUAL=1 tools/bootcheck/boot o2-prom-desktop` builds it (ship builds, console=d, packed `arcfw`; sha256 of the
flash starts 95c54b2c1a9ec211). Build and check each ran once through `tools/bootslot/bootslot` (host load average about 400).

- Big-endian, `dualcount.py`: 35,296,119 instructions, 5 dots, longest silence 7,149,559 (36.7 ms at 195 MHz).
- Big-endian, `dualgaps.py` on a pc-trace capture (`scenario.py --tb --stop-ic 60000000`): 35,296,117 instructions, 5 dots, longest silence 7,149,559.
- Little-endian, `dualcount.py`: 58,433,644 instructions, 11 dots, longest silence 7,162,825 (36.7 ms).
- Against the stock run's 1,057 million: big-endian 3.34 percent (limit 5), little-endian 5.53 percent (limit 10). Both silences are under 100 ms.

The 44 MB trace is not kept. The run had no screen output to dump, so there are no screendumps.
