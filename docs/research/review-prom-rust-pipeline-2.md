# Renewed review: PROM-to-Rust pipeline design (rewrite)

Reviewed: `docs/designs/prom-rust-pipeline.md` at Launcher `63ad99b2215` (the Launcher branch that first held these documents; the
branch has since moved on with three commits that do not touch this page). Reviewer: Sonnet, the level of the
first review. I did not read the other renewed review in this directory.

Ratings: **blocker** (cannot be accepted as a contract until fixed), **should-fix**, **nit**.

Checked against: the first review and the reverse-engineering effort's review; the reference-capture spike; shoji
`spike/prom-trace` `e0297ea53f3` (cloned; patch applies cleanly to this tree with `git apply --check`, the
comparer's 4 tests pass); sgi-retools `origin/main` `022bbbc` (the promkit asset step is on main now);
chips `815f5956` (`prom-software.md`, `prom-r5000.md`, `prom-assets.md`); QEMU `origin/sgi-origami`
`ef0dfe233d2`; `tools/launcher --help`, `run prom --help`, `disasm registers`; the real 4.18 image and its
`o2-seed` file; and the toolchain image `re-toolchain:ffe013d4df50` (spimdisasm 1.42.4) with a public m2c clone
(`c632946`). Everything marked observed below I ran; nothing was run on SGI hardware.

## Counts

0 blockers, 14 should-fix, 9 nits.

No blocker: every problem below is fixable in the page without redesign. The two closest are S2 (tests 4 and
10 depend on data the capture does not record) and S1 (the milestone cannot pass on its stated CPU today). They
stay should-fix because the plan already lists R5000 as a prerequisite and the missing record is a small
plugin addition.

## 1. Findings marked fixed: are they?

In this section the IDs are the first reviews' ("Indep." and "promkit"); my new findings are S1 to S14 and
N1 to N9 below. Fixed in the text, checked: Indep. B1 (no old formats left; the body and the two-file layout
agree, promkit pinned at `a851fc44`, an ancestor of main), B3 (claim reworded with its limits, RAM stores,
`sync`, cache attribute, a mechanical timed-wait rule), S2, S3, S4 (`--icount 3`, the four required settings and `identity-eprom-file` all
match `sgi-machines.json`), S5, S8, S9 (recipe exists and runs, see S14), S10, S11, S12, S13, S14, S15, S16,
S17, N2 to N7, promkit 1, 2, 3, 5, 6, 7, 10. The design's links resolve and `check-banned-words` is clean for
this page.

Not fully fixed:

- **Indep. B2 (milestone concrete).** Scope and layout are pinned, but see S1 to S8: the ten tests contain two that
  cannot run on the stated CPU today, two that rely on data the capture does not produce, one ill-defined
  test, and one wrong packer fact.
- **Indep. S1 (tools reuse).** The Launcher cross-check names a tool that does not do what is claimed (S9).
- **Indep. S6 (fixed entry points).** The reason-code entry at `0xbfc00100`, which the five stubs call, was in the
  first review and is not in the pinned list (S4).
- **Indep. S7 (iris and independence).** The appendix says "independence stated"; the body never says that iris's O2
  parts were ported from QEMU or that the two models are not independent (the words "independent" and "ported"
  occur only for reviewers and in the appendix). It also says iris is "out of milestone 1 acceptance" while test
  1 requires iris's R5000 and the milestone intro leans on it. See S11.
- **promkit 4 (versioning) and 8 (script convention).** Additions must be optional fields, but the call record
  the design asks for cannot be written under the landed schema (S10); where register names come from inside a
  Java export is unsaid (N4).
- **Indep. N1 (deferred).** The plan was edited in the next commit (the clean-room wording is gone and it links the
  design), so "deferred" is stale. `docs/README.md` still does not link the design (nit N6).

## 2. Rejected findings: sound?

All four are sound.

- **Indep. S3, trace events as the primary device source.** Sound. The events carry no PC or instruction count, so
  they cannot be interleaved with `cache` and CP0 records, and they log device-master DMA. The spike's
  one-for-one match (198,553) is the right use: a cross-check.
- **promkit 3, JSON Pointer keys.** Sound. The join by image sha256, segment and address (through region offset)
  works with the landed schema: its `address` object is `{segment, address, offset}` and the schema text states
  the same offset rule.
- **promkit 11, hand-typing strings rather than copying.** Sound under rule 4 (the owner put SGI's text in the
  Rust either way). The remaining exposure is the legal-standing row, which is already in the risk table.
- **promkit 11, local similarity scan.** Sound under rule 3. The denylist catches decompiler identifiers, not
  copied structure, but structure copying is what rule 3 allows.

## 3. Milestone 1: concrete and passable?

Mostly concrete; not passable as written. What I checked, test by test:

| Test | Result |
|---|---|
| 1 hello | Passable. Spike builds exist; iris takes `--prom FILE` raw; QEMU `o2` takes the raw 512 KiB image. QEMU side runs on the R10000 offering only (R5000 refused at `ef0dfe233d2`, `docs/system/mips/sgi/ip32.rst`). |
| 2 packer round trip | Fails as specified (S6). |
| 3 stable reference, R5000 | Cannot run: QEMU's `o2` refuses `R5000` today; the plan puts it on an in-flight branch (QEMU an earlier change, Launcher an earlier change). |
| 4 mixed image | Needs a correction (S7) and executed-address data (S2). |
| 5 cold boot matches, R5000 | Same dependency as 3, plus S2, S3, S12, S13. |
| 6 R10000 path | Passable once the comparer and plugin exist; it is the only whole-run test that can run today, and it is listed after the R5000 tests (S1). |
| 7 damaged `post1` | Ill-defined (S8). |
| 8 unit tests | Passable, with the Unicorn glue the design already lists as new. |
| 9 build checks | Passable; stack bound and canary overlap (N3). |
| 10 records | Needs executed-address data (S2) and code.json for `sloader` (S12). |

### S1. Should-fix. Tests 3, 5, 7 are written for the R5000; the CPU that exists today is test 6's

Evidence: QEMU `ef0dfe233d2`, `docs/system/mips/sgi/ip32.rst`: "The machine accepts only the R10000 ... QEMU's
`R5000` CPU type is refused". The only capture ever made is R10000 (spike). The cache-operation count the design
quotes in test 5 (838,419) is the R10000 run's; the R5000 route does different cache work
(`prom-r5000.md`, "What else the reset path does on an R5000").

Effect: until the in-flight branch lands, the R5000 path of `sloader` (PRId `0x23`/`0x28` set-up, 48-entry TLB
initialiser, K0 write) is verified only by iris reaching `Option?`, which shows nothing about cache tags,
TLB writes or request order.

Fix: say in the milestone which tests pass on which CPU. Make the R10000 cold-boot match the first
whole-run acceptance (today) and the R5000 match the second (when the branch lands). Say the R5000 path stays
unverified at request level until then, as the design already does for the `0x27` path. Name the R5000
owner as the O2 model session (the plan does; the design says "the owner").

### S2. Should-fix. Tests 4 and 10, the entry-point list and the coverage report need executed addresses the capture does not record

Evidence: the plugin records I/O accesses, CP0 operations and `cache` (spike section 1, the design's "capture"
paragraph); the four additions for milestone 1 are RAM stores, `sync`, virtual addresses and a stop. None gives
the set of addresses executed, or which segment each instruction ran in. Test 4's last clause ("every `sloader`
address test 3 executes from `post1` or the firmware") and Stage 4's "every address the stock run executes in
one segment from another" need a cross-segment transfer record; test 10 ("every `sloader` function the stock
run executes") and Stage 7's coverage report need per-function execution. The I/O records' PCs cover only
instructions that touch devices.

Fix: add a fifth plugin record: first execution of each translation block (PC and, from the segment table,
segment), written once per block. It is cheap, and it also answers the PC-coverage question without a
per-instruction callback. Say the sloader function list used by test 10 may come from the static call graph
(S12).

### S3. Should-fix. "The plugin is to stop the machine there" has no mechanism in this tree

Evidence: `include/plugins/qemu-plugin.h` on `ef0dfe233d2` has `qemu_plugin_reset`, vCPU-exit and `atexit`
callbacks and no call that stops, pauses or quits the VM (grep: exit, stop, shutdown, quit). Adding one is a
core QEMU change, which the design itself keeps out of scope (risk table, register description row). The
spike stopped the VM from outside with `qmp quit` on a host-time event, which is why its raw files differed in
length.

Fix: have the plugin write an `end` record at the sync marker and drop everything after it; the runner then
quits through QMP, and the state files are read after a clean quit. The raw logs then end at the same logical
point without the VM stopping there. Reword "stop the machine".

### S4. Should-fix. The scope list omits most of what the first stage does on an R5000, and the pinned entry list drops `0xbfc00100`

Evidence: `prom-r5000.md` ("What else the reset path does") puts these in the first stage: Status set to
`0x34410080` and Cause, PageMask, WatchLo and WatchHi cleared (`0xbfc0062c`..`0xbfc00660`); K0 read-modify-write
(`0xbfc0063c`, `0xbfc00650`); the cache and TLB initialiser at `0xbfc019b0` (48 or 63 TLB entries by PRId,
whole-size primary I-cache invalidate and D-cache store-tag loops sized from Config IC and DC, SE cleared);
register zeroing. The design's scope sentence lists the stack set-up, finder, fallback, blink loops, warm path,
battery RAM and the five stubs. `arcs-vs-nt-arc.md` section 10 says the five stubs each call the first-stage entry
at `0xbfc00100` with a reason code; the design's contract list (reset, four vectors, five stubs) omits
`0xbfc00100`, and the boot-to-menu run never executes it, so test 4 cannot find it either.

Fix: write the scope as "the whole 0x4000-byte segment" and list the initialiser and Config/Status work; add
`0xbfc00100` and its reason-code handling to the pinned addresses with a chips page citation. Test 10 covers
executed functions only, so the initialiser (executed) is caught, but the reason-code entry is not.

### S5. Should-fix. The five flash routines (and the warm path) are in scope and no test exercises them

Evidence: they are not executed in a boot to the menu, and test 8 lists only the finder and the sum rules. The
warm path gets "its unit test only", which test 8 does not contain either; a routine that spins on the CRIME
timer for `0x7f28008` ticks and jumps through a RAM word is not unit-testable on the host without a model of the
registers.

Fix: either add a scenario that reaches them (the maintenance menu or command monitor commands that restart,
halt, power off or reboot; which commands, I did not verify) or move the stubs and the warm path out of
milestone 1 and report them unverified, as the design already does for the `0x27` path. Pinning their
addresses (test 4) is not behaviour.

### S6. Should-fix. The packer facts are wrong for test 2

Evidence (observed on the real `ip32prom.o2-seed.bin`): the gaps between segments are zero, not `0xff`
(`0x9144`..`0x9200`, `0x691fc`..`0x69200`), and the tail after `version` is zero up to `0x69600`, then `0xff`
(`0x69588`..`0x69600` are zeros). A packer that follows the design's "0xff fill" fails test 2 at `0x9144`. The
five segments at `0x0`, `0x4000`, `0x4400`, `0x9200`, `0x69200` with the stated lengths reproduce the file when
the gaps are zero (I checked all ten sums; promkit unpacks the headerless file, uncatalogued, exit 0).

Second, `mkenv.py` takes the `env` header from "a flash the PROM itself wrote after a first boot" (its first
comment). The stock `env` header is length `0x400`, name length 3, version length 3, version text `1.0`; the
PROM-written one is length `0x3f0` and version `v1.0` with length 4 (spike section 2). So the seeded variant in
test 2 cannot be rebuilt from the stock image and promkit alone, and the design says only that `mkenv.py`
"reproduces a PROM-written segment byte for byte", which holds only given that segment. The seeded variant
`b3072966...` is not in the assets directory.

Fix: state the padding rule (zero to the 0x200 boundary, `0xff` after `0x69600`). State where the `env` header
comes from: either constants recorded once from a stock run and checked by test 2's reference run (which
already reads the four stores back), or the stock header with length and version rewritten and the sums
recomputed, verified against the PROM-written one.

### S7. Should-fix. Test 4 says four SGI segments are unchanged; the seeded `env` is not SGI's

The runs need `console=d` and `AutoLoad=No` in `env`, so the mixed image's `env` differs from the stock one.
Say three (`post1`, `firmware`, `version`), or say the stock `env` is checked in the unseeded image.

### S8. Should-fix. Test 7 (damaged `post1`) is not defined well enough to pass

Evidence: `prom-software.md` records only that if `post1` returns the loader falls to a fallback and loops, and
that two forever-loops toggle bits with "a delay between toggles". What the stock loader does when the finder
fails is not on the page; whether the blink delay is timer-based or an instruction count is unknown (the design
itself says an instruction-counted delay escapes the timed-wait rule). "Match for a fixed virtual interval" cannot
hold if the Rust loop takes different instructions per iteration than SGI's: the builds toggle at different
rates in virtual time.

Fix: establish the stock behaviour once (one run, read the loop), then state the test as the same ordered
sequence of requests up to the shorter trace, with the delay compared by the timed-wait rule if it reads a
timer. If the delay is an instruction count, say that this path is unverified, like the warm path. Test 8
already covers the finder and sums.

### S12. Should-fix. Milestone 1 silently depends on the whole of stage 2

A 16 KiB loader needs a function list and call list for one segment. The tests as written need `code.json`
(tests 4 and 10; the entry-point rule), which needs `SgiPromImport.java`, `SgiPromCodeExport.java`, the
`re-run --sgi-prom` option, the `BSim` `matches` machinery and validator checks, none of which exist, all
listed under "Not built". The page gives no dependency order for the milestone, so a reader cannot tell
what must exist before test 5 can run: R5000 on the model (in flight), the plugin additions with review
(S2, S3, S13), `--rtc-base`, the extended comparer (the spike's `promtrace.py` covers `io`, `cp0`, `cache`
only), the packer, the register definitions for CRIME and MACE ISA (risk row), the `sloader` pages, the Rust
and its reset assembly.

Fix: add a short build order for milestone 1. Cut what it does not need: a milestone-1 function and call list
for `sloader` can come from a one-segment Ghidra or spimdisasm pass checked by hand (my spimdisasm run split
the 16 KiB image into 26 pieces in seconds); the code-file export, `matches` and the validator checks can land
with the `post1`/firmware milestone.

### S13. Should-fix. The RAM-store channel is under-defined at the sloader and expensive beyond it

Evidence: the surface table compares "every store outside the firmware's stack". At reset the stack is the
cache-resident 4 KiB at `0x80000000`..`0x80001000` (chips), and the same 4 KiB holds the words the warm path
reads: `0x80000400` (`XFER`), `0x80000404`, `0x80000408`, `0x8000040c`. The loader's fill of that region is the
`sloader`'s own work. "Stack" must not exclude those. The same channel after `post1` starts compares stores of
code that is SGI's unchanged bytes: anything that differs there is caused by hand-off state, which the early
comparison and a snapshot catch. The cost is the plugin's store folding "by pattern" (undefined; a memory test
with address-dependent patterns does not fold) and the trace size the risk table already worries about
(18 GB uncapped).

Fix: define the excluded stack as a per-phase address range table, not "the firmware's stack". For milestone
1 compare stores in full up to the `post1` entry and hash the 4 KiB and the warm-path words at hand-off; keep
the whole-run RAM store channel for the firmware milestone, where Rust code replaces the stores. Define the
folding rule (same value, ascending addresses, constant stride = one record) if the channel stays.

### S9. Should-fix. `tools/launcher disasm registers` cannot do the stated cross-check on a PROM

Evidence (observed): `tools/launcher disasm registers --object ip32prom.o2-seed.bin --base 0xbfc00000` prints
"no register names: no address map describes the board", reads the whole file as text, and lists
base-register-relative offsets (1,348 at or above its `0x1000` floor; with `--floor 0` the rows are offsets
`0x000000`.. with hundreds of sites each). The PROM's device accesses are `lui` constants with a small offset
(`0x14000008`), so they sit below the floor and carry no physical address. The tool is built for drivers whose
base comes from a window register. `tools/object-indirect-targets` is an Launcher `uv run` script (needs angr
and claripy; on this host it stops with a missing `claripy`) and states it never crosses a call in a raw PROM
payload, so it will leave sites unresolved. "No site it leaves unresolved" is therefore unmeetable and its
direction is ambiguous.

Fix: for device accesses, cross-check against a plain constant-address scan (the same `lui`/offset folding the
export's window mode does, run independently in sgi-retools' Python), or drop the cross-check. For indirect
sites say "the export resolves every site the tool resolves, to the same targets".

### S10. Should-fix. A call with no target cannot be written under the landed schema

Evidence: `tools/prom/sgi-prom.schema.json` on `022bbbc`: `calls` items require `from`, `to`, `grade`, with
`to` an `address` object, never null; `modules` items are `{name, address}`. The design's `calls` table says
"site, target or null" with `resolved_by` `unresolved`, its checks say "every call endpoint a function or null",
and `modules` as "name, start, end". `device_accesses` and `functions` add fields, which is allowed.

Fix: either change the schema so `to` may be null (a promkit-owner change, before the export is written) or write
unresolved indirect sites as `calls` entries with an `indirect` flag and no `to` in a separate optional array.
Use the schema's field names (`from`, `to`, `address`) in the table.

### S11. Should-fix. The appendix claims text the page does not contain

The disposition of Indep. S7 says "independence stated"; it is not. Add one sentence in rule 8: iris's O2 devices are in
part ported from QEMU (`src/dev/mace_id.rs` carries a port notice), so agreement between the two is weaker
evidence than agreement with hardware; the second emulator guards against QEMU-specific accidents only. Also
reconcile "iris out of milestone 1 acceptance" with test 1 and the milestone intro.

### S14. Should-fix. The m2c recipe works, but m2c is not in the container the rules require

Evidence (all observed, in `re-toolchain:ffe013d4df50`): the image has spimdisasm 1.42.4, pycparser 2.22,
unicorn, capstone and no m2c; sgi-retools reads m2c from a `references/code/m2c` submodule of each workspace.
Rule 2 says all toolchains run in containers; the page says nothing about where m2c comes from or which
revision.

Flags: `python3 -m spimdisasm singleFileDisasm BIN OUT --start HEX --end HEX --vram 0xbfc00000 --endian big
--abi O32 --arch-level MIPS4 --split-functions DIR` all exist in `--help` (without `--endian`/`--arch-level` the
output is identical on this image; naming them is better). `m2c.py -t mips` is accepted by public m2c
`c632946`; `-t mipsn32`, which sgi-retools' own extractors pass, is rejected by it ("invalid parse value"),
so the repository's pin is not the public head. Name the pin.

Trial on the real `sloader` (observed): spimdisasm split the 16 KiB into 26 pieces; `m2c -t mips` finished 24
with exit 0. The other two are the block from `0x0` (reset code and vectors) and the cache/TLB initialiser at
`0xbfc019b0` with the data after it: spimdisasm found no function start there and m2c reports "contains no
instructions", so function starts from `code.json` are required, as the design says. Inside completed
functions, CP0 and cache code is `M2C_ERROR(/* mfc0 PRevID */)`, `M2C_ERROR(/* mtc0 $at, TagLo */)` and
`unknown instruction: cache 0x9`, so m2c adds the least exactly where the milestone's hard code is (stack set-up
in `func_BFC008F0`). That supports the design's "continue only if m2c completes functions Ghidra leaves
incomplete" criterion.

Fix: say where m2c comes from (add it to `tools/Containerfile` with a pinned revision, or mount the submodule)
and give the flags above. Denylist additions from this output: `var_`, `saved_reg_`, `arg` followed by a digit,
`func_` plus hex, `T_`/`D_` plus hex labels, `.L` plus hex.

## 4. Nits

- **N1.** Stale pointers: sgi-retools `main` is now `022bbbc` (the asset step landed); "Read against" and
  Stage 1 still put `promkit assets` on a branch.
- **N2.** Paths: `mips_shim.py` is `tools/mips_shim.py`, `run_routine.py` is `tools/chips/run_routine.py`; the
  page writes "`tools/chips/run_routine.py` and `mips_shim.py`". `tools/object-indirect-targets` is in Launcher,
  not sgi-retools. `--sgi-prom` is a proposed option (promkit design line 276).
- **N3.** Stack bound from compiler stack sizes and the canary both answer one question; keep the canary and
  define its window as reset to the `post1` call (all later code shares the 4 KiB).
- **N4.** `device_accesses` register names "from `tools/defs`" come from Python generators, the export is a
  Java post-script; say how names reach it (the defs generator has a JSON output). Also the `tools/defs` units for the sloader's
  registers (CRIME `0x14000008`, `0x14000038`, MACE `0x1f310008`, ISA RTC window) are unchecked; the risk table
  says so, so a one-line check at milestone start would settle it.
- **N5.** Unverified: that `nvram0-clock` (24 bytes) does not store a time that follows the virtual clock; if it
  does, two builds with different instruction counts end with different bytes and test 5's "identical state
  files" fails. The spike saw identical files only for identical instruction counts.
- **N6.** `docs/README.md` does not link the design; the plan (second commit after the rewrite) says the PROM is
  "proven 1:1 by difference", a stronger claim than the design's own bold sentence and its limits.
- **N7.** Rule 2 says all toolchains run in containers; the comparer, packer and promkit run as host Python in
  the spike. Stage 5's last bullet says the faithful build runs "in CI everywhere" while assets (fonts,
  bitmaps) need the user's image to build; say which steps skip.
- **N8.** The plugin's GPR handles use QEMU's internal numbering. Add a startup self-check to test 3 (the
  first CP0 write in the capture has a known value: `mtc0 12 0 0x24000000`) so a QEMU rebase that renumbers
  them fails loudly instead of recording wrong operands.
- **N9.** The appendix's "Fixed" for Indep. S1 and S7 and "Deferred" for Indep. N1 are stale or too strong
  (section 1); reword them "partly" and "done in the plan".

## 5. Over-engineering and simplicity

The page is a third the length of the first and the stage list is the right size. What remains beyond what
milestone 1 needs: the whole-run RAM store channel (S13), the code-file export (S12), test 7 (S8), the
stack-bound analysis beside the canary (N3), and `matches` (BSim cross-image) before a second revision is
translated. Fewer moving parts for the same proof: compare in full to the `post1` entry, snapshot the hand-off
state, then keep the existing whole-run trace as the end-to-end check.

## 6. Verified and fine

- `run prom` has `--icount`, `--rtc`, `--state`, `--firmware`, `--assets-root`, `--set`, `--emu-id`, `--mac`,
  `--serial`, `--pc-trace`, `--trace`, `--cpu`; no `--rtc-base` (so the proposed option is right), and the
  launcher refuses passthrough QEMU arguments on `o2`, so the base cannot be passed another way.
- `sgi-machines.json` `o2.1`: shift 3, default `vm`, the four required settings, stores `node0-flash`,
  `node0-flash-state`, `nvram0`, `nvram0-clock`, default CPU `R10000`.
- Contract figures: load-map chunk lengths (`0x48e70`, `0xb290`, `0xbee0`), segment table, PRId paths, the
  `XFER` word and battery-RAM bytes agree with chips `prom-software.md`; `0x28` joins `0x23` as stated.
- The spike's figures quoted in the design (1,390,757, 838,419, 198,553, 123 of 123.5 million reads, 18 GB) match
  its note; the patch applies to current Launcher and is 251 added lines.
- promkit: 17 goldens, ten segment sums plus the load-map check on the 4.18 golden, `validate` exists, the
  schema's key rule matches the design's join.
