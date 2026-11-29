# Elite packers: field split, context mixing and bytecode against LZMA

Question: can a packer better than LZMA shrink the dual-boot image's PROM code enough to matter, without breaking the no-visible-decode-delay budget in [section 7](../designs/dual-boot-image.md#7-no-visible-decode-delay) of the dual-boot design? Three prototypes answer it. Each lives on its own branch, and all three are merged on `branch`. Nothing is wired into an image, and no independent review is recorded.

## Answer

Build none of them now. Plain LZMA (lc 1, lp 2, pb 2) stays the codec.

- The MIPS field split (`branch`) is bigger than LZMA on every full input, by 6.2 to 17.4 percent. The best single cut saves under 0.6 percent on code-only ranges.
- Context mixing (`branch`) saves the most, 1.5 to 11.4 percent of the stream. Its decoder runs 74 to 186 times the cold-path allowance in section 7, so it fails the budget.
- Bytecode for the cold monitor code (`branch`) saves 15,814 bytes of IP27 monitor only when both byte orders store it, at r = 0.59. It needs a 7,193-byte interpreter and runs cold code about 170 times slower than native. It stays a reserve.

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

- O2 (IP32): keep LZMA. The dual image already fits, with 223,864 bytes measured with both halves at -Oz, so the packers would save bytes the O2 does not need.
- IP27 (Origin 200, Origin 2000): the only machine short of flash. It lacks 3,939 bytes at r = 0.79 and has 87,211 spare at r = 0.59. Keep LZMA and bring the little-endian half toward r = 0.59 by sharing the Rust code. If the rebuild lands near 0.79, the bytecode monitor is the reserve. It would leave 25,712 bytes spare. Context mixing saves 30,034 bytes on the big-endian CPU PROM and monitor stream, more than the 3,939-byte deficit. Its little-endian share was not measured on IP27, and its decode cost fails section 7, so it stays out unless the owner changes the budget.
- IP35 (Origin 300, Origin 350, Fuel, Tezro): keep LZMA. The machine has 466,111 bytes spare at r = 1.00 with no packer.

The IP27 decision turns on one number the prototypes cannot give: r, the little-endian half's cost after the big-endian half, measured on the rebuilt monitor.

## What the prototypes measured

### MIPS field split (branch)

The transform cuts each instruction word into opcode, register, immediate and target streams, then LZMAs each stream. Full splits are 6.2 to 17.4 percent bigger than plain LZMA. Detected code runs bring the loss to 5.4 to 8.4 percent on the mixed ranges, which still do not beat LZMA.

Moving branch offsets out saves 324 to 576 bytes on code-only ranges. That saving disappears when one LZMA setting serves both streams. Cutting call targets, or moving load and store offsets, costs bytes.

The full inverse is 344 bytes of code and the branch-offset inverse is 104. Only the big-endian inverse was built and run, under Unicorn.

### Context mixing (branch)

The coder is bitwise. Each context hashes the bytes so far, the position in the word, and the bits of the current byte. Two match models follow repeats. The lean preset has 6 contexts and one mixer, and the full preset has 9 contexts, three mixers and two refinement stages. Savings by image, lean and full, are: O2 big-endian firmware -7.1 and -11.4 percent, IP27 CPU PROM and monitor -1.5 and -6.9, IP35 CPU PROM -6.4 and -10.6, IP35 CPU PROM and monitor +0.6 and -5.1.

For the O2 pair (both byte orders in one stream), LZMA takes 193,487 bytes, lean 180,310 and full 171,473. The little-endian half adds 62,801 bytes on top of the big-endian stream under full, against 70,789 under LZMA. The report's net figure for the full -Os pair is about 17,400 bytes. The report's own table gives 19,568 (22,014 saved, less 2,446 more decoder bytes than the 3,620-byte LZMA decoder). The difference is not explained in the report.

### Bytecode for the cold monitor code (branch)

No report was supplied for this branch. This section uses the branch's commit message (8069dfdb) and its design section 6.5, which were committed with the prototype.

Cold means no stock capture block ran the function. In the IP27 monitor that is 1,087 of 1,806 functions, 48.8 percent of its code.

Converted to bytecode, the code is 0.70 of its native raw size, but 1.08 times native once both are compressed alone. The stored bytecode is therefore no smaller than native code. All of the saving comes from the second byte order storing nothing: 15,814 bytes at r = 0.59, 29,651 at r = 0.79 and 44,181 at r = 1.00. One byte order alone loses 22,359 bytes.

The interpreter is 7,193 bytes big-endian and 7,785 little-endian. It costs 173 instructions per op, or 285 when optimised for size.

The big-endian half would no longer run SGI's bytes in the cold functions, so the stock comparison weakens for them. Cold code assumes big-endian data, and the interpreter reverses bytes on the little-endian half. The bytecode is SGI's compiled code re-encoded, and it is not our rebuild. For the IP35 monitor, no capture exists, and the three cold sets are assumptions. The matched set is a lower bound.

## Budget used

Section 7 sets a proposal for the owner, not a settled rule. It allows no silent gap over 100 ms, about 19.5 million instructions, and at most 5 percent added to the big-endian cold path, about 55 million instructions, and 10 percent on the little-endian side. Context mixing fails the cold-path limit by a factor of 74 at lean and 186 at full on the CPU PROM body. A 100 KB overlay alone takes about 3.7 s at lean and about 9.5 s at full, which is far beyond a 100 ms gap even with progress dots.

## Caveats and gaps

- The baselines differ between reports. Field split uses code ranges, and context mixing uses the whole O2 firmware segment (393,184 bytes) and whole PROM-plus-monitor streams. Compare percentages within a row, not bytes across rows.
- The two reports give different LZMA decode costs for the same decoder: 87 to 118 instructions per byte (branch) and 73 to 89 (branch). Both were measured, and the reports do not explain the gap.
- The context-mixing decoders are C built at -Os and -O2. The split decoder is Rust at opt-level z. The two are not like for like.
- Context mixing was measured as a pair on the O2 only. On IP27 and IP35 it was measured per image, with decode cost from 262,144-byte prefixes.
- Not measured: the IP35 monitor for the split and context mixing, data sections, call targets as indices into the function table, `lui` and `addiu` address pairs, the little-endian split inverse, and a code-run table for context mixing.
- Decode costs are instruction counts, not hardware timings. Nothing ran on QEMU or hardware.

## Tests on the merged branch

The tooling step passed in the toolchain image (`tools/build tooling`). test_cm ran all 5 tests with none skipped. test_mipsplit ran 10 tests with its decoder test skipped, and test_elite ran 13 with 7 skipped. The skipped tests need `ELITEDEC_ELF` (the split decoder) or `ELITE_RUN` (the Unicorn comparison) set, and the tooling step did not set them. The branch report says its decoder test passed with `ELITEDEC_ELF` set. That run is not repeated here, and the packer-3 Unicorn comparison was not run at all.

## Sources

Branches on shoji: `branch` (7cbf5af6), `branch` (2367cb1c), `branch` (8069dfdb), merged on `branch` (f67b164b). The design sections are [section 1](../designs/dual-boot-image.md#1-the-answer-per-machine), [section 6.3](../designs/dual-boot-image.md#63-what-it-saves), [section 6.5](../designs/dual-boot-image.md#65-measured-on-the-monitors), [section 7](../designs/dual-boot-image.md#7-no-visible-decode-delay), [section 12.3](../designs/dual-boot-image.md#123-decode-time-measured-as-instructions-wall-time-estimated) and [section 13](../designs/dual-boot-image.md#13-a-mips-aware-transform-before-lzma-measured-2026-11-28-no-gain). The prototypes are in [tools/pack/elite](../../tools/pack/elite/README.md).
