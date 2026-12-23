# scengen: generated scenarios for the PROM differential checks

`tools/promdiff` runs SGI's routine and a rebuilt one on the same input and compares what they do. Its scenarios were written by
hand, a handful of routines at a time. scengen writes them by machine, for every routine `tools/recomp` lifts, and keeps what a
rebuilt routine is held to: the recorded outcome of SGI's own routine on each input.

Images: `o2` (the O2's 4.18 firmware segment, o32), `indy` (the IP22/IP24 PROM, o32), `ip27` and `ip35` (the Origin and Onyx 3000
PROMs, n64). `routines-IMAGE.txt` lists the routines recomp lifts (`scengen routines IMAGE MANIFEST` rewrites it from a
`manifest.json`).

## What is committed

Not the scenarios. A generated set is a function of the image, the generator and a seed, so the repository keeps, per image:

- `images/IMAGE.json`, the image's description: ABI (o32 or n64), byte order, where it sits and runs, its gp, which ranges are code,
  the RAM its statics use, the device space, and every routine (address, size, name) with chips' confidence and grade. It is made
  by `scengen describe IMAGE` from chips' generated `*.prom.json` and `*.code.json` (`--chips DIR`, a checkout of `chips`, at
  `software/firmware/<family>/generated/`) and the image file on the test bench; nothing in it is the image's code.
- `data/IMAGE.json`, the index: the generation parameters (seed, caps, execution budgets), the image's hash and the chips commit,
  and for each routine a 12-hex-digit hash of every scenario (its input and SGI's recorded outcome). The hashes are the compact
  expected results.

`scengen expand IMAGE` regenerates the scenario files into `out/IMAGE/` (ignored by git) and compares each scenario's hash with
the index, so a set that came out different is refused. `scengen verify IMAGE` is the same check without keeping the files. The
generator uses its own random number generator (`rng.py`, SplitMix64) and no clock, so a set is the same on any Python and for any
number of workers. Unicorn is pinned (`unicorn==2.1.4`). Bump `store.VERSION` with any change that changes what the generator
writes, and regenerate the indexes with `scengen gen IMAGE --index`.

## What a scenario file is

`out/IMAGE/<address>.json`, one per routine: the routine, the callees that are stubbed, and a list of scenarios in two sets.

- `dev` is for tuning a rebuild against. `held` comes from an independent fuzzing run, shares no input with `dev`, and is looked at
  only for the final accept.
- A scenario is an *input* (the argument registers, the bytes of the scratch arena and of the image's own data the routine read,
  the words each device read returns, what each stubbed callee returns on its n-th call) and the *outcome* of SGI's routine on it:
  end state, `v0` when the routine set it, the callee-saved registers it left changed, and the ordered events: device reads and
  writes, each call with the argument registers its callee reads, 32 bytes behind each call argument that points into the frame or
  the arena (event `P`), and each store outside the routine's own frame.
  A run that ends in a trap instruction (`teq` and the other conditional traps, a trapping add that overflows, `break`) is a recorded
  outcome with end `trap`: a rebuild must trap at the same place, and only the events before the trap are compared, since its
  registers are its own locals there.
- Device reads are scripted two ways: in order (the n-th read returns the n-th word), and by address and state (`devat`: what a
  read of an address returns once so many device writes have happened), so a status register that changes after a command write
  is modelled.
- Inputs are cut down to the bytes the run read, so a file is small and a diff of two generations reads.
- Nothing in a file is SGI's code. It holds values SGI's routine computed, which is test data derived from the image.

The outcome leaves out what a rebuild need not reproduce: `v0` of a routine that never set it, an argument register the routine
never set before a call (both hold whatever the caller left), and the words a prologue spills into a frame (`ra` and the
callee-saved registers), which a rebuild keeps in its own state. The memory behind a call argument is compared only where the
routine set that argument.

## How inputs are found

`scengen gen` runs SGI's bytes in Unicorn and keeps an input when it reaches an instruction or a branch outcome (taken, not taken)
nothing before it reached.

- The core is Unicorn's MIPS64 (VR5432). An o32 image runs in the compatibility segments. An n64 image is linked in xkseg
  (`0xC00000001FC00000`), which Unicorn reaches only through a TLB entry, so the harness runs a short program that writes it (16 MiB
  pages) on each new core. Arguments are `a0-a3` (o32) or `a0-a7` (n64, 64-bit registers and 64-bit stack slots).
- Mutations: random arguments and arena contents, byte and word edits, values from the routine's own constants, and
  input-to-state edits: each compare the run executed gives its two operands, and the input is edited so the other side is taken
  (this is what finds `a0 == 0x12345678`).
- Static hints: which arguments are pointers (the base of a load or store), which of the image's globals the routine reads through
  a built constant, and the callee list, from its own decoder (`mips.py`); the n64 images' gp-relative loads use the gp the image
  sets up.
- A load or store that faults is repaired by pointing the base register's source at the arena.
- A routine that reads or writes coprocessor state (TagLo, the TLB, the floating-point registers: `mfc0`, `mtc0`, `cache`, `tlb*`,
  `cop1`, `lwc1`) runs on a core that is thrown away after each run, so the state it leaves cannot reach its next run or the next
  routine. HI and LO are zeroed per run.
- Callees are stubs. Every routine of the image, every static `jal` target, and every target an indirect call (`jalr`) reaches is
  a stub that logs the arguments its callee reads (from a liveness pass over the callee, or the format string for the `printf`
  family) and returns scripted `v0`, `v1`. An indirect call to code no routine map lists is stubbed too, on first use.
- Selection: a greedy set cover over covered features, up to 24 development and 12 held-out inputs, topped up with plain random
  inputs to 6 and 4 so that a routine with one path still sees several values. Only runs that return are kept.
- `--angr SECONDS` (optional, see below) adds inputs for paths fuzzing missed. It supports the o2 image only.

The n64 images' hub registers sit in xkphys uncached space at physical addresses of 2^56 and up, which no stock Unicorn MIPS64 model
reaches (36 bits of physical address, and the 40-bit Loongson models cannot use them either), and their PROMs read coprocessor 0 registers
the VR5432 lacks. `ip27` and `ip35` therefore run on a patched Unicorn, built in the toolchain container by `unicorn/build` and selected
with `LIBUNICORN_PATH` (`unicorn/README.md` has the evidence and the patch); the harness refuses a stock one for them. The patched
build is a test tool: nothing it builds is shipped.

What the harness cannot run: a routine that never returns on any input within the instruction budget, and one whose first act is a jump into
the middle of a neighbouring routine, which the run treats as leaving the routine (`escape`).

## Commands

Run through uv; the script declares its dependencies (unicorn, pyelftools, rabbitizer). `SHOJI_BENCH` names the test bench (the
images are read from it; the files are the user's own and never committed).

```
tools/scengen/scengen --chips DIR describe IMAGE..     write images/IMAGE.json
tools/scengen/scengen routines IMAGE MANIFEST          write routines-IMAGE.txt from tools/recomp's manifest.json
tools/scengen/scengen -j N gen IMAGE [--only ADDR..] [--index] [--out DIR] [--seed S]
tools/scengen/scengen -j N expand IMAGE                make out/IMAGE from the committed seeds, checking the index
tools/scengen/scengen -j N verify IMAGE                regenerate and compare with the index, keeping nothing
tools/scengen/scengen report IMAGE [--data DIR]        replay the files on SGI's bytes: coverage and classification
tools/scengen/scengen check IMAGE ELF_BE ELF_LE        run a lifted build against the scenarios, both byte orders
tools/scengen/scengen control IMAGE RECOMP_OUT WORK      build recomp's output unchanged and with one change per routine, and run both
```

`-j`, `--chips` and `--bench` are global options and come before the subcommand. A routine's generation takes a few seconds to a
minute, so a whole image is hours of CPU: run it as a job (`tools/bootslot/bootslot`).

### Optional path enumeration

`gen --angr SECONDS` runs angr (MIPS32 big-endian, `archinfo.ArchMIPS32(Endness.BE)`) on the instructions the fuzzing runs left
uncovered and turns each solved path into an input, which the fuzzing loop then runs and keeps only if it returns and reaches
something new. It is not a dependency of anything the landing build runs:

```
uv run --script --with angr tools/scengen/scengen gen o2 --angr 15 ...
```

## Checking a rebuild

A routine that calls itself recurses for real on both sides (it is not stubbed for itself). On the lifted side a fetch from the
image's code is accepted only as the target of the call-out trampoline's `jalr`, where the stub answers; any other fetch is SGI's
bytes running, and the run ends `sgi-fetch` (class `sgi fetch`).

`check` compares more than the events and `v0`. When SGI's run set `v1` (the second word of a 64-bit result, which callers read), the
lifted run's `v1` must match it, and so must every floating-point register the routine wrote, at the width it wrote (an o32 double is
an even and odd pair). HI and LO are not compared: a lift keeps them in locals, and nothing downstream reads them. A run that traps
is not compared on state. `--extra N` (default 40) also runs N further inputs per routine, seeded from the routine's address so
they are the same on every run, on SGI's routine live and on the build, and `--no-state` turns the state comparison off. Failures are
reported by class (`v1` and `fp` are the added ones).

The input is the output of `tools/recomp` (read, never edited): `recomp.py IMAGE OUT --no-dispatch --compile WORK` builds a big- and a
little-endian ELF per image (`WORK/recomp-IMAGE/target-{be,le}/<target>/release/lifted`), and `scengen check IMAGE ELF_BE ELF_LE`
runs the scenarios on both. With `--no-dispatch` every callee is a call into the guest, where the harness's stub answers, as on
SGI's side. The routine list comes from the manifest's `address` and `status` (`scengen routines`), and the entries are the
`e_<address>` symbols. A routine that reads a coprocessor 0 register is not compared: Status.FR (clear for SGI's o32 core, set for a
compiled build and for n64) and Config.BE (the core's byte order) differ between the two runs by construction. `control` builds the lift output itself (`recompbuild.py` runs tools/recomp's `build`).

`control` is the positive control: it applies one text-level change to the body of each lifted routine (flip a comparison, swap an
add for a subtract, change a constant, change an operator) and counts how many the scenarios catch. `--triage N` then sorts the
survivors with N further random and mutated inputs each, run on SGI's routine and on the changed build: *gap* if one finds a
difference (the scenarios missed it), *equivalent* if none does and SGI's routine was fully covered by all the inputs run (every
instruction and every branch outcome), *unreached* if none does but some code was never reached. Equivalent is a statement about
the inputs run, not a proof.

## With promdiff

`tools/promdiff/generated.py` turns an o2 scenario into promdiff's `Scenario`:

```
tools/scengen/scengen -j 8 expand o2
python3 tools/promdiff/run.py --machine ip32fw PAYLOAD BUILD --generated [DIR] [--held-out]
```

runs the generated development set (or the held-out set) in place of the hand-written scenarios. promdiff runs SGI's routine itself
and compares it with the rebuild by its own rules; `test_generated.py` holds promdiff's run of SGI's routine to the recorded
result. Limits: a recursive routine is left out, and a routine that reaches the firmware image through a pointer disagrees a few
percent of the time (promdiff keeps its code apart from RAM).

## Tests

`python3 -m unittest test_scengen` (in the toolchain image, with unicorn): the decoder, the engine on hand-encoded routines (o32
and n64: calls, indirect calls, device reads by order and by state, faults, the delay-slot state a stopped run leaves, the budget,
what a callee is shown behind a pointer), a stand-in lifted build on the n64 core, coverage, selection, held-out separation,
the index and its checks, the worker pool's handling of a dead worker, and comparison rules. With `SHOJI_BENCH` set it also
regenerates a sample of each committed index. With `SCENGEN_WORK` and `SCENGEN_LIFT` (a lift output made with `--no-dispatch`)
it builds one lifted routine and checks that a changed copy fails.

## Not automated yet

See `docs/research/scenario-generation.md` for the numbers and the open items.
