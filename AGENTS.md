# shoji: rules for agents

shoji holds the firmware, HALs and drivers that run Windows on SGI machines.
Start with [README.md](README.md), then [docs/README.md](docs/README.md): [the architecture](docs/architecture.md) and [the program plan](docs/plans/program.md) first.
Project decisions live in [the replan](docs/plans/replan.md#10-1-owner-rulings-2026-11-23); they outrank this file.

## Landing

- Work in a worktree made by Launcher's `tools/launcher worktree new NAME --repo shoji`,
  and release it with `tools/launcher release` when done.
- Land on `main` directly; there are no pull requests. Rebase onto `origin/main`, run
  `tools/bootslot/bootslot tools/build -w DIR $(tools/landing-steps/landing-steps origin/main)` (`check`'s steps, minus the PROM
  differentials your change cannot reach, plus `images` for HAL, driver or crate changes; the PROM steps that run
  take their SGI images from the test bench with no environment set, but a boot check needs the platform's bench
  env sourced, and the return checks need `IRIX_DISKS` from it), and run the boot
  checks your change can affect. Push as a separate command, never chained after a rebase or a check.
- Give every `tools/build` run `-w DIR` in your own scratch directory. Without it the work
  directory goes to `$TMPDIR` or `/tmp`, a small shared tmpfs that a few 2-4 GB builds fill.
  The builds' shared cache (cargo home, kits, Wine prefix, shared cargo targets) needs no setup where Launcher names a
  throwaway root; `SHOJI_CACHE=off` disables it.
- Run every boot check, guest run, trace capture and landing build through `tools/bootslot/bootslot`. It submits the command
  to Slurm (partition, on this host, QOS) sized from the command: a boot check gets its guest's
  processors + 2 and RAM + 4G, `tools/build` 32 processors and 64G, anything else 8 and 16G (`BOOTSLOT_CPUS`,
  `BOOTSLOT_MEM` and `BOOTSLOT_TIME` override). The job queues fairly with every other job and its limits hold the
  command's containers too (`tools/toolchain/engine` keeps them in the job's cgroup). Without `srun` (CI) or with
  `BOOTSLOT_LOCAL=1` the command waits for a local slot instead. Inside a job it just runs; do not start a second `srun`.
- Take a boot check's inputs (QEMU, PROM payloads, installed disk) from the test bench, never another run scratch:
  [running a proof](tools/bootcheck/README.md#running-a-proof).
- Keep every desktop boot check in `tools/bootcheck` green. A change that breaks one is reverted.
- Commit messages: lowercase component-prefixed imperative subjects, bodies that say why,
  committer date equal to author date, no AI trailers.
- Never commit homelab host names, paths or addresses; the `denylist` check fails on them.

## Size and comments

- A fix is the smallest change that fixes the observed failure, with one or two focused tests.
- Code comments are one or two lines of why. Rationale, measurements and history go in the
  commit message.

## Finished means documented

A piece of work is finished only when:
- its crate or driver README says what it is, which product and chip revision it serves,
  its sources, and how to build and test it;
- its design doc and the program plan's workstream status (`docs/plans/program.md`) are current;
- its notebook entry under `docs/notebooks/` has the boot log and screenshots. The proof
  for a machine is a logged-in desktop with System Properties or winmsd showing the SGI
  system details, not a logon screen. Record the failed attempts too.

## Sources

- MIPS drivers follow ruling 24: our reverse-engineering repositories first, then BSD
  drivers (adaptable with attribution), Linux (facts only), shipped IRIX binaries
  (behaviour only), datasheets and PROM behaviour. QEMU and iris are test benches, never
  specifications.
- Rebuilds of SGI firmware go shipped binary, then a spec in our words under
  `docs/research/specs`, then Rust. Raw decompiler output is never committed.
- 2026-11-29 (project decision): every rebuilt PROM is Rust. Assembly is allowed only where Rust
  cannot express the operation (CP0 and cache instructions, exception and reset entry, TLB
  writes), written by us from our spec. SGI's instruction sequences that `tools/pack/asmgen.py`
  and `genpk.py` generate as `naked_asm` must not be committed; the ones in the tree are interim
  and are to be converted to Rust. The comparer treats stack-frame and return-address stores as
  a declared divergence class (in progress on branch `branch`).
- Never open IRIX source, leaked Windows source or the Windows Research Kernel. The one exception
  is the quarantined XP contract-note writer (ruling 26); nobody else opens `docs/research/wrk-drafts/`.
- The Visual Workstation port translates SGI's HAL and drivers by the spec route (ruling 25).

## Agents and models

- Fan-outs run as workflows. An agent never starts its own helper.
- Use the cheapest model that can do the job: Haiku for inventories, READMEs and log reading;
  Sonnet for HAL, driver, QEMU and design work; Opus only after a Sonnet attempt has stalled.
- Run long commands in the foreground. Only kill processes you started. A boot you started in the background dies when your turn ends: poll it in the same turn with `tools/bootslot/jobstate CHECK --wait 540`, and report a timeout only when it exits 4.
