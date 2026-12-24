# The gap to an SGI-free PROM build: measurements

Checked 2026-12-20. A measuring spike, not a plan: it counts what today's builds take from SGI's images, how far a tool alone
gets from machine code to readable Rust, and what a single binary for both byte orders would need. The spike code is in
[tools/spikes/sgi-free](../../tools/spikes/sgi-free/README.md). The O2 4.18 firmware was measured first and the Indy 5.3 Rev B10
PROM second. Octane, Origin 200/2000 and Origin 300/Fuel/Tezro have source counts only (question 4). Function maps and names come
from the `chips` repository (commit `2dd7169`, `software/firmware/*/generated`), read as JSON; none of its tools were run. No IRIX
source was opened.

Two of James's decisions shape the reading. Instruction-level Rust may be published as an intermediate, but replacing it with readable
Rust is the priority, so question 2 gets the most space. Being identical beats being SGI-free, so SGI data (chime samples, fonts,
logos, tables) is listed as an *allowed input*, apart from the code that is a gap.

## Answers

1. **SGI-free build.** The O2 is nearly there on code: 91 of 91 modules are our Rust, and the only SGI instruction sequences left
   are 19 instructions (3 `naked_asm!` items and 11 `global_asm!` blocks), next to 67 `asm!` calls (211 instructions) for
   privileged operations. Its allowed SGI data
   inputs are 30,075 bytes of assets, a 904-byte version segment and a 64-byte environment record, plus one item for a decision:
   1,696 bytes of SCSI sequencer microcode. The Indy is the other end: 99 percent of its code is still SGI's instructions
   (757 routines as SGI's bytes, 461 as `naked_asm!` copies), against 59 routines in Rust.
2. **Mechanical to readable.** Structure and expressions are mechanical; names, types and idioms are not. A tool of about 1,200 lines took
   all ten sampled O2 routines from instruction-level Rust to structured Rust over locals (1,357 lines to 231, 5.0 lines per
   instruction to 0.8), and all ten pass 229 differential scenarios for both byte orders. On the whole images it takes 744 of 1,275
   O2 routines (58 percent) and 707 of 1,277 Indy routines (55 percent), and the output compiles for both orders. Hand-finishing three routines took
   about 33 judgement decisions, none of them read off the instructions. The `chips` function names cover 76 percent of call sites.
3. **One binary for both byte orders.** No for one code binary. A little-endian CPU reads the same bytes as different
   instructions, byte order is latched at reset, the compiler fixes order per build, and the R4000-class `Status.RE` bit reaches
   user mode only. Yes for one source and one flash image holding both builds, which exists. The little-endian build costs 13.9
   percent more code (measured).
4. **Work per family**, counts only, in the last section.

## 1. What the build takes from SGI's image

"Gap" means SGI code or SGI-derived structure that must become our own source. "Allowed" means SGI data the owner has ruled may
stay a build and release input where an exact match needs it.

### O2 (IP32, firmware 4.18): measured

Counted from `ip32/prom` source and `ip32/prom/firmware/build.rs`.

| Input | Count | Bytes | Class | What replaces it |
|---|---|---|---|---|
| Rust modules rebuilt | 91 of 91 | 60,307 production lines | done | nothing left |
| `naked_asm!` items | 3 | 6 instructions | gap | Rust with `asm!` for the privileged instruction; mechanical to judgement, small |
| `global_asm!` blocks | 11 | 13 instructions | gap | same |
| `asm!` calls | 67 | 211 instructions | not SGI's text: coprocessor, cache and sync operations the language has no word for | none needed |
| Audio tunes | 1 range | 2,048 | allowed | commit as a data file; `build.rs` stops reading the user's image |
| Cursor glyph, boot logo, tagline | 3 ranges | 128 + 1,084 + 847 | allowed | same |
| Fonts | 1 range | 13,200 | allowed | same |
| GUI icons, dialog marks, tab bitmaps | 3 ranges | 11,636 + 344 + 788 | allowed | same |
| SCSI sequencer microcode (Adaptec) | 1 range | 1,696 | **decision**: it is code for a second processor, not sampled data | keep as an input, or assemble from the public sequencer source form |
| Typed tables in Rust (75 arrays) | 75 | 1,843 | allowed | already source |
| Keyboard layout tables (source) | 1 file | 21,151 | allowed | already source |
| Version segment | 1 | 904 | allowed | copy verbatim today; write the string and fields |
| Environment segment | 1 | 64-byte header + 10 default strings | allowed | `tools/pack/env-record.json` records them |
| Segment order and layout | 5 segments (sloader 0x4000, env 0x400, post1 0x4d44, firmware 0x5fffc, version 0x388) | | structure | today read from `promkit unpack` output of the stock image; becomes our own layout file |
| `sloader` and `post1` segments | 2 | 16,384 + 19,780 | check | not measured here whether they are our build or SGI's bytes |

**Outcome, 2026-12-20.** All four items are done: the nine ranges, the version segment and the factory environment segment are committed under `ip32/prom/data`, the layout
file replaces the unpack, the microcode is kept as data, and `sloader` and `post1` are our own builds (zero-padded to SGI's sizes). The images built with and without the
user's image are byte for byte equal. The 19 instructions of assembly were an undercount of about 1,300 lines (see [the PROM README](../../ip32/prom/README.md#assembly-that-stays)).

Assets total 31,771 bytes in 9 ranges: 30,075 allowed plus the microcode. The O2 needs: (a) the nine ranges as committed data, (b)
a layout file in place of an unpack of the stock image, (c) a ruling on the microcode, (d) a check of what `sloader` and `post1`
are. All of it is mechanical; none needs translation.

### Indy (IP24 5.3 Rev B10): measured

The image is SGI's whole 524,288 bytes with our functions overlaid (`tools/pack/overlay.py`).

| Input | Count | Bytes | Class | What replaces it |
|---|---|---|---|---|
| Functions in Rust | 59 | 2,972 | done | nothing left |
| Functions as `naked_asm!` copies of SGI's instructions | 461 (462 items) | 109,616 (27,314 instructions) | gap | translation: 55 percent of routines go through the tier 1 and 2 tool (below) |
| Functions left as SGI's bytes | 757 | 191,540 | gap | lift with the tool, then as above |
| Code area total | 1,277 listed functions | 304,128 (76,032 instructions) | | |
| Data area | one run | 218,976 | allowed | audio is 98,405 of it (chime samples); strings, tables, env records, timing records (7,184) are the rest |
| Fonts, icons, logo inside the data area | | not measured | allowed | |

The little-endian build already carries none of SGI's functions but still copies SGI's timing records (7,184 bytes) from the
image. The dual-order flash packs SGI's PROM, compressed, as its big-endian half.

## 2. From instruction-level to readable

### Method

A tier 0 lifter (`lift.py`) turns each instruction into Rust over a register struct with accessors that fix the guest's byte
order. Tiers 1 and 2 (`restructure.py`) are one tool with these passes, each counted:

1. decode to statements over register locals, delay slots folded (likely branches included);
2. stack frame recovery: `sp` adjustments dropped, `sp`-relative words become locals, a byte or half load from a spilled word
   becomes a shift (the guest frame is big-endian, so the result no longer depends on any order);
3. copy and constant propagation, forward substitution, simplification (multiply rebuilt from shift-add, `slt` and branch to one
   comparison, sign test of a shifted word to a bit test, `dsll32`+`dsrl32` pairs to nothing);
4. dead code removal by liveness: this deletes callee-saved register save and restore, link register traffic, dead temporaries;
5. parameters from live-in argument registers; call arguments from each callee's own argument-register reads;
6. control flow by the dominator-tree method of Ramsey's "Beyond Relooper" (labelled blocks and loops);
7. tidy: label inlining, early exits, `while` recognition.

It declines (and the caller keeps tier 0 for that routine) anything it cannot place, rather than guess.

Checking: `harness.py` runs SGI's routine on a big-endian Unicorn core and the lifted build on a core of its own order, on the same
synthetic input, with scripted devices and stubbed callees. It compares the return value, callee-saved registers, ordered device
accesses and calls, stores, and output buffers. A call event compares only the argument registers the callee reads. Devices are
scripted as bus bytes, so a little-endian build that forgets to reverse a word gets another value. Positive control: a build with one
shift changed (`device << 4` for `<< 5` in `ec_mdio_rd`) is reported by 4 of its 5 scenarios, and a good build is not.

### The ten routines

Chosen to cover kinds: leaf, loop-heavy, device-heavy, calls others, uses tables.

| Routine (O2 4.18) | Instr. | Kind |
|---|---|---|
| `fromBcd` 0x81026610 | 8 | leaf, arithmetic |
| `log2` 0x81003524 | 10 | loop |
| `to_upper` 0x81045fe0 | 13 | table lookup, branch-likely |
| `xdigit` 0x8103e720 | 22 | table, nested branches |
| `strcasecmp` 0x81046014 | 43 | loop, calls a leaf six times |
| `strncpy` 0x8104735c | 30 | loop-heavy, branch-likely, zero fill |
| `in_cksum` 0x810216f0 | 51 | calls three routines, frame spills, 64-bit sign idioms |
| `ec_mdio_rd` 0x81007518 | 39 | device registers, wait loop |
| `read_codec_reg` 0x810017f4 | 33 | device, spilled argument read back as a byte, four calls |
| `printenv` 0x8100b350 | 25 | calls, string table |

229 scenarios; 306 of the 307 SGI instructions run in some scenario (the missing one is dead code after `to_upper`'s second
return). Results, big-endian and little-endian builds alike:

| Form | Lines for the ten | Differing scenarios | Compiled bytes of the ten (BE / LE) |
|---|---|---|---|
| SGI's code | 274 instructions, 1,096 bytes | | 1,096 |
| Tier 0, instruction by instruction | 1,357 (5.0 per instruction) | 0 of 229 | about 8,290 / 9,960 (7.6x / 9.1x) |
| Tier 1 and 2, tool only | 231 (0.8 per instruction) | 0 of 229 | 1,860 / 2,196 (1.7x / 2.0x) |
| Hand-finished (3 of the ten) | 231 to 180 | 0 of 229 | 1,800 / 2,136 |

Sizes are `e_*` symbol sizes for tiers 1 and hand (everything inlined at opt-level 2) and `.text` less the fixed runtime for tier 0.

### Whole images, tool only

Counts only; the O2 output was compiled for both orders and not run.

| | O2 4.18 firmware | Indy 5.3 Rev B10 |
|---|---|---|
| Routines | 1,275 (74,387 instructions) | 1,277 (76,032) |
| Tier 0 takes cleanly | 1,264 (99.1 percent); the rest are floating point | 1,266 (99.1 percent) |
| Tier 0 compiled, whole firmware | 364,643 lines of Rust in 1.7 s; `.text` 2,544,352 BE and 3,458,784 LE bytes (8.6x and 11.6x SGI's 297,548); compiled, not run | not built |
| Tier 1 and 2 takes | 744 routines (58 percent), 26,120 instructions, 20,582 lines | 707 routines (55 percent), 27,849 instructions, 20,375 lines |
| Tier 1 and 2 compiled | 744 routines: `.text` 441,264 BE and 502,772 LE bytes (SGI's same routines: 104,480) | 707 routines: 428,608 BE and 495,300 LE bytes (SGI's: 111,396) |
| Run time of the survey | both images 12 s | |

Branch-likely instructions: 1,561 in the O2 firmware, none in the Indy PROM, which says the two were not built by the same
compiler. Only the O2's ten routines were run in the harness; the Indy's output was counted and compiled.

What the tool declines, grouped by what it would take:

| Group | O2 | Indy | What it takes |
|---|---|---|---|
| Computed jumps (switch tables, function pointers) | 168 | 154 | find the table or vtable: mechanical where the table is found, judgement for dispatch tables |
| Address of a local taken, or byte stores into the frame | 157 | 143 | stack objects with types: judgement |
| Multiply, divide, `hi`/`lo` | 68 | 68 | tool extension, mechanical |
| Cache, `mfc0`/`mtc0`, `sync`, `eret`, `break` | 71 | 61 | keep as `asm!`, as tier 0 does: mechanical |
| Control flowing into the next function or out of the routine | 12 | 100 | function boundaries from the stock map are wrong or shared tails: judgement |
| 64-bit loads, stores and shifts | 20 | 7 | typed 64-bit locals: mechanical, larger |
| Floating point | 8 | 7 | `f32`/`f64` locals: mechanical |
| Unaligned `lwl`/`swl`, trapping `add` | 10 | 7 | mechanical |
| Reads a value never written (stack arguments past four) | 13 | 22 | extend parameters to stack slots: mechanical |
| Other | 4 | 1 | |
| **Declined** | **531** | **570** | |

About a third of the declines (O2 190 of 531, Indy 172 of 570: hi/lo, privileged, 64-bit, floating point, unaligned, stack
arguments) are extensions of a kind the tool already has. More than half (O2 325, Indy 297) are frame objects and computed
jumps that need typed recovery. The Indy's 100 function-boundary cases are the one group the tool cannot fix alone.

### Hand-finishing three routines

I took the tool's output for `in_cksum`, `ec_mdio_rd` and `strncpy` and wrote readable Rust, then re-ran all scenarios for both
orders (`tools/spikes/sgi-free/hand/`). Lines of code in the tool's output against the hand version: 26 to 18, 26 to 18, 51 to 16; of
the tool's lines 3, 2 and 4 survived unchanged. Each step, with its class:

| Step | Mechanical? | Seen here |
|---|---|---|
| Register to local variable | Yes, done by the tool | 100 percent of values; 7,500 dead assignments removed across the O2 survey |
| Stack frame recovery, save and restore deletion | Yes | `in_cksum`: all five frame stores and five loads gone; `read_codec_reg`: argument spill read back as a byte became `a0 & 0xff` |
| Control flow structuring | Yes to structured form; the idiomatic loop form is partly judgement | the tool gets `strncpy` right in 51 lines with three nested loops; the 16-line form needs recognising "copy to NUL, then pad" |
| Folding and idiom peepholes | Yes for ones written down: multiply, bit test, `min` | `fromBcd` is one expression; `min` shown as `if a1 < v0 { s0 = a1 }` until hand-written |
| Call arguments and arity | Yes from the callee's own code; variadic callees need the format string | `printf` gets its argument count from reading the format (one conversion) |
| Constant naming from `chips` | Yes where `chips` has the register and the base is typed | `ec_mdio_rd`: offsets 0x64, 0x6c, 0x74 are low words of the 64-bit `phy_data`, `phy_address`, `phy_read_initiate` registers; bit 16 is `busy`. Needs the knowledge that this PROM touches the low word and that parameter 0 is the MAC base |
| Function names from `chips` | Yes where present | 1,536 of 2,010 call sites (76 percent) have a name; confidence is at most 90 and one is doubtful: `printf`-shaped 0x810442dc is named `vprintf`, and `to_upper` 0x81045fe0 is named `tolower` at confidence 50 though it maps lower case to upper |
| Parameter and local names | No | 7 names for `in_cksum` (`pkt`, `len`, `hdr_len`, `take`, `data`, `sum`, `missing`); `chips` has no signatures |
| Types (signed, unsigned, pointer, bool) | No | `len` as `i32`, `hdr_len` as `i16` |
| Joining values into one variable | Partly | `v1` set in both arms of a branch becomes `sum` updated in one |
| Library routine recognition | No | `strncpy` is `strncpy`; the match is by `chips` name (confidence 65) and the harness |
| Fidelity decisions | No | sign extension of the PHY byte kept (`as i8`); `dsll32`/`dsrl32` pairs treated as identity, valid only if no consumer sees a zero-extended value with bit 31 set |

About 33 judgement decisions across the three routines (names 14, types 5, idioms 6, constants 6, fidelity 2). A byte-exact check
needs the harness, and it exposed four tool bugs along the way: a self-copy that never settled, constants not folded across
blocks, nested calls that Rust's borrow check refuses, and arguments the callee does not read compared as different.

So readable is mechanical for what the code does and not mechanical for what it means. The tool gets the control flow and the
data flow; `chips` supplies names where it has them; the rest is a person (or a model with the same evidence) naming, typing and
deciding which idioms to keep. For the 744 routines the tool takes, the work left is naming and typing; for the other 531 it is
first a tool extension, then naming.

### Limits

The ten routines are small (8 to 51 instructions); the largest tool-run routine is not the largest in the image. No O2 routine other
than the ten was run. Floating point, `lwl`/`swl` and `ll`/`sc` are not translated at tier 0 either (11 O2 routines, 439
instructions). The tool assumes 32-bit values kept sign-extended (the o32 convention); 64-bit-address code (Origin, Octane kernel
windows) breaks that assumption, and nothing here measures it.

## 3. One binary for both byte orders

**No for one code binary; yes for one source and one image.**

- *Instruction encoding.* A MIPS instruction is a 32-bit word stored in memory. A CPU of the other order reads the same four bytes
  as a different word: `jr ra` (`0x03e00008`, bytes 03 e0 00 08) read the other way is `0x0800e003`, a `j`. The flash is read the
  same either way, so code cannot be stored once and run natively by both, apart from a few hand-built words such as the start-up
  block ([dual-boot-image](../designs/dual-boot-image.md): "reads the same flash bytes as different instructions"; `test_spike.py`
  checks the `jr ra` case).
- *Data in memory.* Every load and store of a word or doubleword, every byte access to a word table and every device word differs by
  order. The O2 little-endian build handles this with accessors that reverse each word; that costs code size, measured here as 13.9
  percent for the tier 1 and 2 output of 744 routines (441,264 to 502,772 bytes), against 13.6 percent recorded for the real
  build in [dual-boot-image](../designs/dual-boot-image.md). Tier 0 costs 36 percent. Sharing one copy would make the
  big-endian side swap too, which changes its instruction stream from stock.
- *No run-time switch in the hardware.* The order is a reset strap or mode word: R5000 reads a mode stream at reset and
  `Config.BE` is read-only; R10000 latches `MemEnd` from the serial ROM at cold reset; the Indy path rewrites the EEPROM and
  restarts ([o2-little-endian](../designs/o2-little-endian.md), table of CPUs; chips `software/firmware/byte-order.md`).
  `Status.RE` reverses byte order in user mode only (NEC VR-series manual U10278EJ4V0UM p. 221, as cited in
  [dual-boot-image](../designs/dual-boot-image.md)), and firmware runs in kernel mode. A soft reset keeps the old order.
- *Compiler.* LLVM fixes endianness per module through the data layout (`E` or `e`; LangRef, "Data Layout"). Our target files
  differ in `data-layout` (`E-...` and `e-...`), `llvm-target` (`mips-unknown-none`, `mipsel-unknown-none`) and `target-endian`
  (`ip32/targets/mips-r5000-none.json`, `mipsel-r5000-none.json`). One rustc invocation emits one order. `asm!` on MIPS still
  needs nightly `#![feature(asm_experimental_arch)]`: without it the spike's build failed with E0658.

What does work, and exists: one source (the accessors are the identity on big-endian), two builds, one flash holding both with a
dispatcher on `Config.BE` (the Indy's one image, passed to the NT desktop on the little-endian half on 2026-12-18 per
[dual-boot-image](../designs/dual-boot-image.md)). Whether "one image" in the plan means that or a run-time-switchable binary is
unsettled in the plan; this answer says only the first is possible.

Not checked: the NEC page number and the R5000 mode-stream statement were taken from the repository's own cited notes, not
re-read from the manuals; no hardware was touched.

## 4. Work per family

Counts only, from questions 1 to 3. "Raw" means SGI's bytes still in the image; "copy" means SGI's instruction sequences written
back as `naked_asm!`. Raw counts for Octane, IP27 and IP35 are inferred from the number of exported function names in the Rust
source, not checked against a built image. The tier 1 and 2 tool was run on the O2 and the Indy only.

| | O2 (IP32) | Indy (IP22/IP24) | Octane (IP30) | Origin 200/2000 (IP27) | Origin 300/Fuel/Tezro (IP35) |
|---|---|---|---|---|---|
| Functions (stock map) | 1,275 | 1,277 | 1,766 | 1,335 prom, 1,806 base I/O monitor | 1,488 prom, 3,110 base I/O monitor |
| Code bytes | 297,548 | 304,128 | 501,788 | 489,104 + 521,184 | 572,336 + 943,672 |
| Rebuilt (exported names) | 91 of 91 modules | 520 | about 345 | about 1,323 + 781 | about 1,374 + 3,110 |
| of which Rust | all | 59 | about 51 | about 927 + 119 | about 807 + 0 |
| Copy (`naked_asm!`) | 3 items, 6 instr. | 462 items, 27,314 instr. | 294 items, 19,335 instr. | 396 items, 16,331 + 662 items, 70,765 | 567 items, 44,027 + 3,110 items, 235,918 |
| Raw | 0 | 757 (191,540 bytes) | about 1,420 | about 12 + 1,025 | about 114 + 0 |
| Packed SGI blob in the image | none | none | none | monitor gzip 344,599 bytes | monitor gzip 656,023 bytes |
| Allowed data in the image | 30,075 assets | 218,976 data area | not measured | strings 104,589, tables 51,512, pointers 26,524 | strings 173,564, tables 113,039, pointers 33,195 |
| Tool declines (measured) | n/a, already Rust | 570 routines | not run | not run | not run |

Work by kind, from the above:

- **O2.** Data as committed files (9 ranges); a layout file instead of an unpack of the stock image; a decision on the 1,696-byte
  microcode; a check of `sloader` and `post1`; 14 assembly items (3 `naked_asm!`, 11 `global_asm!`) to review. No translation, no readable-ification (the
  source is already idiomatic). The differential harness covers 10 of 1,275 routines.
- **Indy.** 1,218 routines to translate (757 raw and 461 copy). The tool takes 707 of 1,277 as readable-structure Rust (compiles,
  not run); 570 remain: 172 tool extensions, 297 frame objects and computed jumps, 100 function-boundary cases. Then naming and typing for everything. Extend the differential harness beyond ten routines, which
  has no Indy scenarios yet. The data area is allowed.
- **Octane.** About 1,420 routines raw plus 294 copies; the tool has not been run on its code, and the R10000 code uses 64-bit
  values the tool does not type. Counts of declines are unknown.
- **Origin 200/2000.** Prom nearly all exported as Rust but 396 copy items and 327 `asm!` calls; the base I/O monitor has about 1,025
  raw routines and 662 copy items (70,765 instructions), and ships SGI's gzip stream, regenerated byte for byte by gzip 1.14 level
  6 per [dual-boot-image](../designs/dual-boot-image.md). 64-bit code throughout; every count here is a source count.
- **Origin 300/Fuel/Tezro.** Prom has 567 copy items (44,027 instructions) and 250 `asm!` calls; the base I/O monitor is 3,110 of
  3,110 functions as copy (235,918 instructions, 943,672 bytes), the single largest block of SGI instruction sequences in any family.

What the spike did not answer, in order of importance: how much of the Octane, Origin and Fuel code the tool takes (64-bit values
are the first test); how many of the 744 O2 routines the harness would pass if it covered them; whether the copy items'
`naked_asm!` are a faithful record of SGI's bytes in every family (the build checks it by byte equality, not re-measured here);
and the cost of function names that are wrong, since `chips` rates them inferred.
