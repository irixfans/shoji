# Generated scenarios for lifted routines: what they cover and what they miss

Measured 2026-12-21 on four images: the O2's 4.18 firmware segment (`o2`), the Indy's IP22/IP24 PROM (`indy`), and the Origin 200/2000
(`ip27`) and Origin 3000 (`ip35`) PROMs. The tool is [tools/scengen](../../tools/scengen/README.md). It checks the output of
[tools/recomp](../../tools/recomp/README.md) as of recomp's floating-point and trap changes, run on a big- and a little-endian core,
and [promdiff](../../tools/promdiff/README.md) runs the O2's scenarios (`--generated`). The problem it answers is in
[the gap measurements](sgi-free-gap.md), question 2: a lifted routine cannot be accepted until a differential scenario exists for it.

## What was built

For each routine recomp lifts (O2 1,259, Indy 1,175, IP27 1,492, IP35 1,504), scengen runs SGI's bytes in Unicorn and keeps
inputs that reach a new instruction or a new branch outcome. A routine gets a development set (to tune against) and a held-out set
(from an independent fuzzing run with a different seed, sharing no input with the development set, for the final accept); a scenario
is an input and what SGI's routine did with it. Callees are stubs named from the chips routine map and return both `v0` and `v1`;
device reads are scripted; stores outside the frame, calls with the arguments the callee reads, and device accesses are the expected
events.

Since the O2-only version of this tool:

- **Any image.** A description per image (`images/IMAGE.json`) holds the ABI (o32 or n64), byte order, load and run addresses, gp,
  the code ranges, the RAM the statics use, the device space and every routine, from chips' generated `*.prom.json` and
  `*.code.json`. The device address ranges are a table in `image.py`, not read from chips. The Indy is o32 and runs from its PROM
  window. IP27 and IP35 are n64: 64-bit registers, `a0-a7`, 64-bit stack slots, linked in xkseg, which Unicorn reaches only
  through a TLB entry the harness writes by running a short program.
- **Seeds and hashes, not scenarios.** The repository holds one index per image: the generation parameters and a 12-hex hash of
  every scenario. `scengen expand` regenerates the files and refuses a set whose hashes differ.
- **Indirect calls.** A `jalr` through a function pointer loaded from a table is stubbed on first use, even when no routine map
  lists the target.
- **Device reads by address and state.** A read of an address can return different values once so many device writes have happened.
- **Memory the routine writes behind a pointer it passes.** A call event carries 32 bytes behind each argument that points into the
  arena or the frame, so a store that only the callee would read is compared.
- **Traps.** A run that ends in a trap instruction (`teq` and the other conditional traps, a trapping add that overflows) is a
  recorded outcome; a rebuild must trap there, and only the events before the trap are compared.
- **Floating point and coprocessor 0.** Status.FR is clear for SGI's o32 code and set for the compiled build and for n64, as
  tools/recomp's own check does. A routine that reads a coprocessor 0 register is not compared: Status.FR and Config.BE differ between
  the two runs by construction (before this, one to six routines per image failed only on the little-endian core; every one of the
  o2, indy and ip27 ones reads Config).
- **Core state.** Routines that touch coprocessor state (TagLo, the TLB, the floating-point registers) run on a core thrown away
  after each run. Their leftovers used to reach the next routine on the same worker and change what it generated: an Indy routine
  and an IP27 routine produced different scenarios depending on which worker ran them.
- **Stack.** A routine may read its caller's stack arguments up to 0x1100 above sp (n64 routines with many arguments read them
  well above it); that memory was unmapped.
- **Traps seen.** Scenarios that end in a trap exist for 15 o2 routines (71 scenarios), 11 indy (50), 3 ip27 (9) and 5 ip35 (7).

## Coverage of SGI's routines

Development set; the held-out set reaches 5 to 8% fewer instructions. "Full" is every branch outcome reached.

| | o2 | indy | ip27 | ip35 |
|---|---|---|---|---|
| routines lifted | 1,259 | 1,175 | 1,492 | 1,504 |
| routines with a scenario | 1,213 | 1,114 | 1,279 | 1,410 |
| development / held-out scenarios | 7,229 / 4,905 | 6,518 / 4,447 | 7,693 / 5,232 | 8,480 / 5,835 |
| instructions reached | 49,525 of 72,514 (68%) | 49,231 of 73,247 (67%) | 59,423 of 89,788 (66%) | 71,699 of 104,887 (68%) |
| branch outcomes reached | 6,880 of 11,962 (58%) | 6,601 of 11,918 (55%) | 7,845 of 14,150 (55%) | 8,912 of 15,932 (56%) |
| routines with every branch outcome | 703 | 616 | 794 | 863 |
| routines with no scenario | 46 | 61 | 213 | 94 |

The O2's coverage is lower than the 87% and 77% measured on the earlier 744-routine set because the set is now every routine the
lifter takes, including the large ones that call and poll devices. Replaying every committed scenario on SGI's bytes reproduces its
recorded outcome in all four images (0 differ).

Why a routine has no scenario: before the patched Unicorn (see Limits) IP27 had 388 and IP35 274, the larger share because the run
raised an exception at a hub register address (above the 36-bit physical range its MIPS64 models allow) or at a `dmfc0` of an
R10000 register the VR5432 model lacks. With it, 175 and 181 of them have scenarios. Of the 213 IP27 routines still without, a probe
of 20 random inputs each found 164 whose every run ends by jumping into the middle of a neighbouring routine (the harness treats
that as leaving the routine), the rest faulting on an unaligned or unmapped pointer. Of the 33 sampled before the change, 6 ended in an
indirect jump the harness does not follow.

## Checking recomp's output

The lifter's output (`recomp.py IMAGE OUT --no-dispatch --compile WORK`) built for both byte orders, every callee replaced by the
same stub as on SGI's side. Both sets together; routines that read coprocessor 0 are left out (30, 38, 62 and 67).

| | o2 | indy | ip27 | ip35 |
|---|---|---|---|---|
| routines compared | 1,188 | 1,084 | 1,232 | 1,366 |
| pass, big-endian | 1,188 | 1,079 | 1,223 | 1,354 |
| pass, little-endian | 1,188 | 1,079 | 1,223 | 1,354 |
| pass on both | 1,188 (100%) | 1,079 (99.5%) | 1,223 (99.3%) | 1,354 (99.1%) |
| fail | 0 | 3 (and 2 declined) | 9 | 12 |
| fail, the earlier run of this table | 10 | 17 | 69 | 87 |

Failing routines by class (a routine can be in several): indy: call args 2, event count 2, event order 2, store 1, v1 1, v0 1,
saved 1. ip27: event count 5, call args 3, event order 3, v1 2, call memory 2, end 1, v0 1, call target 1, device 1. ip35: event count
6, event order 5, call args 5, v1 4, call target 3, saved 2, v0 2, device 1. The two Indy routines counted as declined build 64-bit
(`xkphys`) addresses that a 32-bit build cannot reach; they used to run the lifted build on the wrong address.

The classes say where the two runs diverge, not why. The remaining failing routines are indy `bfc052f4`, `bfc06660` and `bfc37e7c`;
ip27 `c00000001fc04884`, `c00000001fc06220`, `c00000001fc0a6dc`, `c00000001fc13b7c`, `c00000001fc186b8`, `c00000001fc1a948`,
`c00000001fc1dffc`, `c00000001fc3ff10` and `c00000001fc58c3c`; and twelve on ip35 (the `c00000001fc0518c`, `c00000001fc064d8`,
`c00000001fc0d700`, `c00000001fc1a7c8`, `c00000001fc26f34`, `c00000001fc38a54`, `c00000001fc3ab28`, `c00000001fc3ca6c`,
`c00000001fc3ccb0`, `c00000001fc3cefc`, `c00000001fc649a0` and `c00000001fc698dc` routines). None was diagnosed beyond its class.

## Positive control

One change in the body of each lifted routine (a flipped comparison, an add turned into a subtract, an operator swapped, a constant
changed by one, never a shift amount), built and run on both byte orders. "Tested" is a changed routine that passes its scenarios
unchanged.

| | o2 | indy | ip27 | ip35 |
|---|---|---|---|---|
| changed / tested | 1,108 / 1,091 | 1,041 / 1,017 | 1,155 / 1,137 | 1,274 / 1,253 |
| caught by the scenarios | 875 (80.2%) | 795 (78.2%) | 847 (74.5%) | 929 (74.1%) |
| plus the further comparison of `v1` and floating-point registers | 882 (80.8%) | 800 (78.7%) | 881 (77.5%) | 975 (77.8%) |
| plus 40 further inputs per routine | 887 (81.3%) | 804 (79.1%) | 887 (78.0%) | 979 (78.1%) |
| before (only events and `v0`; either set) | 878 / 1,082 (81%) | 797 / 1,006 (79%) | 631 / 937 (67%) | 728 / 1,027 (71%) |

The two sets of figures are for different scenario sets (regenerated since) and different lifts, so the first row differs from the
old one for reasons beyond the check. The extra comparison is worth 34 and 46 catches on the 64-bit images and 12 and 9 on o2 and
indy, where `v1` and floating-point state are rarely what a change touches. The survivors below are from the earlier run, which
compared less; they were not triaged again.

Each survivor was run against 300 further inputs on SGI's routine and on the changed build:

| survivors | o2 | indy | ip27 | ip35 |
|---|---|---|---|---|
| gap: a further input shows a difference the scenarios missed | 57 | 43 | 29 | 33 |
| equivalent: none found, and SGI's routine fully covered | 45 | 41 | 109 | 104 |
| unreached: none found, and some of SGI's routine never ran | 102 | 125 | 168 | 162 |

"Equivalent" is a statement about the inputs run, not a proof. The gaps are real: the scenarios as selected (by coverage, with a few
plain random top-ups) do not distinguish an arithmetic change that a different value would. The unreached survivors are in code no
scenario reaches, which is the coverage gap above seen from the other side. The earlier O2 control caught 92% of 677 changes; the
tested set is now 1.7 times larger and includes the routines that call and poll devices. Whether the memory comparison (call-memory
events) caught survivors of the earlier control was not measured separately.

## What was verified about the tool itself

- Determinism: each index was generated with 16 workers and regenerated with 10 (o2 and indy also with 7), with 0 hashes differing
  in the end. Earlier regenerations differed: an Indy routine and an IP27 routine came out different depending on which worker ran
  them, traced to state an earlier routine left on the core (the TLB, floating-point registers); replacing the core after such a
  routine removed the differences. Widening the stack window changed 2 o2 and 5 indy routines, whose index entries were
  regenerated and then verified again.
- Positive control on each new image before trusting a pass: the unchanged build passes 95 to 99% of the compared routines, and the
  changed one fails most of them (above). The unit tests include a stand-in lifted build on the n64 core.
- The worker pool used to hang forever when a worker died, and could deadlock a forked worker; tasks are now handed out through a
  shared counter and a dead worker costs only its task.

## Limits

- The core is Unicorn's MIPS64 (VR5432). No stock MIPS64 model reaches the Origin hub register spaces (xkphys physical addresses of
  2^56 and up; every model's physical address is 36 bits, the 40-bit Loongson models cannot use theirs, and only the release 6
  models have the 48-bit extension, with the wrong instruction set) or has the coprocessor 0 registers the Origin and Onyx PROMs
  touch, so IP27 and IP35 run on a patched Unicorn (`tools/scengen/unicorn`): physical address width raised, and those registers
  as plain 64-bit latches, which is an approximation of the R10000's.
- A routine that reads coprocessor 0 is not compared (Status.FR, Config.BE).
- A run that divides by zero records an unpredictable HI and LO.
- Stubs return values only; a callee that writes memory the routine reads back, or a device that answers by state beyond what the
  scenario scripts, is not modelled. Most of the routines below full branch coverage call or touch devices.
- The held-out set shares the generator with the development set; the two are not independent of the tool's blind spots.
- `v0` is compared only when SGI's routine set it.
- Device address ranges and the harness's reserved memory are tables in `image.py`, not read from chips.
- The lifted-build check and the control need the toolchain container, so they are not in the landing build; the tool's own tests
  and the promdiff conversion tests are.
- Path enumeration with angr (`gen --angr`) supports the O2 only and added almost nothing when tried on the first 173 O2 routines
  (one scenario in 173).

## Cross-check with promdiff

`tools/promdiff/generated.py` hands each input to promdiff's own run of SGI's routine. Over a sample of 363 O2 scenarios from an
earlier generation, promdiff's run returned what scengen recorded in 358; the other 5 are in two routines, one recursive (promdiff
cannot stub the routine under test; those scenarios are left out) and one that stores through a pointer into the firmware image.
Against the landing build's rebuilt firmware (`run.py --machine ip32fw --generated`, also an earlier generation) 4,346 convertible
scenarios gave 209 passes, 882 divergences and 3,255 skips (routines the rebuild keeps as SGI's bytes). The divergences were not
triaged and the run was not repeated on the new sets.

## Data size

Before: 50,380,800 bytes in 744 JSON files under `tools/scengen/data/ip32fw-4.18/` (9.8 MB compressed), 31 MB of it from 60 routines.
After: 1,026,808 bytes of indexes for all four images (443 KB compressed), plus 266,125 bytes of image descriptions and 124,461 bytes of
routine lists; the scenarios (about 46,500 development and held-out scenarios) are regenerated by `scengen expand`. The old files
are removed from the tree and remain in git history; history was not rewritten.
