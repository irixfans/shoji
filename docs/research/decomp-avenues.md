# Avenues to a tool-driven PROM translation

Checked 2026-12-20. Repository dates and releases come from the GitHub API and release pages on that day. Anything marked
*unverified* was read in a search result or a secondary write-up, or is a guess about our own images that nobody has tested.
Nothing here was built or run; the counts and two header reads of the images below are the only measurements. The compiler for each PROM, how much of the
IRIX 6.5.7 source covers which PROM, and every cost figure for our images are open until the trial in the last section runs.

This document opens avenues. [The first survey](decomp-tooling-2026-12.md) read the job as "a MIPS binary and nothing else",
found no off-the-shelf tool for that, and rated byte-matching tools down because the shipped build is Rust. That framing was
too narrow. We have much more than a binary, and byte equality, though not a goal of the shipped build, is the strongest proof
available for an intermediate step. Read that survey for the tool inventory (splat, spimdisasm, rabbitizer, SLEIGH bindings,
rev.ng, angr, N64Recomp) and for equivalence tiers. This one adds avenues and what they need from us.

## What we hold

| Input | What it gives |
|---|---|
| Several revisions of each PROM: O2 2.3 to 4.18 (about 20 images, 1996 to 2002), Indy 5.0 Rev B6 and 5.3 Rev B10, Indigo2 5.1 and 5.3 Rev E, Octane, Origin 200/2000 (6.156) and Origin 300/Fuel/Tezro (6.210) | Which code is stable across builds, what a small change touches, names and types moved from one revision to another |
| IRIX kernels, standalone programs (`sash`, `symmon`, `ide`, `fx`, `boot`) and libraries, many with symbols or `.mdebug` tables | Callers of the ARCS vector and the PROM's private vectors, so argument types, error codes and call order; identical library code, so names; compiler version and flags from the object comments |
| IRIX 6.5.7 source, read by the reverse-engineering (RE) repositories | Structures, constants, routine behaviour, module boundaries, as facts in our words and generated headers. Implementers never open it (see "Source-derived specifications") |
| RE repositories (chips, sysco, crime and the rest) and `sgi-retools` | Generated headers and JSON for registers, `facts.py`/`hostfacts.py` per-routine call, constant and branch sheets, `mdebug.py`, Ghidra import and export scripts, m2c driver, promkit unpackers for 17 images, function-family matching by code hash |
| Published manuals and shipped IRIX headers | ARCS structures and calls, MIPS ISA, device manuals |
| SGI's compilers: the Library's acquisition manifests list MIPSpro 7.2 for IRIX 6.2 (held status not checked) and IRIX install media carry the compilers; the run tool boots IRIX guests | A way to compile C the way SGI did (see avenue 1) |
| `tools/promdiff`: per-routine Unicorn scenarios, mutation check, coverage lists; `tools/compare`: whole-boot trace comparison on QEMU and iris | The oracle every avenue below ends at |
| `tools/pack`: `funcmap.py`, `modmap.py`, `datamap.py`, `asmgen.py`, `overlay.py`, `freelink.py` | Function lists, mixed images (SGI's bytes with ours laid over), data maps, the interim `naked_asm!` generator |

Measured on shoji `6dcfc91b`: 5,607 `naked_asm!` items remain in `ip22` (579, covering both the IP24 and the Indigo2 Rev E modules), `ip27` (1,058), `ip30` (294) and `ip35` (3,676),
and 3 in `ip32`. Function lists: IP24 1,283, IP27 1,336, IP30 1,767, IP35 1,489, including inline-text entries. The O2 firmware
is the furthest along: its module map lists 91 of 91 modules rebuilt. Two reads of the images: the Origin base I/O monitor's
ELF header is ELF64, big-endian, MIPS IV (flags 0x30000000, no ABI bits), and the Indy and O2 crates target o32 (MIPS III and
MIPS IV with 32-bit registers). The compiler behind any of them is not recorded anywhere in the tree.

## Constraints that shape every avenue

- The output is Rust that builds big- and little-endian from one source, and the build makes the whole image without an SGI
  image as input. Today the data tables, strings and fonts still come from the user's image (`datamap.py`, `assets.d`). That
  is a separate track; this document is about code.
- Raw decompiler output, m2c output and matching C are private intermediates. They stay in scratch and never reach a commit,
  as [the pipeline design](../designs/prom-rust-pipeline.md) already says for decompiler output. Only the Rust ships.
- The comparer treats stack-frame and return-address stores as a declared divergence class. Hand assembly stays only where
  Rust cannot express the operation (CP0, cache, TLB, exception and reset entry), written from our own spec.
- Many `naked_asm!` bodies exist because a frame, a hazard slot or a delay slot is itself part of the routine's observable
  behaviour in a mixed image (SGI callers, our routine). Once every caller is ours, those constraints relax. Bottom-up order
  (leaves first) and a final relayout step belong in the plan.

## Avenue 1: matching C built with SGI's compiler, then C to Rust

**Idea.** Write C that SGI's own compiler turns into the same bytes as a PROM routine. A byte-identical function is
equivalent on every input, which no test set proves. Then translate the C to Rust and check that step with the harness and with
host-side differential fuzzing of the C against the Rust.

**Needs.**
- The right compiler and flags. Unknown for each PROM. SGI's o32 code came from the older ucode compilers (IDO is that family)
  and n32/n64 code from MIPSpro ([MIPSpro 64-Bit Porting and Transition Guide](https://irix7.com/techpubs/007-2391-006.pdf), as
  summarised by a search result). Our Indy and O2 crates are o32 and the Origin PROMs are n64, so Indy and O2 are candidates for
  IDO and the Origin and Octane PROMs are not.
- Compiler access. [ido-static-recomp](https://github.com/decompals/ido-static-recomp) turns IDO 5.3 and 7.1 into Linux
  programs (release 1.5, 2026-11-30). It does not cover MIPSpro n32/n64. For those: an IRIX guest on QEMU or iris, or
  [qemu-irix](https://github.com/n64decomp/qemu-irix) user-mode targets (`irix`, `irixn32`, `irix64`; last push 2024-08-06, so
  *unverified* that it runs MIPSpro 7.x). No public work was found on matching MIPSpro n32/n64 output; decomp.me's compiler
  list could not be fetched (the API refused the request), so its MIPSpro coverage is unknown.
- Splitting into function-sized units (we have `funcmap.py`), relocation-aware comparison
  ([objdiff](https://github.com/encounter/objdiff) 3.8.3, 2026-10-19; [asm-differ](https://github.com/simonlindholm/asm-differ)),
  and for near misses [decomp-permuter](https://github.com/simonlindholm/decomp-permuter) (MIT; IDO-aware) and
  [n64-decomp-workbench](https://github.com/akratch/n64-decomp-workbench) (CC0; IDO 5.3 and 7.1 pass replay, mismatch
  classification). [m2c](https://github.com/matt-kempster/m2c) gives first drafts (GPL-3.0; fine for private use; our toolchain
  image already carries a fork).

**How real projects run it** (all N64, PS1, PS2; none is firmware):
- Snowboard Kids (N64, IDO 5.3): 2,145 functions in about 84 days. m2c alone matched 17 of 1,830; about 4.8% of function-matching
  commits needed expert help; the author estimates progress would have stalled near 89 to 90% without that. Libultra
  (over a hundred segments) was named by signature matching first and then matched from known source. Per-function working
  directories, four parallel worktrees sharded by hash, a deadline visible to each agent, a shared learnings file, hooks that block
  edits to the checksum and to tests, and a similarity search that offers already-matched look-alikes as references.
  Dollar cost is not published ([84 days](https://blog.chrislewis.au/decompiling-a-nintendo-64-game-in-84-days/)).
- Snowboard Kids 2 (GCC 2.7.2): about 25% to 58% in one pass, about 75% after a workflow revision, then a long tail: agents give
  up on functions over about 1,000 instructions; display-list macros and matrix maths resist; the permuter was dropped because it
  produces odd code and agents chased its percentage by deleting calls
  ([long tail](https://blog.chrislewis.au/the-long-tail-of-llm-assisted-decompilation/)).
- Brave Fencer Musashi (PS1): 218 byte-identical binaries reported, Ghidra driven over MCP, emulator traces for overlays, a
  "compiler idiom cookbook"; self-reported ([BFM-decomp](https://github.com/Druthulu/BFM-decomp), via a secondary summary).
- Retrobench scores agents on byte match of IDO output; the best reported mean is 98.4% and the 1,600-instruction target scored
  92.2% ([retroreversing summary](https://www.retroreversing.com/ai-assisted-decompilation), operator-reported; the board moves).
- Agent skills and tools to read for design: [decomp-skills](https://github.com/Ketbome/decomp-skills) (MIT; loop: pick smallest,
  show, check, revert on failure, commit only on a whole-file match), [nigel](https://github.com/cdlewis/nigel), RetroReversing's
  [decompdecomp](https://github.com/RetroReversing/decompdecomp) and [decomp-repair](https://github.com/RetroReversing/decomp-repair)
  (both AGPL-3.0: read, do not copy).

**Gives.** Per routine: C with real variables, types and control flow (m2c plus an agent), plus a proof that the C means what
the PROM does, exhaustive over inputs. The compiler's own flags and quirks become documented facts. For library routines the
match often falls out of a donor object (avenue 3).

**C to Rust.** Three checks, cheapest first.
1. Host differential fuzz: compile the matching C for the host against a stub memory model, run the Rust against the same model
   on the same inputs, compare outputs, stores and device accesses. This is native speed and needs no emulator.
2. The existing promdiff scenarios against the PROM image with our routine laid over it.
3. [c2rust](https://github.com/immunant/c2rust) (v0.22.1 on 2026-02-11, repository pushed 2026-12-11) gives a literal, unsafe
   translation of the C. Its output is a second oracle, not the shipped text: its README calls it the first step of a migration.
   It targets C99 and `libc`-using code, so freestanding firmware needs adaptation (*unverified* how much). LLM translation of
   the matching C is the likely main path; [VERT](https://arxiv.org/pdf/2404.18852) (C to WebAssembly to Rust through rWasm as an
   exact oracle for an LLM's Rust) is the published pattern.
Evidence that the last step needs strong checks: of 34 LLM C-to-Rust translators surveyed in November 2026, eleven were
re-tested and all eleven shipped defective translations, 86 of which the tools' own checks had accepted
([2611.23839](https://arxiv.org/abs/2611.23839)).

**Cost.** Medium to high per routine, dominated by agent attempts on the hard tail. Low machine cost. One-off: compiler
forensics (version, flags, link order) per PROM family.

**Risks.**
- The compiler may not be IDO, or may not be obtainable as a runnable Linux tool (Origin, Octane).
- Hand-written assembly and routines with inline CP0 or cache operations cannot be matched from C. They stay as the allowed
  assembly, written by us from a spec.
- The match proves the C, not that the C avoids fake tricks (register-forcing, dead code). Review the C once before translating.
- C to Rust loses the compiler's frame layout; the declared divergence class covers that for the harness.
- The PROM objects were linked in an order and with `-G` and section settings we do not know; one-function-at-a-time matching
  avoids that but cannot detect cross-function effects (shared constants, merged strings).

## Avenue 2: typing and naming the lift from RE facts

**Idea.** Feed everything the RE repositories and shipped material already know into the analysis so a lift or a draft is typed
and named by tools, not by an agent guessing.

**Needs and gives.**
- Register and field headers (`generated/c`, `generated/json`, the Rust register crates): name every device access in a routine
  by site (`device_accesses` in the code file the pipeline design defines).
- Shipped headers and manuals: ARCS structures and calls (system parameter block, firmware vector, configuration tree, memory
  descriptors, directory entries, file calls). Generate Rust definitions from them mechanically.
- `sgi-retools` already has the Ghidra scripts (`ApplyStruct`, jump-table and `gp` recovery, `ReMdebugImport`) and `mdebug.py`
  for `.mdebug` types and procedure signatures of donor binaries. `hostfacts.py` gives per-routine calls with argument
  registers, constants and block structure; its README says to base offset, condition and argument claims on it, not on
  hand-reading.
- Names from strings: PROM messages carry routine names (the O2's `<post1> <SizeMEM>` style prefixes; `hal-debug-strings.txt`
  holds the equivalent for HALs). Extract and attach them by tool.
- Type inference by tools where nothing names a type: Ghidra propagates types between callers and callees by default;
  [retypd](https://github.com/GrammaTech/retypd) (GPL-3.0, last push 2024-01-14, so quiet), BinSub
  ([2409.01841](https://arxiv.org/pdf/2409.01841)) and [TypeForge](https://github.com/noobone123/TypeForge) (Ghidra extension for
  structs) exist. A 2025 benchmark of Hex-Rays, Binary Ninja, Ghidra, angr and retypd found Hex-Rays best overall
  ([SURE 2025](https://sure-workshop.org/accepted-papers/2025/sure25-8.pdf)); a 2026 study had retypd ahead of Ghidra on two struct
  tasks and behind on a third (both read through summaries).
  On 32-bit and 64-bit firmware with few structs and many tables, expect the RE facts to beat inference; use inference to find
  fields nobody named.

**How it plugs in.** Produce, per routine, a context file (struct definitions, prototypes, named globals and registers) and use
it in three places: m2c's context input for draft C (avenue 1), the typed variable layer of the lift (avenue 5), and the prompt
of any LLM step. The types, not the decompiler's prose, are what carries over.

**Cost.** Low once the importers exist; the generated headers are the expensive part and are done for most chips.

**Risks.** Register-layout headers say nothing about PROM-private structures, which need avenue 3 or 4. Names from strings are
sparse. Inference can invent a field that looks real; every inferred type is graded `inferred` until a trace shows it.

## Avenue 3: IRIX callers, library twins and other PROM revisions

**Interfaces from callers.** The kernel, `sash`, `symmon`, `ide`, `fx` and the loaders call the ARCS vector and the private
vectors with typed arguments. Collect every call site by vector index (retools' `resolve_got`, `hostfacts` and the Ghidra export
already give call sites and argument registers). Their `.mdebug` or symbols give prototypes. The result is a typed contract for
each exported PROM routine that does not depend on reading the PROM. The same callers are free test inputs: real argument
values from running a guest through the model, recorded as scenario seeds.

**Library twins.** SGI's PROMs and its standalone programs share library code. Where a PROM routine's code, with relocations
masked, equals a routine in an IRIX binary that has symbols and types, the name, prototype and often the compiler version
come with it. `inventory.py` already admits family members by code hash across binaries (its "bulk family" entries). Signature
matching of this kind is routine in console decomp: [n64sym](https://github.com/shygoo/n64sym) finds SDK library functions in a
ROM from signatures built from the library's objects; Snowboard Kids used it first. The pattern is "find the library first,
then match the rest". Compiler comments in the donor objects (`.comment`, `.MIPS.options`) identify the version, which settles
avenue 1's open question for those routines.
Routines of public lineage (string and memory functions, number conversion, sorting) can be written from the C standard and
BSD sources instead of from SGI's code, and checked by the harness. This takes a large share of any firmware image off the
translation queue.

**Other revisions.**
- Unchanged routines at different addresses give name and type transfer: match with relocations masked, copy names, prototypes
  and specs from the revision that has them. [coddog](https://github.com/ethteck/coddog) (opcode-sequence similarity, Apache-2.0,
  last push 2026-07-07) does this for console projects; Ghidra's BSim and Version Tracking do it inside Ghidra; retools' promkit
  design already plans `matches` records between revisions. [BinDiff](https://github.com/google/bindiff) (Apache-2.0, push
  2026-12-16; last release v8, 2023) and [Diaphora](https://github.com/joxeankoret/diaphora) (AGPL-3.0) are alternatives, both
  interactive.
- A small difference between two revisions shows intent: a changed constant, an added check. The pair of 4.12 and 4.13 or of
  Indy 5.0 and 5.3 is a free diff of what the author changed.
- A translation that passes the harness on two revisions where the code is the same, and on both where it differs only in a
  constant, is stronger evidence than one pass on one image. Make the harness run each routine against every revision that holds
  it (the Indy and Indigo2 pairing in `ip22/prom/reve-map.txt` is the start of that).
- Five machine families share libraries. A routine rebuilt once for the Indy is a ready, tested draft for the Indigo2, O2 and
  Origin crates; matching by similarity finds the twins.

**Cost.** Low machine cost, moderate engineering to wire the matches into the routine lists. Pays on every other avenue.

**Risks.** Similar is not equal: a twin may differ in one branch. A match proposes; the harness decides. Source drift between
revisions can mean the revision we hold for scenarios and the one a spec was written for are not the same.

## Avenue 4: source-derived specifications (clean room)

**Owner decision, December 2026.** The IRIX 6.5.7 source holds the source of most SGI PROMs, and its use is approved on a
clean-room basis. Readers turn it into facts and per-routine specifications in the RE repositories; shoji implementers work
only from those. Which PROMs the source covers, and which units and revisions, is **pending**: the graphics RE owner is
producing that inventory. Until it lands, nothing here claims coverage of any PROM, and the owner's "most of them" is a statement,
not a measurement.

**What readers produce, in the RE repositories, in their own words.**
- Structure layouts and constant sets as generated headers (the publish-safe pipeline in `tools/defs` already forbids vendor
  paths, routine names and raw addresses in them).
- Per-routine specifications: inputs, outputs, effects in the order that matters (device access order, retries, error exits),
  constants, callee roles, which structures it touches.
- Module partition: which routines belong together, under neutral module names. This turns a flat 1,300-function list into work
  packages, tells live code from code the image carries and nothing calls, and tells what is conditional.
- ARCS and private-vector interface tables, resource formats, which compile-time options the shipped PROM revision has on.
- The `irix-source.md` rules stay: names from the source are fine; no code, comments, copied layout, source file names or paths.

**How it combines with the other avenues.**
1. Types and names (avenue 2): source names and structures become the context file. This is the largest single gain: struct
   layouts and names that nothing else would supply.
2. Matching C (avenue 1): a spec narrows the search (the record is twelve bytes, the loop stops on a null entry) without handing
   over source. The C is written from the binary and checked by the compiler, so its provenance is the binary. The line to hold:
   a spec states behaviour, not statement structure. A spec that reads as pseudo-code is a paraphrase of the source and fails
   review.
3. Independent oracle: the harness compares binary to rebuild, so it only tests paths its scenarios reach, and stock boots reach few.
   A spec states paths the stock boot never takes; generate scenarios from it (error exits, boundary values) and use the binary
   as the answer. A disagreement between spec and binary is a finding: a bug in the spec, a revision difference, or an SGI bug.
4. LLM loops (avenue 6): the spec is the contract in the brief; the agent works from the binary's assembly and the spec, never
   the source.
5. Cross-check at scale: where a spec says a routine is library-lineage, route it to the public-source path of avenue 3.

**Version skew.** The source is IRIX 6.5.7 (released about 1999; date not checked). The Indy 5.3 image is 1996, O2 revisions run
1996 to 2002, Octane 2003, Origin 200/2000 2003, Origin 300 2004. A source-derived claim is a hypothesis about the revision
held until checked against its bytes: the binary decides, the source explains. The nearest binary in time (for the O2, 4.12 and
4.13, early 1999) is the revision to check against first, then diff forward and back (avenue 3). Grade each spec item with the
repository's six ratings and a second field, "checked against bytes of revision X", so implementers can tell confirmed from
inherited.

**Keeping the boundary in tooling.** Exists today: the written rules (`irix-source.md`; the one-line disclosure of which devices'
source an agent read), Library queries that take a `roots=` list, `leakcheck.py` (hosts and paths, optional decompiler
identifiers) and `check-publish-safe.py` for register headers. Proposed, none built:
- Separate roles by permission, not by instruction. Readers run where the source is mounted and have only RE repository
  checkouts; implementers run in a container with no source mount and a Library gateway whose allow list excludes the source
  roots for that identity, instead of trusting each prompt to pass `roots=`.
- A read ledger per spec page, kept in the RE repository and never shipped: which source units informed it. The implementer's
  brief records the spec pages used and the declaration "source read: none"; a failed run or a doubtful claim is checked against
  the ledger.
- A similarity gate in CI with access to a private index of normalised token shingles of the source (and of SGI decompilation
  text). It fails a commit whose added lines overlap, prints only pass or fail and a count, and never echoes a hit, so the check
  is not itself a leak path. It runs on RE repositories and on shoji.
- A spec format with required fields and a lint that rejects code-shaped content (statements, braces, loop headers as prose),
  and a cold read by a reviewer who never saw the source: "could someone write this routine statement by statement from this
  page?" If yes, rewrite.
- shoji's `AGENTS.md` says never to open IRIX source; it needs a line saying that readers work in the RE repositories under the
  rules above and that shoji implementers do not.

**Cost.** Reader effort per PROM, then cheap for implementers. The quality gate (cold read) is the real cost.

**Risks.** The boundary between a behaviour spec and a paraphrase is a judgement and models memorise code; the lint and the
shingle gate catch the obvious cases only. A contaminated agent cannot later implement the same unit, so the roles must stay
fixed. Source and binary can disagree on revision, so a spec can mislead if its "checked against bytes" field is skipped. The
O2 and Indy may have different coverage in the source; the pending inventory decides what the trial can test.

## Avenue 5: direct lift to Rust, then automated restructuring

**Idea.** Translate each instruction mechanically to a Rust statement over named registers, as the N64 recompilers do, then
raise the result to readable Rust with passes that each preserve behaviour and are checked by the harness.

**What exists.**
- [N64Recomp](https://github.com/N64Recomp/N64Recomp) (MIT, about 8,500 stars, push 2026-11-03) emits one C statement per
  instruction over a context struct, duplicates delay slots, turns jump tables into switches.
- [N64Rusty](https://github.com/mobdon/N64Rusty) (Apache-2.0, created 2026-11-24, no stars, *unverified* beyond its README)
  is the one MIPS-to-Rust recompiler found: VR4300 integer and floating point to Rust with delay slots, one function per guest
  function as `loop { match pc { ... } }`, and per-instruction conformance tests against a reference interpreter. VR4300 is
  MIPS III, close to our R4000 family. Read its design; do not depend on it.
- Decoding and semantics: rabbitizer and spimdisasm (MIT), Ghidra's SLEIGH through pypcode and libsla (the first survey).
  [rev.ng](https://github.com/revng/revng) (GPL-2.0, push 2026-12-11) lifts through QEMU's semantics to LLVM IR and typed C.
  [Remill](https://github.com/lifting-bits/remill) and [rellic](https://github.com/lifting-bits/rellic) (Apache-2.0; rellic's
  last push 2026-02-12) lift to IR and restructure IR into goto-free C; no MIPS lifter in Remill was confirmed.

**Our own pipeline, tool-driven.**
1. Decode with rabbitizer; build basic blocks and the call graph from `funcmap.py` plus jump-table recovery; fold delay slots.
2. Emit Rust per instruction over `u64` or `u32` locals in the routine's own ABI. Test the instruction lowering alone against
   Unicorn, per opcode and operand class, the way N64Rusty tests against its reference CPU. This is the one trusted component.
3. Memory access goes through the byte-order accessors the crates already use (`hw.rs`, `be.rs`). The lift marks each access
   RAM, device (from the register headers) or table (from `datamap.py`), which is what makes one source build both endians.
4. Passes, each re-run through promdiff: promote registers to locals (SSA-like renaming), remove dead moves and the frame
   stores the divergence class declares, fold constants and `lui`/`addiu` pairs, merge blocks, replace the `loop { match pc }`
   dispatcher with structured control flow (a relooper-style pass, or Ghidra's structurer as a read-only hint), turn jump
   tables into `match`, replace `hi/lo` pairs by named registers and constants from avenue 2.
5. An LLM step for names, comments of two lines, and idiom replacement, gated by the harness. A pass or an LLM edit that changes
   behaviour is reverted automatically.

**Gives.** Works on any ABI, compiler and hand assembly; no compiler needed. Every routine gets a first Rust version by tool
alone, so agents work on the rewrite, not the translation. Gives the per-routine facts (calls, constants, jumps) for free.

**Cost.** Medium engineering up front (lowering plus passes; the lowering is small, the passes are the work), then low per
routine. Machine cost is Unicorn runs.

**Risks.** The output starts as register soup and every pass is a place to be wrong; only the harness stands between a bad pass
and a bad image. Restructuring irreducible control flow from hand assembly needs the state-machine fallback. Floating point
is soft-float in the Indy target (`.word` encodings of `mtc1`); the lift must either model it or leave those routines to a
named allow list. Readability of the end result is unproven: no public project took a lift to idiomatic Rust.

## Avenue 6: LLM loops with gates

**State of the art, checked.**
- Loops that work have an exact, automatic referee. In console decomp the referee is bytes; that is why those loops reach 90%
  or more. Our referee is behaviour, which is weaker unless it is held out and mutation-tested.
- Two 2026 studies measure the gap. 5.4% of LLM-decompiled candidates that passed every provided test still diverged on fuzzer
  inputs, 13% in the worst corpus ([2609.05370](https://arxiv.org/abs/2609.05370)); all eleven re-tested C-to-Rust translators
  shipped defects their own checks missed ([2611.23839](https://arxiv.org/abs/2611.23839)). The remedy both give: compare full
  outputs on inputs the repair loop never saw, and confirm that the check can fail.
- [Rosetta](https://arxiv.org/pdf/2612.12500) (2026-12-08; Apache-2.0) trains with differential fuzzing as the reward and checks
  crash parity; x86-64 and ARM64 only. Open LLM decompilers (LLM4Decompile, SK2Decompile) were trained on x86 and ARM and report no
  MIPS.
- Interactive helpers exist: [GhidraMCP](https://github.com/LaurieWired/GhidraMCP) (Apache-2.0, 2026-10-10) and
  [ida-pro-mcp](https://github.com/mrexodia/ida-pro-mcp) (MIT; IDA is commercial). Our retools wrap Ghidra headless already.

**Loop design for shoji.**
- One routine per task, in its own worktree, with: the assembly, the facts sheet, the context file (avenue 2), the spec page if
  there is one (avenue 4), the twin's Rust if avenue 3 found one, and similar already-accepted routines as references (Lewis's
  similarity retrieval).
- Gates in this order, each failing closed: build; promdiff scenarios; mutation check (every immediate change caught, as
  `--mutate` does); held-out fuzz; coverage of the original's reachable instructions (`--cover`); no `naked_asm!` outside the
  allow list; leak scan. Accept only when all pass, then run the whole-boot comparison for the slice.
- Held-out means three things: a scenario generator the translator cannot read or edit, fresh seeds each run, and, where
  possible, other revisions' images. Make the harness, scenarios and expectation files read-only to the agent and block edits
  to them by hook; Lewis reverted later work after an agent edited the checksum to fake a match, and decomp.wtf's judge tests
  check for stale match records and wrong constants ([tests](https://github.com/i12bp8/decomp.wtf/blob/main/tests/test_fork_judge.py);
  the project was discontinued 2026-10-15, per a secondary page). Test the gate by feeding it a deliberately wrong routine per batch.
- Stop rules: a fixed attempt budget, escalate model once, then queue for a person; log the compiler or tool command, revision and
  diff for each attempt. Reported for Snowboard Kids 2: the 85th percentile of successful matches took 28 attempts, one took 87.
- Models: cheap models for mechanical passes and naming, stronger models for the tail, per the repo's model rule. An unattended
  strong-model loop can exhaust a plan within days (reported by Lewis); budget by routine, not by session.
- A shared learnings file per compiler and per family (Lewis's file, the BFM cookbook) so later routines reuse earlier findings.
- Adversarial review before accept: a second agent tries to find an input where the Rust and the stock routine differ, using
  the fuzzer and the spec.

**Cost.** Highest per routine, lowest engineering. Stable only inside the gates above.

## Avenue 7: other practice from real projects that applies

- Library first: identify and take the library routines before hand work (avenue 3).
- A whole-image check in CI, not only per routine: matching functions can still link into a mismatch. Ours is the whole-boot
  trace comparison and the byte-compare of replaced images; keep it per slice.
- Progress tables per machine (functions rebuilt in Rust, in asm, hand assembly allowed, never reached), generated by `modmap.py`
  style tools and tracked in CI, the way decomp projects publish percent matched.
- Rank the queue by similarity to accepted routines, not by size alone; size-only ordering stopped helping in the long tail.
- Per-instruction conformance tests for any lifter against Unicorn, kept in CI.
- Round-trip first: a lossless disassembly that reassembles to the same bytes is the zero rung
  (the public ip32prom-decompiler project, readable in the Library, does this for the O2). `asmgen.py` is that rung for us; keep it as the
  fallback for routines the other avenues fail on, behind the allow list.
- Emulator evidence beats guessing: traces from QEMU and iris, as BFM used a PS1 emulator for overlays, feed scenario seeds and
  settle revision questions.
- Coverage-guided fuzzing of the Unicorn harness with [unicornafl](https://github.com/AFLplusplus/unicornafl) (Apache-2.0, push
  2026-12-14) to find inputs the scenario author did not think of; [Kani](https://github.com/model-checking/kani) (Apache-2.0)
  can bound-check the small pure routines of the Rust side. Both are additions to the harness, not replacements.
- Avoid in the shipped text: permuter-style odd code; the permuter only on private matching C and only near the end.

## How the avenues differ

| | 1 Matching C | 2 Typed context | 3 Callers, twins, revisions | 4 Source specs | 5 Lift and restructure | 6 LLM loops |
|---|---|---|---|---|---|---|
| Needs a compiler | yes | no | no (reads its marks) | no | no | no |
| Needs new tools | little | importers | matchers, harness runs per revision | ledger, gates, lint | lowering, passes | gates, orchestration |
| Works on hand assembly | no | yes | yes | yes | yes | yes |
| Works on n64 Origin and Octane | only with MIPSpro access | yes | yes | yes | yes | yes |
| Proof it gives | bytes (exhaustive, for the C) | none | name and type evidence | oracle independent of the binary | per-instruction tests plus harness | harness only |
| Best use | Indy-style o32 code, library code | every routine | library and repeated code | specs, structs, work packages | the default first Rust | the tail and naming |
| Main risk | compiler unknown | sparse names | similar is not equal | boundary and skew | readability | gate too weak |

## Recommended combination

Use a router, then the cheapest avenue that clears the gates for each routine. This is a recommendation from reading, to be
confirmed or overturned by the trial.

1. **Classify every routine by tool** (a script over the function lists): size, loops, calls, device access, floating point, CP0
   or cache use, jump tables, library-twin hash, spec available. Output a queue with a route per routine.
2. **Build the context** (avenues 2 to 4) once per family: struct and register context files, names from strings and twins,
   revision matches, interface contracts from callers, source-derived specs where they exist.
3. **Library and public-lineage routines**: route to twins and standard-library implementations, check by harness. Smallest
   effort, largest count.
4. **Everything else gets the lift first** (avenue 5), so every routine has a tested Rust draft from a tool, with the frame
   stores declared. This also replaces `naked_asm!` quickly for routines whose hazard and frame details do not matter once the
   callers are ours.
5. **Where the compiler is available and matches** (Indy and O2 first, if the trial confirms IDO or its relatives): matching C
   for routines where the lift's output is unreadable or the routine is large and risky. Its proof of the C is worth the cost
   there, and the C-to-Rust step is checked by host fuzz plus promdiff.
6. **LLM loops** do the rewrite, naming and the tail, inside the gates; cheap models first.
7. **Hand assembly** remains only for the CP0, cache, TLB and entry code, written from specs, with each routine on an allow list.
8. **Gates are shared and read-only to agents**: promdiff scenarios with mutation, held-out generator, other revisions where
   code is identical, instruction coverage, whole-boot comparison, `naked_asm!` count, leak scan, similarity gate.

What would change this: if the compiler cannot be identified for the Indy, avenue 1 drops to library routines only; if the lift's
passes cannot get below an agreed unsafe and goto-state density, avenue 1 becomes the main path for routines it can match; if the
source inventory shows no coverage for a PROM, avenue 4 contributes nothing there.

## Trial on the Indy and O2 PROMs

**Targets.**
- *Indy IP24 5.3 Rev B10* (`ip22/prom`, o32 MIPS III). Production target: the crate still holds 579 `naked_asm!` items (IP24 and Rev E together). The image dates from
  February 1996, an era IDO-class compilers plausibly cover (*unverified*). Scenarios exist in `tools/promdiff`
  (`scenarios_ip24*.py`) and slice comparisons run on iris.
- *O2 4.18 firmware* (`ip32/prom/firmware`, o32 MIPS IV). Calibration target: the Rust is already written from specs and 91 of 91
  modules are rebuilt, so the arms are scored against known-good Rust, and `tools/promdiff --machine ip32fw` scenarios exist. The
  sampled routines are removed from the working checkout, history included, so no arm can read the existing Rust.

**Step 0, before any arm, by tool and without agents.** Fingerprint the compilers: hash-match PROM routines against IRIX binaries
whose objects carry `.comment` data (avenue 3) and read the compiler version off the twin; then confirm by getting one real PROM
routine per machine to match byte for byte from C under that version and flags, or record that none does. This decides whether
arm A runs on each machine. It uses IDO through ido-static-recomp and, for MIPSpro, an IRIX guest.

**Sample.** 24 routines per machine, chosen by script from the function lists, stratified by size (under 30 instructions, 30 to 100,
100 to 300; none larger in the first trial) and by kind (pure computation, device access, loops over tables, calls, jump
table, floating point). The same routines on every arm. Routines on the CP0 and cache allow list are out.

**Arms.**
- **A, matching C then Rust:** m2c draft with the context file, agent loop against the compiler and objdiff-style comparison,
  permuter only for near misses, then C to Rust with host fuzz as the first check. Skipped per machine if step 0 finds no compiler.
- **B, lift then restructure:** lowering, passes, then an LLM naming and idiom step, gated by the harness.
- **Overlay, source spec:** for the subset of sampled routines that have a spec once the pending inventory lands, run A and B again
  with the spec in the brief. Reports what the spec adds; does not block the trial.
- The current method (agent writes `naked_asm!` or Rust from a spec) is the baseline; take its figures from the history of
  `pk_*` and the O2 modules where recorded. Token counts for it are *unverified* and probably not recorded.

**Acceptance for a routine on any arm** (same gates as above): builds; promdiff scenarios pass; mutation check catches every
changed immediate; 10,000 held-out generated inputs per routine from a generator and seeds the arm never saw, including other
revisions where the code is identical; every instruction the stock boot reaches is reached; no `naked_asm!`; leak scan clean.

**Record per routine and arm:** gates passed and the first that failed, attempts, wall clock, tokens by model, the divergence
classes used, lines of Rust, `unsafe` blocks, remaining `loop { match pc }` dispatchers, whether a person intervened.

**Decision rules, fixed before running.** Prefer the arm with the lower cost per accepted routine among those that pass every
gate; break ties on readability measured by the unsafe, dispatcher and line counts and a blind review of five routines per arm.
If neither arm accepts more than half the sample, the trial found the gates or the context too weak, and the next step is
avenue 2 and 3 work, not a choice of arm. Report the O2 results as calibration (known answer exists) and the Indy results as the
decision, and say where they disagree.

## Unverified and open

- The compiler and flags for every PROM; whether IDO 5.3 or 7.1 generates our MIPS III and MIPS IV o32 code; whether MIPSpro 7.x
  runs under qemu-irix or needs a guest.
- Which PROMs the IRIX 6.5.7 source covers and at which revision. Pending the graphics RE owner's inventory.
- Whether a lift can reach idiomatic Rust; no public example found.
- The figures from Snowboard Kids and Retrobench are authors' or operators' own, read through blog posts and summaries; the
  primary pages were fetched for Snowboard Kids but not the repositories' histories. BFM-decomp and the Retrobench score are
  secondary reports.
- c2rust on freestanding no-std C, N64Rusty's quality, qemu-irix with MIPSpro, decomp.me's compiler list, and whether decomp.me
  carries any MIPSpro preset were not checked.
- All cost statements about our images are guesses until the trial.
- The IRIX 6.5.7 release date is from memory.

## Sources checked 2026-12-20

Decomp and matching: [ido-static-recomp](https://github.com/decompals/ido-static-recomp), [n64decomp/ido](https://github.com/n64decomp/ido),
[qemu-irix](https://github.com/n64decomp/qemu-irix), [decomp-permuter](https://github.com/simonlindholm/decomp-permuter),
[asm-differ](https://github.com/simonlindholm/asm-differ), [objdiff](https://github.com/encounter/objdiff),
[n64-decomp-workbench](https://github.com/akratch/n64-decomp-workbench), [coddog](https://github.com/ethteck/coddog),
[n64sym](https://github.com/shygoo/n64sym), [decomp-skills](https://github.com/Ketbome/decomp-skills),
[nigel](https://github.com/cdlewis/nigel), [Snowboard Kids decomp](https://github.com/cdlewis/snowboardkids-decomp).
LLM use: the two Chris Lewis posts linked above, [RetroReversing's AI-assisted decompilation page](https://www.retroreversing.com/ai-assisted-decompilation),
[AI Signal's workflow page](https://aisignal.day/en/ai-game-decompile-howto-2026/).
Lifting and translation: [N64Recomp](https://github.com/N64Recomp/N64Recomp), [N64Rusty](https://github.com/mobdon/N64Rusty),
[c2rust](https://github.com/immunant/c2rust), [VERT](https://arxiv.org/pdf/2404.18852), [rev.ng](https://github.com/revng/revng),
[rellic](https://github.com/lifting-bits/rellic), [Remill](https://github.com/lifting-bits/remill).
Types and matching across binaries: [retypd](https://github.com/GrammaTech/retypd), [BinSub](https://arxiv.org/pdf/2409.01841),
[TypeForge](https://github.com/noobone123/TypeForge), [BinDiff](https://github.com/google/bindiff), [Diaphora](https://github.com/joxeankoret/diaphora).
Verification: [2609.05370](https://arxiv.org/abs/2609.05370), [2611.23839](https://arxiv.org/abs/2611.23839),
[Rosetta](https://arxiv.org/pdf/2612.12500), [unicornafl](https://github.com/AFLplusplus/unicornafl), [Kani](https://github.com/model-checking/kani).
Compilers and ABIs: [MIPSpro 64-Bit Porting and Transition Guide](https://irix7.com/techpubs/007-2391-006.pdf).
