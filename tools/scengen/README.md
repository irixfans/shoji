# scengen: generated scenarios for the PROM differential checks

`tools/promdiff` runs SGI's routine and a rebuilt one on the same input and compares what they do. Its scenarios were written by
hand, a handful of routines at a time. scengen writes them by machine, for every routine the spike lifter
(`tools/spikes/sgi-free`) can take, and commits them next to this file so a rebuilt routine can be accepted without anyone writing
inputs.

Scope today: the O2's 4.18 firmware segment (744 routines in `routines-ip32fw.txt`). The Indy's PROM is not done.

## What a scenario file is

`data/ip32fw-4.18/<address>.json`, one per routine: the routine, the callees that are stubbed, and a list of scenarios in two sets.

- `dev` is for tuning a rebuild against. `held` comes from an independent fuzzing run, shares no input with `dev`, and is looked at
  only for the final accept.
- A scenario is an *input* (four arguments, the bytes of the scratch arena and of the firmware's own data the routine read, the
  words each device read returns in order, what each stubbed callee returns on its n-th call) and the *outcome* of SGI's routine on
  it: end state, `v0` when the routine set it, the callee-saved registers it left changed, and the ordered events (device reads and
  writes, each call with the argument registers its callee reads, each store outside the routine's own frame).
- Inputs are cut down to the bytes the run read, so a file is small and a diff of two generations reads.
- Nothing in a file is SGI's code. It holds values SGI's routine computed, which is test data derived from the image.

The outcome leaves out what a rebuild need not reproduce: `v0` of a routine that never set it, and an argument register the routine
never set before a call (both hold whatever the caller left).

## How inputs are found

`scengen gen` runs SGI's bytes in Unicorn (the O2's CPU, big-endian) and keeps an input when it reaches an instruction or a
branch outcome (taken, not taken) nothing before it reached.

- Mutations: random arguments and arena contents, byte and word edits, values from the routine's own constants, and
  input-to-state edits: each compare the run executed gives its two operands, and the input is edited so the other side is taken
  (this is what finds `a0 == 0x12345678`).
- Static hints: which arguments are pointers (the base of a load or store), which firmware globals the routine reads through a
  built constant, and the callee list, from its own decoder (`mips.py`).
- A load or store that faults is repaired by pointing the base register's source at the arena.
- Callees are stubbed. Every routine of the chips routine map, and every static `jal` target, is a stub that logs the arguments
  its callee reads (from a liveness pass over the callee, or the format string for the `printf` family) and returns scripted
  `v0`, `v1`. Device reads (any address in the two 128 MiB device windows) return the scripted words.
- Selection: a greedy set cover over covered features, up to 24 development and 12 held-out inputs, topped up with plain random
  inputs to 6 and 4 so that a routine with one path still sees several values. Only runs that return are committed.
- `--angr SECONDS` (optional, see below) adds inputs for paths fuzzing missed.

## Commands

Run through uv; the script declares its dependencies (unicorn, pyelftools, rabbitizer).

```
tools/scengen/scengen routines [--from-spike]        the routine list
tools/scengen/scengen gen [--only ADDR..] [--angr S] [-j N] [--out DIR]
tools/scengen/scengen report [--json]                replay the committed files on SGI's bytes: coverage and classification
tools/scengen/scengen check ELF_BE ELF_LE            run a lifted build against the committed scenarios on both byte orders
tools/scengen/scengen control WORK                   build the lifter's output unchanged and with one change per routine, and run both
```

`--bench` names the test bench (default `$TESTBENCH`, which is where `ip32.env` points; the firmware segment is
`ip32/prom-unpack/segments/firmware.bin`). The routine map is committed (`functions-ip32fw-4.18.txt`, from the chips
repository's `software/firmware/ip32/generated/ip32prom-4.18.image.code.json`); `scengen functions --chips DIR` regenerates it.
Generation is deterministic: the same seed and image give the same files.

### Optional path enumeration

`gen --angr SECONDS` runs angr (MIPS32 big-endian, `archinfo.ArchMIPS32(Endness.BE)`) on the instructions the fuzzing runs left
uncovered and turns each solved path into an input, which the fuzzing loop then runs and keeps only if it returns and reaches
something new. It is not a dependency of anything the landing build runs:

```
uv run --script --with angr tools/scengen/scengen gen --angr 15 ...
```

## Checking a rebuild

`scengen check` and `control` build with the toolchain container (they call `tools/spikes/sgi-free/build_lifted.py`).
`lifted.py` replaces the lifted build's native call dispatch with a call into the guest so that, as on SGI's side, every callee is
the harness's stub. The scenarios then run on the lifted build on a little- and a big-endian core.

`control` is the positive control: it applies one text-level change to the body of each lifted routine (flip a comparison, swap an
add for a subtract, change a constant, change an operator) and counts how many the scenarios catch. A change nothing observes
(dead code, a value no caller reads) survives; the survivors are listed.

## With promdiff

`tools/promdiff/generated.py` turns a scenario into promdiff's `Scenario`:

```
python3 tools/promdiff/run.py --machine ip32fw PAYLOAD BUILD --generated [DIR] [--held-out]
```

runs the generated development set (or the held-out set) in place of the hand-written scenarios. promdiff runs SGI's routine itself
and compares it with the rebuild by its own rules; `test_generated.py` holds promdiff's run of SGI's routine to the recorded
result. Limits: a recursive routine is left out, and a routine that reaches the firmware image through a pointer disagrees a few
percent of the time (promdiff keeps its code apart from RAM).

## Tests

`python3 -m unittest test_scengen` (in the toolchain image, with unicorn): the decoder, the engine on hand-encoded routines (calls,
device reads, faults, the delay-slot state a stopped run leaves, the budget), coverage, selection, held-out separation, file
round trip, and comparison rules. With `TESTBENCH` set it also replays a sample of the committed files and regenerates two. With
`SCENGEN_WORK` set (and the toolchain container) it builds one lifted routine and checks that a changed copy fails.

## Not automated yet

See `docs/research/scenario-generation.md` for the numbers and the open items.
