# Our own PROMs, built from our own source

Status: design. The owner has decided the goal, the method and the pipeline below. Everything not stated as decided is under [Open questions](#open-questions). The O2 PROM is the first trial, the Indy PROM a second target, and the pipeline has not been run end to end yet. Nothing here has run on real hardware.

[authentic-firmware.md](authentic-firmware.md) records, per machine, the routes that exist today and the flash layouts. This document sets where those routes end up and how we get there.

## Goal

shoji's own build produces every PROM image: the CPU PROM, the I/O PROM and monitor, and everything inside them (graphics, fonts, logos, sound, tables, configuration records). The inputs are our source and our resources.

- No SGI image is an input to the build, and no SGI image is modified. Routes that use the user's own SGI image stay allowed as interim routes while a machine's PROM is being built (see [Interim routes](#interim-routes)).
- No SGI instruction sequence is in the result. Every `naked_asm` block that copies SGI's code is removed, though the first preview does not wait for it ([release plan](../release/plan.md#publication)). Assembly we write ourselves stays allowed where Rust cannot express the operation (CP0 and cache instructions, exception and reset entry, TLB writes), as the repository's agent rules already say.
- SGI's images remain what the checks compare against. The checks read them, the build does not.

### Interim routes

The O2 build no longer takes an SGI image: its SGI data is committed under `ip32/prom/data` and its segment order is `ip32/prom/layout.json` ([README](../../ip32/prom/README.md#data-from-sgis-image)). Other machines' routes that touch the user's SGI image are fine for now. Before the goal commits to "SGI-free and native" for every machine, a spike is measuring the gap: [the SGI-free gap](../research/sgi-free-gap.md) (pending). Until it reports, nothing in this document commits to that end state for a machine.

### What "our own PROM" means

"Our own PROM" means the rebuilt PROM. Today it is a hybrid that still contains SGI code, and what is hybrid differs by family:

- **Origin 200, Origin 2000 and Origin 300 families.** The rebuild has `naked_asm` blocks that hold SGI's instructions, and it is built over SGI's payload.
- **Indy and Indigo2.** About 260 routines are in Rust and are overlaid on the user's SGI image.
- **O2.** The code is translated, but the build packs SGI's modules into the image.

The bring-up firmware (`devarc`) is a separate thing. It is our own firmware that does what a PROM would do for NT, and it is not a rebuild of SGI's PROM.

## Method

We translate SGI's PROM into Rust one for one. One source builds big-endian and little-endian, and one image boots both IRIX and Windows NT.

### What one for one means

Our routines do not need SGI's names. A name taken from the source or the binary is a label that helps the translation. "One for one" works at two levels.

- **While SGI's code and ours coexist,** the unit of translation and of per-routine checking (`promdiff`) is SGI's routine. This is scaffolding. It keeps mixed images bootable.
- **The contract is external behaviour:**
  - device accesses and their order,
  - console output,
  - the ARCS interface and the in-memory structures that IRIX and NT read,
  - the layout of the environment and NVRAM,
  - the fixed addresses.

Instruction-by-instruction Rust may serve as an intermediate form. How much of the step from that to readable Rust is mechanical is measured by the same spike as above.

Once no SGI code remains, routines may be merged, split, renamed or restructured freely. They are checked by comparing whole-PROM traces. OpenRCT2 is the model: it replaced the original game function by function, then restructured freely.

### Clean-room use of the IRIX source

The IRIX 6.5.7 source holds the source of most PROMs. The owner has approved using it clean-room, as an input to the translation:

- Readers turn it into facts and per-routine specifications in our own words, and put them in the reverse-engineering repositories.
- Implementers work only from those repositories and never open the source. No SGI source, comment or layout is copied.
- The graphics reverse-engineering side owns all reading of PROM source and never writes shoji code. No record is kept of who has read which source.
- Which PROMs the source covers, and which routines, is not yet inventoried. The graphics reverse-engineering owner is producing the inventory.

### Layout

The image layout is ours. Routines are placed by symbol. A list derived by tooling names the fixed points that cannot move:

- reset and exception vectors,
- entry points that other code calls directly,
- flash headers and configuration records at fixed offsets.

### Tooling and agents

The work is driven by tooling and automation. Agents do only what the tools cannot.

Tooling lives in `tools/` and stays internal: it is not a supported interface and is not part of any release. GPL tools (angr, Unicorn, rev.ng, QEMU plugins) are development aids only and are never linked into what we ship. The repository may itself become GPL if that turns out to be needed.

## The pipeline

Seven stages, accepted by the owner. The survey of candidate tools is in [decomp-tooling-2026-12](../research/decomp-tooling-2026-12.md).

1. **Split.** spimdisasm and rabbitizer cut each image into routines and data. A per-PROM manifest is generated from the function map and the data map. The manifest, the symbol list and the boundary decisions live in the repository. Tool output does not.

   The input to this stage already exists. The chips repository holds the output of the graphics reverse-engineering tooling for 168 PROM images: decoded tables (`.prom.json`) and named routine maps (`.code.json`), under `software/firmware/<family>/generated/`.
2. **Mechanical lift.** Each routine becomes Rust by a mechanical translation, accepted as an intermediate form. It replaces the current assembly generator (`asmgen`). Its job is a baseline the differential check can accept and a draft to restructure.
3. **Idiomatic Rust.** An automated loop turns the lifted routine into idiomatic Rust. Its inputs are decompiler drafts, the reverse-engineering facts and the generated register headers. The differential check (`promdiff`) gates every step.
4. **Checking, in tiers.**
   - `promdiff` with held-out fuzz inputs that the loop never sees, plus branch coverage to show the inputs reach the branch under test.
   - angr path enumeration on the MIPS side, giving per-path vectors and expected device accesses.
   - Kani proofs of small, critical Rust routines, with stated loop bounds.
5. **Resources.** Each resource is converted first, then replaced by code in the firmware that generates it: a synth and player for sound, generator code for fonts and logos, tables computed at boot. The generated output is checked against the converted original. Rendering sound or bitmaps at build time and packing them is not the goal.

   Resources match SGI's exactly:
   - **Startup chime.** It matches SGI's exactly. On the O2 and the Indigo2 the same plucked-string synthesis algorithm and voice data give an exact match. On the Indy and the Octane SGI plays stored compressed samples, so an exact match means using that data.
   - **Boot art.** It is SGI's exactly, plus our own badges and overlays.
   - **Origin boot screens.** The Origin 200 and 2000 and the Origin 300 family machines (Onyx, Tezro and others) show a graphics boot screen. It does not come from the CPU PROM. It comes from another PROM image: the I/O PROM or monitor, or the graphics board's PROMs. Resource work takes it from there.
   - **Test data.** Data derived from SGI images may be committed when tests need it: recorded traces, converted resources and the held-out inputs.
6. **Image builder.** A manifest-driven builder lays out the image. Its flattener fails closed: an unexpected section stops the build instead of being placed silently. A small-decompressor packer stores what must be compressed to fit.
7. **Boot checks.** QEMU and iris boot the result and the check reads serial markers. Per-PROM progress is reported from the manifest.

Raw decompiler output is never committed. What is committed is ours, written from our own specification.

## First targets

- **The O2 PROM** is the first trial: the first PROM to go through the whole pipeline. The O2 rebuild that exists today is described in [the O2 status](../status/ip32-o2.md) and [the PROM notebook](../notebooks/prom.md).
- **The Indy PROM** (IP24 5.3, Rev B10) is a pipeline target beside it. It is a hybrid today: about 260 routines in Rust overlaid on the user's SGI image, whose bytes the pipeline has to replace. State on iris:
  - The Indy and the Indigo2 install NT from our little-endian PROM image on iris, without the PROM patch or the low-memory alias.
  - The switch from IRIX to NT passes (`indy-os-type`, `indigo2-os-type`). Switching back to IRIX has not been run.
  - The route of SGI's PROM plus our loader is retired on IP22. SGI's reset code flips the processor back to big-endian before any of our code runs.
- **Gradual steps.** Each machine's own PROM enters the tech preview when its checks pass. The machines do not wait for each other.

## How this relates to the earlier ladder

The earlier [ladder decision](../decisions/D-0019-authentic-firmware-ladder.md) has four steps. It stays where it agrees with the above.

| Earlier step | Now |
|---|---|
| 1. One-for-one Rust rebuild, proven by traces | Agrees. The proof is the checking tiers of stage 4 |
| 2. Same source built little-endian | Agrees. One source builds both byte orders |
| 3. ARC library linked in so NT is one more thing the PROM boots | Agrees. One image boots IRIX and NT |
| 4. Little-endian reached by the hardware's reset latch, modelled by the emulator | Not addressed by the decisions above. It stays as authentic-firmware.md states it |

Routes that exist before a machine's PROM is complete (the chain loader behind SGI's PROM, the bring-up firmware) stay labelled as interim, as before.

## Research

Two research notes feed the pipeline. They open avenues and decide nothing.

- [Avenues to a tool-driven PROM translation](../research/decomp-avenues.md): a matching C decompilation with SGI's compiler, type recovery from the reverse-engineering facts, and IRIX callers as a source of types.
- [Generating the PROM resources in code](../research/procedural-firmware-resources.md): what SGI stores, what the boot scene needs, and the packer choice (Shrinkler if its licence allows use, otherwise upkr).

## Decided, from the earlier open questions

- **Routes that touch an SGI image.** Allowed as interim routes for now. The spike on [the SGI-free gap](../research/sgi-free-gap.md) (pending) decides what "SGI-free and native" commits to.
- **The mechanical lift.** Instruction-by-instruction Rust may serve as an intermediate. The same spike measures how much of the step to readable Rust is mechanical.
- **Converted resources and held-out inputs.** They may be committed when tests need them.
- **What "one image" means.** One binary that handles both byte orders at run time is acceptable if it can be done properly, and the spike assesses it. Otherwise the design stays as two builds in one flash with a mode word ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md)).
- **First-target acceptance.** Each machine's own PROM enters the tech preview when its checks pass.
- **The Indy hybrid's state.** Recorded under [First targets](#first-targets).
- **Rules that needed updating.** `AGENTS.md` now says shoji implementers never open the IRIX source and that the remaining `naked_asm` copies of SGI code do not gate publication.
- **Recording exposure.** No records are kept. The graphics reverse-engineering side owns all PROM source reading and never writes shoji code.

## Open questions

- **The mechanical lift in the published tree.** Whether Stage 2 output may remain in the published tree and history, or must be gone like the `naked_asm` blocks, is not decided. It may serve as an intermediate until then.
- **SGI-derived resources in the build.** The chime and boot art must match SGI's exactly, and on the Indy and the Octane the chime means using SGI's stored samples. Test data derived from SGI images may be committed. Whether such data may also be an input to the build and to a release is not decided.
- **First-target acceptance, in checks.** The rule is that a PROM enters the preview when its checks pass. Which checks the O2 trial and the Indy target must each pass before the next PROM starts is not listed here.
- **The older pipeline design.** The [pipeline design](prom-rust-pipeline.md) still has the build extract bitmaps and sound from a user-supplied image, which disagrees with the goal above. It is not rewritten here.
