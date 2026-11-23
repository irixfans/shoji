# From SGI PROM images to Rust firmware: the pipeline

Status: design, for decision; nothing is built except where a commit is named. New names are marked
*(proposed name)*; the appendix dispositions every review finding.

Read against: sgi-retools `main` `022bbbc`; chips `origin/main` `815f5956` and `prom-assets.md` at `255dded9`;
QEMU `sgi-origami` `31bd5b20a13`; the [iris spike](../research/spike-iris-o2-target.md); the
[reference-capture spike](../research/spike-o2-reference-capture.md); shoji `spike/prom-trace`
`e0297ea53f3`.

## Goal

A reusable pipeline that decompiles a shipped SGI PROM and rebuilds it in Rust: first a faithful build that
behaves like SGI's, then modified builds whose every difference is declared and switchable. The O2 (IP32)
PROM 4.18 and 4.8 come first, big-endian; the little-endian build that boots Windows NT 4.0 for MIPS
([the NT plan](../plan.md)) follows as declared differences. Indy, Indigo2 (iris the only
target, after its determinism work) and Origin reuse the stages later.

Ratings are the project's six. What the PROM does, read from its instructions, is established; hardware
drawn from the PROM's code is a software expectation; a claim resting only on decompiler output is inferred.

## Rules

1. **Rust for shipped code**; tooling follows each repository (Python and Ghidra Java in sgi-retools,
   Python for shoji's packer and comparer, C for the QEMU plugin).
2. **All toolchains run in containers**: `tools/re-run`, shoji's Rust and CI containers (packer and comparer
   included), Launcher's QEMU build container.
3. **Raw decompiled output is never committed or published.** Ghidra projects, pseudo-C, m2c output and
   listings stay in the throwaway root's cache, never on the NFS durable root or in any commit, pull
   request, issue or artifact. Symbol names from shipped binaries and their debug info are fine in RE
   outputs. Translators may follow the decompilation closely, control flow included; each module has a
   behaviour specification in our own words, and the Rust is ours, publishable, with no decompiler-generated
   identifiers (such as `FUN_` or `local_` names); SGI's own symbol names are allowed. A graded claim must be checkable against bytes or a trace. It also covers the HAL rebuild
   (halborg). IRIX source, the restricted software store, leaked Windows source and the Windows Research
   Kernel stay out; our RE repositories may be read
   (Launcher `docs/decisions/D-0038-implementers-read-re-repositories.md`).
4. **Displayed strings live in the Rust source**, copied exactly from `prom.json` `strings` by a scripted
   step that cites each address, so a reviewer can check it. Bitmaps, fonts, icons and the chime's tune and
   voice data are extracted by promkit at build time from a user-supplied image, never committed. The chime
   synthesiser is ported to Rust in shoji. SGI's noise generator starts from stale stack contents
   (`prom-assets.md`, "Sound"), so ours uses a seed measured from a deterministic stock run, graded observed
   on the model once the model has audio.
5. **Formats.** One schema, `sgi-prom` version 1 (`tools/prom/sgi-prom.schema.json`), with
   `"kind": "prom" | "code"`; two files per image, `<image>.prom.json` from promkit and `<image>.code.json`
   from the analysis. Decompiled output has no schema. Specifications are chips Markdown pages; the run
   trace format and the comparer live in shoji.
6. **m2c is trialled beside Ghidra** (stage 2).
7. **Big-endian faithful first**; NT changes are declared divergences. The faithful build stays in CI.
8. **Verification targets.** QEMU's `o2` is primary. The R10000 cold-boot match is the first acceptance; the
   R5000 match is the second, once the O2 model session's integration branch lands R5000 support (QEMU PR
   #2416, Launcher an earlier change). iris is the second target, after the determinism work another run is doing
   (deterministic O2 clocks, a structured access trace, frame hashes); milestone 1 uses it only for the
   hello test. iris's O2 devices are partly ported from QEMU, so the two agreeing is weaker evidence than
   agreeing with hardware: iris guards against QEMU-specific accidents only.

Nothing from the pipeline reaches QEMU or iris; a model defect it finds is fixed there under that
repository's review, never absorbed into the firmware. Private material (Ghidra projects, decompiler output,
raw logs, mixed images, extracted assets) stays in the throwaway root cache; nobody passes pseudo-C on.

## Stages

```
image ─1─> <image>.prom.json, segments          promkit (sgi-retools)
      ─2─> Ghidra program ─> <image>.code.json  SgiPromImport + SgiPromCodeExport (sgi-retools)
                          └> private decompile  Ghidra, m2c trial
      ─3─> specification pages                  chips
      ─4─> Rust, address map, unit tests        shoji
      ─5─> flash image, build checks            shoji packer; promkit unpack as the check
      ─6─> raw run logs, stock and ours         Launcher capture on QEMU, later iris
      ─7─> normalised traces, comparison        shoji
```

### 1. Unpack (promkit)

Built on sgi-retools `main`: `identify`, `unpack`, `validate`, the container plug-ins, goldens for 17 images
and `promkit assets` for the O2. Not built: the facts finders and the Ghidra import `SgiPromImport.java`
(sgi-retools `docs/designs/prom-toolkit.md`), stage 2's first dependency. The import maps the O2 firmware's
three load-map chunks at their run-time addresses; every other tool reads the segment as one flat blob, 8
and `0x10` bytes off for data ([assets spike](../research/spike-prom-assets.md), section 5).
promkit stops at `prom.json` plus the import, and owns one address resolver in `tools/prom` (the formula
below) that the export, `promkit validate`, the m2c extractor and the comparer call or copy.

### 2. Analyse (Ghidra, then the code file)

One headless run, `re-run --ghidra-export IMAGE --sgi-prom PROM.json` (option proposed): `SgiPromImport.java`
as pre-script, Ghidra's analysis, then the post-script `SgiPromCodeExport.java` (approved name), which reads
`prom.json` for the region map and writes `code.json`. The scripts and the RE container belong to
graphics-arch's toolchain design (sgi-retools branch `design/re-toolchain-hardening`, c32591a4, settled, names
approved by the owner) owns the scripts, the m2c fork (commit 9dc1bd4b) and the container. The Java
post-script writes the records, and a Python finish step resolves addresses, joins register names from the
per-family device map (`devices/address-map.toml` in each RE repo), merges hand edits, validates and writes `code.json`. Neutral names
are `fn_<entry>`. Decompile status is complete, partial or failed with a reason, under a deterministic
instruction budget. The file's sections:

- `tool` and `analysis` at the top. Optional `image.segments` hashes.
- `functions`: segment, entry, end, optional `ranges` for split bodies, name, name_source, boundary,
  decompiled and reason, decompiler, grade. Debug-symbol names appear only with `--debug-symbol-names`, and
  are allowed in committed files.
- `calls`: site, from, to (nullable), resolved_by, grade, optional `tail` and `table`. Addresses here and
  below are `{segment, address}` objects, because calls cross segments. Calls resolved from traces enter
  only as hand-curated records.
- `device_accesses`: site, function, physical, width, op, addressing, register, grade, optional `base` and
  `load_site`.
- `jump_tables`: committed.
- `modules`: id, segment, start, end, functions, spec (curated).
- `matches`, only in the newer file: entry, other_image, other_entry, method, score.

The code kind of the landed schema is revised within version 1 to hold this. `boundary` marks hand-set
boundaries, which the finish step preserves and grades inferred.

- **The key between the files.** `image.sha256` selects the `prom.json` with that `identity.sha256`;
  `segment` names a segment there (names are unique per file). Segments can share one Ghidra program (the
  O2's five flash segments do), so the export finds the segment by region lookup. Resolver: the address falls
  in one region of the segment; offset in segment = region `offset` + (address − region `address`); file
  offset = segment `offset` + offset in segment; a segment without regions is one run from `load`. An
  address in a zero-filled region (null `offset`) is rejected for functions, and addresses use the form
  `load` or the region uses, not a K0/K1 alias. No hash binds the two files; an optional per-segment hash map
  in `code.json`, checked by `promkit validate`, is the promkit owner's to add.
- **Curated apart from generated.** The export copies `modules` and `boundary` entries from the existing
  file; coverage and trace data belong to shoji's comparer. **Matches:** newer means the larger
  dotted-numeric version (`4.18` over `4.8`) of the family's version-bearing segment, `firmware` for the O2;
  segments whose versions tie (`sloader`, `env`, `post1` are `1.0` in both) get none; a family with no
  version names its pair with `--against`. The older file never changes, but the newer needs the older image
  analysed first, in the private BSim cache; scores are not byte-stable across BSim versions, so `matches`
  is outside the run-twice diff.
- **Checks.** Writers validate before writing; readers refuse an unknown version; additions within version
  1 are optional fields. `promkit validate` checks format contracts (address in a region of its segment,
  `image.sha256` matches a `prom.json`, segment names resolve), finding the `prom.json` by `--prom` or the
  sibling name. Analysis semantics (every function in one module, every call endpoint a function or null)
  live in `ghidra/import/sgi-prom/tests/check.py`. The Ghidra CI job also triggers on `tools/prom/**` and
  diffs two exports of a synthetic O2-shaped image (and real images when present); a failing diff blocks the
  change until its cause is understood.
- **Manual cross-check on the first O2 run.** An independent constant-address scan (`lui` plus small-offset
  folding, in sgi-retools' Python) must find no device access the export lacks; `tools/launcher disasm
  registers` does not decode a raw PROM. Register names reach the Java export from the `tools/defs` JSON.

**m2c trial.** m2c runs per function through spimdisasm's Python API, using function starts from
`code.json`, so m2c depends on the code file, not the reverse. Its output stays in `.cache/m2c/`, and only a
status file reaches the export, which records `decompiler`. On the real `sloader` (observed in the review)
m2c finished 24 of 26 pieces, with CP0 and cache instructions as `M2C_ERROR`. The trial continues only if m2c
completes, with no error marker, at least three `sloader` functions Ghidra leaves incomplete or failed
*(proposed threshold)*.

### 3. Specify (chips)

One page per module, `platforms/ip32/prom-<module>.md`, shaped like `prom-software.md` and `prom-r5000.md`
(graded prose with addresses, open items in `questions/ip32-prom-software.md`): entry conditions, observable
behaviour, owned state with byte layouts, algorithms and exact constants, error paths, 4.8 against 4.18. No
pseudo-C. The module map is drawn on Sonnet, Opus only after a Sonnet attempt stalls. The writer owns each
page; a translator who takes a fact from the decompilation sends it to the writer, who adds it in our words
with its address. An independent reviewer checks each page against the bytes.

### 4. Translate (shoji)

Translators work one module at a time from the specification, both files, the register definitions, the
traces and, where exactness needs it, the private decompile.
- Device access only through registers generated by `tools/defs`; a raw address literal outside the reset
  assembly fails a check. A missing unit is written first, in the owning RE repository.
- Byte order explicit wherever bytes are stored, so one source builds both orders. Doubleword device access
  through inline assembly (a 64-bit volatile is two 32-bit loads under o32, [firmware
  spike](../research/spike-rust-firmware.md)).
- Contract addresses sit where SGI's do: flash entry points, exception vectors, RAM structures a loaded
  program reads. The entry-point list is every `code.json` call crossing segments plus every address the
  stock run enters from another segment (the first-execution records, stage 6).
- Substituted segments keep SGI's segment and chunk lengths, padded: `post1`'s copy loop and the cache
  operations after it count the load-map lengths (text `0x48e70`, read-only `0xb290`, data `0xbee0`).
- Exact checks are `cargo test` unit tests with expected values recorded once from the stock routine in
  Unicorn (`tools/chips/run_routine.py`, `tools/mips_shim.py`; new are loading a `prom.json` segment,
  following calls within the image and an o32 argument wrapper). Recorded values carry SGI tables, so only
  shoji holds them.

Two shoji files support verification, each a plain text list: the **address map**, one line per Rust item
with its image sha256 and SGI address, so the comparer can name both sides of a divergence; and the
**divergence list** *(proposed name)*, the comparer's allow-list, one line per deliberate difference with
address range, build option and reason. For the faithful build it is empty.

### 5. Build and pack (shoji)

- Targets: o32, MIPS IV with 32-bit registers (`+mips4,-gp64`), `-Z build-std`, big-endian first; n64 later.
- CI checks: an ISA scan of emitted mnemonics (QEMU runs MIPS32 instructions on its R5000); segment size;
  a canary high-water check on the model for pre-memory code (the 4 KiB cache-resident stack, window reset
  to the `post1` call, since later code shares it), indirect calls forbidden there; the link-script check of
  contract addresses; the raw-address check; shoji's denylist, extended with Ghidra identifiers (`FUN_`,
  `DAT_`, `LAB_`, `uVar`, `iVar`, `param_`, `local_`, `extraout_`, `CONCAT`) and m2c's (`temp_`, `phi_`,
  `M2C_`, `var_`, `saved_reg_`, `func_` plus hex, `.L` plus hex), reconfirmed by the m2c trial.
- The packer (Python) writes the 524,288-byte flash: five `SHDR` segments at 0x200-aligned offsets, both
  sums, the load map, seeded `env` variables. Gaps between segments and the tail after `version` up to
  `0x69600` are zero-filled, then `0xff` (observed on the seed image). The seeded `env` header (length
  `0x3f0`, version `v1.0`) comes from a PROM-written flash, not the stock segment (`0x400`, `1.0`): the packer
  carries those constants, recorded once from a stock run's read-back flash, and the spike's `mkenv.py`
  rebuilds the PROM-written segment from them byte for byte; any other layout is rewritten on first boot
  (observed). promkit unpacks every packed image as the check. Mixed images stay local.
- Unit tests and the `sloader` build need no assets and run in CI everywhere. Assets (`promkit assets IMAGE
  --out DIR`; the build refuses an unsupported sha256), packing and runs need the user's image and skip
  without it, printing the sha256 they need.

### 6. Capture (Launcher, on QEMU)

Runs go through `tools/launcher run prom`; no new launcher. The reference-capture spike made two stock 4.18
runs to the serial menu byte-identical (observed, R10000 offering: 1,390,757 normalised requests, the same
serial transcript and frame hash). Controls:

- `--icount 3` with `--rtc vm` (the O2 offerings' only shift and default, `hw/mips/sgi/sgi-machines.json`),
  plus a fixed RTC base through the launcher option `--rtc vm,base=TIME` the plugin pull request adds (without it the
  runs differed at the first DS1685 seconds read).
- Fixed `--emu-id` (otherwise random), `--mac` and `--serial`; the four required settings
  `password-clear-input` and the three `rom-at29c040a-*` locks and protection; `identity-eprom-file` fixed or
  absent. All go in the trace header. Input is scripted and injected only at sync points.
- `--state` names a new directory, created from `--firmware` (`assets/firmware/NAME` under `--assets-root`);
  an existing one is reopened as left and ignores a new image (`docs/origami-maintainer-guide.md`, "Keep a
  machine's writable state"). No option sets `env` variables, so the packed image is the seed. The four
  stores (`node0-flash`, `node0-flash-state`, `nvram0`, `nvram0-clock`) are read back at the end.

The capture is the `pc-trace` plugin's `dev` mode, from the spike's patch of about 250 lines, loaded
through the existing `--pc-trace` plumbing; an Launcher pull request carrying it is in progress. In order, with PC and
instruction count, it records every I/O access with physical address, width, direction and value
(`qemu_plugin_mem_get_value`), `mtc0`, `dmtc0`, `tlbwi`, `tlbwr`, `eret`, `cache`, `sync`, and each
access's virtual address (the cache attribute); it folds repeated reads of one register. The pull request
adds RAM stores, one first-execution record per translation block (PC; the segment follows from the address,
so executed addresses, cross-segment transfers and per-function coverage need no per-instruction callback), a
record cap, and an end record at the sync marker. The plugin API has no stop call: the plugin drops records
after the end record and the harness quits QEMU over QMP, then reads the state files, so both raw logs end at
the same logical point. At startup the plugin checks that the first Status write carries its known value
(`0x24000000`), so a QEMU rebase that renumbers its GPR handles fails loudly. Its records matched the
`memory_region_ops_read`/`_write` trace events one for one (observed, 198,553), which stay a cross-check:
they lack PC and also log DMA. An uncapped spike run wrote 18 GB, so the runner checks free space first.

The raw format is the plugin's, documented beside it in Launcher. shoji holds the normalised format and
comparer, drafted on `spike/prom-trace` (`io`, `cp0` and `cache` only, so the new records extend it); its
scenario runner calls `run prom` and records the Launcher and QEMU revisions in the trace header. Committed
per scenario: the script and its expectations (serial text, store contents).

### 7. Compare (shoji)

**The faithful build matches when it is bit-identical to the stock PROM in device requests, cache and
synchronisation instructions, RAM stores, serial bytes and persistent stores, in order, as the model sees
them, under the same deterministic clock.** That does not show the model answers as hardware does, that
caches and write buffers behave as on hardware (neither emulator models the R5000's caches), or that timing
matches beyond the timed-wait rule; where the model answers wrongly, only coverage shows it.

| Channel | Compared | From |
|---|---|---|
| Device requests | address, width, direction, written value, in order; values read are diagnostic | milestone 1 |
| CP0, TLB, `cache`, `sync` | operation and operands, in order; cache attribute for every access to device, DMA and contract memory | milestone 1 |
| RAM stores | below | milestone 1, then firmware |
| Serial | console log per port, its own channel: the transmit register also carries the UART self-test's loopback | milestone 1 |
| Persistent stores, memory | flash and NVRAM state files hashed at scenario end; memory hashes at sync points; timed waits by the rule below | milestone 1 |
| Contract memory, frames, audio | byte-exact at hand-off; pixel hash with cursor and pointer rectangles masked, in a graphical-console scenario; synthesiser samples against stock's | later milestones |

**RAM stores.** A record is address, width, value, in order; stores of one value and width at ascending
addresses with a constant stride fold into one record (the loader's stack fill is one). In milestone 1 the
channel runs from reset to the call into `post1` (the first execution outside the `sloader`'s range) and is
compared in full, nothing excluded: the loader's fill of the 4 KiB at `0x80000000`..`0x80001000` and the
warm-path words `0x80000400` (`XFER`), `0x80000404`, `0x80000408`, `0x8000040c` are its own work. After the
call, that 4 KiB is compared by hash at sync points. The whole-run channel returns at the firmware
milestone with a per-phase table of excluded ranges (the firmware's stack).

| Case | Normalisation, the same for both builds |
|---|---|
| Status poll | repeated reads of one register until a condition: one record of register and exit value; count never compared |
| Time-dependent register | listed per machine in a shoji table: for the O2 the CRIME counter at `0x14000038` (about 123 of the 123.5 million polled reads to the menu), MACE UST at `0x1f340000`, the DS1685 clock, and CP0 Count if `mfc0` reads matter. A read compares as "a read happened here", without its value; the write after a delay is compared as usual. Other registers polled with changing values (`0x1a001062`, `0x1a002062`) are classified before the table is used |
| Timed wait | a run of reads of a time-dependent register; ours passes when its elapsed count at exit is at least stock's minus stock's last read-to-read interval. No analyst decides which waits matter |
| Timer-derived value | replaced by the decision it feeds; a printed ratio of two virtual clocks must match exactly |
| PC, instruction count | attribution only (nearly every PROM read goes through one helper at `0x81004d70`) |
| Sync point | the console's input-status polls (UART, or PS/2 on the graphical console) and time-dependent reads only, for a fixed virtual interval; the plugin's end record marks it (stage 6). The spike's cut on console text serves only scenarios without input |

A delay counted in instructions without a timer read escapes the rule; the specification records each one
and the Rust copies its calibration method. The comparer reports the first divergence with both PCs, the
stock function from `code.json`, the Rust item and the module, and per module the functions the stock run
executed: the coverage report.

## First milestone: the O2 4.18 first-stage loader

Scope: our whole 0x4000-byte `sloader` segment in the stock 4.18 image in place of SGI's; the rest is SGI's,
chunk lengths included. It covers the vectors; the reset work of `prom-r5000.md` (Status `0x34410080`,
Cause, PageMask, WatchLo and WatchHi cleared, the K0 read-modify-write at `0xbfc0063c` and `0xbfc00650`, the
cache and TLB initialiser at `0xbfc019b0`, register zeroing); the PRId-keyed cache-resident stack and its
fill; the segment finder and checksum; the call into `post1`; the fallback and two blink loops; the warm
`XFER` path; the battery-RAM writes; the reason-code entry at `0xbfc00100`; and the five flash routines.
Acceptance runs on QEMU's `o2`: the R10000 offering now, the R5000 offering when the O2 model session's
branch lands (rule 8); until then the R5000-only work (48-entry TLB loop, Config-sized cache loops, K0
write) has unit tests and iris reaching `Option?` and is unverified at request level.

Pinned (`prom-software.md`, "Flash layout"; promkit golden `11230c353cb14fcc.json`): `sloader` at flash
`0x0`, `0x4000` bytes, version `1.0`, header sum at `+0x3c`, body balance in its last word; `env`
`0x4000`/`0x400`, `post1` `0x4400`/`0x4d44`, `firmware` `0x9200`/`0x5fffc`, `version` `0x69200`/`0x388` unchanged.
Contract addresses: reset `0xbfc00000`; boot-exception vectors `0xbfc00200`, `0x280`, `0x300`, `0x380`; the
first-stage entry `0xbfc00100`, called with a reason code (2 to 6) by the five routines the firmware patches
into ARCS slots 3 to 7, `0xbfc015f0`, `0xbfc0161c`, `0xbfc01648`, `0xbfc01674`, `0xbfc016a0`
([ARCS comparison](../research/arcs-vs-nt-arc.md), section 10).

Build order. Milestone 1 needs a function list for one segment, not stage 2; the export, `matches` and
validator checks land with the `post1` and firmware milestones.

1. Check `tools/defs` has units for the loader's registers (CRIME `0x14000008`, `0x14000038`, MACE
   `0x1f310008`, the ISA RTC window); write missing ones.
2. The plugin pull request (stage 6) with `--rtc vm,base=TIME`; the extended comparer and scenario runner.
3. A one-segment function list from a spimdisasm or Ghidra pass, checked by hand, with starts at the reset
   block and `0xbfc019b0`; the `sloader` pages in chips.
4. The packer, then the Rust and its unit tests, the mixed image and the runs; the R5000 acceptance last.

Acceptance tests, in order:

1. **Big-endian target.** A big-endian build of the firmware spike's hello prints its line on the MACE UART
   on QEMU `o2` (R10000) and on iris's R5000 O2.
2. **Packer round trip.** Packing promkit's five 4.18 segments reproduces `ip32prom.o2-seed.bin` (sha256
   `8c1898c1a2288f51…`) byte for byte, and with `console=d` and `AutoLoad=No` the spike's seeded variant
   (`b3072966726c4f0d…`); promkit reports all ten sums good.
3. **Stable reference.** Two stock runs on the R10000 offering give identical raw logs from reset to the
   first serial sync point after `Option?`; the plugin's startup self-check passes; the four state files
   match, or `nvram0-clock` is found to follow the virtual clock and is masked.
4. **Unit tests.** In shoji's CI against recorded stock answers from Unicorn: the finder and both sum rules
   over generated good and damaged headers; the fallback and blink loops' request order for a fixed number
   of toggles (delays not compared); each flash routine reaching `0xbfc00100` with its stock reason code;
   the warm path's access sequence from a set `XFER` word and Status, timer register stubbed.
5. **Mixed image structure.** promkit unpacks the mixed image with all sums good, the three SGI segments'
   (`post1`, `firmware`, `version`) sha256 unchanged, our `env` equal to the seeded one and our `sloader`
   exactly `0x4000` bytes; the link-script check passes, and every `sloader` address the stock run enters
   from `post1` or the firmware is a pinned contract address.
6. **Cold boot matches, R10000.** Normalised traces equal on every milestone 1 channel to the same sync
   point, `cache` operations in order included (838,419 to the menu in the spike's run), empty divergence
   list, identical serial transcript and state files (battery-RAM bytes `0x37`..`0x3f` included). The `0x27`
   PRId path has no emulator and is unverified.
7. **Build checks.** ISA scan, canary under 4 KiB in the test 6 run, size, raw-address, denylist.
8. **Records.** The `sloader` pages are independently reviewed; every Rust item is in the address map and every
   `sloader` function the stock run executes has a Rust item.
9. **Cold boot matches, R5000.** Once the model session's branch lands, tests 3 and 6 pass on the R5000
   offering (PRIds `0x23` and `0x28`, its own TLB and cache work).

Unverified on the model, as no run reaches them: the five routines past `0xbfc00100`, the warm `XFER` path
unless QEMU's `o2` can raise a soft reset or NMI (checked first), the damaged-`post1` fallback in virtual
time, and the R5000 parts before test 9. Unit tests are their only check until command-monitor scenarios
(restart, halt, power off, reboot) exist.

Later milestones, in order: the 4.8 `sloader`; `post1`; the firmware to its first serial line, to the serial
menu, the command monitor; graphical console, frames and chime; sash and IRIX 6.5.30 from disk; the ARCS
corpus under both PROMs; iris as second target; little-endian with NT changes off; NT's changes one at a
time; NT's loader to kernel hand-off.

## Little-endian and NT

The same source built little-endian with NT changes off is compared against the big-endian stock trace,
with the register classes of the [QEMU little-endian spike](../research/spike-o2-little-endian-qemu.md)
applied to device values; what remains is byte-order-dependent structure (ARCS comparison, section 11.2) or
a defect. NT's changes (ARC numbering, byte-granular `Read` and `Seek`, MBR, FAT and ISO 9660, the inverted
opposite-endian rule) then go in one at a time behind build options, each in the divergence list. Results
are model-relative: real little-endian CRIME, MACE and GBE behaviour is unknown.

## Risks and unknowns

| Risk or unknown | What would settle it |
|---|---|
| R5000 not yet on QEMU's `o2`; the second acceptance waits for it | The O2 model session's branch; meanwhile the R10000 offering, iris and unit tests |
| Determinism shown on one scenario, one QEMU build, R10000 only | Test 3 on both CPUs; every accepted scenario run twice |
| Ghidra decompiled 909 of 1,549 firmware functions and merged some boundaries | `decompiled` per function; hand-set boundaries graded inferred; the m2c trial |
| Reference runs may miss paths hardware takes (the disk-less spike run listed no audio, network or SCSI node) | Scenarios with disks, network and input; coverage report |
| Big-endian Rust target untried; MIPS is Rust's lowest support level and needs nightly | Test 1; pinned nightly, rebuild and compare on each pin change |
| The raw-address ban needs definitions for every register touched | Build order step 1; missing `tools/defs` units written first |
| Trace size: an uncapped capture wrote 18 GB; RAM stores add more | Record cap, folding, the bounded RAM-store window, free-space check |
| The plugin's GPR handles use an internal numbering (a register description is a QEMU core change, out of scope) | The startup self-check |
| Frame hashes differ by cursor phase; the model has no audio, so the chime seed is unverified | Mask cursor and pointer rectangles; a codec on the model's audio path |
| Strict request order may be harder than idiomatic Rust allows; Rust may exceed SGI's chunk lengths | Measured in milestone 1 and at the firmware milestone |
| No real-hardware O2 PROM captures found in one non-exhaustive Library search; legal standing of closely followed translation | Full holdings search, the owner's O2 only through a physical-test proposal; the owner's decision before shoji's mirror is public |

## Appendix: review findings

"Indep." and "promkit" are the first-round [independent](../research/review-prom-rust-pipeline.md)
and [promkit-owner](../research/review-prom-rust-pipeline-graphics-arch.md) reviews; "Indep. 2"
and "promkit 2" the renewed [independent](../research/review-prom-rust-pipeline-2.md) and
[promkit-owner](../research/review-prom-rust-pipeline-graphics-arch-2.md) ones.

Round 1 findings were fixed in the rewrite the renewed reviews examined, which confirmed all but Indep. B2,
S1, S6, S7, promkit 4 and 8 (finished below). Rejected in round 1, found sound by Indep. 2: trace events as
the primary source (Indep. S3; no PC or CP0 records, they log DMA; kept as the cross-check), promkit 3's JSON
Pointer keys, promkit 11's hand-typed strings and similarity scan.

| Finding | Disposition |
|---|---|
| Indep. 2 S1, R5000-only tests | Fixed: R10000 cold boot first (test 6), R5000 second (test 9); R5000-only parts unverified until then |
| Indep. 2 S1, R5000-only tests | Fixed: R10000 cold boot first (test 6), R5000 second (test 9) |
| Indep. 2 S2, S3, N8, plugin data, stopping, GPR check | Fixed: first-execution records, end record then QMP quit, startup self-check |
| Indep. 2 S4, S5, S8, scope, `0xbfc00100`, flash routines, test 7 | Fixed: whole segment, `0xbfc00100` pinned, test 4 reaches each routine's call, the rest unverified. Test 7 dropped: the stock blink delay is unknown |
| Indep. 2 S6, S7, N7, packer, unchanged segments, skipped steps | Fixed |
| Indep. 2 S9, S10, N4, cross-checks, schema, defs | Fixed: independent scan, agreed field list, defs JSON and a defs check as build step 1 |
| Indep. 2 S11 to S14, N1 to N3, N5, N9, section 5 | Fixed: rule 8, build order, bounded RAM channel, m2c pin, canary window, `nvram0-clock` check |
| Indep. 2 N6, `docs/README.md` link, plan's "proven 1:1" wording | Deferred: this revision edits only this page |
| promkit 2 resolver, names, stale references, formats | Fixed: one resolver; the owner ruled symbol names fine |
| promkit 2 script reuse, nondeterminism, hand-set boundaries, CI job, `check.py`, `validate` | Fixed: handed to the toolchain design; `boundary` preserved |
| promkit 2 join key, `name_source`, newer revision, BSim, matches | Fixed. Rejected: a `{kind, name, address}` citation (a table is found by the function's address). Per-segment hash binding deferred to the promkit owner |
| promkit 2 m2c writer, jump tables, labels, tooling, threshold, strings, denylist | Fixed. Rejected: m2c status in `code.json` (breaks the single producer and run-twice diff) |
