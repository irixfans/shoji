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
| `harness.py` | the machine model, `Scenario`, `Stub`, comparison and the mutation check; the little-endian overlay (`hybrid_le`) |
| `scenarios.py` | one or more scenarios per work package, each naming the unverified path it drives |
| `discover.py` | finds the scenario files by name: `scenarios_ip27_*.py` and the early lettered files for the IP27, `scenarios_ip35_*.py` for the IP35. A new file in either pattern needs no registry line |
| `run.py` | `run.py PAYLOAD ELF [--only TEXT] [-v] [--events] [--mutate] [--report] [--cover]` |
| `test_harness.py` | engine tests on hand-encoded code, then every scenario and a mutation check against the user's files |
| `test_discover.py` | a new file is found and counted; no scenario file is left unfound |

The scenario tests skip without `IP27PROM_PAYLOAD` and `IP27PROM_ELF`; the engine tests need only unicorn. `IP27PROM_ELF` is the free layout's (`build.sh`'s default); `IP27PROM_LAYOUT=sgi` says it is `build.sh --layout sgi`'s. In the toolchain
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

## Free-linked builds

`run.py --free PAYLOAD ELF` takes an ELF from `build.sh` (`ip27/prom`, where free is the default) or `build.sh --layout free` (`ip35/prom`): it lays the ELF over the payload with
`tools/pack/freelink.py` (SGI's data in place, every code pointer and vector `j` word rewritten), starts each scenario at our address for
SGI's function, and puts each callee's stub at ours and at SGI's (a scenario may pass SGI's address as a pointer). A stub or store value
that is a flash address of our code is taken back to SGI's address for it before the runs compare, so a string kept in a function's own
section compares as the same pointer. A scenario that makes our code read data at an SGI address inside a function's old range (a table
kept in a function, a string in a function) fails on a free image until the Rust names the object by symbol: `--free` shows which.
A scripted device word that is SGI's address of a function (or its complement, a check word) is handed to our run as ours, like an argument.

## Little-endian rebuilds

`run.py` takes an ELF of either byte order. A little-endian one runs on a little-endian CPU beside SGI's big-endian run of the same
scenario, and the two compare by byte address, as `tools/compare`'s `promtrace.py diff --ours-le` does for the O2:

- Both CPUs see the same bytes at the same addresses. A load or store wider than a byte is logged as the bytes in address order read
  big-endian, so a rebuild that reverses every 16-, 32- and 64-bit value it moves matches SGI's run, and one that skips a reversal
  diverges (a different event, `out` buffer or return value). A scenario's device values, `init` bytes and `out` buffers are read
  as SGI's big-endian run sees them, so every existing scenario file serves both orders unchanged.
- Registers compare as values: arguments, results, callee-saved registers, CP0, and a stub's logged arguments.
- Instruction fetch and data reads of the flash are separate views. The CPU fetches SGI's code word-reversed, with each rebuilt
  function as the ELF has it. Loads read the payload bytes, with the ELF's `.rodata*` laid over, so a read of a code range sees SGI's bytes
  on both sides. `scn.patch` goes into the data view.
- A function larger than SGI's (a reversal adds code) goes to free flash after the payload with a jump at SGI's address; the
  harness does it for any `.text.fn_<offset>` and enters at SGI's address, so callers and stubs are unchanged. A scenario with an
  `entry` inside such a function is refused. Overflow sections (`.text.ovf.fn_*`) and compiler-made helpers (`.text._R...`) stay
  where the link put them; other section addresses do not matter, so a freely linked ELF works. Its calls must still go to
  SGI's address for a function (the `fn_<offset>` symbol), or a scenario's stub for the callee is bypassed.
- Only the `ip27` profile was run in little-endian mode. `ip35` and `ip30` take the same path untested; `io6` and `ip24` are refused.

The engine tests in `test_harness.py` carry the positive control on hand-encoded code: the same accessor with and without its
byte reversal, which diverges without it. `IP27PROM_LE_ELF` and `IP27PROM_LE_FUNCTIONS` (hex offsets) let `LittleEndianPayloadTests`
require every scenario of those functions to pass against a little-endian `ip27prom-sgi-le.elf` (`build.sh --order le --layout sgi`: the harness has no little-endian free image yet) and the payload. Such an ELF was first made by hand: the target JSON with `target-endian` `little`, an `e-` data layout and `mips64el-unknown-none`,
the `hw.rs` accessors reversing 16-, 32- and 64-bit values, and the `$gp` table loads going through `rd64`.

Three `Scenario` fields serve routines too big to script by hand. `fill` is a seed: RAM nobody wrote reads back as seeded words (mostly 0, 1 and small
values, some random) instead of zeros. `entry` starts the run at an offset inside the function, for the entry points a reset routine has. `regs` takes `lo` and `hi`
for a routine that is handed a flag in `LO`. `scenarios_ip30.py`'s `seeded()` builds one scenario per seed from these: arguments, callee results, CP0 reads,
device reads and RAM all come from the seed, and the committed seeds are the ones that reached the most of each function. `scenarios_ip24.py` has its own `seeded()`; `IP24_SEED_POOL=N` in the environment replaces every group's seeds with 0 to N-1, to search for new ones that run cleanly and reach more.

Limits. A callee stub that takes pointers into the caller's frame must log through a `view`, because the rebuild's
frame layout differs. A stub is the scenario author's claim about the callee's effects; `quiet` stubs are
not logged at all. Unaligned device accesses, `tlbr`, `tlbp`, `syscall` and `break` are not modelled and raise
a harness error; `eret` ends the run with all 32 registers logged. Timing is not compared: instruction counts differ, and the PROM's counter-timed waits are scripted.
