# IP27 base I/O PROM rebuild

The monitor that SGI's Origin 200 and Origin 2000 CPU PROM (6.156, big-endian R10000) loads and runs after its last
console line, `Loading BASEIO prom ..... DONE`: the System Maintenance Menu, the command monitor, the device probes and
the rest of what the machine does before it starts a system. Rebuilt in Rust and, where a caller's contract needs
SGI's registers and delay slots, in assembly, a function at a time, and checked against the stock image by what it
does to the machine on QEMU's `origin200`. The method is [the PROM pipeline design](../../docs/designs/prom-rust-pipeline.md)
and the CPU PROM's rebuild, [origint/prom](../prom/README.md), which is the model; the plan is
[prom-rebuilds](../../docs/plans/prom-rebuilds.md). No SGI code or data is in this repository: images come from the user.

## What the image is

The monitor is one 64-bit big-endian ELF with a single segment, `PT_LOAD` at file offset 0, loaded at
`0xc000000011c00000` (physical `0x1c00000`, the CPU PROM's TLB maps it), entry `0xc000000011c00140`, no section headers,
and a memory size far past its file (the bss). So an offset into the file is an offset from the load address. SGI's
6.156 comes in two builds, both 18 November 2003:

| Copy | Where | Built | File | Memory | Code | gzip stream |
|---|---|---|---|---|---|---|
| nested | the gzip stream at `0x75e00` of the CPU PROM payload (`segments/ip27prom.bin`), used when no base I/O card answers: the Origin 200 | 11:05:48 AM | 741,486 | 0x35cbe0 | `0x140`-`0x7f520` | 344,599 bytes, `0x75e00`-`0xca017` |
| card | `io6prom.img` (the BaseIO card's flash, the Origin 2000): a promgen container, a 4 KiB header and one gzip segment | 11:26:28 AM | 773,406 | 0x364b20 | `0x140`-`0x85000` | 361,226 bytes at `0x1000` of the image |

GNU gzip at level 6 reproduces both streams byte for byte after the ten-byte header (`tools/pack/baseio.py info` and
`card-info` check it), so a rebuilt image goes back into either by `baseio.py embed` and `card-embed`. The first
instruction runs at the uncached alias `0xa800000001c00140`, before the TLB maps the image.

## Layout

| Path | What |
|---|---|
| `src/` | the Rust and assembly, a module per work package: `pk_a` is slice 1 |
| `functions.txt` | offset, size and neutral name of every function of the nested copy: 1,806 (`tools/mkfunc.py`) |
| `functions-card.txt` | the same for the card's copy: 1,895 |
| `map.txt` | 1,145 functions paired between the two builds by their words with addresses set aside (`tools/xmap.py`); 440 are equal byte for byte |
| `slices.d/` | the slices' end lines and capture settings, `b1.env` to `b4.env` |
| `executed.d/` | the blocks the stock run executes, cumulative from the first instruction to each slice's end: `b1` to `b4` for the nested copy, `card-b1` to `card-b4` for the card's |
| `divergences.d/` | the comparer's declared differences |
| `tools/` | `mkfunc.py`, `xmap.py`, `executed.py`, `asmgen.py` (SGI's instruction sequence as a `naked_asm!` body), `trial.sh` |
| `build.sh`, `build.rs` | build `io6prom.elf` in the toolchain image; each `.text.fn_<offset>` section goes to SGI's address |
| `../../tools/pack/baseio.py` | find, extract and re-embed the monitor in the CPU PROM payload or the card image |

```sh
promkit unpack ip27prom.img --out UNPACK                      # sgi-retools; 6.156 is sha256 0dbd5d5f...
python3 tools/pack/baseio.py extract UNPACK/segments/ip27prom.bin MONITOR.elf
origint/baseio/build.sh OUT                                    # OUT/io6prom.elf
python3 tools/pack/overlay.py --profile io6 MONITOR.elf OUT/io6prom.elf origint/baseio/functions.txt HYBRID.elf
python3 tools/pack/baseio.py embed UNPACK/segments/ip27prom.bin HYBRID.elf HYBRID.bin
python3 tools/ip27prom-diff/run.py --machine io6 MONITOR.elf OUT/io6prom.elf         # the differential scenarios, in the toolchain image
PAYLOAD=... STOCK_TRACE=... LAUNCHER=... QEMU=... SLICE=b1.env origint/baseio/tools/trial.sh WORKDIR
```

`trial.sh` builds, overlays, embeds, captures the slice on `origin200` and compares it with the stock capture cut at the
slice's end (`promtrace.py cut`). The capture needs the plugin's `dev from pc` line (below). The CPU PROM runs for 1.07
billion instructions before the monitor starts, so a capture is about fifteen minutes with nothing recorded until then.
Traces are 46 MB for slice 1 and 785 MB to the menu: keep them in scratch and delete them after the comparison.

## Sources of the function map

The map is made from the images alone (`tools/mkfunc.py`). It was checked against what our reverse-engineering repositories hold:
chips `platforms/ip27/prom-console-input.md` and `prom-environment.md` give 12 addresses of the card's build (the keyboard probe, the
console choice, the byte-copy helper, the NVRAM checksum, validity and field writers), and all 12 are function starts in
`functions-card.txt`. sysco holds no base I/O PROM material (its one IO6 page is a register). The names those pages use are not
imported: the functions here stay `fn_<offset>` and the names in the source are our own descriptions.

## Capturing the monitor

The pc-trace plugin's `dev` mode (Launcher `tools/plugins/pc-trace.c`) records every request from reset, which for the
monitor means 35 million records of the CPU PROM first. Two lines start the trace later: `dev from pc ADDRESS` (record
nothing until that instruction runs) and `dev from text PA TEXT`. The slices start at `dev from pc 0xa800000001c00140`.
The Origin 2000 runs two processors, so its capture needs the plugin to trace processor 0 only (`dev cpu`) and a far `dev stop ic` armed, and two captures of it are not identical. Both changes are
a private Launcher patch, not in Launcher main (`docs/notebooks/prom/io6/pc-trace-from.patch`).

## Slices

The stock run, captured once from the first instruction to the menu's prompt (5,180,661 records, 1.38 billion
instructions, 785 MB), is cut at each slice's last console text. Counts are cumulative:

| Slice | To | Records | Functions run | Bytes of them |
|---|---|---|---|---|
| b1 | the first console word, `DONE` | 348,313 | 18 | 8,984 |
| b2 | the banner line, `BASEIO PROM Monitor SGI Version 6.156 ... (BE64)` | 350,236 | 22 | 9,448 |
| b3 | `NVRAM checksum is incorrect: reinitializing.` | 453,782 | 107 | 34,724 |
| b4 | the menu's `Option? ` | 5,180,661 | 535 | 187,784 |

The card's copy, captured once on an Origin 2000 node, needs 540 functions (181,428 bytes) to the menu. The nested image has 1,806 functions in 521,184 bytes of code, so the menu needs about 36 percent of them; the command
monitor's commands, the diagnostics and the Origin 2000's multi-node paths are past it.

## Status

Slice 1 is rebuilt: all 18 functions are in our sources, 14 as SGI's instruction sequences in assembly (their bytes equal
SGI's) and 4 in Rust (`0x2b0`, `0x7b4`, `0x7e8cc`, `0x7eba8`), 8,984 bytes. See the [prom notebook](../../docs/notebooks/prom.md)
for what it was compared against and the numbers, and [spec a](../../docs/research/specs/spec-io6prom-a.md) for what each
routine does. Slices 2 to 4 are captured and their blocks listed, not rebuilt. The card's copy has no rebuilt function:
the same functions sit at other addresses (`map.txt`), and a Rust routine that names a data address needs that build's.

Rules a rebuilt function lives by, as in the CPU PROM's:

- `#[inline(never)]` (or `naked`), export name `rb_fn_<offset>`, section `.text.fn_<offset>`; `build.rs` checks the first and places the second.
- SGI's frame size, padded if need be, and SGI's instruction count where code runs before a timed wait.
- Calls to other functions go through `extern` `fn_<offset>`, never by a Rust path across packages.
- A function must fit SGI's range: the image has no free tail (the bytes after the file are the bss), so `overlay.py --profile io6` refuses an overflow function.
- The CPU PROM's deflate reads the stream from flash with no length: a hybrid whose gzip -6 stream is longer than SGI's room is stored with gzip -9 or zlib 9, which are about 0.6 percent smaller.
