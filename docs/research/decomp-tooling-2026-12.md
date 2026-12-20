# Decompilation, lifting and verification tooling: state of the art, December 2026

Checked 2026-12-20. Repository status comes from the GitHub API on that day ("pushed" is the
last push to any branch), release pages and project blogs. Anything marked *unverified* was
seen only in a search result or a secondary write-up. Nothing here was built or run: every
fit assessment is a reading of documentation, not a trial.

## Question and constraints

We rebuild SGI MIPS PROM firmware (big-endian MIPS III and IV, 64-bit, compiled by SGI's
compilers) as Rust whose own build produces the whole image, for big- and little-endian
hosts. The tree's rules shape which tools are useful:

- Output is Rust, proved by behaviour, not byte-matched. The existing per-routine
  differential harness (`tools/promdiff`) runs SGI's routine and ours under Unicorn on the
  same synthetic inputs and compares device accesses, stores, call arguments and results.
- Rebuilds go shipped binary, then a specification in our words, then Rust. Raw decompiler
  output is never committed (`AGENTS.md`). Tools below are readers and drafters, not
  sources of committed text.
- Compiler-specific matching (IDO and the byte-for-byte workflows around it) is not our
  goal, so tools whose value is byte equality are rated down.

The pipeline is split, lift, verify, build. Each tool is placed in one of those stages.

## Headlines

1. Nothing off the shelf takes a big-endian MIPS III/IV firmware image to verified Rust.
   Every public MIPS result found is for game consoles (N64, PS1, PS2, PSP) or Linux
   userland. No source found demonstrates a decompiler or recompiler on SGI-style 64-bit
   firmware. The verification harness we already have is likely the only MIPS
   equivalence evidence we will get.
2. The reusable parts are libraries: the instruction decoder and disassembler stack
   (rabbitizer, spimdisasm), SLEIGH semantics (Ghidra and its Rust and Python bindings),
   and the literal per-instruction recompilation pattern (N64Recomp).
3. LLM loops work well where there is a strict oracle, and the published oracles are byte
   matches. Ours is behavioural, which is stronger on semantics but only as good as the
   inputs it sees. Two 2026 studies show tests passed by a candidate do not imply behaviour
   preserved on other inputs.
4. Formal equivalence on MIPS is thin. The practical route is tiered: differential fuzzing
   with held-out inputs first, symbolic path enumeration on the MIPS side second, bounded
   proof of small Rust routines third.

## 1. Splitting and asset pipelines

| Tool | Status | Licence | Relevance |
|---|---|---|---|
| [splat](https://github.com/ethteck/splat) | 0.50.1; last commit 2026-12-01; Python | MIT | Medium |
| [spimdisasm](https://github.com/Decompollaborate/spimdisasm) | 1.43.0 released 2026-11-30 (Python); 2.0.0-alpha.1 (Rust rewrite) on [crates.io](https://crates.io/crates/spimdisasm) dated 2025-08-07, no later 2.0 release | MIT | High |
| [rabbitizer](https://github.com/Decompollaborate/rabbitizer) | 1.16.2 released 2026-05-29; 2.0.0-alpha.9 tag | MIT | High |
| [slinky](https://github.com/decompals/slinky) | 0.6.0 released 2026-07-21; Rust | MIT | Low-medium |
| [mapfile_parser](https://github.com/Decompollaborate/mapfile_parser) | 2.13.2 released 2026-08-22; Rust | MIT | Low |

- **splat** describes an image in YAML: segments, subsegment types, symbol files. It
  generates split assembly, extracts assets, and writes linker scripts. Its
  [configuration docs](https://github.com/ethteck/splat/blob/main/docs/Configuration.md)
  list four platforms (n64, psx, ps2, psp), with an `is_unsupported_platform` escape hatch,
  and compilers GCC, SN64, IDO, KMC, EGCS, PSYQ, MWCCPS2 and EEGCC. Endianness is
  configurable. 0.50.0 rewrote symbol tracking (prioritised segments, absolute symbols,
  overlays sharing addresses; see the [changelog](https://github.com/ethteck/splat/blob/main/CHANGELOG.md))
  and is not backward compatible. It still requires spimdisasm 1.x.
  Fit: the YAML-describes-the-image model is the right shape for a manifest. The platform
  and overlay assumptions are console-specific and our images (flash layouts, per-node
  copies, nested compressed payloads) are not ROMs with a linker-script round trip. Slot:
  split. Use it as a model, or for a quick first cut, not as the source of truth.
- **spimdisasm** is the disassembly engine under splat: MIPS I to IV, big, little and
  middle endian, hi/lo pairing, symbol, string and float detection, jump-table recovery.
  Its README does not name IDO. The Rust 2.0 line is what to build against if we want the
  library inside our own Rust tools, but it is pre-release and splat is pinned to 1.x.
  Pick a line and vendor it. Slot: split.
- **rabbitizer** is the decoder under spimdisasm and N64Recomp. It is the natural decoder
  for a custom lifter. Slot: split and lift.
- **slinky** and **mapfile_parser** serve linker-script-driven matching builds. They matter
  little when our build is a Rust workspace that lays out the image itself.

## 2. Decompilers and lifters

| Tool | Status | Licence | MIPS | Relevance |
|---|---|---|---|---|
| [Ghidra](https://github.com/NationalSecurityAgency/ghidra) | 12.2 released 2026-10-22 | Apache-2.0 | SLEIGH specs for MIPS BE and LE, 32 and 64 bit | High |
| [pypcode](https://github.com/angr/pypcode), [libsla](https://github.com/mnemonikr/libsla) | pypcode 4.1.0 (push 2026-12-14); libsla 1.2.0 (push 2025-11-16) | mixed | via SLEIGH | High |
| [sleigh-rs](https://github.com/rbran/sleigh-rs), [rsleigh](https://github.com/ShaneBreazeale/rsleigh) | sleigh-rs last push 2024-12; rsleigh 0.7.0 (2026-10-16, 19 stars) | MIT, Apache-2.0 | via SLEIGH | Low |
| [m2c](https://github.com/matt-kempster/m2c) | no releases; last commit 2026-10-22 | GPL-3.0 | mips, mipsel, mipsee; IDO and GCC modes | Medium |
| [rev.ng](https://github.com/revng/revng) and Studio | engine push 2026-12-11; Studio beta 2026-12-02 | GPL-2.0 engine; Studio paid after beta | MIPS; function prototypes for Debian MIPS BE and LE | Medium-high |
| [angr](https://github.com/angr/angr) | 10.0.9; push 2026-12-20 | BSD-2-Clause | via pypcode, BE and LE | Medium |
| [IDA 9.3](https://hex-rays.com/blog/ida-9.3-release-expanded-architecture-support-faster-ui-and-more) | shipped 2026-02-14 | commercial | Hex-Rays MIPS 32 and 64 ([decompiler page](https://hex-rays.com/decompiler)) | Medium |
| [Binary Ninja 6.0](https://binary.ninja/2026/09/03/binary-ninja-6.0-krypton.html) | released 2026-09-03 | commercial | MIPS not named in the release notes | Low-medium |
| [Reko](https://github.com/uxmal/reko) | 0.12.5 released 2026-09-29 | GPL-2.0 | not confirmed from the README | Low |
| [RetDec](https://github.com/avast/retdec) | v5.0 2022-12-08; README says "limited maintenance mode" | MIT | MIPS listed, endianness not stated | Low |
| [Remill](https://github.com/lifting-bits/remill) | v6.0.1 2026-04-21 | Apache-2.0 | no MIPS lifter confirmed | Low |
| [McSema](https://github.com/lifting-bits/mcsema) | archived 2022 | AGPL-3.0 | no | None |

- **Ghidra.** 12.0 made Python 3 (PyGhidra 3.0) the default scripting language and
  extended headless loader options; 12.1 and 12.2 are decompiler polish and PyGhidra
  headless run configurations ([12.2 change history](https://www.ghidradocs.com/12.2_PUBLIC/docs/ChangeHistory.html)).
  The last MIPS-specific decompiler item found is from 11.1 (PIC call-address recovery).
  Treat the C view as a reading aid. The durable asset is SLEIGH, a table-driven semantics
  for MIPS that other tools reuse. The repo's own rebuild notes already name Ghidra as the
  map-making tool. Slot: split (function starts, cross-references) and lift (p-code).
- **SLEIGH bindings.** pypcode (Python) and libsla (Rust over the C++ library) give
  p-code per instruction without the Ghidra GUI. sleigh-rs and rsleigh reimplement SLEIGH
  in Rust but are young and single-maintainer. p-code is the most plausible common
  semantics for both a lifter and an SMT checker. Slot: lift and verify.
- **m2c** turns GNU-as assembly (spimdisasm output) into C with context files and struct
  inference. Its own README says loops can come out suboptimal. It handles IDO-style
  control flow better than anything else open, but its output is C for humans, so it
  supplies drafts of control flow only. Slot: lift (draft), read-only.
- **rev.ng** lifts through QEMU to LLVM IR, so MIPS comes with QEMU's semantics, and emits
  typed C through a new MLIR-based C representation ([November 2026 update](https://rev.ng/blog/whats-new-2026)).
  Its weekly mass test reports about 64 percent success over 21k binaries, hosts are Linux
  x86-64 only, and the blog says to expect rough edges. The [Studio announcement](https://rev.ng/blog/introducing-revng-studio)
  says linking recovered C "is possible, but takes more work"; for rebuilding it points to
  the LLVM IR stage. Studio becomes a paid subscription after the beta; the engine stays
  free software. Worth a trial on a few routines because it is the only open engine with
  typed, structured output from MIPS. Slot: lift (draft), read-only.
- **angr** has a September to October 2026 run of big-endian MIPS decompiler fixes
  ([7102](https://github.com/angr/angr/pull/7102), [7147](https://github.com/angr/angr/pull/7147),
  [7504](https://github.com/angr/angr/pull/7504)), including functions that decompiled to
  nothing and incomplete structuring on MIPS64. Good for symbolic execution and control-flow
  recovery, not a primary decompiler. Slot: verify (section 6).
- **IDA and Binary Ninja** are strong interactive tools. IDA ships a headless product and an
  MCP server; Binary Ninja 6.0 added an MCP server. Licence cost and non-reproducibility keep
  them out of a build pipeline. Fine as human cross-checks.
- **RetDec, Reko, Remill, McSema** are either in limited maintenance, unconfirmed for MIPS,
  or have no MIPS lifter.

## 3. Static recompilers: what transfers to firmware

| Tool | Status | Licence | Relevance |
|---|---|---|---|
| [N64Recomp](https://github.com/N64Recomp/N64Recomp) | push 2026-11-03; about 8.5k stars; no versioned release | MIT | Medium-high as design, low as a drop-in |
| [PS2Recomp](https://github.com/ran-j/PS2Recomp) | v0.4 tag; push 2026-12-20; "experimental" | GPL-3.0 | Low-medium |
| [XenonRecomp](https://github.com/hedge-dev/XenonRecomp) | last push 2025-08-04 | MIT | Low (PowerPC) |
| [recomp-forge](https://github.com/finalpantasy/recomp-forge) | 1 star, 208 commits, no releases | MIT or Apache-2.0 | Low-medium |
| [psprecomp](https://github.com/sp00nznet/psprecomp), [PSXRecomp](https://github.com/RetroPortingToolKit/psxrecomp) | per-console, young | various | Low |

- **N64Recomp** translates one instruction per line into macro-wrapped C over a register
  context struct, duplicates delay slots, turns jump tables into switches, and sends
  indirect calls through a runtime lookup. It needs an ELF with symbols and a runtime that
  supplies the macros, and has been tested on IDO and gcc 2.7.2 output. What transfers is
  the literal lowering: each Rust statement maps to one instruction, so a mismatch in the
  differential harness localises to an instruction. What does not: its TLB, memory and RSP
  assumptions, the C output, and any model of CP0 or cache side effects (PS2Recomp handles
  SYSCALL, COP0 and CACHE through configuration patches). Writing the same lowering over
  rabbitizer in Rust is a small tool, not a port. Slot: lift, as the first stage.
- **recomp-forge** has a SLEIGH p-code front end whose MIPS32 support is IR generation only,
  and Unicorn differential tests (per-function oracle, first-divergence trace) that report
  "0 mismatches on 76k random instructions" for its own interpreter. One star and one
  headline case study: read it for ideas, do not depend on it.
- Other projects (re-obiwan, Fallout-NV-MacOS) convert Ghidra p-code to C in a few hundred
  lines. Mechanical p-code to code is an established pattern.
- None of these is built for non-game firmware. PS2Recomp executes the IOP modules rather
  than recompiling them, and says nothing about BIOS or firmware.

## 4. LLM-assisted decompilation and repair

Numbers are as reported by the cited sources and were read through summaries, not
independently reproduced. Re-check before quoting outside this repo.

**No MIPS behaviour benchmark exists.** The open LLM decompilers were trained and evaluated
on x86 and ARM:

- [LLM4Decompile](https://github.com/albertan017/LLM4Decompile) (MIT code, DeepSeek model
  licence; last push 2026-02-12) states x86-64 only; its latest release is SK2Decompile
  (2025-10-04). Its Ref models refine Ghidra pseudo-C, scoring about 52.7 to 64.9 percent
  re-executability at the 6.7B to 9B sizes on its own table.
- [Rosetta](https://arxiv.org/abs/2612.12500) (single author, 8 December 2026) trains with
  differential fuzzing as the reward and reports 85.37 percent on HumanEval-Decompile
  Track B. No MIPS.
- AutoDecompiler ([2606.16162](https://arxiv.org/abs/2606.16162)), Agent4Decompile
  ([2604.23940](https://arxiv.org/abs/2604.23940)) and Decompile-Bench
  ([2505.12668](https://arxiv.org/abs/2505.12668)) do not report MIPS in what we read.
- [HELIOS](https://arxiv.org/abs/2601.14598) is the only study found that spans MIPS
  (six instruction sets including 32- and 64-bit MIPS). It feeds a general model a
  control-flow summary plus decompiler output with compiler-error feedback, no fine tuning,
  and reports a narrower spread across architectures. The abstract has no MIPS figures.

**Gates that only check a fixed test set overstate correctness.**

- [When LLM Decompilers Recompile More and Preserve Less](https://arxiv.org/abs/2609.05370)
  (AAAI 2027): 5.4 percent of outputs that pass every provided test diverge on fuzzed
  inputs; on real GitHub functions LLM4Decompile raises the build rate from 75 to 90
  percent while behavioural match falls from 74 to 62 percent.
- [Re-Testing LLM-Based C-to-Rust Translations](https://arxiv.org/abs/2611.23839): of 34
  translators, 11 had runnable artefacts; differential testing found 160 defects, and the
  tools' own checks had accepted 86 defective translations, in 81 cases because no checked
  input reached the defect.
- Agent4Decompile reports compile-only validation gives 0 percent behavioural correctness
  despite 91 to 99 percent compile rates.

Practical consequence: keep a held-out input set the repair loop never sees, and check that
the inputs reach the branch under test.

**Agentic matching-decompilation loops** (the closest published work to our task shape):

- A published agent-skills project called decomp-skills (author Ketbome; its repository was
  not located directly, so *unverified*) runs per function: take the smallest unmatched
  function, show assembly and an m2c draft, write C, compare, revert on failure, commit only
  on a full match, resume after interruption. Control flow worth copying; the gate is bytes.
- [djsaunde/decomp](https://github.com/djsaunde/decomp), [mizuchi](https://github.com/macabeus/mizuchi)
  (MIT, last push 2026-08-17) and decompdecomp (AGPL-3.0 per a summary; read for design
  only) wrap splat, m2c, asm-differ, decomp-permuter and IDO. Mizuchi's author reports a best
  run of 80 percent of functions matched and an average of 74 percent on a GBA game and an
  N64 game ([write-up](https://macabeus.medium.com/can-llms-really-do-matching-decompilation-i-tested-60-functions-to-find-out-4e39b0ae4288);
  the page returned 403 to our fetch, so this figure came from a search summary and is
  *unverified*).
- [Chris Lewis's N64 write-up](https://blog.chrislewis.au/using-coding-agents-to-decompile-nintendo-64-games/)
  (November 2025, GCC 2.7.2 game): agents helped but stayed human-led. They failed at
  struct-offset arithmetic, exact control flow in nested conditionals and final register
  allocation. The register-allocation problem is a byte-match problem and disappears under
  behavioural verification, which is an argument that our oracle suits agents better than the
  hobby one.
- Retrobench, a hobbyist MIPS/IDO leaderboard (*unverified*; metadata inconsistent across
  versions), reports frontier models near the ceiling on small N64 targets. Take it as
  evidence that small MIPS routines are within reach, not as a benchmark.

**C to Rust.** [CRUST-Bench](https://arxiv.org/abs/2504.15254) reported 15 percent pass@1
for the best model at the time, rising to 37 percent of tasks with three repair rounds.
[ORBIT](https://arxiv.org/abs/2604.12048) reports 100 percent compile and 91.7 percent test
pass on that benchmark with a multi-agent translator, with no code stated. DARPA's
[TRACTOR](https://www.darpa.mil/research/programs/translating-all-c-to-rust) program has a
public [test corpus](https://github.com/DARPA-TRACTOR-Program/PUBLIC-Test-Corpus) and a
[benchmark paper](https://arxiv.org/abs/2609.25121), but we could not read the official
evaluation report, so we have no authoritative pass rates. These all start from C source;
we start from machine code, so they bound what a refine step can do, not our full path.

[c2rust](https://github.com/immunant/c2rust) (v0.22.1 released 2026-02-11) translates C
source to unsafe Rust. It is useful only if we first obtain C, which we do not plan to commit.

**Slot.** Drafting and repair, inside the verify gate. Relevance: medium. Use frontier-model
agents with our harness as the gate; do not fine-tune an open decompiler (no MIPS evidence,
and every released model is x86 or ARM).

## 5. Matching-decompilation workflow tools

| Tool | Status | Licence | Relevance |
|---|---|---|---|
| [objdiff](https://github.com/encounter/objdiff) | v3.8.3 released 2026-10-19 | Apache-2.0 or MIT | Low-medium |
| [decomp-toolkit](https://github.com/encounter/decomp-toolkit) | v1.9.1 released 2026-11-15 (GameCube and Wii, PowerPC) | Apache-2.0 | Low as a tool, medium as a design |
| [decomp.me](https://github.com/decompme/decomp.me) | push 2026-12-12 | MIT | Low |
| [asm-differ](https://github.com/simonlindholm/asm-differ), [decomp-permuter](https://github.com/simonlindholm/decomp-permuter) | pushes 2026-09-06 and 2026-11-10 | Unlicense, MIT | Low |
| [decomp.dev](https://decomp.dev/) | index switched off, new projects closed, code never open-sourced | n/a | None |
| [ido-static-recomp](https://github.com/decompals/ido-static-recomp) | v1.5 released 2026-11-30 | none stated | Low |

- **objdiff** diffs relocatable objects (MIPS for N64, PS1, PS2, PSP among many targets) and
  feeds progress reports from per-unit entries in `objdiff.json`. It scores instruction
  equality, which our verification does not use. What carries over is the ledger: a unit has
  a state (matched, partial, stubbed), and a report is generated from the states on every
  commit. We should build that ledger from the differential harness results.
- **decomp-toolkit** shows how a mature pipeline is organised: YAML for symbols and splits,
  automated analysis, split into relocatable objects, swap rewritten objects in one at a
  time, relink, compare to the original. The lesson that carries over is the swap-in loop:
  keep the original image runnable and replace one routine at a time, which `tools/promdiff`
  and the overlay packer already do. The tool itself is PowerPC-only.
- **decomp.dev**: the author closed the public index and new submissions, citing
  AI-generated forks, and states the code has never had an open source licence. Do not
  plan public progress tracking around it.
- **decomp.me, asm-differ, decomp-permuter, ido-static-recomp** serve byte-matched C. They
  matter only if we ever want to compile candidate C with the original compiler for
  comparison.
- Big projects share a layout: a script that generates the build config, a split assembly
  tree that shrinks as C lands, a progress report per commit, and shared scratch pages for
  hard functions. The expert-time bottleneck is the last 10 percent.

## 6. Equivalence checking

| Tool | Status | Licence | MIPS 64 BE input | Relevance |
|---|---|---|---|---|
| Unicorn harness (ours) | [Unicorn](https://github.com/unicorn-engine/unicorn) 2.1.4 released 2025-09-09 | GPL-2.0 | yes (in use) | High |
| angr symbolic execution | 10.0.9 uploaded 2026-12-16 | BSD-2-Clause | `ArchMIPS64`, default big-endian, in source | High |
| [Kani](https://github.com/model-checking/kani) | 0.68.0 released 2026-09-16 | Apache-2.0 | Rust side only | Medium |
| QEMU TCG plugins | QEMU's own cadence ([docs](https://www.qemu.org/docs/master/devel/tcg-plugins.html)) | GPL-2.0 | target-independent API; MIPS not run here | Medium |
| [Sail](https://github.com/rems-project/sail) with [CHERI-MIPS](https://github.com/CTSRD-CHERI/sail-cheri-mips) | Sail 0.20.3 (2026-09-23); MIPS model last commit 2021-08-17 | NOASSERTION | model is MIPS64 v2.5 plus BERI, not R4000 to R16000 | Low (long term) |
| [Aeneas](https://github.com/AeneasVerif/aeneas), [hax](https://github.com/cryspen/hax) | pushes 2026-12-20 and 2026-12-18 | Apache-2.0 | Rust side only | Low |
| BINSEC, Macaw, Remill, Alive2, KLEE, SAW | various | various | no MIPS machine-code input found | None |
| BAP | v2.5.0 2022-07-11, pushed 2026-05-07 | MIT | MIPS listed | Low |

- The staged pattern of [VERT](https://arxiv.org/abs/2404.18852) (property-based testing,
  then bounded proof with Kani, then full verification) is the closest published fit to our
  case. [RustAssure](https://arxiv.org/abs/2510.07604) compares symbolic return values of
  C and Rust and reports 69.9 percent of compiled functions matching. [SACTOR](https://arxiv.org/abs/2503.12511)
  argues symbolic execution and fuzzing do not scale to real C-to-Rust code and uses
  end-to-end tests.
- A QEMU TCG plugin can log per instruction the program counter, registers and every memory
  access with size, endianness, value and an MMIO flag, so a full-system MIPS run could be
  diffed against the Rust build's own trace. Faulting accesses are not reported by the
  plugin interface. The MIPS system-mode path has not been run in this research.
- Ghidra p-code is the most plausible shared semantics for an SMT checker. SuperGhidra
  (Z3-based p-code equivalence) exists on PyPI but we could not reach its repository and
  its architecture coverage is *unverified*. Treat as unvetted.
- Searches for MIPS binary equivalence or lifting verification found only x86-64, ARM and
  RISC-V work.

## 7. Firmware and BIOS reimplementation in a high-level language

| Project | Language and target | Last commit | Licence | What to copy |
|---|---|---|---|---|
| [oreboot](https://github.com/oreboot/oreboot) | Rust coreboot fork; RISC-V, ARM under QEMU | 2026-07-13 (stalled) | GPL-2.0 | Stage split, QEMU run target per board; patterns only |
| [Patina](https://github.com/OpenDevicePartnership/patina) | Rust UEFI DXE core; aarch64, x64 | 2026-12-17 | Apache-2.0 | Boot gate: every change boots under QEMU and runs test apps |
| [RustSBI](https://github.com/rustsbi/rustsbi) | Rust RISC-V SBI | pushed 2026-12-20 | MIT | QEMU CI with pinned, checksummed inputs and serial success markers |
| [Hubris](https://github.com/oxidecomputer/hubris) | Rust kernel, Cortex-M | 2026-12-15 | MPL-2.0 | `app.toml` manifest-driven image build with size budgets |
| [m1n1](https://github.com/AsahiLinux/m1n1) | C with Rust parts; Apple Silicon | 2026-12-05 | GPL-2.0 | Thin C-to-Rust boundary; host-side proxy client over a debug link |
| [CrabEFI](https://github.com/ArthurHeymans/CrabEFI) | Rust UEFI payload for coreboot | 2026-12-19 | Apache-2.0 | Build-time third-party attribution file |
| [Tock](https://github.com/tock/tock) | Rust OS, Cortex-M and RISC-V | 2026-12-20 | see its LICENSE (API reports NOASSERTION) | Board crate per platform over a shared chip layer |

- No Rust or other high-level rewrite of an SGI, ARC or ARCS PROM was found. NetBSD and
  Linux consume ARCS and do not replace it. [ip32prom-decompiler](https://github.com/mattst88/ip32prom-decompiler)
  (GPL-3.0, last commit 2026-02-22) decompiles the O2 PROM to assembly and reassembles it
  bit-identically; its method is useful as a check on our own understanding, but its output is
  SGI code and must not be reused. A repository that builds SGI PROM source for an old QEMU
  machine carries no licence, so it is off limits.
- Rust on MIPS NT 4.0 ([write-up](https://gamozolabs.github.io/fuzzing/2021/11/16/rust_on_nt_mips.html), 2021)
  is the closest prior art for `no_std` Rust on MIPS under QEMU. Its lesson: LLVM cannot
  emit COFF for MIPS, linker scripts fail open (stray sections placed silently) and
  `objcopy` cannot emit zero-filled BSS, so the author used an explicit flattener that checks
  sections and writes a header. That fits a PROM image build.
- The tests in these projects are QEMU boot gates with serial markers, not unit tests of
  routines. None documents a reproducible bit-identical build check as part of its own CI.

## 8. Rust and LLVM for 64-bit big-endian MIPS

- Every MIPS target on the [platform-support page](https://doc.rust-lang.org/rustc/platform-support.html)
  is tier 3: no CI, no prebuilt standard library. The bare-metal targets are 32-bit
  (`mips-mti-none-elf`, `mipsel-mti-none-elf`, `mipsel-unknown-none`); there is no built-in
  bare-metal mips64 target. A 64-bit PROM needs a custom target file and `-Zbuild-std`.
  The tree already carries such files (for example `chainload/ip27/mips64-chainload.json`),
  so this is a maintenance risk, not a new problem.
- LLVM's [MIPS definitions](https://raw.githubusercontent.com/llvm/llvm-project/main/llvm/lib/Target/Mips/Mips.td)
  list `mips3`, `vr4300`, `r4000` and `mips4` CPUs, but the MIPS IV subset is marked
  experimental in the file. The backend has no active owner: the 2026 fixes found are an MSA
  vector fused-multiply-add bug ([llvm-project#245047](https://github.com/llvm/llvm-project/pull/245047),
  merged 2026-11-23, due in LLVM 24) and ABI lowering changes. Scalar codegen is not
  reported broken, but each LLVM bump needs a test.
- Inline `asm!` for MIPS needs the nightly `asm_experimental_arch` feature
  ([Unstable Book](https://doc.rust-lang.org/beta/unstable-book/language-features/asm-experimental-arch.html)).
  Naked functions are stable since [Rust 1.88](https://blog.rust-lang.org/2025/06/26/Rust-1.88.0),
  but whether `naked_asm!` is accepted on MIPS without that gate is unverified.

## 9. Procedural generation and small decompressors (for the resource side)

- Audio: demoscene synths ([Sointu](https://github.com/vsariola/sointu) MIT,
  [Oidos](https://github.com/askeksa/Oidos) Zlib, [WaveSabre](https://github.com/logicomacorp/WaveSabre) MIT)
  target x86, and none has a MIPS replayer. Because we generate at build time on the host,
  render at build time and store compressed samples; a runtime synth would mean writing a
  MIPS VM.
- Fonts and logos: stroke fonts are compact (a Hershey table is about 3 KiB) but one project
  measured SSIM of 0.18 to 0.36 against reference rasters, so convert the original bitmap
  fonts, pack them, and compare decoded glyphs pixel for pixel. Use procedural forms only
  where a pixel threshold is set and met.
- Tables (CRC, timing, colour maps): compute at build time, no packer budget.
- Packer: [upkr](https://github.com/exoticorn/upkr) (Unlicense; Rust library; ratio "on par
  with Shrinkler" per its README) is the first choice, with [ZX0](https://github.com/einar-saukas/ZX0)
  (BSD-3-Clause; smallest simple decoder) as the fallback. [Shrinkler](https://github.com/askeksa/Shrinkler)
  has the best ratio and a MIPS decoder in libdragon but no stated licence; do not use it
  until that is cleared. No MIPS decoder exists for upkr or ZX0, and decoder sizes on MIPS are
  unmeasured. The tree already holds packer prototypes in `tools/pack/elite` (a MIPS field split that
  lost to plain LZMA on three PROMs); measure these candidates against the same inputs.

## Recommended toolchain

Stage by stage, preferring libraries we can script and run in the build container.

1. **Split.** spimdisasm (pinned 1.x for now, with rabbitizer) for symbols, function
   boundaries, strings, floats and jump tables, driven by a YAML image manifest modelled on
   splat's rather than splat itself. Ghidra headless (PyGhidra) as a second opinion on
   function starts and cross-references. Keep the manifest, symbol list and boundary
   decisions in the repo; keep tool output out.
2. **Lift, stage one.** A small Rust tool over rabbitizer in the N64Recomp style: one visible
   statement per instruction, delay slots duplicated, CP0, cache and TLB operations as
   explicit hooks. Its job is a faithful, mechanical baseline that the differential harness
   can accept, and a first draft for people and agents to restructure.
3. **Lift, stage two.** Restructuring into idiomatic Rust, written from our own spec, using
   m2c and rev.ng output as readable drafts and Ghidra p-code where semantics are in doubt.
   LLM agents do the rewriting with the harness as the gate. Nothing generated here is
   committed unreviewed; committed code is ours.
4. **Verify.** Tier one: the existing Unicorn harness, with generated inputs and a held-out
   fuzz set the repair loop never sees. Tier two: symbolic path enumeration on the MIPS side
   with angr (big-endian MIPS64) to produce per-path vectors and expected device accesses.
   Tier three: Kani proofs of small Rust routines against those paths, with stated loop
   bounds. Side channel: QEMU TCG plugin traces of device accesses in a full-system run,
   after a spike confirms the plugin works on the MIPS system model. Per-routine status
   ledger in the style of objdiff reports, generated from harness results.
5. **Build.** The Rust workspace as now: pinned nightly, custom 64-bit big-endian target
   files, `-Zbuild-std=core`, an explicit image flattener that fails closed on unexpected
   sections, a manifest-driven layout with size budgets, a QEMU boot gate with serial
   success markers, and a build-time attribution file for third-party code. Procedural
   resources and a small decompressor feed the image from the same build.

Not recommended now: fine-tuning an open LLM decompiler; IDA or Binary Ninja in the
pipeline; PS2Recomp, recomp-forge or RetDec as dependencies; formal ISA semantics
(Sail, Aeneas, hax), which is a multi-year project given the stale MIPS model.

## Open risks

- **No prior art on this CPU class.** Public MIPS work targets MIPS I to III game consoles
  and Linux userland. PROM code has no libc, uses CP0, cache and TLB sequences,
  self-relocation and hand assembly, which every decompiler here handles worst.
- **Gate coverage.** A routine can pass the harness and still diverge on inputs the scenarios
  never reached. The 2026 studies above measured this at 5 to 13 percent for LLM output on
  x86. Mitigation: held-out fuzz inputs, coverage reports, and checking that scenarios reach
  the claimed branch.
- **Library churn.** spimdisasm and rabbitizer 2.0 are alpha, splat is pinned to 1.x, the
  Rust SLEIGH ports are single-maintainer. Pin and vendor.
- **Toolchain.** Tier 3 targets, a nightly pin, an experimental MIPS IV backend and an ownerless
  LLVM backend. Each toolchain bump needs the full differential run.
- **Licences.** m2c (GPL-3.0), rev.ng (GPL-2.0), PS2Recomp (GPL-3.0), decompdecomp (AGPL-3.0)
  and Unicorn (GPL-2.0) are fine as tools run on our own machines but must not be linked into
  shipped code. Shrinkler and several MIPS decoders have no licence. Output derived from SGI
  images stays out of the tree.
- **Commercial and unstable inputs.** rev.ng Studio goes behind a subscription; decomp.dev is
  closed; Retrobench and several preprints are single-source and unreproduced.
- **Unverified here.** The angr MIPS64 BE lifter and the QEMU MIPS plugin path have not been
  run on a PROM routine. Several LLM-loop figures were read through summaries. The `naked_asm!`
  behaviour on MIPS is unconfirmed.
