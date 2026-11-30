# IP27 PROM differential harness

Runs one function of SGI's IP27 CPU PROM and the rebuild's version of it on the same synthetic inputs and compares what
they do. `run.py --machine io6` does the same for the base I/O PROM monitor (`ip27/baseio`, scenarios in `scenarios_io6.py`): its image is
the monitor's ELF, which the harness runs at its load address's physical alias, and its stores to itself are RAM stores, not device writes. It covers the paths the stock boot never takes, which every work package's spec lists as unverified.

Both images run under Unicorn: the user's `ip27prom.bin` (promkit's `segments/`), and that payload with the rebuilt
ELF laid over it by `tools/pack/overlay.py`. Loads, stores, CP0 moves, cache ops and `sync` are answered from a Python
model, so both runs see the same scripted device reads, RAM and CP0. A run leaves a trace of device accesses and RAM
stores (address, width, value, order), calls into stubbed callees with their arguments, CP0 and cache requests, the
return value, callee-saved registers and declared output buffers. Stores below the entry sp are the stack-frame class:
not compared, because a rebuild's frame and call sites differ by design, but counted (`run.py` prints the total). A store at or above the entry sp is the caller's and is compared. Callees are stubs unless a scenario runs them for real.

| File | What |
|---|---|
| `harness.py` | the machine model, `Scenario`, `Stub`, comparison and the mutation check |
| `scenarios.py` | one or more scenarios per work package, each naming the unverified path it drives |
| `run.py` | `run.py PAYLOAD ELF [--only TEXT] [-v] [--events] [--mutate] [--report] [--cover]` |
| `test_harness.py` | engine tests on hand-encoded code, then every scenario and a mutation check against the user's files |

The scenario tests skip without `IP27PROM_PAYLOAD` and `IP27PROM_ELF`; the engine tests need only unicorn. In the toolchain
image, `IP27PROM_PAYLOAD=/path/ip27prom.bin tools/build check` runs the scenarios against the ELF the `ip27prom` step builds.

A scenario ends as:

- `pass`: the traces match. `identical`: they match and the rebuild's bytes equal SGI's (hand assembly), so only the scenario's
  reach is shown.
- `diverge`: a finding against the rebuild. `documented`: a divergence the scenario declares in `expect_divergence`; it
  turns `stale` once the divergence is fixed, so the declaration cannot outlive it.
- `skip`: the ELF leaves that function as SGI's bytes. The scenario still runs on SGI's bytes and must reach its path.
- `unreached`: SGI's run never produced a `reach` event, so the scenario does not drive the path it claims.

`--mutate` changes each immediate of the rebuilt function in turn and counts how many a scenario notices. `--report` adds the count per function over all the scenarios run, and `--cover` lists the instructions of each function that no scenario's stock run reaches. The test requires
a catch for every function in `MUTATION_FUNCTIONS`.

Three `Scenario` fields serve routines too big to script by hand. `fill` is a seed: RAM nobody wrote reads back as seeded words (mostly 0, 1 and small
values, some random) instead of zeros. `entry` starts the run at an offset inside the function, for the entry points a reset routine has. `regs` takes `lo` and `hi`
for a routine that is handed a flag in `LO`. `scenarios_ip30.py`'s `seeded()` builds one scenario per seed from these: arguments, callee results, CP0 reads,
device reads and RAM all come from the seed, and the committed seeds are the ones that reached the most of each function. `scenarios_ip24.py` has its own `seeded()`; `IP24_SEED_POOL=N` in the environment replaces every group's seeds with 0 to N-1, to search for new ones that run cleanly and reach more.

Limits. A callee stub that takes pointers into the caller's frame must log through a `view`, because the rebuild's
frame layout differs. A stub is the scenario author's claim about the callee's effects; `quiet` stubs are
not logged at all. Unaligned device accesses, `tlbr`, `tlbp`, `syscall` and `break` are not modelled and raise
a harness error; `eret` ends the run with all 32 registers logged. Timing is not compared: instruction counts differ, and the PROM's counter-timed waits are scripted.
