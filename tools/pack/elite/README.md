# elite: packer prototypes

## MIPS field split

A prototype for [dual-boot-image section 13](../../../docs/designs/dual-boot-image.md#13-a-mips-aware-transform-before-lzma-measured-2026-11-28-no-gain).
It cuts instruction words into fields, one stream per kind, and LZMAs each stream. Measured against plain LZMA on
the O2, IP27 and IP35 PROMs it loses, so nothing here is wired into the packers. Words are MIPS IV in either byte
order; a little-endian build is word-swapped first.

| File | What it is |
|---|---|
| `mipsplit.py` | `split`/`join` (full cut), `split_partial`/`join_partial` (move one field kind out, words stay four bytes), `code_runs` (which words look like code) |
| `measure.py` | `table` and `pair`: sizes of every cut against plain LZMA, each stream at its best lc, lp, pb |
| `decode/`, `build.sh` | the LZMA decoder and the inverse cuts for the O2's big-endian target, built in the toolchain image: `build.sh OUT` |
| `decode_cost.py` | runs that build under Unicorn on real streams, checks the output and counts instructions |
| `test_mipsplit.py` | round trips, field placement and run detection; the decoder test runs when `ELITEDEC_ELF` is set |

```sh
python3 tools/pack/elite/measure.py table o2-be-oz=BE_FIRMWARE.bin,fw o2-le-oz=LE_FIRMWARE.bin,fw,le \
    ip27-cpu=UNPACK/segments/ip27prom.bin@0:0x5b000 ip35-code=UNPACK/segments/ip35prom.bin@0x400:0x8bbb0
python3 tools/pack/elite/measure.py pair o2-be-oz=BE_FIRMWARE.bin,fw o2-le-oz=LE_FIRMWARE.bin,fw,le
tools/pack/elite/build.sh OUT        # OUT/elitedec.elf and .bin
tools/toolchain/ctr OUT python3 /src/tools/pack/elite/decode_cost.py /w/elitedec.elf o2-be-oz=...   # inputs mounted with CTR_MOUNTS
(cd tools/pack/elite && python3 -m unittest test_mipsplit)
```

`UNPACK` is promkit's unpack of SGI's stock image; the firmware segments are `ip32/toolchain/build.sh firmware` outputs
(`SHOJI_VARIANT=ship`, `SHOJI_FW_OPT=z` for -Oz). Sizes are bytes of raw LZMA1 with the stream lengths and run table counted.

## Context-mixing coder

A prototype to measure what a PAQ/Crinkler-style coder would save over LZMA on SGI PROM code, and what its decoder costs
in flash bytes and instructions. Findings are in the commit message and the pack design page; nothing here is wired into
an image.

| file | what it is |
|---|---|
| `cm.c` | the model, encoder and decoder in one source: the host builds it as the `cm` command, the toolchain image builds the decoder alone for MIPS |
| `inputs.py` | cuts the pieces out of the PROM files: the O2 firmware RAM images (little-endian code words swapped), the IP27 and IP35 bodies and nested monitor ELFs |
| `build-mips.sh` | builds the decoder for both byte orders, both presets, at `-Os` and `-O2`, and prints code and read-only data bytes |
| `mipsrun.py` | runs a decoder build under Unicorn, counts instructions, and compares the output with the original |
| `bench.py` | `sizes`: stream bytes against LZMA, round trip checked. `decode`: instructions of one decoder build on an image |
| `test_cm.py` | round trips, the pair test, and (in the toolchain image) the decoder as MIPS in both orders |

The model is bitwise. Each context hashes the bytes so far, the place in the 4-byte word and the bits of the current byte to a
16-bit slot: 7 check bits, the last bit seen, and a pair of 4-bit counts that a learned table turns into a probability. Two match
models (shortest repeat 4 and 9 bytes) follow repeats through mismatches. The contexts are the word so far, the opcodes and
destination registers of the previous words, order 1 and 3, and the bytes the match models expect. Preset 0 (lean) has 6
contexts and one mixer; preset 1 (full) has 9, three mixers with a final one, and two refinement stages.

```sh
python3 tools/pack/elite/inputs.py IN --o2-be BE_FW --o2-le LE_FW --ip27 ip27prom.bin --ip35 ip35prom.bin
tools/pack/elite/build-mips.sh WORK
python3 tools/pack/elite/bench.py sizes IN WORK
python3 tools/pack/elite/bench.py decode IN WORK --order le --preset 1 --opt O2 --image o2-pair --bytes 786368
```

## Bytecode for the monitors

A prototype that answers one question from [the dual-boot design](../../../docs/designs/dual-boot-image.md#6-a-bytecode-monitor-the-elite-option):
how many flash bytes does it save to store the monitor code no capture runs once, as byte-order-neutral bytecode run by a small
interpreter, instead of once per byte order. It does not ship in any image. Sources: the monitors' own bytes (user supplied),
`ip27/baseio` for the capture runs, and the O2 firmware builds of `ip32/toolchain/build.sh`.

| File | What |
|---|---|
| `mips.py` | the MIPS integer subset: word to instruction and back |
| `bytecode.py` | the encoding (shape table, bit-packed operands, delay slots folded, call table), its reference decoder, `encode_functions` |
| `survey.py` | cold sets, density, whole-image LZMA bytes with and without the bytecode, net bytes per machine |
| `vm/` | the interpreter, `no_std` Rust: `build.sh` links it for both PROM byte orders and prints its size, `host.sh` builds the runner `test_elite.py` uses |
| `vmcost.py` | interpreter instructions per op, by running the interpreter under Unicorn |
| `test_elite.py` | unit tests; the comparison with Unicorn needs `ELITE_RUN` (host runner) and `unicorn`, the real roundtrip `ELITE_IP27_MONITOR` |

```sh
python3 tools/pack/baseio.py extract UNPACK/segments/ip27prom.bin IP27-MONITOR.elf     # IP35's is the ELF its payload carries
SHOJI_WORK=DIR tools/pack/elite/vm/build.sh OUT                                         # OUT/target/*/release/size, OUT/target-run for vmcost
SHOJI_WORK=DIR tools/pack/elite/vm/host.sh OUT2                                         # OUT2/elite_run
python3 tools/pack/elite/survey.py --ip27 IP27-MONITOR.elf --ip35 IP35-MONITOR.elf --vm-be OUT/target/mips64-r10000-none/release/size \
    --vm-le OUT/target/mips64el-r10000-none/release/size --o2-be O2-BE/firmware.elf --o2-le O2-LE/firmware.elf
```

The measured numbers and what they mean are in [the design](../../../docs/designs/dual-boot-image.md#65-measured-on-the-monitors).
