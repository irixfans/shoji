# lift: SGI PROM routines to Rust

`lift.py` reads an SGI PROM image and the `chips` routine map for it, and writes each routine as Rust that builds for a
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
| SGI images | `TESTBENCH`, the test bench directory (source a bench env file). `o2` is the unpacked 4.18 firmware segment, `indy` the 5.3 Rev B10 chip image, `ip27` and `ip35` the CPU PROM payloads |
| Routine map | `CHIPS_DIR`, a checkout of `chips`: `software/firmware/<family>/generated/<image>.code.json` gives routine boundaries, names and confidences |

Boundaries come from the map. A name with confidence 65 or more becomes the Rust function name (two routines claiming one
name each get their address appended). A lower-confidence name stays out of the code: the routine is `fn_<address>` and the
candidate is recorded in `names.sidecar.json`, keyed by that name. A map entry whose words mostly do not decode is reported as
`not code` and left out of the coverage counts.

## Run

```
tools/lift/lift.py IMAGE OUTDIR [--tier0] [--only ADDR,...] [--compile WORKDIR]
```

`--compile` wraps the output in a bin crate under WORKDIR and builds it for both byte orders in the toolchain container
(run it through `tools/bootslot/bootslot`). Python 3 standard library only.

## Output

```
OUTDIR/manifest.json        what was lifted and declined, with reasons, and the coverage
OUTDIR/names.sidecar.json   candidate names below the confidence threshold
OUTDIR/routines/NAME.rs     one module per lifted routine; routines/mod.rs lists them
OUTDIR/dispatch.rs, rt.rs, lib.rs   the call table, the runtime (register file, accessors, guest call) and the crate root
```

`manifest.json` (schema 1) is what other tools read. `routines` is a list; each item has `address` (hex string), `size`,
`insns`, `rust_name`, `chips_name`, `name_confidence` and `status`: `lifted`, `instruction-level`, `declined` or `not code`.
A lifted routine also has `tier`, `lines`, `module` (path under OUTDIR) and `entry` (`h_<address>`, the function that takes the
register file `Regs`); a declined one has `reason`. `coverage` counts routines and instructions lifted and declines by reason.

## Checking

`check.py WORKDIR` lifts ten O2 routines of different kinds, builds them for both orders and runs SGI's own bytes and each
build on 229 synthetic scenarios under Unicorn (big-endian core for SGI and the big-endian build, little-endian core for the
other). It compares the return value, callee-saved registers, device accesses in order, stores outside the frame, calls into
stubbed callees and output buffers. `test_correctness.py` is the positive control: a build with one changed constant must be
reported. `test_lift.py` needs no SGI image (hand-assembled routines through `mipsasm.py`).

```
python3 -m unittest test_lift                              # no inputs needed; image tests skip without TESTBENCH and CHIPS_DIR
LIFT_WORK=DIR uv run --with unicorn --with pyelftools python3 -m unittest test_correctness
```

The spike that this grew from, and its measurements, are in `tools/spikes/sgi-free` and
[the gap report](../../docs/research/sgi-free-gap.md).
