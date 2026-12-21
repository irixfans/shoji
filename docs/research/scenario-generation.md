# Generated scenarios for lifted routines: what they cover and what they miss

Measured 2026-12-20 on the O2 4.18 firmware segment. The tool is [tools/scengen](../../tools/scengen/README.md), the scenarios it
wrote are in `tools/scengen/data/ip32fw-4.18/`, and [promdiff](../../tools/promdiff/README.md) runs them (`--generated`).
The problem it answers is in [the gap measurements](sgi-free-gap.md), question 2: the spike lifter takes 744 O2 routines, and
only ten had a differential scenario, so a lifted routine could not be accepted.

## What was built

For each of the 744 routines the spike lifter's restructurer is asked to take, scengen runs SGI's bytes in Unicorn and keeps
inputs that reach a new instruction or a new branch outcome. It writes one JSON file per routine: a development set (to tune
against) and a held-out set (from an independent fuzzing run with a different seed, sharing no input with the development set,
for the final accept), each scenario an input and what SGI's routine did with it. Callees are stubs named from the chips routine
map; device reads are scripted by read order and recorded; stores outside the frame, calls with the arguments the callee reads, and
device accesses are the expected events. See the README for the mechanics.

## Coverage of SGI's routines

744 routines, 4,375 development and 2,979 held-out scenarios; generated in 247 s with six workers on a host at load 125.
Replaying every committed scenario on SGI's bytes reproduces its recorded outcome (0 of 7,354 differ).

| | 100% | 90-99% | 75-89% | 50-74% | under 50% | none |
|---|---|---|---|---|---|---|
| instructions, development | 514 | 99 | 54 | 46 | 21 | 10 |
| instructions, held-out | 480 | 82 | 64 | 65 | 43 | 10 |
| branch outcomes, development | 507 | 38 | 79 | 72 | 38 | 10 |
| branch outcomes, held-out | 466 | 26 | 93 | 81 | 68 | 10 |

Overall the development set reaches 22,717 of 26,120 instructions (87.0%) and 3,424 of 4,474 branch outcomes (76.5%); the
held-out set 21,603 and 3,094. 507 routines (68%) have every branch outcome in the development set; 468 of them have every
instruction too, and 39 keep some code no input reaches (dead code or a path that needs a state the generator did not build).

The 237 routines below full branch coverage, by the likely reason:

| reason | routines |
|---|---|
| a routine that calls: the missing paths depend on what a callee does | 160 |
| a routine that touches devices: the missing paths depend on a device protocol | 40 |
| no clean input found (every try faulted or ran away) | 10 |
| nothing identified: no calls, no devices, branches still missing | 27 |

The first two are the routines that need manual stubs: scripted return values and read words reach many paths, but a callee that
changes memory the routine then inspects, or a device that answers by state, is not modelled (stubs return values only). The ten
without a clean input read firmware data or low memory the generator has no value for, or run past the instruction budget.

## Path enumeration with angr

angr 10.0.9 installs with `uv run --with angr` and supports MIPS32 big-endian (`archinfo.ArchMIPS32(Endness.BE)`). Run for 20 s
per routine over the 173 routines of up to 400 instructions that fall short of full branch coverage, it produced inputs that
the fuzzing loop could keep for one routine: one scenario kept in 173 routines, which added 2 instructions and 1 branch outcome.
The remaining misses in the routines looked at (a handful, not all 173) depend on what callees and devices do, which neither technique
models; why angr found so little elsewhere was not investigated. The committed data is fuzzing only (deterministic, a few minutes). angr
stays an option of `gen`.

## Checking the spike lifter's output

The restructurer takes 738 of the 744 routines whole (the rest it declines). Its output was built unchanged for both byte orders
in the toolchain container, with every callee replaced by the same stub as on SGI's side, and run on a little- and a big-endian
core.

| set | routines | pass | fail |
|---|---|---|---|
| development, big-endian | 734 | 709 | 25 |
| development, little-endian | 734 | 709 | 25 |
| held-out, big-endian | 733 | 709 | 24 |
| held-out, little-endian | 733 | 709 | 24 |

Both sets together: 711 of 738 routines pass, and 27 fail in the same scenarios on both byte orders. If `v0` is not compared
(`--ignore-v0`), 721 pass and 17 fail. The failures were read, not tallied only:

- 10 routines return a value in `v0` that the lifted version does not: SGI's routine leaves a value there as a side effect and
  the lifter treats the routine as returning nothing. Whether any caller reads it is not known.
- About 11 routines pass an incoming argument register through to a callee unchanged (the routine does not read it itself); the
  lifted routine passes a stale value in that register. This is a real difference in what the callee sees, or would see.
- `GetRelativeTime` (81003360) stores a 5-byte unaligned value at a different place, and `_ip_input` and a few others differ in
  stored words or in a call; these were not traced further.

### Positive control

One change was made in the body of each of 677 lifted routines (a flipped comparison, an add turned into a subtract, an operator
swapped, a constant changed by one). Of those, 641 are routines that pass their scenarios unchanged; the scenarios caught 589
(92%): 576 by the development set and 543 by the held-out set. 52 changes pass both sets. The survivors are mostly `wrapping_add`
turned into `wrapping_sub` (22) and flipped comparisons; whether each is an equivalent change, or hides in code the inputs never
reach, was not examined one by one. The 36 changed routines that already fail unchanged are not counted.

## Cross-check with promdiff

`tools/promdiff/generated.py` hands each input to promdiff's own run of SGI's routine. Over a sample of 363 scenarios (every 20th
routine's file, an earlier generation) promdiff's run returned what scengen recorded in 358; the other 5 are in two routines, one
recursive (promdiff cannot stub the routine under test; those scenarios are now left out) and one that stores through a pointer into
the firmware image. `test_generated.py` holds the match at 97% on a sample.

Run against the landing build's rebuilt firmware (`run.py --machine ip32fw --generated`), the development set's 4,346 convertible
scenarios gave 209 passes, 882 divergences and 3,255 skips (routines the rebuild keeps as SGI's bytes, so SGI runs alone).
The divergences were not triaged. The most common are "did not return within the instruction budget" (156), a callee-saved
register changed (55) and wrong return values; some are real rebuild differences and some are globals that sit elsewhere in
the rebuild, which a scenario cannot place on both sides.

## What is not automated yet

- The Indy PROM: the 707 routines the lifter takes there have no scenarios; the tool's image, routine map and ABI
  assumptions are written for the O2's 4.18 firmware segment (MIPS32 big-endian, run from RAM at 0x81000000).
- Stubs return values only. A callee that writes to memory the routine reads back, or a device that changes state, is not
  modelled, which is most of the 200 routines below full branch coverage. Writing those stubs is still by hand.
- Device reads are scripted by read order, not by address and state, so a polling loop is shortened, not exercised.
- The held-out set shares the generator with the development set. A rebuild fitted to the development set generalises to it by
  design, but the two sets are not independent of the tool's blind spots.
- `v0` is compared only when SGI's routine set it. Whether a caller needs it needs the callers.
- The lifted-build check and the positive control need the toolchain container, so they are not in the landing build; the
  tool's own tests and the promdiff conversion tests are.
- The 27 failing routines are findings for the lifter, not yet fixed or explained one by one.
- The generated data is 50 MB uncompressed (about 10 MB compressed): 60 routines whose stores write whole buffers take 31 MB of it.
