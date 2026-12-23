# Elite packers: field split, context mixing and bytecode against LZMA

Question: can a packer better than LZMA shrink the dual-boot image's PROM code enough to matter, without breaking the no-visible-decode-delay budget in [section 7](../designs/dual-boot-image.md#7-no-visible-decode-delay) of the dual-boot design? Three prototypes answer it. Each lives on its own branch, and all three are merged on `packer`. Nothing is wired into an image, and no independent review is recorded.

## Answer

Build none of them now. Plain LZMA (lc 1, lp 2, pb 2) stays the codec.

- The MIPS field split (`packer-1`) is bigger than LZMA on every full input, by 6.2 to 17.4 percent. The best single cut saves under 0.6 percent on code-only ranges.
- Context mixing (`packer-2`) saves the most, 1.5 to 11.4 percent of the stream. Its decoder runs 74 to 186 times the cold-path allowance in section 7, so it fails the budget.
- Bytecode for the cold monitor code (`packer-3`) saves 15,814 bytes of IP27 monitor only when both byte orders store it, at r = 0.59. It needs a 7,193-byte interpreter and runs cold code about 170 times slower than native. It stays a reserve.

## Techniques and machines

Each row gives one representative input. Sizes are relative to LZMA on the same input. Decode cost is instructions per output byte, counted at one instruction per cycle and converted at 195 MHz. The budget column compares the decode of the IP27 CPU PROM body (564,152 bytes, the eager case in section 7) with the 55 million instruction cold-path allowance. LZMA takes about 54 million there, which matches section 7.

| Machine | Technique | Size against LZMA | Decoder bytes | Instructions per byte | Decode time | Against section 7 |
|---|---|---|---|---|---|---|
| O2 | LZMA, baseline | 0 | 3,620 (BE), 3,952 (LE) | 73 to 118 | 0.2 to 0.3 s, whole pair | Fits |
| O2 | Field split, full | +6.6% (BE code, -Oz) | 344 on top of LZMA | 106 to 131 | 163 ms, BE code | Bigger than LZMA. Reject |
| O2 | Context mixing, lean | -7.1% (BE firmware) | 4,754 (-Os) to 7,774 (-O2) | 7,190 (-O2) | 29 s, whole pair | Fails, about 74 times |
| O2 | Context mixing, full | -11.4% (BE firmware) | 6,066 (-Os) to 8,978 (-O2) | 18,130 (-O2) | 73 s, whole pair | Fails, about 186 times |
| O2 | Bytecode | Not measured | | | | Not needed. The O2 row fits |
| IP27 | LZMA, baseline | 0 | 3,620 | 73 to 118 | about 0.3 s, body | Fits |
| IP27 | Field split, full | +6.2% (CPU PROM prefix), +16.7% (body) | 344 on top of LZMA | 106 to 131 | about 0.4 s, body | 1.3 times the allowance, and bigger. Reject |
| IP27 | Context mixing, lean | -1.5% (CPU PROM and monitor) | 4,754 to 7,774 | 7,190 | about 21 s, body | Fails, about 74 times |
| IP27 | Context mixing, full | -6.9% (CPU PROM and monitor) | 6,066 to 8,978 | 18,130 | about 52 s, body | Fails, about 186 times |
| IP27 | Bytecode, monitor only | 15,814 saved at r = 0.59, 29,651 at r = 0.79. One order alone costs 22,359 | 7,193 (BE), 7,785 (LE) | 173 per cold op | Not a decode step | Open. Cold code runs only off the stock path, and the boot path is unmeasured |
| IP35 | LZMA, baseline | 0 | 3,620 | 73 to 118 | about 0.3 s, body | Fits |
| IP35 | Field split, full | +14.9% (CPU PROM code) | 344 on top of LZMA | 106 to 131 | about 0.4 s, body | Bigger than LZMA. Reject |
| IP35 | Context mixing, lean | -6.4% (CPU PROM) | 4,754 to 7,774 | 7,190 | about 21 s, body | Fails |
| IP35 | Context mixing, full | -10.6% (CPU PROM), -5.1% (CPU PROM and monitor) | 6,066 to 8,978 | 18,130 | about 52 s, body | Fails |
| IP35 | Bytecode, monitor only | 1,398 to 37,591 saved at r = 0.59, on assumed cold sets | 7,193 (BE) | 173 per cold op | Not a decode step | Not needed. 466,111 bytes free at r = 1.00 |

## Recommendation per machine

- O2 (IP32): keep LZMA. The dual image already fits, with 222,596 bytes measured with both halves at -Oz and the stock assets, so the packers would save bytes the O2 does not need.
- IP27 (Origin 200, Origin 2000): the only machine short of flash. It lacks 3,939 bytes at r = 0.79 and has 87,211 spare at r = 0.59. Keep LZMA and bring the little-endian half toward r = 0.59 by sharing the Rust code. If the rebuild lands near 0.79, the bytecode monitor is the reserve. It would leave 25,712 bytes spare. Context mixing saves 30,034 bytes on the big-endian CPU PROM and monitor stream, more than the 3,939-byte deficit. Its little-endian share was not measured on IP27, and its decode cost fails section 7, so it stays out unless the owner changes the budget.
- IP35 (Origin 300, Origin 350, Fuel, Tezro): keep LZMA. The machine has 466,111 bytes spare at r = 1.00 with no packer.

The IP27 decision turns on one number the prototypes cannot give: r, the little-endian half's cost after the big-endian half, measured on the rebuilt monitor.

## What the prototypes measured

### MIPS field split (packer-1)

The transform cuts each instruction word into opcode, register, immediate and target streams, then LZMAs each stream. Full splits are 6.2 to 17.4 percent bigger than plain LZMA. Detected code runs bring the loss to 5.4 to 8.4 percent on the mixed ranges, which still do not beat LZMA.

Moving branch offsets out saves 324 to 576 bytes on code-only ranges. That saving disappears when one LZMA setting serves both streams. Cutting call targets, or moving load and store offsets, costs bytes.

The full inverse is 344 bytes of code and the branch-offset inverse is 104. Only the big-endian inverse was built and run, under Unicorn.

### Context mixing (packer-2)

The coder is bitwise. Each context hashes the bytes so far, the position in the word, and the bits of the current byte. Two match models follow repeats. The lean preset has 6 contexts and one mixer, and the full preset has 9 contexts, three mixers and two refinement stages. Savings by image, lean and full, are: O2 big-endian firmware -7.1 and -11.4 percent, IP27 CPU PROM and monitor -1.5 and -6.9, IP35 CPU PROM -6.4 and -10.6, IP35 CPU PROM and monitor +0.6 and -5.1.

For the O2 pair (both byte orders in one stream), LZMA takes 193,487 bytes, lean 180,310 and full 171,473. The little-endian half adds 62,801 bytes on top of the big-endian stream under full, against 70,789 under LZMA. The report's net figure for the full -Os pair is about 17,400 bytes. The report's own table gives 19,568 (22,014 saved, less 2,446 more decoder bytes than the 3,620-byte LZMA decoder). The difference is not explained in the report.

### Bytecode for the cold monitor code (packer-3)

No report was supplied for this branch. This section uses the branch's commit message (8069dfdb) and its design section 6.5, which were committed with the prototype.

Cold means no stock capture block ran the function. In the IP27 monitor that is 1,087 of 1,806 functions, 48.8 percent of its code.

Converted to bytecode, the code is 0.70 of its native raw size, but 1.08 times native once both are compressed alone. The stored bytecode is therefore no smaller than native code. All of the saving comes from the second byte order storing nothing: 15,814 bytes at r = 0.59, 29,651 at r = 0.79 and 44,181 at r = 1.00. One byte order alone loses 22,359 bytes.

The interpreter is 7,193 bytes big-endian and 7,785 little-endian. It costs 173 instructions per op, or 285 when optimised for size.

The big-endian half would no longer run SGI's bytes in the cold functions, so the stock comparison weakens for them. Cold code assumes big-endian data, and the interpreter reverses bytes on the little-endian half. The bytecode is SGI's compiled code re-encoded, and it is not our rebuild. For the IP35 monitor, no capture exists, and the three cold sets are assumptions. The matched set is a lower bound.

## Budget used

Section 7 sets a proposal for the owner, not a settled rule. It allows no silent gap over 100 ms, about 19.5 million instructions, and at most 5 percent added to the big-endian cold path, about 55 million instructions, and 10 percent on the little-endian side. Context mixing fails the cold-path limit by a factor of 74 at lean and 186 at full on the CPU PROM body. A 100 KB overlay alone takes about 3.7 s at lean and about 9.5 s at full, which is far beyond a 100 ms gap even with progress dots.

## Caveats and gaps

- The baselines differ between reports. Field split uses code ranges, and context mixing uses the whole O2 firmware segment (393,184 bytes) and whole PROM-plus-monitor streams. Compare percentages within a row, not bytes across rows.
- The two reports give different LZMA decode costs for the same decoder: 87 to 118 instructions per byte (packer-1) and 73 to 89 (packer-2). Both were measured, and the reports do not explain the gap.
- The context-mixing decoders are C built at -Os and -O2. The split decoder is Rust at opt-level z. The two are not like for like.
- Context mixing was measured as a pair on the O2 only. On IP27 and IP35 it was measured per image, with decode cost from 262,144-byte prefixes.
- Not measured: the IP35 monitor for the split and context mixing, data sections, call targets as indices into the function table, `lui` and `addiu` address pairs, the little-endian split inverse, and a code-run table for context mixing.
- Decode costs are instruction counts, not hardware timings. Nothing ran on QEMU or hardware.

## Tests on the merged branch

The tooling step passed in the toolchain image (`tools/build tooling`). test_cm ran all 5 tests with none skipped. test_mipsplit ran 10 tests with its decoder test skipped, and test_elite ran 13 with 7 skipped. The skipped tests need `ELITEDEC_ELF` (the split decoder) or `ELITE_RUN` (the Unicorn comparison) set, and the tooling step did not set them. The packer-1 report says its decoder test passed with `ELITEDEC_ELF` set. That run is not repeated here, and the packer-3 Unicorn comparison was not run at all.

## Sources

Branches on shoji: `packer-1` (7cbf5af6), `packer-2` (2367cb1c), `packer-3` (8069dfdb), merged on `packer` (f67b164b). The design sections are [section 1](../designs/dual-boot-image.md#1-the-answer-per-machine), [section 6.3](../designs/dual-boot-image.md#63-what-it-saves), [section 6.5](../designs/dual-boot-image.md#65-measured-on-the-monitors), [section 7](../designs/dual-boot-image.md#7-no-visible-decode-delay), [section 12.3](../designs/dual-boot-image.md#123-decode-time-measured-as-instructions-wall-time-estimated) and [section 13](../designs/dual-boot-image.md#13-a-mips-aware-transform-before-lzma-measured-2026-11-28-no-gain). The prototypes are in [tools/pack/elite](../../tools/pack/elite/README.md).

## Addendum, 2026-11-29: LZMA tuning on the O2 ship builds

Question: does a different lc, lp or pb, a stronger encoder or another stream order beat the O2 dual stream's lc 1, lp 2, pb 2, and does any elite packer win on the ship builds? Measured with `tools/pack/lzmatune.py` on shoji `main` `6b8c517c`. Raw tables and input hashes: [o2-lzma-tuning-20261129.md](../notebooks/windo2/o2-lzma-tuning-20261129.md). Not independently reviewed. Nothing on QEMU or hardware.

**Answer: the final flash keeps lc 1, lp 2, pb 2, liblzma at `xz -9e`'s mode (what `dualpack.py` does), big-endian image then little-endian. The best alternative of each kind saves under 0.12 percent of the stream, so no change.**

Inputs: big-endian at -Oz (ship equals proof for it), little-endian ship at -Oz with arcfw at the flash shift (`firmware-le-dual`, the pair the dual image carries). The stream is 181,919 bytes in the zero-asset build (193,474 with the assets), and 1 percent of it is 1,819.

**The anchor reproduces with the stock assets.** [Section 12.1](../designs/dual-boot-image.md#121-flash-bytes-each-technique-on-and-off-measured-dualpackpy-measure) gives 187,106 bytes for the -Oz pair without arcfw at lc 1, lp 2, pb 2. `dualpack.py measure` on today's pair gives 187,106 when the firmware is built with `SHOJI_PROM_FIRMWARE=UNPACK/segments/firmware.bin` and 175,661 without it, where the bitmaps and fonts `build.rs` copies in are zeros (the little-endian data alone is 18,419 bytes against 29,891). Every size in this addendum below is of a zero-asset build, 11,400 to 11,600 bytes under the shipped one, so read its percentages, not its byte counts. The with-assets pair with arcfw at the flash shift is 193,474 bytes; the decision does not change: next best setting 0 2 2 at +94, best order saves 365 bytes (0.19 percent) for a big-endian decode of 54.5 million instructions against 35.4 million, best encoder (liblzma bt3) saves 357. The field split ran on the text chunk, which assets do not touch.

**Settings** (liblzma, then p7zip, which also takes lc plus lp over 4). Best settings by input, bytes:

| Input | 1 2 2, liblzma | Best liblzma | 1 2 2, 7z | Best 7z |
|---|---|---|---|---|
| Proof pair (anchor) | 175,661 | 1 2 2 | 175,662 | 1 2 2 |
| Ship, no arcfw | 178,881 | 1 2 2 | 178,879 | 1 2 2 |
| Ship with arcfw | 181,919 | 1 2 2 | 181,941 | 1 2 2 |

Next best on the ship pair with arcfw: 0 2 2 at +478 (liblzma), 2 2 2 at +514, 1 2 3 at +613, and 3 2 2 at +80 with 7z. The best setting with lp 0 (the IP27 decoder's 3 0 2) is 2,672 bytes bigger, lp 1 is 1,805 bigger, lp 3 is 1,564 bigger. Every one of the 75 liblzma and 125 7z settings per input is in the raw tables; 1 2 2 comes first on all three inputs.

**Decode cost.** Unicorn instructions from the thunk to the firmware's entry, unpackers built for each setting (the shipped source with the three constants edited, not committed; 1 2 2 is byte for byte the shipped build):

| lc lp pb | Stream, liblzma | Stream, 7z | Decoder bytes (BE, LE) | Big-endian instructions (per output byte) | Little-endian instructions (per output byte) |
|---|---|---|---|---|---|
| 1 2 2 (shipped) | 181,919 | 181,941 | 3,788, 4,124 | 32.42 million (82.44) | 55.59 million (70.69) |
| 0 2 2 | 182,397 | 182,187 | 3,760, 4,092 | 32.06 million (81.54) | 54.94 million (69.86) |
| 2 2 2 | 182,433 | 182,122 | 3,792, 4,128 | 32.32 million (82.19) | 55.56 million (70.65) |
| 3 2 2 | n/a (lc + lp over 4) | 182,021 | 3,792, 4,128 | 32.20 million (81.90) | 55.42 million (70.48) |
| 1 2 3 | 182,532 | 182,409 | 3,796, 4,132 | 32.54 million (82.75) | 55.75 million (70.90) |
| 3 0 2 | 184,591 | 184,211 | 3,788, 4,124 | 32.10 million (81.65) | 55.23 million (70.24) |
| 0 0 0 | 191,915 | 191,666 | 3,712, 4,036 | 30.98 million (78.80) | 53.49 million (68.02) |

The setting moves decode cost by under 1.1 percent among the viable ones, and 4.4 percent at 0 0 0, which costs 5.5 percent more stream. The shipped setting is 3.1 percent of the stock run's 1,057 million instructions on the big-endian side (section 7 allows 5 percent) and 5.3 percent on the little-endian side (10 percent allowed). The progress dots are per 64 KiB of output and are unaffected. The earlier 34.8 and 57.4 million (section 12.3) were for a larger image.

**Encoders** at 1 2 2 on the same input, bytes against 181,919: liblzma depth 0 to 1,048,576 +4 to 0; bt3 -75; nice 128 -36; hc4 +582. p7zip bt4 +22 (no end marker), mc up to 10 million +11, bt3 -121, hc4 +1,373, no optimal parse (`a=0`) +17,333. liblzma and p7zip are independent optimal parsers and agree to 0.03 percent, so a parse at maximum effort is saturated here. The best option, bt3 at 7z, saves 0.07 percent. I did not write a third encoder: the two agree, and a gain above 1 percent would have to come from a different parse than both use, which nothing here suggests. This is a judgement, not a measurement.

**Orders** (liblzma, 1 2 2, big-endian instructions with the little-endian unpacker decoding the prefix; the shipped order's real big-endian count is 32.42 million and this method gives 32.5):

| Order | Stream | Big-endian prefix | Big-endian instructions |
|---|---|---|---|
| Big-endian, then little-endian (shipped) | 181,919 | 393,184 | 32.5 million (3.1 percent of 1,057 million) |
| Little-endian, then big-endian | 182,110 | 786,368 | 53.9 million (5.1 percent, over) |
| Code of both, then data of both | 181,812 | 691,792 | 51.7 million (4.9 percent) |
| Code interleaved in 64 KiB blocks, then data | 181,717 | 691,792 | 51.6 million (4.9 percent) |
| Same, 16 KiB blocks | 181,981 | 691,792 | 51.6 million |
| Same, 4 KiB blocks | 182,911 | 691,792 | 51.7 million |

Any order that puts little-endian bytes before the last big-endian byte makes a big-endian CPU decode them too. The best one saves 202 bytes (0.11 percent) for a 59 percent larger big-endian decode, a decoder that scatters the pieces, and 4.9 percent against a 5 percent limit; with the assets it saves 365 bytes (0.19 percent) for 54 percent more big-endian decode. Rejected.

**Elite packers on the ship builds.** Field split, run with the existing `mipsplit.py` on the text chunk of the ship pair (each stream at its best lc, lp, pb): the register-in-opcode plan is 7.6 percent bigger than plain LZMA for the big-endian code and 7.0 percent for both orders in one stream. The default plan is 21.9 and 24.2 percent bigger. This matches the earlier 6.2 to 17.4 percent; the split loses. Context mixing was not run. Its cost is 7,190 (lean) to 18,130 (full) instructions per byte against 82, so the big-endian half alone would take 87 to 220 times the shipped decode, from the earlier prototype's rates and not re-measured on these builds. Both fail as before; no elite packer wins on the O2.

**The packed ARC layer** (46,800 bytes, packed 20,561 with the shipped encoder, same decoder instance at 1 2 2): the best setting is 0 2 2 at 20,435 with 7z, 20,522 with liblzma, saving 126 and 39 bytes. Encoder options save at most 68 bytes (7z bt3). Keep 1 2 2, which shares the decoder with the stage-two unpacker's.

**What is left.** No change to `dualpack.py` or the unpackers. `test_lzmatune.py` is not in the `tooling` step of `tools/toolchain/build-all.sh`; the 75 liblzma settings take about 3 seconds, so wiring it is cheap. Hardware decode times are instruction counts at one instruction per cycle, as in section 12.3, not timings.
