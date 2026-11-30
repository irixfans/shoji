# IP35 base I/O PROM function map

The monitor that SGI's IP35 CPU PROM (6.210) inflates to RAM and runs after its own start-up: the same System Maintenance Menu
and command monitor family as the [IP27 base I/O monitor](../../ip27/baseio/README.md), built for the Origin 300 and 3000
class, Fuel, Origin 350 and Tezro. This directory holds the map only: nothing is rebuilt yet. No SGI code or data is in this
repository: images come from the user.

## What the image is

| | |
|---|---|
| where | the gzip stream at `0x8bbb0`-`0x12be47` of the CPU PROM payload (`segments/ip35prom.bin`, sha256 `55492438...`), 656,023 bytes behind a promgen header at `0x8abb0` |
| image | one big-endian ELF64, 1,468,990 bytes (sha256 `f903b3ce...`), a single `PT_LOAD` at file offset 0 |
| load, entry | `0xc000000013000000` (the IP27 monitor loads at `0x11c00000`), entry `0xc000000013000140`; file size `0x166a3e`, memory size `0xa8a510` |
| code | `0x140`-`0xe6778`, then 64-bit code pointers, strings and records; no text between functions |

`tools/pack/baseio.py info` and `extract` read this payload unchanged (the container format is the IP27 card's): GNU gzip at level 6
reproduces the stream byte for byte.

## The map

`functions.txt` lists 3,110 functions, offsets from the load address, in the format `tools/pack/overlay.py` reads. It comes from
the image alone:

```sh
python3 tools/pack/baseio.py extract UNPACK/segments/ip35prom.bin MONITOR.elf
python3 ip27/baseio/tools/mkfunc.py MONITOR.elf --code 0x140:0xe6778 --base 0x13000000 --table-starts \
    --name "the base I/O monitor of SGI's IP35 PROM 6.210 (sha256 f903b3ce...)" > ip35/baseio/functions.txt
```

2,815 starts are `jal` targets, words after a return and its delay slot that no branch reaches past, and code pointers in the
data that follow a jump. 295 more are what `tools/pack/funcmap.py`'s table rule proves: a pointer-table target that opens with a
frame allocation or follows a `b`- or `j`-ended routine, which the return rule misses (callbacks). Pointer-table targets inside a
function (switch labels and the like, 757 of them) are left out. Names stay `fn_<offset>`. Not checked against a run: no boot or capture
produced this map, so a start that only a run could show (a function nothing calls and no table names) is missing.
