# Review: PROM decompile-to-Rust pipeline design

Reviewed: `docs/designs/prom-rust-pipeline.md` at Launcher `a6ef74c003f` (the Launcher branch that first held these documents).
Line numbers are from that revision. A later commit (`971203445d8`) only names the schema and its two
files; it does not change any finding below.

Checked against: promkit design `5b2348b7` (`docs/designs/prom-toolkit.md`), and, because it turned out to
matter, the newer promkit branch `prom/promkit-core` `5d9f982` (fetched; its design page commit `ba0bfdc`
records the owner's one-schema decision and `tools/prom/sgi-prom.schema.json` implements it). Also the
research notes in this directory, `tools/launcher --help`, `docs/tool-index.md`,
`docs/origami-maintainer-guide.md`, `tools/plugins/pc-trace.c`, QEMU `31bd5b20a13`
(`hw/mips/sgi/sgi-machines.json`, `include/plugins/qemu-plugin.h`), sgi-retools `origin/main`
(`b0d982b`), iris and the project `CLAUDE.md`.

Ratings used: **blocker** (the design cannot be accepted as a contract until fixed), **should-fix**
(wrong or missing, fixable without redesign), **nit**.

Not verifiable here: every claim that rests on chips pages (`platforms/ip32/prom-software.md`: the 4 KiB
cache-as-RAM stack, RTC bytes `0x37`..`0x3f`, the 28-entry command table). chips is not checked out on
this host. I did not read the other review file in this directory, to keep this one independent.

## Counts

3 blockers, 17 should-fix, 7 nits.

## What I checked and found correct

- `tools/launcher run prom` has `--icount`, `--rtc`, `--state`, `--trace`, `--pc-trace`, `--emu-id`,
  `--mac`, `--serial` (ran `--help`). `tools/launcher plugin-build` exists. `analyze mgras-trace` and
  `tests/qtest/sgi-replay-test.c` exist.
- The Launcher analysis envelope fields (`functions`, `annotations`, `name_source`, `callers`, `callees`,
  `ranges`) are as described (`docs/analysis/README.md` lines 148-214), and "65 of 412 indirect sites" is
  there (line 75).
- sgi-retools has `ReDecompileExport.java`, `--bsim-db`, `hostfacts.py`, `facts.py`, `reading_round.py`,
  `fact_check.py`, `grade_readings.py`, `mips_shim.py`, `run_routine.py`, `tools/defs/` with a Rust
  generator, `leakcheck.py`. (Several sit in `tools/`, not `tools/chips/`; the design gives no path.)
- The chime comparison (0 mismatches of 124 288 words) is in
  the evidence store, `evidence/chimes-o2-20261105/README.md`.
- The `spike/rust-fw-hello` branch at `7eff4743` exists on the shoji remote (`git ls-remote`).
- `design/prom-toolkit` is `5b2348b7` and `prom/promkit-core` exists on the sgi-retools remote.
- Catalogue has the 4.8 image `820585be...` (`assets/prom-catalog.toml:197`).
- Firmware segment budget `0x5fffc` and the three-chunk load map are in `spike-prom-assets.md` 3.1.
- `check-doc-links` is clean and no banned word appears in the design.

---

## Blockers

### B1. The body still specifies what the owner cut; the appended section does not reconcile it

Sections: Summary (L24-44), Stage 1 (L162-170), Stage 2 (L172-280), Stage 3 (L282-304), Stage 4
(L306-345), Stage 5 trace format (L356-371), Stage 8 and "Where each piece lives" (L478, L717), Open
questions.

Evidence. The last section (L796-811) says "read [the eight names] as sections of this layout", but the
body is written as eight formats and an implementer follows the body. Specific contradictions with the
owner's decisions:

- **Displayed strings.** L164-170 and L424 say strings are extracted at build time and referenced "by
  message key ... never committed"; L719 says "no SGI assets or strings committed". Decision: displayed
  strings live in the Rust source. The "message key" mechanism, the key-to-address table and the
  string-asset lock are all dead.
- **Decompiled output has no schema.** L239-280 defines `prom-decomp/1` with a signature, a `lines` map
  and "Pseudo-C conventions applied by promkit" (renaming, MMIO comments, string comments). That is a
  schema plus a post-processor. L481 and L645-657 build the comparer's "line in the private pseudo-C"
  report on it. A second decompiler "writes the same schema" (L280): same contradiction.
- **Two analysis files.** Stage 2 defines `prom-functions/1` with per-function `callers`/`callees`,
  `indirect`, `observed`, `match`, `decompile`, `module`. The landed schema
  (`tools/prom/sgi-prom.schema.json` on `prom/promkit-core`) has a `code` file with five flat top-level
  arrays (`functions`, `calls` as an edge list, `device_accesses`, `matches`, `modules`) where every entry
  is `{address: {segment, address, offset}, grade}` and grades are the six ratings. The sample JSON at
  L183-218 would fail `promkit validate`.
- **Specifications.** L312-322 defines a `prom-spec/1` TOML header with a `vectors =` JSON-lines file.
  Decision: Markdown pages in chips, exact checks as Rust unit tests in shoji. L337-340 commits the
  JSON-lines vectors to chips.
- **Trace format and comparer.** L149, L481, L717 and L635 put the comparer and normaliser in
  sgi-retools; decision: shoji. `prom-trace/1` is still `prom-trace/1`.
- **Module map** L291-300 is a third TOML format (`prom-modules/1`). Decision: it is a section of the
  second analysis file.
- Summary L35-37 still says "Nine stages, each with a file format at its boundary" and "two new schemas
  defined here".
- Open question 1 (L815) still asks for names the owner has since approved; the "Open questions" list is
  stale on questions 2, 4, 5.

Fix. Rewrite, do not append. One page: stages as the work that happens; the two `sgi-prom` files described
by what they hold, with a pointer to `sgi-prom.schema.json` instead of a copy of a sample that will drift;
spec = Markdown page; trace = shoji. Delete `prom-decomp`, `prom-modules`, `prom-spec`, the pseudo-C
conventions, the string-key mechanism and the `lines` map. Change the promkit design pointer from
`5b2348b7` to the commit that records the one-schema decision (`ba0bfdc`).

### B2. The first milestone is not concrete as written, and one acceptance test cannot pass

Section: First milestone (L725-773), acceptance 5 (L760), Segment substitution (L466, L571).

Evidence.

- Step 3 ("firmware entry to the serial banner") has no cut point until the reference capture exists:
  "If the capture shows that this pulls in a large part of the image ... the slice ends at the last
  module boundary before the line" (L745-748). "Module boundary" is undefined at that point (the module
  map is a later stage). What serial text is first, and who prints it, is not known to the design: the
  serial text in `spike-prom-assets.md` section 2 starts with "Running power-on diagnostics...", and
  `arcs-vs-nt-arc.md` L525 lists "POST1 messages" among start-up text, so the first lines may come from
  SGI's `post1`, not the firmware segment, and the first line the firmware writes comes after most of its
  initialisation. A milestone whose scope is decided by a result it does not yet have is not testable.
- Acceptance 5 requires the mixed image (our `firmware`, SGI's `sloader` and `post1`) to match the stock
  trace on the cache channel "in order". The chunk copy to `0x81000000` and the cache operations after it
  are done by SGI's `sloader`/`post1` (`o2-feasibility.md` L294-296, inferred; I did not read the
  code), and their loop counts follow the load-map chunk lengths (text `0x48e70`, rodata `0xb290`, data
  `0xbee0`, `spike-prom-assets.md` 3.1). A Rust firmware will have different chunk lengths. Unless the
  link script pads each chunk to SGI's exact length, the copy loops and cache-op counts differ and the
  test fails for a reason that is not a defect. The design never says the chunk lengths are pinned.
- The milestone also bundles: the Rust sloader, a packer with both checksum rules, the capture
  extension, an iris cross-run, 4.8 as well as 4.18 (acceptance 8), a similarity scan and a promkit
  round trip. Eight acceptance tests, three of which depend on tooling that does not exist (see S3, S7).

Fix. Make milestone 1 the sloader slice only: reference capture (twice, stable), packer, Rust `sloader`
substituted into the stock image, acceptance 1, 2, 4 and the build checks. That is concrete and every
piece of it exists on paper today. Move "firmware to the first serial line" to milestone 2 and define its
cut by a function address from the reference capture, not by "module boundary". State that substituted
segments keep SGI's chunk lengths (pad to them) or declare the copy phase a normalised region. Move 4.8
and iris to later milestones.

### B3. The "independent of the model's fidelity" claim overstates what the comparison proves, and part of the observable surface is missing

Section: Summary (L28-34), Observable surface (L506-516), What counts as 1:1 (L522-534).

Evidence. Identical request streams make Rust and stock indistinguishable to the model. They make them
indistinguishable on hardware only if everything hardware reacts to is in the stream. Three things that
matter on hardware are invisible to a QEMU request stream, and the design does not list them:

1. **RAM stores that are not MMIO.** The surface compares MMIO, CP0, cache ops, UART, frames, persistent
   stores and "contract memory" only. The O2 PROM scrubs and tests memory (the spike's `hinv` and the
   POST1 messages; CRIME memory needs initialising before use on hardware, which QEMU RAM does not).
   Those are plain stores with chosen values. A Rust build that skips or shortens a scrub or test
   pattern produces a byte-identical request stream and a different machine on real DRAM.
2. **Caches, write buffers and ordering.** QEMU does not model them, so `cache` ops and `sync` have no
   effect there. The design logs `cache` ops (good) but not `sync`, and does not compare whether each
   load/store to DMA or contract memory used a cached (KSEG0) or uncached (KSEG1) address. Cached versus
   uncached on a DMA buffer is exactly the bug an emulator hides.
3. **Time.** Poll collapsing (L398-400) discards counts, which hides a loop that real hardware needs and
   the model never makes iterate (QEMU answers a status poll at once). The Timing channel (L516) covers
   only waits "the specification marks as timing-critical", so it depends on an analyst's judgement, the
   same weakness the comparison was meant to remove.

Fix. Reword the claim to what it is: "bit-identical device, cache and serial behaviour as the model
sees it". Add to the surface: a RAM-store extent map outside the firmware's own image (page-granular
written/not-written plus a content hash for ranges SGI writes with a defined pattern), `sync`, and the
KSEG attribute of accesses to contract and DMA memory. Make timing a rule instead of a judgement: every
loop that the stock code exits on a time condition is listed in `code.json` and compared as a duration
bound. Say in "What counts as 1:1" what the guarantee does not cover.

---

## Should-fix

### S1. Stage 2 rebuilds an inventory that existing tools already produce

Section: Stage 2 (L172-221), "What already exists" (L90-116).

Evidence. The design lists `hostfacts.py` for MMIO resolution and the analysis envelope for field names,
but not the tools that already produce the content:

- `tools/launcher disasm registers --object PATH` ("every device-register access an object makes, by offset
  from its base", ran `--help`); `FindWindowStores.java` (folded-base stores to a register window, with a
  `window` mode for constant addresses, `ghidra/scripts/README.md`); this is the `mmio` field.
- `DumpCallEdges.java` ("caller and callee per function and the indirect calls it could not resolve");
  `tools/object-indirect-targets` + `tools/object_indirect.py` (angr-driven resolution of `jalr`/`jr` for
  MIPS big-endian blobs); this is `callers`, `callees`, `indirect`.
- `tools/launcher disasm build/show/resolve` and `docs/analysis/<image>/` (function boundaries, notes).

The one real gap, documented in `spike-prom-assets.md` section 5, is that these tools treat the O2
firmware as one flat blob, so data addresses are off by 8 and `0x10`. The fix is to feed them promkit's
region layout, not a new inventory generator.

Fix. State that `code.json` is assembled from those tools' outputs over promkit's chunk-aware layout, name
them, and list what is new (the schema writer and the module map). That also removes most of the "two
promkit gaps ... specified here for promkit's owner" (L16-17).

### S2. Harness 4 overstates `run_routine.py` and contradicts the "exact checks are Rust unit tests" decision

Section: Harness 4 (L583-589), Stage 4 test vectors (L337-340), Address map `contract` (L443).

Evidence. `tools/chips/run_routine.py`'s own docstring: it copies a routine out of an ELF `.text`, builds
"a chip record ... with the window base at +8 and the chip-type halfword at +114", and logs accesses to a
RAM stub standing in for a register file. It is a chip-driver routine runner, not a general "run a shipped
routine on chosen inputs" tool, and it reads ELF symbols, not a flat PROM. The design also has the Rust
item "built as a MIPS object with the same calling convention" run in Unicorn beside the stock routine,
which needs a Rust-in-Unicorn harness, per-routine glue and a stable ABI for items that are internal Rust.
The owner decided exact checks are Rust unit tests in shoji.

Fix. Replace harness 4 with: run the stock routine in Unicorn once (private), record input/output pairs,
and commit them as constants in a Rust unit test that runs natively (`cargo test` on the host, `no_std`
crate with `std` tests). Say which part of `run_routine.py` is reused (the Unicorn setup and
`mips_shim.py`) and which is written (flat-image loading, an o32 calling-convention wrapper). Drop the
`contract = true` flag and the JSON-lines vector files.

### S3. The capture extension is larger than "extend `pc-trace.c`", and one "unknown" can be settled by reading a header

Section: Stage 5 capture sources (L373-394), Reuse table (L106-108).

Evidence.

- `tools/plugins/pc-trace.c` instruments only listed addresses (L19-20: "only the listed instructions are
  instrumented"), timestamps with `CLOCK_MONOTONIC` host nanoseconds (L23-24, `monotonic_ns()`), and is
  wired by `pc_trace_argv` in `tools/origami_lib/launch.py:574-600` to one `spec=` watch list and one
  output file, `pc-trace.txt`. A whole-boot MMIO and CP0 capture has no watch list, needs a per-memory-access
  callback, a MIPS decoder for `mtc0`/`dmtc0`/`cache`/TLB instructions, and a virtual-time source. That is a
  new plugin sharing a buffering idea, plus a new launcher option, not an extension.
- The trace `vt` field cannot come from host nanoseconds. Under `-icount shift=3` virtual time is the
  instruction count times 8 ns, so the plugin needs its own per-vCPU instruction counter.
- The design lists "does the plugin return I/O values" as the first unknown (L379-382, L779). The tree's
  `include/plugins/qemu-plugin.h:690` has `qemu_plugin_mem_get_value()`. And the QEMU trace events the
  design calls the fallback, `memory_region_ops_read`/`_write` (`system/trace-events:19-20`), already carry
  `value`, `size`, `addr`, `cpu_index` and the region name. So device-request capture needs no plugin; only
  CP0/cache/PC attribution does, and PC is "attribution only" (L401).

Fix. Make MMIO capture the existing `--trace memory_region_ops_read,memory_region_ops_write` with a
parser, and make the plugin a later step for CP0 and cache only. Say that `vt` is derived from a counter.
Delete the "first unknown" or reduce it to "confirm the values are right for I/O at 8 bytes".

### S4. The trace header and settings are wrong for the O2 launcher

Section: Trace format (L361), Nondeterminism (L547-556), First milestone (L730-731).

Evidence. The trace header example uses `"icount":"shift=0"`. In `hw/mips/sgi/sgi-machines.json` the `o2.1`
offering has `"clock": {"default-icount-shift": 3, "icount-shifts": [3], "default-rtc": "vm", ...}`, so
`--icount 0` is refused by `select_clock` (`tools/origami_lib/launch.py:1112-1121`); the default is
already counting at shift 3 with `--rtc vm`. The same offering lists four settings as `required: true`:
`password-clear-input`, `rom-at29c040a-protection`, `-lower-lock`, `-upper-lock` (the spike note says the
launcher refuses an O2 PROM run without them). The design names none. The flash lock settings change what
a flash-writing firmware sees, so they belong in the trace header.

Fix. Use `--icount 3`, record the four required settings and the `identity-eprom-file` input in the
header, and say the clock is a catalogue property of the offering, not a free choice.

### S5. How a mixed or seeded image reaches the run is unspecified and the obvious route does not work

Section: Nondeterminism "Persistent state" (L551), Segment substitution (L466), Milestone (L731).

Evidence. The maintainer guide (`docs/origami-maintainer-guide.md`, "Keep a machine's writable state"):
state is created from `--firmware` only when the directory does not exist, and "an existing directory is
reopened as the last run left it". The design's plan is "a fresh copy of one seed `--state` directory per
run" with "`console=d` and `AutoLoad=No` already in the `env` segment", plus mixed images built by the
packer. A seed directory copied from a stock run holds the stock `flash.raw`; `--firmware mixed.bin`
would be ignored. Also `spike-prom-assets.md` section 5: `--firmware` must lie under the assets root.

Fix. State the mechanism: the packer writes the seeded `env` segment into the image (the spike did exactly
that), each scenario starts with a fresh `--state` created from `--firmware`, and the "seed hash" is the
image hash. If a retained state is wanted, say the packer writes `flash.raw` into the state directory
and the launcher is given only the directory.

### S6. The fixed-address contract between flash segments is missing

Section: Stage 6 contract list (L425-428), Stage 7 packer, Milestone step 2.

Evidence. SGI's later segments call into flash code at fixed addresses: the first-stage entry at
`0xbfc00100`, and the five flash routines at `0xbfc015f0`..`0xbfc016c4` that the firmware patches into
ARCS vector slots 3-7 (`arcs-vs-nt-arc.md` L492-497, grade E). Exception vectors are at fixed offsets. The
`sloader` segment is `0x4000` bytes at `0xbfc00000` (promkit golden `11230c353cb14fcc.json`). The mixed
image test with a Rust `sloader` therefore requires the link script to place those entry points at
exactly those addresses with SGI's calling conventions. The design's "contract" list names only RAM
addresses (parameter block, vectors, descriptors).

Fix. Add "flash entry points and vector offsets" to the contract list, put them in `code.json` as module
entry points with their callers' segments, and make the link-script check part of the build checks.

### S7. The second-emulator check has no capture path and its independence is overstated

Section: Keeping the model's limits out (L600-603), Milestone acceptance 1 and 3 (L752-754, L756), table
L109, worked cases.

Evidence. `tools/launcher run prom` launches QEMU only (`tools/launcher.d/run/prom.py` takes `--src` QEMU
tree; no `--emulator` option). iris has `devlog.rs` modules and a gdb stub but no MMIO-request trace in a
fixed format, no TCG plugin equivalent and no instruction-count clock (grep of `src/` finds `icount` only
in the benchmark and JIT). Acceptance 1 and 3 require "every request the two models both log" and a
matching stock-versus-Rust run on iris. Independence: iris's O2 was written by upstream contributors, but
parts are ported from QEMU (`src/dev/mace_id.rs:18` "Ported from hw/mips/sgi/mace-id.c"), and the project
rule is QEMU leads, iris is ported afterwards (`CLAUDE.md`, hardware fidelity). Iris does matter for one
thing the design misses: it models an R5000 O2 (`docs/o2-ip32.md`), QEMU only R10000/R12000 (see S16).

Fix. Drop iris from milestone 1. Later, use iris for the serial and screen channels, which need no
tracing, and say what tracing iris needs before a request-level comparison. Replace "written separately"
with the true statement.

### S8. The normaliser is under-specified where equivalence is actually decided

Section: Normalisation (L396-404), Frames (L511), Nondeterminism (L558-565).

Evidence. Three cases the rules do not cover:

- "Consecutive identical reads of one register that end in a changed value" does not cover a poll loop
  that also reads a free-running timer or a second status register each iteration (interleaved reads
  never become consecutive), or a delay done by reading the CRIME timer until it passes a value. The
  stock and Rust loops run different iteration counts and read different timer values; neither collapses.
- Frame hashes at a sync point: the text window has a blinking cursor and the spike saw animation
  candidates (`spike-prom-assets.md` section 2, "a green block cursor blinks", "rate unknown"). Under
  instruction counting the two builds reach the same idle point at different virtual times, so the blink
  phase differs and the pixel-exact hash fails.
- The sync definition ("nothing but console-input status polls for a set virtual interval") is
  UART-shaped; on the graphical console the idle loop polls PS/2.

Fix. Define the normaliser as a short table: a delay loop is a record `{register, until-condition,
duration}`; timer-derived values are replaced by the decision they feed; frames are compared with the
cursor and pointer rectangles masked (the spike already masked the pointer corner) or sampled at a fixed
count of blink periods. Define the idle test per console.

### S9. The m2c trial has no input path, no pass criterion and no place in the schema

Section: Prior art m2c row (L124), Stage 2 (L279-280), Open question 4 (L822-823).

Evidence. The owner decision is "trial m2c beside Ghidra through sgi-retools' existing pipeline".
sgi-retools' "pipeline" (`ghidra/scripts/README.md` lines 3 and 21-40) is spimdisasm objects plus m2c for
IRIX ELF objects with symbols or DWARF; its extractors are per-workspace scripts (`tools/crime/
extract_crime_ddx.py` and similar) that call an `m2c/m2c.py` submodule checkout (`tools/setup-clone.sh:10,
77`; m2c is not in the toolchain `Containerfile`, which installs only pycparser for it). It documents
failures on stripped static functions and jump tables, both of which a flat PROM has. There is no
extractor that splits a flat image into per-function assembly. The design also says a second decompiler
"writes the same schema" (L280), which the owner's "no schema for decompiled output" rules out.

Fix. State the input path (a flat-image splitter over `.prom.json` regions that writes spimdisasm input,
by function from `code.json`), keep m2c output private text, and give the trial a pass criterion, for
example "functions m2c completes with no error that Ghidra marks incomplete, on the O2 4.18 `sloader`
and `post1`". If neither number is useful the trial ends.

### S10. Hand-authored and trace-derived data inside a generated analysis file

Section: Stage 2 `consumes`/`observed` (L190-191, L208-210), module map (L282-304), schema section.

Evidence. The `code` file is "from the Ghidra and m2c analysis" and "deterministic: the same manifest,
facts, trace and tool revision give byte-identical output" (L236). The design puts into it (a) the module
map, drawn by hand once per family by an agent, and (b) `observed` coverage taken from a run trace. A
regenerate overwrites (a). (b) makes a static analysis depend on a dynamic run on one QEMU build, so the
file changes whenever the emulator or scenario does, and a trace is not committed (L352-353).

Fix. Make the module map hand-edited input that the generator reads and checks (every function in exactly
one module), kept in a separate small committed list, or generated once and then edited with a check. Keep
coverage out of `code.json`; the comparer's report owns "which functions the scenario ran".

### S11. Dependency status of promkit is not stated, and the design reads against a superseded page

Section: Preamble (L13-17), Stage 1.

Evidence. The design says promkit "identifies and unpacks images, finds their tables, extracts assets and
loads Ghidra". On `prom/promkit-core` `5d9f982`, only `identify`, `unpack`, `validate`, the container
plug-ins and the `sgi-prom` layout of `firmware_layout.py` exist; the page `ba0bfdc` says "facts, assets
and Ghidra loading are not" built, and `tools/ghidra-export.py` has no `--sgi-prom` option there. Stage 2
cannot start without the Ghidra import (it is what maps the three chunks at the right offsets). The page
the design cites, `5b2348b7`, also still describes three schemas and a `tools/prom/` layout that has
moved on.

Fix. Add a short "what exists today" line with the commit, name the Ghidra import as the first dependency
of the inventory, and cite `ba0bfdc`/`5d9f982`.

### S12. The accuracy-first rule depends on a decompilation the spike showed is incomplete

Section: The rule on decompiled material (L47-78), Risks (L775-794).

Evidence. `spike-prom-assets.md` section 5: `object-analyze --decompile-all` decompiled 909 of 1,549
functions; "function boundaries are partial (the menu builder at `0x810123f0` sits inside a larger Ghidra
'function')", call targets print as `func_0xc000...`. The design's module check ("a function in the
inventory belongs to no module or to two", L302) and "every function the capture ran is covered" (L765)
both assume the inventory is complete and correct. No risk row mentions it, and the Ghidra-misses risk
(L788) covers only indirect calls.

Fix. Add a risk row with the 909/1,549 figure and the fallback (linear disassembly for the gaps, with
hand-set boundaries recorded in `code.json` at a lower grade). Make "functions Ghidra left incomplete" a
listed count per module, so the translator knows where the decompilation cannot be followed.

### S13. The shoji and Launcher boundary is undefined

Section: Where each piece lives (L713-723), Stage 5, Stage 8.

Evidence. Decision: trace format and comparer live in shoji. But the producer (the plugin or trace-event
parser, `run prom`, the QEMU build container, the catalogue settings of S4) lives in Launcher, which the
plan says shoji sits in "until the project has its own repository" and which is being wound down
(memory index: Launcher fades out; no cross-repo dependencies). The design does not say how a shoji
developer or CI job runs a scenario: a submodule of Launcher, a pinned container image, or a path. A trace
format defined in shoji but emitted by Launcher's plugin also inverts the dependency.

Fix. Define the boundary as a raw event log written by the Launcher capture (documented in the maintainer
guide, no shoji types) and a normaliser plus the `prom-trace` format in shoji that reads it. State how
shoji invokes `tools/launcher run prom` (and which Launcher revision it pins).

### S14. Audio is designed as extraction; the evidence says it is a synthesiser

Section: Assets (L167-169, L387-388, L472), Risks (L786).

Evidence. promkit's design (L395-409, L478) lists audio as a WAV asset "at the rate the PROM programs".
`spike-prom-assets.md` 3.9 and section 7 show there is no sample: the PROM holds 11 tunes of 32-byte voice
descriptors and a plucked-string synthesiser (`0x81000e08`, `0x81001368`) that must be ported and checked
against a capture. The pipeline design inherits the WAV assumption and treats audio as a channel to
compare, without saying the Rust must contain the synthesiser or that the voice descriptors are the
extracted data. Also the spike's `hinv` showed no audio node (no disk), so playback may not run.

Fix. Say: the sound is Rust code (synthesiser, written from the spec) plus tune descriptors extracted at
build time like fonts; verification is the sample comparison on whichever emulator plays it. Correct the
promkit asset kind `audio` in the schema's `asset.kind` description when this is settled.

### S15. Over-engineering: what to remove

Section: various. The owner just cut eight formats to two. In order of payoff:

1. **Address map extras** (L432-447): `spec_sha256` staleness tracking, `contract`, and `follows` (L640).
   Keep a two-column list (Rust item to SGI addresses). Staleness is handled by review of the changed
   spec page; hashing pages against items is machinery.
2. **Harness 5 (device replay)** and **harness 4 as designed** (see S2). Defer 5 until a graphics bring-up
   scenario exists; the design itself says the precedent is MGRAS.
3. **Harness 3 (ARCS client "of our own")** (L575-582): iris `cpu-tests/harness/arcs.c` (166 lines) and the
   toolchest ARCS probe already exist and the design names them. Reuse and extend; do not write a new one.
4. **Similarity scan** in Stage 7 (L469-471, L763): tokenised pseudo-C compare with a threshold "to be set
   from the first modules", local-only because CI lacks the export. The owner accepted close following;
   the denylist of decompiler identifiers (`FUN_`, `uVar`, ...) already in shoji's check is the useful part.
5. **Prior-art table** (L118-137): nine rows, five of them "does not fit"; the design admits the other
   tools' details were "known before another run; versions were not checked" and links to third-party
   blog pages. Keep one sentence on m2c and one on splat. Delete the rest.
6. **Worked cases and reuse tables** (L677-711): eight board families, five with no emulator, none with a
   consumer. The NT plan names the O2 and then Indy/Indigo2. Keep O2 and Indy; say the rest follow.
7. **Nine trace channels** (L359, L506-516): milestone 1 needs mmio, cache, cp0, uart, store. Add
   frame, audio, mem, handoff, timing when their scenarios arrive.
8. **Nine agent roles and four review points** (L615-643): `CLAUDE.md` already sets the delegation and
   review rules. Keep one paragraph on who may read the private export and the amendment rule; drop the
   table.
9. **`code.json` fields** that no consumer asks for: `leaf`, `noreturn`, `instructions`, `ranges: null`,
   `data`, `strings`, `decompile` status. The schema already omits them.

Effect: roughly a third of the page and two of the five new committed artifacts go away without losing a
stage.

### S16. Missing risks

Section: Risks and unknowns (L775-794).

Evidence and fix, one row each:

- **R5000 is not covered.** `o2-feasibility.md` B7: QEMU admits only R10000/R12000. The stock reset code
  has a separate PRId path for the R5000 (`o2-feasibility.md` L298-301). The owner's O2 and the NT target
  are R5000. The first-stage and cache bring-up for that CPU can only be compared on iris, with no capture
  (S7). Add the row; say the R5000 path is unverified until QEMU or iris can trace it.
- **Reference runs may not reach paths real hardware takes.** In the spike's disk-less run `hinv` listed
  no audio, network or SCSI node, the keyboard-layout dialog blanked the display, and clicks were ignored
  (`spike-prom-assets.md` section 2). Reference scenarios need disks, a network and input to cover those
  paths; the coverage report should be a milestone gate, not an afterthought.
- **RAM scrub, memory test and ECC init** are invisible to the request stream (B3).
- **Scale.** 1,549 functions and 93,971 instructions (spike section 5) in a 0x5fffc-byte segment; the
  design sizes nothing. Rust text for the same behaviour may exceed the segment budget, and the
  pinned-address data layout (S6) constrains the linker. The size risk (L783) says "measure at the first
  milestone", which is the sloader only.
- **Big-endian target untested.** The spike built little-endian only. The design builds big-endian first
  (L453-457); the BE target spec, doubleword inline assembly and stack behaviour are unproven.
- **Register-definition completeness.** The raw-address ban (L415-418) needs generated definitions for
  every register the PROM touches (CRIME, MACE ISA/PS/2/UART/one-wire/audio, GBE, flash command
  sequences). Any missing unit blocks translation of the module. Add a step "write the missing unit
  first" or allow a reviewed local definition.
- **Stack bound.** "From the compiler's emitted stack sizes" (L461-462) needs a call graph and cannot see
  indirect calls; say the check is a bound with a stated assumption, or check a fixed-size stack canary
  on the model.

### S17. The sgi-retools evidence order contradicts the pipeline's use of the decompilation, unstated

Section: The rule on decompiled material (L47-78).

Evidence. `ReDecompileExport.java` header: "Decompiler output is navigation. Nothing here makes it
evidence." `tools/README-analysis.md` and the promkit design L580 repeat it. The owner has decided that
translators may follow the decompilation closely, which does not conflict with grading (a fact in a spec
page still rests on bytes), but the design does not say which statement wins in sgi-retools' own pages, so
a reviewer of the spec pages will apply the old rule.

Fix. One sentence: decompilation is an input to translation and remains navigation for grading; a graded
claim in a spec page must be checkable against bytes or a trace.

---

## Nits

- **N1. The plan still says "clean-room rewrite"** (`docs/plans/windows-nt-mips.md` L25) while the design
  follows the decompilation closely. Edit the plan or say in the design which wins. The design is not
  linked from `docs/README.md` or the plan (`grep` finds no link).
- **N2. Six ratings.** `CLAUDE.md` mandates six (established, observed, software expectation, inferred,
  approximation, unknown). The design uses four (L20-21) and the schema already has six.
- **N3. `fact_check.py` is for per-routine role entries** (its docstring): it tests prose about one
  routine's calls and branches against a fact sheet. "Run it on a module page" (L343-345) needs per-routine
  entries or an adapter.
- **N4. Committed trace digests** (L352-353) go stale on every QEMU rebase ("traces from different builds
  are never compared", L556). Commit the scenario script and the expectations (serial text), not digests.
- **N5. The Opus module mapper** (L621) states a reason (partition across subsystems) but not that a
  cheaper attempt failed, which `CLAUDE.md` asks for before moving above Sonnet. Either start on Sonnet or
  say why it cannot reach the depth.
- **N6. The packer's language is unspecified** (L463-465). shoji's own tooling is Python; the comparer is
  in shoji too. Say so, and say the packer is the one reimplementation of the container checksums that
  promkit's unpack is meant to check independently.
- **N7. Dated references.** Stage and risk text cite "sgi-retools `origin/main` `b6db4a8`" (L92); `origin/main`
  is now `b0d982b`. Cite a commit and avoid the word "current".

---

## Notes on the owner's decisions

- Rust for shipped code, containers, no raw decompiled output committed: respected, except the
  `prom-decomp` post-processor (B1) and the committed pseudo-C-adjacent address mapping, which is fine in
  a private shoji.
- Strings in Rust source: contradicted by the body (B1).
- One schema, two files: contradicted by the body (B1) and the sample (S1, S10).
- m2c trial: no input path or pass criterion (S9).
- Big-endian first, then declared divergences: sound, and the divergence register is the right size.
  Keep it; make it the comparer's allow-list file so there is one list.
