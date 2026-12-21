# Review: docs/designs/prom-rust-pipeline.md (a6ef74c003f), the reverse-engineering effort / promkit boundary

Reviewer: Sonnet. Scope: promkit boundary, the two-file split, the Ghidra and m2c export, chips spec pages,
clean room. Compared against promkit on sgi-retools `prom/promkit-core` at aa7c4ff (design and `tools/prom/`),
the `ghidra/import/sn2-prom` pattern and `ghidra/scripts/README.md`.

Not checked: I could not find any `platforms/*/prom-software.md` in the chips checkout I could reach
(origin/main at 08c8955de; `platforms/ip32` has `prom-rom.md`, `prom-environment.md`,
`prom-console-input.md`). The document cites `platforms/ip32/prom-software.md`. Finding 9 therefore compares
against the chips pages I could read plus the promkit design, not against prom-software pages. Anything that
depends on those pages is unverified.

## Verdict

Needs revision before it is the plan of record. The "File formats" section at line 796 states the right
decisions, but it is bolted onto 800 lines that still specify the old design (eight schemas, promkit owning the
function inventory and decompile export, strings as assets, a decompile schema, a trace consumed by the
inventory). The body and the decisions contradict each other in at least six places. Fixing that is a rewrite of
stages 1, 2, 3 and 4, not a footnote. Beyond the stale text there are three real design gaps: the cross-file key
is not defined, `code.json` mixes generated and hand-curated content, and the m2c reuse is not concrete.

## Findings

### 1. Stage 2 gives promkit work the decisions assign to the Ghidra/m2c analysis (boundary)

Problem. Stage 2 is headed "(promkit)" and the intro says the function inventory and decompile export are
"specified here for promkit's owner to build inside promkit". The decision is that `code.json` comes from the
Ghidra/m2c analysis. The promkit design is Python discovery before Ghidra, a Ghidra script that applies it, and
no code export at all. Its `Out of scope` and its pipeline end at manifest, facts, assets and Ghidra loading.
The "Where each piece lives" table also says sgi-retools holds "promkit and its two new schemas". Promkit does
not produce the decompile export in any form that exists; `ReDecompileExport.java` runs from
`re-run --ghidra-export`, not from promkit.

Fix. Say that promkit stops at `prom.json` plus the Ghidra import. Name a separate producer for `code.json`
(for example a post-script beside `ReDecompileExport.java`, driven by `re-run --ghidra-export --sgi-prom`) and
give it its own owner line. Delete "inside promkit" from the intro and stages 1 and 2.

### 2. Stage 1 still contradicts decided items (boundary)

Problem. Stage 1 proposes display strings as build-time assets keyed by message key, with a committable key to
address table. The decision is that displayed strings go in the Rust source. Open question 2 is marked decided
but the stage text is not changed. The audio asset is described as PCM compared sample for sample, and stage 5 and
the first milestone treat the chime as an extracted asset. The decision is that the chime synthesiser is in
shoji and promkit exports only tune and voice descriptors. Nothing in the design says what a descriptor is, which
promkit command emits it, or that the facts step must find the tune and voice tables. The promkit design's asset
index has `audio` as a WAV with a `rate`, so the promkit side also needs a change.

Fix. Remove the strings-as-assets paragraph. State that `prom.json` assets for audio are tune and voice
descriptors only, and add to the promkit design the descriptor shape and the finder (a new promkit item that this
design should list as a dependency, with an owner). Rewrite the audio rows of the verification table as
"synthesiser output vs PROM output".

### 3. `code.json` keys back into `prom.json` are not defined (two-file split)

Problem. Function records carry `segment` and an absolute `address`, and the image block carries
`manifest_sha256`. That is not enough:

- The O2 flash is one Ghidra program containing sloader and post1 at `0xbfc00000` and the firmware chunks at
  their run-time addresses. IO4 segmented images have several CPU payloads that reuse the same load addresses.
  The promkit manifest already has `programs[]`; function records name `segment` but not `program`, so the key is
  ambiguous for IO4.
- There is no rule to go from a function address to a region and a file offset. The golden for the 4.18
  firmware has regions with offsets that are not contiguous (rodata at file offset `0x48e78` after text of
  length `0x48e70`), which is why the true chunk offsets matter. A reader must map address to region to offset,
  and the text never says that is the join.
- Binding to `manifest_sha256` invalidates every `code.json` when only the promkit revision changes, because the
  manifest contains `tool.revision`. The existing promkit design binds downstream data to segment hashes.
- Cross-references such as `name_source: "prom-facts:vectors.firmware[31]"` and `fact: "environment.special"`
  use a syntax that exists nowhere.

Fix. Define the join once, in the schema: image sha256 plus program name plus address, with the address resolved
through `prom.json` regions; bind to `segment_sha256` and the schema version, not to a file hash. Define one
pointer syntax into `prom.json` (for example a JSON Pointer rooted at the file) and use it for `name_source` and
`fact`. Add a check (see finding 6) that every function lies in a region of its named program.

### 4. One schema name, two files; versioning and refusal are not specified (two-file split)

Problem. "Every file carries the schema name and version at the top" but there is one schema name,
`sgi-prom`, for two files. A reader cannot tell which file it has, and the refusal rule is not stated. The
promkit design says "a reader refuses a major schema it does not know"; that rule is not carried over, and
there is no minor-version rule. Also:

- Promkit already ships `prom-manifest/1` and 17 golden manifests, and has an `--sgi-prom` option and a
  `firmware_layout.py` layout both called `sgi-prom`. Reusing the same word for the schema, the layout and the
  flag makes `sgi-prom 1` ambiguous. The migration from `prom-manifest/1` and the golden files is not mentioned.
- Promkit's facts are one document per segment; `prom.json` is one per image. How per-segment facts merge, and
  which promkit command writes the combined file, is undefined.
- Where the JSON Schema file lives, who validates it, and when (promkit on write, the exporter on write, CI) is
  not said.

Fix. Add a `kind` (or two schema ids under one family, `sgi-prom/prom` and `sgi-prom/code`) plus one integer
major, with the rule: refuse an unknown major, ignore unknown fields in a known major. Name the schema path in
sgi-retools and require both writers to validate before writing. Say how the existing manifest and goldens
migrate (regenerate goldens, keep `prom-manifest/1` readable or not).

### 5. Formats beyond the two survive in the text (two-file split)

Problem. The closing paragraph says to read the old names "as sections of this layout", which does not work:

- `prom-modules/1` is a TOML file (stage 3) and `prom-spec/1` is a TOML header in each page (stage 4).
- The address map is a TOML file, and the divergence register and the asset lock file are further committed
  formats.
- Test vectors are JSON lines under `generated/prom/`, and `run_routine.py` plus Unicorn generate them in
  sgi-retools, while the decision is that exact algorithm checks are Rust unit tests in shoji.
- `prom-trace/1` is in `consumes` of the function inventory (see finding 7).
- `prom-decomp/1` is described in full, including a JSON schema, although decompiled output has no schema.

Fix. Delete `prom-decomp/1` and the stage 2 "Pseudo-C conventions" as a format. Fold module map into
`code.json` (finding 6) and drop the spec TOML header (use plain page front matter that carries only the image
sha256 values and status, or nothing). Move vectors into Rust test data in shoji, generated by a script that is
not committed output. State for the address map, register and lock file whether each is allowed as a shoji
internal file or must be cut; the owner decision was "the fewest that do the job", so each one needs a stated
reason or removal.

### 6. `code.json` mixes generated and hand-authored content (two-file split)

Problem. The module map is drawn by an Opus agent once per family and revised by hand, but the decision puts it
in `code.json`, which the analysis regenerates. A rerun with a new Ghidra version overwrites the curated part, or
the generator needs to read its own previous output. Cross-revision matches have a similar problem: the 4.8 file
holds matches into 4.18 (`match[].image`), so neither file can be final before the other exists, and BSim
similarity is a number that changes with BSim version.

Fix. Define the module map as the one hand-edited section: the generator preserves it byte for byte and fails if
a function gained or lost by re-analysis leaves it with a gap or overlap. Record matches in one direction only
(newer to older, or a canonical pair file) and record the BSim version. Add a `check.py` (finding 8) that
enforces "every function in exactly one module".

### 7. The function inventory consumes the trace; that is a cross-repo dependency (two-file split)

Problem. `consumes: prom-trace/1` and the per-function `observed` field make `code.json` depend on a run of the
stock PROM, and the trace format now lives in shoji. A sgi-retools schema that embeds a shoji format breaks the
standing rule that the RE repositories and shoji are self-contained and share only published artefacts. It also
makes `code.json` stop being a pure function of the image and the tool revision, which the determinism claim in
stage 2 needs.

Fix. Drop `observed` and the `indirect[].resolved_by: "trace"` value from the schema. Coverage and
trace-resolved indirect targets belong to the comparer in shoji, which can read `code.json` and report them
itself. If trace-resolved indirect calls must reach Ghidra, make them an optional input file with its own
version, not part of the committed `code.json`.

### 8. The Ghidra script convention does not match the SN2 import (Ghidra and m2c export)

Problem. The SN2 pattern is: Python finds facts, `SN2PromImport.java` applies them as a pre-script, and
`tests/check.py` re-parses the result with plain Python (the promkit design restates this for
`SgiPromImport.java`). The stage 2 export goes the other way (Ghidra to JSON) and the design gives it no script
name, no test, no `check.py`, and no statement of what `hostfacts.py` does versus Ghidra. Specifically:

- `mmio.resolved_by: "hostfacts"` implies a Python step inside code the Ghidra script emits; it is unclear
  whether Ghidra or Python writes the `mmio` list.
- Determinism ("byte-identical output") is asserted, but nothing says that Ghidra analysis is deterministic
  across runs; promkit's own claim is about unpacking, not analysis. No test is named.
- There is no boundary statement of which fields come from the private decompile run (instruction counts, leaf,
  noreturn, `decompile.status`) and which from the program database. `decompile.record_sha256` points at a
  private file that nobody outside the owner's host can verify.

Fix. Specify: a `ghidra/import/sgi-prom` import (already designed) that applies the facts; an export script
(new, named) that only reads the analysed program and writes `code.json`; a `tests/check.py` that reparses
`code.json` against `prom.json` and the schema, and a determinism test (run twice, diff). Say which fields come
from Ghidra versus Python, and drop `decompile.record_sha256` or replace it with a status enum that needs no
private artefact.

### 9. The m2c reuse is not concrete (Ghidra and m2c export)

Problem. The only statements are in the prior-art table ("worth a trial") and "a second decompiler writes the
same schema". The existing pipeline (`tools/Containerfile` pins spimdisasm 1.42.4 and m2c's pycparser; the
`ghidra/scripts/README.md` describes extractors that produce spimdisasm objects from IRIX binaries) is built
around IRIX objects, not flat ROM images with an address-window map. The design does not say:

- how a promkit segment and region become a spimdisasm input (vram base, function starts), and whether function
  starts come from Ghidra's inventory (then m2c depends on code.json, not the other way round);
- what m2c adds to a committed file. Its output is C text, which stays private. The only committable result is a
  per-function status or a disagreement flag, and the schema has no field for it;
- that the README lists failure modes that apply directly to PROMs: jump tables unusable without a base address,
  one rejected branch failing a whole extracted file, and static functions in stripped builds not extracted at
  all. The O2 PROM is stripped and flat, so these are the expected case.

Fix. Add a short section: input recipe from `prom.json` regions to spimdisasm, which tool writes the function
list, and the committed result (for example `decompilers: [{name, version, ok}]` per function). Set a trial
success criterion (functions decompiled by both tools, disagreement count) and note which README failure modes
are expected.

### 10. Spec pages: shape, grading and authorship (spec pages in chips)

Problem. The spec section is detailed, but:

- Grades. The text says "Grades follow the project's words: established, observed, inferred, unknown". The
  project's set has six ratings (those four plus software expectation and approximation). A PROM claim read from
  a decompilation or disassembly is a software expectation by the project's own rule, and the design does not use
  it. It also needs to say how a page's grade relates to promkit's facts grades (promkit grades only what the
  bytes show: established, inferred, unknown).
- Shape. Each module page carries a TOML header, a vectors path, and ten fixed sections. I could not find the
  per-board PROM pages named in the text (`prom-software.md`) in the chips checkout I reached, and the pages I
  found (`prom-rom.md`) are prose with graded headings and a Sources list. The fixed-section template and the
  TOML header are new patterns; "beside the existing per-board PROM pages" is not shown to be consistent with
  them.
- Authorship. The roles table has the spec writer and the translator both reading the decompilation, and the
  translator adds "Amendments" to the spec page. That makes the translator a writer of the spec, which breaks
  "one writer per file" and the independence of the spec as a check on the Rust. The decision that exact
  algorithm checks are Rust unit tests also makes the "Algorithms and constants" section partly redundant.
- Stale text. "If the owner later tightens the rule to specification only" and the rule's item 3 ("no longer
  the only input") are still framed as open; the decision is made.

Fix. Use the six ratings, name which grade a decompile-derived claim takes, and map promkit's three grades onto
them. Drop the TOML header; keep the section list short and say which sections are required versus optional,
checked against an existing chips page. State that spec writers own the page and translators send amendments to
the spec writer (or that translators may edit the amendments section only, as one named exception). Say that
exact constants move to Rust unit tests in shoji, and the page links them.

### 11. Clean room: where vendor material could reach QEMU, iris or shoji generated code

I found no instruction to commit decompiled text. The remaining exposures are narrower:

- **Vendor symbol names.** `name` comes "from the binary's own tables". Promkit's design also lets the Ghidra
  import "apply any names the payload carries (ELF or ECOFF symbol tables)". Those are vendor identifiers. They
  would land in a committed `code.json` and then in a translator's context. Add a `name_source` value for
  payload symbols and a rule that Rust item names are never taken from them; either keep them out of the
  committed file or mark the file as private to chips.
- **m2c identifiers.** The artefact patterns are Ghidra's (`FUN_`, `uVar`, `param_`, `local_`). m2c emits its own
  (`temp_`-prefixed temporaries, `phi_` variables, `D_` and `M2C_` names, `sp`-offset locals). I did not run m2c
  here, so the exact set is unverified, but the pattern list must be extended once m2c is trialled or the
  denylist check will pass m2c-shaped code.
- **Strings and test vectors.** `prom.json` strings carry vendor message text (promkit exports referenced
  strings). That is acceptable in chips under the promkit design, but the Rust rule is that displayed strings go
  in the Rust source: those must be written by hand in shoji, not pasted from `prom.json` by a generator that
  would put vendor bytes in shoji generated code. Say so. Vector corpora that contain table contents or
  captured outputs belong in shoji (private), not in chips or any public repository.
- **Nothing from this pipeline may reach QEMU or iris.** The design routes iris and QEMU only through runs and
  model fixes, which is right. State it as a rule next to the "Where each piece lives" table, since the address
  map and spec pages contain SGI addresses and are only safe in chips and shoji.
- **Local similarity scan** runs against the private pseudo-C and cannot run in CI. Fine, but it is the only
  guard against verbatim carry-over, so record that it is a pre-review step with a named owner.

## What is fine

- Verification by difference as the proof of 1:1, the trace and comparer in shoji, and the packer in shoji with
  promkit unpack as an independent check all agree with the decisions and with promkit's read-only rule.
- `ReDecompileExport.java` and the throwaway root for private output match the existing private-storage rule.
- Neutral names built from facts (`arcs_fv_31`, `cmd_boot`) match promkit's naming rule.
