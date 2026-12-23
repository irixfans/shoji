# recomp: SGI PROM routines to Rust

The PROM rebuild is moving to a decompile-to-Rust pipeline built on general tools: Ghidra, the IRIX m2c fork, c2rust, a
syn-based rewrite engine and a per-routine checker on Unicorn. The design is sgi-retools docs/designs/prom-recomp-pipeline.md.
tools/recomp's instruction-level translator isn't used for new work or extended. It's kept only because the tech-preview
little-endian PROMs come from it, and it's retired once the pipeline builds a passing image. shoji keeps the pipeline's
PROM-specific parts: the rewrite rules, the runtime primitives, the generated crates and the image packer. Those live in [recomp/](../../recomp/README.md).

`recomp.py` reads an SGI PROM image and the `chips` routine map for it, and writes each routine as Rust that builds for a
big-endian and a little-endian CPU. It is a repeatable tool for whole images, not a per-routine process. Output goes to a
generated directory; nothing here writes into the hand-written PROM crates, and no SGI bytes are committed.

Two forms come out. The structured form (tiers 1 and 2) is Rust over locals with `if`, `while` and `loop`: stack frames,
saved registers and dead temporaries are gone, call arguments come from the callee's own code. The instruction-level form
(tier 0, `--tier0`, o32 images) is one Rust statement group per instruction for the routines the structurer declines. Words
in guest memory are big endian whatever the CPU's order, so every load and store goes through accessors in `rt/rt.rs` that
reverse a word on a little-endian build.

## Inputs

| Input | How |
|---|---|
| SGI images | `SHOJI_BENCH`, the test bench directory (source a bench env file). `o2` is the unpacked 4.18 firmware segment, `indy` the 5.3 Rev B10 chip image, `ip27` and `ip35` the CPU PROM payloads |
| Routine map | `CHIPS_DIR`, a checkout of `chips`: `software/firmware/<family>/generated/<image>.code.json` gives routine boundaries, names and confidences |

Boundaries come from the map. A name with confidence 65 or more becomes the Rust function name (two routines claiming one
name each get their address appended). A lower-confidence name stays out of the code: the routine is `fn_<address>` and the
candidate is recorded in `names.sidecar.json`, keyed by that name. A map entry whose words mostly do not decode, or are text, is reported as `not code`, and so is one that nothing but data calls and
that is a shared epilogue (a neighbour's branch target) or whose flow leaves the image: all are left out of the coverage counts.

## Run

```
tools/recomp/recomp.py IMAGE OUTDIR [--tier0] [--only ADDR,...] [--no-dispatch] [--compile WORKDIR]
```

`--compile` wraps the output in a bin crate under WORKDIR and builds it for both byte orders in the toolchain container
(run it through `tools/bootslot/bootslot`). `--no-dispatch` sends every call to the guest's bytes instead of a lifted callee,
which is what a harness that stubs the callees needs (below). A routine that takes more than 30 CPU seconds is declined as a timeout and says so. Python 3 standard library only.

## What it lifts

| Feature | How it comes out |
|---|---|
| multiply, divide | `hi` and `lo` as locals |
| privileged operations | `mfc0`, `mtc0`, `cache`, `tlb*`, `sync`, `syscall`, `break` stay as small `asm!` calls in `rt/rt.rs` |
| 64-bit values, MIPS III and IV | `u64` locals where a value is wider than a word; n64 images (`ip27`, `ip35`) use 64-bit words and a0-a7 |
| unaligned access | `lwl`, `lwr`, `ldl`, `ldr` and the stores, as the pair they come in when the pair is adjacent, else as helpers |
| calls | arguments come from the callee's own reads; a routine's own arguments passed on are parameters; `jalr` is a call through the register |
| inputs | a register read before any path writes it (gp, v0 when only some paths set it, a callee-saved register or a temporary the caller set) is an input read from the register file; `hi`, `lo` and `sp` are not |
| control across the map's boundaries | a branch into a neighbour's tail is followed and its instructions copied (`borrowed_insns`); a `j` to another routine is a tail call (`tail_calls`) |
| switch tables | `sll idx,2; lui; addu; lw; jr` with the table read from the image: a tree of comparisons (`jump_tables`) |
| floating point | one global register array in `rt.rs` (the PROMs park values in them across routines): moves, loads, stores, `add` `sub` `mul` `div` `abs` `mov` `neg`, compares feeding `bc1t`/`bc1f`, conversions and `cfc1`/`ctc1` of register 31. An o32 double is an even/odd pair, an n64 one a register. The control register is the machine's own, so rounding, flags and enabled exceptions are the hardware's (`fp.py`) |
| frame objects | a frame whose address is taken, or that is read as bytes, lives in guest memory below `g.r[29]`; callees get it as their `sp`; a callee that reads stack arguments finds them there |
| computed jumps | a `jr` whose target is a constant, a copy of `ra`, or a table is resolved (`jumps.py`); one through a code pointer from outside the routine (an input, a floating-point-register hook, a loaded pointer) is a tail call through it |
| what a call reads and writes | after a call only the registers the callee and its callees write are lost (an epilogue's reload of a saved register is not a write); a register a callee reads that is not an argument is stored into the register file before the call (`rfset`), and the callee-saved ones put back after it |
| `ll`, `sc`, `lld`, `scd` | helpers in `rt.rs` that keep the link address and value and compare-and-swap on the store |
| irreducible control flow | a loop over a block number (`pc`) with a tree of comparisons at its top; the locals are initialised for rustc |
| `bal .+8` | a program-counter read: ra was copied away before it and is put back after it, so the register-numbered accessors (`jr` into a run of `jr ra; mfc0 v0, N` pairs) become a switch on the register number |
| traps | `teq` and the other conditional traps test in Rust and execute the real instruction to trap; `add`, `addi`, `sub`, `dadd`, `daddi` and `dsub` wrap, and on signed overflow execute the real instruction, so they trap as SGI's code does |
| `sp` outside a prologue and epilogue | the routine is lifted again with no frame: `sp` is a value in the register file; declined when it also returns through a return address it read from a frame it did not set up |

Not done, each declined with its reason in the manifest: a `bal` that is not a plain call or a program-counter read, a routine
that returns to a code pointer it was given (`jalr` with a link register other than `ra`, `jr` through a register the routine
never set up), a `jr` that is a table nothing bounds or goes to a register set in another routine (the reset vectors),
square root and `cfc1` from register 0, a routine that tests the floating-point status flags (`cfc1` then `andi` with a flag or
cause bit), a 64-bit address (`xkphys`) in a 32-bit build, which the build's 32-bit pointers cannot reach, a read after a call of a register the call clobbers, and a read of a register no path
wrote that is not one the routine's callers could set (`hi`, `lo`, `sp`).
Floating-point conversions to a float round to nearest, and conversions to an integer neither set the inexact or invalid flags
nor trap; the lifted build is compiled with one register per double, so a host that runs it needs `Status.FR` set while SGI's
o32 code runs with it clear.

## Coverage

Routines lifted, by image (`recomp.py IMAGE OUT --no-dispatch`; not-code entries are left out of the counts: O2 3, Indy 7, IP27 16, IP35 37, each text, a table or an epilogue the map lists that no real code calls):

| Image | Lifted | Declined, with the reasons |
|---|---|---|
| O2 | 1,264 of 1,272 (99.4%) | 8: computed jump 3, `bal` into the middle of a neighbouring routine 2, read after a call clobbered it 2, tests the status flags 1 |
| Indy | 1,178 of 1,190 (99.0%) | 12: computed jump 3, reads never written 2, `jalr` with another link register 2, a 64-bit (`xkphys`) address in a 32-bit build 2, read after a call clobbered it 1, `cop1` format 1, tests the status flags 1 |
| IP27 | 1,504 of 1,513 (99.4%) | 9: computed jump 5, reads never written 2, implementation register 1, read after a call clobbered it 1 |
| IP35 | 1,517 of 1,532 (99.0%) | 15: computed jump 7, reads never written 2, read after a call clobbered it 2, runs off the image 2, implementation register 1, `jalr` 1 |

## No SGI code in a build

A lifted build never runs SGI's bytes. A routine that calls itself calls its own lifted function (`callh`), in a `--no-dispatch`
build too. Every other call goes to lifted code through the dispatch, and a call to anything recomp did not lift goes to the
embedder's `guest_call_raw`; the manifest's `coverage.external_calls` lists those targets. Three checks hold this:

- `recomp.py` runs `sgifree.py` over what it wrote and fails on a data directive in an asm string, an image word handed to the
  unsupported-instruction stop, or three consecutive image words written out as literals;
- the harness (`harness.py`, and scengen's `machine.py`) fails a run of a lifted build that fetches an instruction from SGI's image
  other than as the target of a call-out the scenario stubs (end `sgi-fetch`);
- `autocheck.py` reports such a run as `SGI-FETCH` and exits non-zero.

## Output

```
OUTDIR/manifest.json        what was lifted and declined, with reasons, and the coverage
OUTDIR/names.sidecar.json   candidate names below the confidence threshold
OUTDIR/routines/NAME.rs     one module per lifted routine; routines/mod.rs lists them
OUTDIR/dispatch.rs, rt.rs, lib.rs   the call table, the runtime (register file, accessors, guest call) and the crate root
```

`manifest.json` (schema 1) is what other tools read. `routines` is a list; each item has `address` (hex string), `size`,
`insns`, `rust_name`, `chips_name`, `name_confidence` and `status`: `lifted`, `instruction-level`, `declined` or `not code`.
A lifted routine also has `tier`, `lines`, `module` (path under OUTDIR), `entry` (`h_<address>`, the function that takes the
register file `Regs`), `args` (the parameters it takes) and `returns_value` (false when v0 is never set), and where they apply
`borrowed_insns`, `tail_calls` and `jump_tables`; a declined one has `reason`. `coverage` counts routines and instructions
lifted and declines by reason. A scenario tool needs only `address`, `status`, `args` and `returns_value`.

## Checking

Three checks, none of which proves a routine equal to SGI's; each finds routines that differ.

- `autocheck.py WORKDIR [--image o2] [--addr A,..] [--seeds K]` lifts the selected routines, builds them for both orders and
  runs SGI's own bytes and each build under Unicorn (big-endian core for SGI and the big-endian build, little-endian core for the
  other) on seeded inputs: small values, bit patterns and pointers into a buffer. Every callee is stubbed on both sides. It
  compares the return value, callee-saved registers, device accesses in order, calls with the arguments the callee reads, and
  stores outside the frame. A scenario where SGI's own run traps is compared up to the trap, and the lifted build must trap too; one that never ends, or ends in a return to an address the scenario made up, is skipped. The stubs return both v0 and v1. The harness runs the O2 only; the
  n64 images are checked by building them, not by running them. `--mutate OLD=NEW` changes the output text before the build:
  the positive control.
- `check.py WORKDIR` does the same for the ten O2 routines the spike checked, on 229 scenarios.
- The generated scenarios in `tools/scengen` (738 O2 routines, a development and a held-out set) run against a `--no-dispatch`
  build: `recomp.py o2 OUT --no-dispatch --compile WORK`, then `tools/scengen/scengen check ELF_BE ELF_LE --set both` with the two
  ELFs `--compile` printed.

Differences autocheck reported on the O2 at 4 seeds, none of them a wrong lift as far as the traces show (a rerun is pending):
`prcfgdata`, `prcomponent`, `cpu_hardreset`, `0x81022ddc` and `resetClock` call a variadic routine whose spill reads argument registers
the caller never set, which SGI's run leaves as the stubs found them and the build passes as zero or its own argument;
`0x8104100c` returns `ra` and `setjmp` stores it and `sp`, which differ between SGI's run and a build with no real return address.

`test_recomp.py` needs no SGI image (hand-assembled routines through `mipsasm.py`); `test_correctness.py` assembles routines for
the instructions the O2 image rarely uses and runs them through the same harness, with a positive control for each check.

```
python3 -m unittest test_recomp                              # no inputs needed; image tests skip without SHOJI_BENCH and CHIPS_DIR
RECOMP_WORK=DIR uv run --with unicorn --with pyelftools python3 -m unittest test_correctness
```

The spike that this grew from, and its measurements, are in `tools/spikes/sgi-free` and
[the gap report](../../docs/research/sgi-free-gap.md).
