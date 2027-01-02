# shoji: rules for agents

shoji holds the firmware, HALs and drivers that run Windows on SGI machines.
Start with [docs/NOW.md](docs/NOW.md), the current state and next steps, then [README.md](README.md), [docs/development.md](docs/development.md) and [docs/README.md](docs/README.md): [the architecture](docs/architecture.md) and [the program plan](docs/plans/program.md) first.
The project's standing decisions live in [the replan](docs/plans/replan.md#101-decisions-of-2026-11-23); they outrank this file.

## Start of a session

1. Read [docs/NOW.md](docs/NOW.md).
2. Source the test bench env of the family you will touch, then check it: `. "$SHOJI_BENCH/ip32/ip32.env"` and `tools/bench/check ip32`
   (set `SHOJI_BENCH` to the bench directory first; a missing path or a QEMU that does not run is named).
   [tools/bench/README.md](tools/bench/README.md) says what each variable is and has an example env to copy.
3. Only the PROM trace captures need a run tool for the emulator: set `SHOJI_RUN_TOOL` to its executable
   ([what still needs the run tool](tools/bench/README.md#what-still-needs-the-run-tool)).
   Boot checks, the PROM dialogue scripts and landing builds do not.
4. Make a worktree, build in it and land it as below.

## Landing

- Work in a git worktree of your own, and remove it when done.
- Land on `main` directly; there are no pull requests. Rebase onto `origin/main`, run
  `tools/bootslot/bootslot tools/build -w DIR $(tools/landing-steps/landing-steps origin/main)` (`check`'s steps, minus the PROM
  differentials your change cannot reach, plus `images` for HAL, driver or crate changes; the PROM steps that run
  take their SGI images from the test bench when `SHOJI_BENCH` names it, and without it skip their differentials, so
  source a bench env file, which sets `SHOJI_BENCH`; a boot check needs the platform's bench env sourced anyway, and
  the return checks need `IRIX_DISKS` from it), and run the boot
  checks your change can affect. Push as a separate command, never chained after a rebase or a check.
- Give every `tools/build` run `-w DIR` in your own scratch directory. Without it the work
  directory goes to the system temporary directory, a small shared tmpfs on this host that a few 2-4 GB builds fill.
  The builds' shared cache (cargo home, kits, Wine prefix, shared cargo targets) needs no setup where `SHOJI_SCRATCH`
  names a directory with a `cache` pool; `SHOJI_CACHE` names another cache and `SHOJI_CACHE=off` disables it.
- Run every boot check, guest run, trace capture and landing build through `tools/bootslot/bootslot`. It submits the command
  to Slurm (`BOOTSLOT_PARTITION` and `BOOTSLOT_QOS` name the queue; unset, the cluster's defaults apply) sized from the command: a boot check gets its guest's
  processors + 2 and RAM + 4G, `tools/build` 32 processors and 64G, anything else 8 and 16G (`BOOTSLOT_CPUS`,
  `BOOTSLOT_MEM` and `BOOTSLOT_TIME` override). The job queues fairly with every other job and its limits hold the
  command's containers too (`tools/toolchain/engine` keeps them in the job's cgroup). Without `srun` (CI) or with
  `BOOTSLOT_LOCAL=1` the command waits for a local slot instead. Inside a job it just runs; do not start a second `srun`.
- Take a boot check's inputs (QEMU, PROM payloads, installed disk) from the test bench, never somebody else's scratch:
  [running a proof](tools/bootcheck/README.md#running-a-proof).
- Keep every desktop boot check in `tools/bootcheck` green. A change that breaks one is reverted.
- Commit messages: lowercase component-prefixed imperative subjects, bodies that say why,
  committer date equal to author date, no AI trailers.

## What may be committed

This repository is published, so its files carry nothing that only means something in one lab.

- No machine-specific absolute paths, host names, forge URLs, account or session names, or private network
  addresses. Use a relative path or an environment variable that a tool requires and names when it is unset, and
  never another absolute default. Examples in docs use the documentation address ranges (192.0.2.0/24,
  198.51.100.0/24, 203.0.113.0/24) and `/path/to/...`. `tools/leakcheck/leakcheck` (the `tooling` step, and the CI workflow with the private name list) fails on lab names, internal addresses and paths, and the lab's tools and process words, in files and in new commit messages.
- One `LICENSE` file covers the repository, so source files need no per-file SPDX header. A third-party file keeps
  its own notice and is listed in `docs/provenance.md`.
- No Microsoft files and no SGI binaries: no PROM image, kit, installer or driver binary, and no disc image. The one exception is
  the O2 PROM's data files (`ip32/prom/data`): art, sounds, the environment segment and the SCSI sequencer program, cut
  out of SGI's image so the PROM we build matches it byte for byte. They are data; no SGI code is committed or built in.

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
  and are to be converted to Rust. Removing those copies does not gate publication: the preview
  ships the rebuilt PROMs as they are, and what gates it is the history rebuild and the leak cleanup
  ([release plan](docs/release/plan.md#publication)). The comparer treats stack-frame and return-address stores as a declared divergence class (in progress).
- 2027-01-02 (project decision, [replan](docs/plans/replan.md#101-decisions-of-2026-11-23) decision 29): hand-written MIPS assembly written from scratch for our own shared PROM unpacker (`crates/prom-unpack/src/mips_core.S`) is allowed alongside one unified Rust host packer (`tools/shoji-pack`); the Rust-only rule still applies to rebuilt SGI PROMs and all other crates.
- shoji implementers never open the IRIX source. Source-derived facts come from the chips repository, written by the
  graphics reverse-engineering side, which never writes shoji code. Never open leaked Windows source or the Windows
  Research Kernel either. The one exception is the quarantined XP contract-note writer (ruling 26); nobody else opens `docs/research/wrk-drafts/`.
- The Visual Workstation port translates SGI's HAL and drivers by the spec route (ruling 25).

## Unattended runs

- Run long commands in the foreground. Only kill processes you started. A boot you started in the background dies when your turn ends: poll it in the same turn with `tools/bootslot/jobstate CHECK --wait 540`, and report a timeout only when it exits 4.
