# Re-review: docs/designs/prom-rust-pipeline.md, the reverse-engineering effort / promkit boundary

Reviewer: Sonnet. Document: the Launcher branch that first held these documents, `docs/designs/prom-rust-pipeline.md` (387 lines, fetched
2026-11-22). Compared against sgi-retools `origin/main` at 022bbbc (`tools/prom/`, `sgi-prom.schema.json`, `schema.py`,
`cli.py`, goldens, `docs/designs/prom-toolkit.md`), `ghidra/scripts/{ReDecompileExport,DumpCallEdges,FindWindowStores}.java`,
`ghidra/scripts/README.md`, `tools/Containerfile`, `.forge/workflows/ghidra-check.yml`, `tools/crime/extract_*.py`.
Nothing was built or run; every claim below is from reading files at those revisions.

## Verdict

Most of the first review is resolved, and the boundary is now right: promkit stops at `prom.json` plus the import, strings
are in Rust, one schema with `kind`, curated and generated content separated, trace out of the code file. The old design text
is gone. The design is not yet the plan of record, because the new `code.json` section describes fields and tool reuse that
the landed schema and the named scripts do not support. Four things need fixing first:

1. The field names and shapes in the stage 2 table do not match the landed `code_file` schema (`calls` has `from`/`to`, not
   site/target-or-null; `device_accesses` needs a segment address for a physical device address; `matches` has nowhere for the
   other image's address; `functions` and `modules` carry one `address`, not entry/end or start/end).
2. `DumpCallEdges` and `FindWindowStores` do not give what "reuses the edge walk and the window mode" implies. It is closer
   to a rewrite than a move into a helper class.
3. m2c writes into `code.json` after the file is produced, which contradicts "the export is the only producer", the curated
   preservation rule and run-twice determinism; and the jump-table step of the recipe uses the wrong source.
4. "Newer revision" is undefined, and a string compare gets the O2 pair backwards (`"4.8" > "4.18"`).

## Claim 1: promkit stops at prom.json plus its Ghidra import. Partly OK

Resolved: stage 1 and the stage table name promkit only for unpack, `assets` and the import; `SgiPromCodeExport.java` is a
separate producer with a named location. `prom/promkit-assets` descriptors are real (d8203b8, tune and voice, no WAV).
`SgiPromImport.java`, the facts finders and `re-run --sgi-prom` do not exist at 022bbbc (`ghidra/import/` holds only
kona-arm, mmsc-aout and sn2-prom; `ghidra-export.py` has `--sn2-prom` only). The design says so.

Remaining:

- **The address-to-offset formula is specified in this document and will be implemented four times**: the Java export
  (Ghidra address to `(segment, address)`), `promkit validate`, the m2c extractor, and shoji's comparer. That is a promkit
  concern (it owns regions). Fix: put one documented resolver in `tools/prom` (and the formula in the schema's `address`
  description, which today says only "resolves against the segments of the prom file") and have the other three call or copy
  it. Name the resolver as a promkit deliverable; it is not on the design's dependency list.
- **Zero regions and aliases.** The formula uses region `offset`, which is `null` for a zero-filled range, and
  K0/K1 aliases of one physical address (0x81... vs 0xa1..., 0xbfc... vs 0x9fc...) are not mentioned. State that an address in
  a zero region is rejected for functions, and that the key uses the form the segment's `load` or region `address` uses.
- **Promkit's own design contradicts this one on names.** `prom-toolkit.md` ("What each finder may not do") allows names from
  "the binary's own symbol tables", and the import "applies any names the payload carries (ELF or ECOFF symbol tables)". This
  document says vendor names stay in the private project. One of the two must change; see Clean room below.
- **Stale reference points.** The header says sgi-retools `main` is `a851fc44` and `promkit assets` "is on
  `prom/promkit-assets`". At the revision I read, `origin/main` is 022bbbc and contains it. Update both.

## Claim 2: code.json from SgiPromCodeExport.java, reuse, checks. Not concrete enough

**The scripts exist but do less than claimed.**

- `DumpCallEdges.java` (43 lines) writes `program, caller name, callee name-or-address, kind` as tab-separated rows. It
  records no call-site address, dedups per function by callee name (`seen.add("d"+n)`), prints `?` for every unresolved
  indirect call (deduped by site but without printing it), and has no `resolved_by`. The design's `calls` entry needs a site
  and a target-or-null per call. That is a different walk, not a move.
- `FindWindowStores.java` (257 lines) uses the decompiler for every function, so a function that fails to decompile
  yields no accesses (the design's own risk row: 909 of 1,549 functions decompiled). Its access mode emits `r` or `w`,
  width, and a folded constant for kseg0/kseg1/XKPHYS, and with no min and max offset it lists every constant address in the
  program. There is no read-modify-write class and no register name. The design's `device_accesses` wants both, and takes the
  name "from `tools/defs`", a Python tool in a different language from the Java post-script. Nothing says who joins them.
  CRIME and MACE accesses through a base register loaded from a table are tagged `field` or `chain`, not `window`, so the
  "window mode" misses them; the cross-check against `tools/launcher disasm registers` will report this on day one. Plan for
  it rather than treat it as a surprise.
- Moving each into "a helper class both scripts call" edits two scripts that the README says every IRIX workspace shares,
  and neither has a test under `ghidra/scripts/tests`. Say how the refactor is checked (a before/after diff of both scripts'
  output on a synthetic object), or write the new walks as new code and leave the old scripts alone.
- `decompiled` per function (`complete`/`incomplete`/`failed`) requires running the decompiler inside the post-script, a
  second decompile pass beside `ReDecompileExport`'s, or reading its output. Neither is specified. The decompiler has a
  wall-clock timeout (`ReDecompileExport` takes `timeout` in its spec), so under load a function can flip between
  `complete` and `failed`, and the run-twice determinism diff will flake. Fix: record a status that does not depend on
  wall-clock (decompile with a node/size limit, or leave the status out of the byte-compared fields), and say which.
- Address conversion: `ReDecompileExport` writes Ghidra addresses and `tools/ghidra-export.py` converts them to the
  published space afterwards. The new script writes `(segment, address)` directly, so it needs the region map itself.
  Say that it reads the same `prom.json` as `SgiPromImport` and from where.

**The schema does not match.** At 022bbbc the `code_file` item shapes are: `functions[] {address, grade}`,
`calls[] {from, to, grade}` (both `address` objects, `to` required and non-null), `device_accesses[] {address, grade}`,
`matches[] {address, image_sha256, grade}`, `modules[] {name, address}`. The design's table uses entry and end, site and
target-or-null, physical target, other image's sha256 and address, and start and end. Items have no
`additionalProperties: false`, so extra fields are allowed, but the required ones conflict: an unresolved indirect call
has no `to`; a device's physical address has no segment, so it cannot be the schema's `address`; a match has no field for
the matching function's address in the other image; a function has no `end`. The top-level object does have
`additionalProperties: false`, so a new top-level field (a `decompilers` or BSim version block) needs a schema change, and
the "readers ignore unknown fields" rule the first review asked for is not what `schema.py` does (it errors on unknown fields at
that level). Fix: edit the table to the schema's names, and list the schema changes needed (make `to` nullable, add
`target` (plain hex) for device accesses, add the other image's address to `matches`, add `end` and `name`/`name_source` as
optional) as a promkit-owned schema PR with a golden. State the forward-compatibility rule honestly: additions inside entries
are safe; top-level additions need a reader update.

**Hand-set boundaries have no home.** "Boundaries set by hand reach `code.json` graded inferred" (end of stage 2), but only
`modules` is preserved on regeneration. A hand-set function boundary in `functions` is overwritten by the next run, which is
the same generated/curated problem finding 6 raised. Either preserve those entries by address with a `curated` flag or drop
the sentence.

**Checks.**

- Run-twice determinism in the Ghidra CI job: the design is concrete about the intent, but `ghidra-check.yml` has one job
  (`ia64`), triggers only on `ghidra/**`, `tools/Containerfile.ghidra` and the workflow itself, and its checks do not cover
  `tools/prom`. A promkit schema change would not trigger it. Name the job, its synthetic image (the promkit design plans an
  O2-shaped one), and add `tools/prom/**` to the paths. Ghidra analysis is not guaranteed deterministic (the decompiler issue
  above; analyzer ordering); the plan should say what happens if the synthetic diff fails, not only that it runs.
- The SN2 pattern is a pre-script plus `tests/check.py`. This design gives the new import and export a `promkit validate`
  step and a CI diff but no `check.py` for the export. Put the export's check in
  `ghidra/import/sgi-prom/tests/check.py` (promkit's design already plans that directory) and have it call
  `promkit validate`.
- **Boundary.** Putting code-kind checks in `promkit validate` is acceptable for the ones that need promkit's own knowledge:
  every address lies in a region of its named segment, `image.sha256` matches a `prom.json`, segment names resolve. Those
  are format contracts and promkit owns the resolver. "Every function in one module" and "every call endpoint is a function"
  are analysis semantics; keep them in the export's `check.py`, so promkit does not need to know what the analysis intends. Also
  `promkit validate FILE...` today takes independent files; say how a code file finds its `prom.json` (sibling name
  from `image.file`, or an explicit `--prom`).
- Cross-checks named (`tools/launcher disasm registers`, `tools/object-indirect-targets`) both exist in Launcher. They are manual
  and cross-repo, which is acceptable for a first-run check but must not become a CI dependency of sgi-retools.

## Claim 3: join key is image sha256, segment name, address. Mostly OK

Checked against the 17 goldens.

- IO4 segmented images: `ip21` and `ip25` (or `graphics`) load at the same `0xa800000001800000`, and `ip19` at
  `0xffffffff81800000`. The names differ, so `(segment, address)` is unique where address alone is not. Each payload is its own
  program, as `--program` says. OK.
- O2 flash: `sloader`, `env`, `post1`, `firmware` and `version` are five segments. `sloader`, `env` and `post1` have empty
  `regions` and one run from `load`; `firmware` has three regions. The promkit design puts these in one Ghidra program, so
  the export must go from a Ghidra address to a segment by region lookup; the segments do not overlap in address, so the
  lookup is unambiguous. The design's phrase "names are unique per file so it also fixes the Ghidra program" is backwards: a
  name fixes the segment, and several segments can share one program. Reword.
- Duplicate segment names are rejected for kind `prom` in `schema.py` and tested (`test_duplicate_segment_names_write_nothing`).
  Verified.
- Rejection reason: "indexes shift between promkit revisions" is sound for array-index pointers. "Every entry already has an
  address" is not enough for the references the first review actually named, `name_source` and `fact`. A `prom.json` table,
  string or asset is identified by kind and address, and two entries can share an address (a table and its first string, or two
  named views of one table). The design drops those references without saying how a function name cites its table now
  (`name_source: table` names no table). Fix: cite `{kind, name, address}`, or say that `name_source` is only a category.
- Binding by image sha256 alone means a promkit change to regions or `load` for the same image (a bug fix to an offset) leaves
  an old `code.json` silently wrong. The first review suggested segment hashes. A cheap fix is an optional `image.segments`
  map of segment name to sha256 in `code.json`, checked by `promkit validate`. Not a blocker.

## Claim 4: cross-revision matches only in the newer file. Partly OK

It does remove the committed-file dependency: the older file never names the newer one, and adding a later image does not edit
older files. Remaining:

- **"Newer" is undefined.** The O2 pair's segments carry `version` `"4.18"` and `"4.8"` on `firmware` and `version`, and `"1.0"` on
  `sloader`, `env` and `post1` in both. A string compare puts 4.8 after 4.18; the other segments tie. Fix: define newer as the
  dotted-numeric comparison of the family's version-bearing segment (firmware for the O2), name that segment per family, and
  say what happens with no version (IO4 flat, `raw`, `ip27prom` have none): tie-break by catalogue date, or require an explicit
  `--against` list and record matches in the file named in the command.
- **The newer file's regeneration still needs the older analysis**, not the older committed file: BSim needs the older
  program in a BSim database (`ReBSimAdd.java`). So "either file regenerates alone" is true of the older file; the newer
  needs the older image analysed first. Say so, and say where the BSim database lives (private cache) and that match scores
  are not byte-stable across BSim versions, so `matches` is excluded from the run-twice diff or the version is pinned.
- Per-segment matches: with `sloader` at `1.0` in both images, which file holds `sloader` matches? Fix by comparing per segment
  by its own version first, then falling back.

## Claim 5: the m2c recipe. Not yet a plan

The recipe now exists and meets the three named failure modes in intent. Remaining problems:

- **Who writes `decompiled.m2c`?** m2c runs after `code.json` exists (it takes function starts from it), and its status is
  "committed". So `code.json` is rewritten after the Ghidra post-script. That breaks "the export is the only producer", the
  run-twice test (the second run now reads a file the first run's m2c step changed), and the preserved-content rule. Fix:
  record m2c status in a separate, non-committed sidecar read at trial time, or make the m2c step a documented second pass
  that preserves everything else and is excluded from the determinism diff. Pick one.
- **Jump-table labels from "table-resolved calls" is the wrong source.** `calls.resolved_by: table` is a function-pointer
  call resolved through a `prom.json` table. A switch `jr` table is a different thing, and the README says no tool recovers one
  unaided. The schema has no jump-table section. Either add one (the Ghidra post-script emits table base, entry count, targets;
  `IrixJumpTables.java` is IRIX gp-specific and handles o32 gp-relative entries, which a flat PROM may not use) or say the
  trial skips functions with an unresolved switch and records them as `failed`.
- **Function-per-file loses callee context.** The README says a call to a same-object function without a symbol takes the nearest
  preceding symbol's name, and the existing extractors write a whole group per file. A one-function file has no labels for
  its callees at all. Say that call targets are labelled from `code.json` function starts so m2c names them consistently.
- **Tooling is not where the recipe says.** `tools/Containerfile` installs `pycparser==2.22` and `spimdisasm==1.42.4` but not m2c;
  the existing runners call `${ROOT_DIR}/m2c/m2c.py`, a submodule at the workspace root, not in the container. And I found no
  caller of spimdisasm in the extractors: `tools/disasm_kernel.py` writes its own `glabel`, `.L` and `jpt_` text. The recipe's
  "disassembles each code region with spimdisasm 1.42.4" is therefore a new, untried path (flat image, vram base, per-function
  ranges), not reuse. Prove it on one function before it becomes the plan. Similarly `-t mips` versus the `mipsn32` the existing
  runners use is a decision to test against the O32 PROM, with a one-function result in the design as evidence.
- **Success criterion.** "Continues only if m2c completes functions Ghidra leaves incomplete" is a criterion, but not a
  threshold. Name a number from the 4.18 first-stage loader (small, so countable).

## Stale text, extra formats, clean room

Stale text left: the header and stage 1 revisions (above). Nothing of the old eight-schema design survives; I found no
`prom-decomp`, `prom-trace` in `consumes`, string-key or lock-file text. The appendix row "promkit 4... two shoji files remain
with reasons" matches stage 4.

Formats beyond the two still in the text, all outside `sgi-prom`: the address map and divergence list (shoji, described as
a two-column list and an allow-list with no format given), the plugin's raw trace format (Launcher), shoji's normalised trace
and the scenario scripts, and the `env`/packer layout. Each is within the owner's rules (traces in shoji, checks in Rust). Give
the address map and divergence list a one-line format each, since the comparer depends on them, or say they are Rust data.

Clean room:

- **Vendor symbol names reach `code.json`.** `name_source` is `table` or `neutral`; there is no rule that stops the export
  emitting Ghidra symbols applied by the import from an ELF or ECOFF payload (IO4 and promgen64 images carry payloads). "Stay
  in the private Ghidra project" is a statement, not a check. Fix: the export writes a name only where it knows its source is a
  `prom.json` table or a neutral fact name, ignores names whose Ghidra `SourceType` is IMPORTED or USER_DEFINED from the
  payload, and the schema enum rejects other `name_source` values. Reconcile with `prom-toolkit.md`, which still allows payload
  symbol names. No shoji check can catch a vendor identifier reused in Rust (the denylist only knows decompiler patterns), so
  keeping them out of the committed file is the only control.
- **m2c patterns are deferred.** The denylist is "confirmed from the trial's output", so until the trial runs, m2c-shaped code
  passes. Add the patterns known from `extract_*` runners now (`temp_`, `phi_`, `M2C_`, `D_` plus an address are the design's;
  I did not run m2c to verify them) and make the trial's first deliverable the confirmed list, before any translator sees
  m2c output.
- **Strings.** Rule 4 copies SGI's displayed text into the Rust source. That is the decided position. The design should say the
  copy is from `prom.json` `strings` by a one-time hand or scripted step with the address cited, so it is reviewable.
- **Similarity guard.** Rejecting the local similarity scan is consistent with the decision that translators may follow the
  decompile closely and 1:1 is proven by diff. The denylist then only catches identifiers, not carried-over comments or
  structure; the design says so in rule 3 ("accuracy comes first"), which is enough.
- Nothing reaches QEMU or iris: stated in the section after the rules. OK.

## Top remaining items

1. Rewrite the stage 2 table to the landed schema and list the schema changes it needs (nullable `to`, `target` for devices,
   other-image address in `matches`).
2. Replace "reuses `DumpCallEdges`/`FindWindowStores`" with what is true: new walks (site, resolved_by, RMW, register name join),
   a plan for decompiler dependence and timeout nondeterminism, and no unverified edit of two shared scripts.
3. Settle who writes the m2c status, fix the jump-table source, and prove spimdisasm on a flat range before it is the plan.
4. Define "newer" as dotted-numeric over a named segment per family; record the BSim dependency on the older analysis.
5. Name payload-symbol handling in the export and reconcile `prom-toolkit.md`; extend the denylist with m2c patterns now.
6. Put the address resolver in `tools/prom`; keep semantic checks in the export's `check.py`; widen the CI paths.
