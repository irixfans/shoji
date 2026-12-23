# sgi-free spike

This is a spike, not a product. It measures how far a tool alone gets from SGI's machine code to Rust, and what
that costs; the numbers and the reading are in [docs/research/sgi-free-gap.md](../../../docs/research/sgi-free-gap.md).
Nothing here is built into an image, and nothing in `ip*/` or `tools/pack/` imports it.

| File | What it does |
|---|---|
| `lift.py`, `rt/rt.rs`, `mk_trampoline.py` | Tier 0: one Rust statement group per instruction, a `Regs` struct, delay slots folded, the routine as `loop { match pc }`. Memory goes through accessors that fix the guest's byte order, so one text builds for both orders |
| `restructure.py` | Tiers 1 and 2: registers to locals, stack frame recovery, folding, dead code removal, call arguments, structured control flow. Declines (raises `Unsup`) what it cannot place |
| `hand/` | Three routines restructured by hand from the tool's output |
| `harness.py`, `scenarios.py`, `run_spike.py` | Differential run under Unicorn: SGI's bytes against a big- and a little-endian build, 229 scenarios over ten routines |
| `survey.py`, `survey_t1.py`, `build_all.py`, `build_all_t1.py` | Whole-image counts and compile checks (O2 firmware, Indy 5.3 Rev B10) |
| `inventory.py` | What each family's build takes from SGI's image, counted from the source |
| `test_spike.py` | Tests, including the positive control (a deliberately wrong build must be reported) |

Inputs are not in the repository: set `SHOJI_BENCH` to the directory with the unpacked stock O2 4.18 image
(`ip32/prom-unpack/segments/`) and the Indy 5.3 Rev B10 dump (`ip24/ip24prom-5.3revB10.bin`), and `CHIPS_DIR` to a checkout
of the `chips` repository. Builds run in the toolchain container (`tools/toolchain/ctr`) in a scratch directory you pass
as `WORKDIR`. Tools are `uv run --script` files.

```
tools/spikes/sgi-free/run_spike.py WORKDIR --tier t0|t1|h     # lift, build both orders, run all scenarios
tools/spikes/sgi-free/survey_t1.py                            # how many routines the restructurer takes whole
SPIKE_WORK=WORKDIR tools/spikes/sgi-free/test_spike.py
```
