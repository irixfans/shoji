# Review: o2-little-endian design

Reviewed: `docs/designs/o2-little-endian.md` on the Launcher branch that first held these documents
(head `ccd645f824f`), by an independent reviewer who did not write it. The owner
has approved the adopted rule (address invariance) and it is not re-litigated;
this review checks the facts around it, the "one hunk each" claim, the tests,
the integration-branch conflicts and the size of the design.

## What was checked, and against what

- CRIME 1.5 rev 0.3, MACE and GBE: the Library copies
  `docs/library/cache/sgi-hw/o2-{CRIME,MACE,GBE}-spec.pdf` (the ones the design
  names, SHA-256 `5420aa06...`, `ecbb6880...`, `cc9e14e1...`, verified) and the
  `datasheets/sgi/o2/{crime1_5,mace,gbe}.pdf` copies named in the brief. The two
  sets hash differently but have the same page counts and the same pages for
  every passage cited below (checked with `pdftotext` page by page). Only the
  register, endian and protocol pages were read; one cited MACE page (p. 77) printed a
  few lines of sample C when opened for its neighbours, and none of it is used here.
- Bridge rev 4.0: no text layer, so every cited page was read from rendered images
  (printed page = PDF page minus 14).
- QEMU: `origin/sgi-origami` `31bd5b20a13`; published integration tip
  `origin/sgi-origami-o2-unified-20261122` `89263097412` (after `git fetch origin`
  and `fj`); the unpublished offering rework in
  `<scratch>` (head `df1bab5d7ab`, six
  commits above the integration tip, on no remote); `origin/o2-crime-control-r5000-20261122`
  (`34fc4d8b557`); spike `origin/sgi-origami-o2-le-spike` (`ce31f398f2a`).
- The spike note, `windo2-nt-platform.md` (3.1, 3.7, 4.1), the feasibility note
  (lines 160-185), CLAUDE.md.
- Not done: nothing was built or run. Library search for a CRIME 1.1 specification
  was not repeated (the design's negative claim stands as the author's, unverified
  by me; the Library cache directories hold only CRIME 1.5).

## Verdict

The design's core claim holds. For every O2 region, a little-endian CPU gets the
byte reversal of what a big-endian CPU gets with no region change, because QEMU's
TCG path dispatches MMIO in aligned big-endian pieces and the memory core swaps
against each region's declaration (spike observations agree). No handler I read
depends on the CPU's order. The spec citations are almost all correct. The
problems are around the edges: three factual statements about the model that are
false or overstated, an unrecorded conflict with a pending CRIME CONTROL change, a
migration guard the repo already has a pattern for, a test plan that cannot run as
sequenced, and a lot of machinery for a rule that needs very little.

Counts: **0 blocker, 9 should-fix, 7 nit.**

## Findings

### Should-fix

**S1. "One hunk each in `o2.c` and `crime.c`" is true for `mace*.c` and region
tables, but understated for `o2.c` and the catalogue.**
The negative half is verified. Every region is either `DEVICE_BIG_ENDIAN` or an
existing little-endian declaration that is already correct under the rule:
`crime_ops` (`crime.c:4533`; the two bank-filler tables at 4182 and 4218), every
`mace*.c` table, `gbe_ops`, `sgi-mace-eth.c:893`, `o2_rom_ops`
(`o2-rom.c:625`), `o2_private_ops` (`o2.c:1037`) are big-endian; the UART
(`mace.c:1028`), `ds1685.c` (1065-1085), `aic7880.c` and the MACE PCI-side tables
(`mace.c:682`, `719`) are little-endian. The little-endian ones are either byte-wide
with address-ignoring handlers or on the PCI side where the CPU never appears. The
PCI-config, window and legacy-word handlers all take (offset, size) and produce a
value, so they are invariant. Nothing in DMA, GBE, PCI config or flash needs a hunk.
The positive half is not "one hunk" in the offering rework:

- `o2.c` has at least three separate sites: the literal `big-endian=true`
  (`o2.c:2065`), the CRIME property next to the CRIME creation, and the
  `prom_sb64_reset` word at 2067-2073 (which today copies `processor->mode_bits`).
  There is also the R12000-only check `"requires a big-endian CPU"` at 1664.
- The byte order has to reach the machine from the catalogue. The R5000 offering
  commit (`4a9dfeaaa2f`) shows the real cost of one catalogue input: 14 files,
  among them `model_ip32.py`, `model_emit.py`, `settings.py`, `sn-model.json`,
  `sgi-machines.json`, `test_sgi_model_ip32.py` and `sgi-catalogue-launch-test.c`.
  A new `byte-order` processor field adds a C struct member and the emitter too.

Fix: say "no `mace*.c`, `gbe.c`, flash or region-table change" (true and the
valuable claim), and drop or re-estimate the "about 40 production lines across
`crime.c`, `crime.h`, `o2.c`, one catalogue script and the layer YAML" budget in
7.1. See S2 for a way to make the budget real.

**S2. The `byte-order` offering field, specimen offering and compile-time check
are more machinery than the rule needs.**
The rework already has the cheaper precedent: required catalogue *settings* that
target CPU properties (`ec` and `ep` to `r5000-ec`/`r5000-ep`), and
`sgi-cpu.c` documents CPU properties as overridable inputs. Byte order is one such
input: a setting that targets the CPU's `big-endian` property, default big, with
`o2.c` reading the CPU's property (instead of forcing it) to set CRIME bit 8 and to
clear bit 15 of the reset word when it applies it. That removes the schema field,
the "compile check", the separate specimen offering and one validator. The
provenance label ("mode PROM reprogrammed, approximation") travels with the setting
description. If the owner wants a named specimen row anyway, it can be a preset of
that setting. Either way, decide before step 4; the cost difference is roughly an
order of magnitude in changed files.

**S3. Claim: the CPU validator checks mode bit 15 against `big-endian`. It does so
only for R12000 and R16000, not for the R10000 the design targets.**
Section 2, items 2 and 3, and the reset-word sentence: "catalogue compile and the CPU
validator both check it, so there is one source of truth" and "The CPU's
`reset-mode` property is accepted only if its bit 15 matches `big-endian` (observed
in `r10k_cpu.c`)". The comparison is at `r10k_cpu.c:310` (R12000) and `:358` (R16000).
`mips_r10k_reset_mode_validate` (`:140`) checks only cache geometry and its comment
says "BE still follows the big-endian property at reset"; `cpu.c:273` then deposits
`is_big_endian` over Config0 bit 15, so a stale bit 15 in an R10000 word is silently
overridden, not rejected. Fix: correct the sentence, and either add the check to the
R10000 path (a small CPU-model change with a test, outside `o2.c`) or state that the
catalogue/`o2.c` derivation is the only guard. Also note the O2+ R12000 word is
`0x011a8603` (bit 15 set; `ip32.yaml`): the design only mentions `0x00198603`. Say
the little-endian specimen excludes `o2plus` (the spike did; the rework's R12000
validator would refuse it anyway) or give the R12000 word.

**S4. "Writes to bit 8 stay rejected" (3.6, 6.4) is wrong for the legacy profile
and collides with the pending CRIME CONTROL change.**
`crime.rst` and `sgi-crime-legacy-test` say the legacy profile accepts writes of 0
or `0x100` (bit 8 is a no-op). Branch `origin/o2-crime-control-r5000-20261122`
(`34fc4d8b557`, an R5000 start-up write of `0x3000`) rewrites exactly the
`case 0x0008` read (`0x100 | control_check << 12`) and the write acceptance mask in
`crime.c`, adds `control_check` and a vmstate subsection. The design acknowledges
that branch only for `crime.rst`; the C hunk conflicts textually and the tests it
cites (`0x20`/`0x00`) must become `0x20 | check<<12` forms. Fix: build step 3 on that
branch (or after it lands), restate the expectation as "bit 8 is read-only; the
legacy profile accepts and ignores it as today", and have the new test pin the
accepted write `0x3000` under a little-endian CPU (bit 8 reads 0, so IRIX-style
`saved & ~0x200 | 0x3000` writes `0x3000`).

**S5. The CRIME migration guard the repo already uses is not mentioned.**
Test item 4 says migration is covered because the property is "part of the machine
configuration (an identical-build restriction)". `crime.c:4752` sends
`VMSTATE_UINT8_EQUAL(configuration, ...)` built in `crime_realize` (line 4902) from
every profile property, precisely so a source and destination that differ refuse to
migrate. The new `cpu-big-endian` property changes CONTROL reads, so it belongs in
that byte (bit 4) with a refusal test, as the others have. Fix: state that, and
reuse the existing migration test pattern. (No new vmstate field is needed.)

**S6. R5000 test rows cannot run where the plan puts them.**
Step 5/6 run the width table on "each of R10000 and R5000" from a little-endian
image, before step 7 (product profile). The rework refuses it: `o2.c`
"register-test-profile requires an R10000" (commit `4a9dfeaaa2f`), and the product
profile is the one whose big-endian reference the spike could not finish and which
requires 1 GiB (windo2 needs 64-256 MiB). So the R5000 half of step 6 depends on
step 0, step 7 and on the small-memory work, not on step 5. Fix: run the full table on
the R10000 under register-test-profile (where the spike already ran), reduce R5000
to one smoke row on the product profile after step 0, and say so. Note also that
EC/EP are required inputs with no default (test values `ec=3 ep=5`); say the R5000
rows use them.

**S7. Test items 2 and 5 are vacuous or very costly; item 3 is wider than the
rule needs.**
- Item 2 ("the same suites on the little-endian configuration"): qtest accesses go
  through the target's address-space loads, which are independent of the CPU's
  runtime byte order, so every result is identical by construction. The design
  admits this but then says the identity "shows no device consults the CPU's order",
  which it cannot show for accesses that never pass through the CPU; the one
  device-side dependence (bit 8) is covered by item 4. It would also re-run
  `sgi-o2-test` (225 s in the spike, with meson's 60 s default exceeded), `sgi-mace-eth-test`
  (71 s) and the rest. Replace by: construction smoke on the little-endian
  configuration plus the item 4 checks.
- Item 5 (DMA round trips "with a little-endian CPU that stores byte-reversed
  descriptors"): DMA agents read RAM bytes and never see the CPU, so a qtest
  writing the descriptor bytes is identical for either CPU, and the existing
  big-endian suites already cover those bytes. What differs is what the guest
  driver stores, which is the `o2hw` unit tests in windo2. Delete, or keep exactly
  one CPU-driven row (an `sd` of a reversed constant to RAM, then read by one agent).
- Item 3 is the right core (it tests the memory core on the real access path), but
  four widths times every class times two CPUs is more than needed. The
  discriminating rows are the ones the 3.2 table lists (CRIME ID `ld`, MACE PCI
  revision `lw`, CONFIG_ADDRESS/CONFIG_DATA, UART wide store, flash read). Cut to
  those plus RAM and GBE `lw`.

**S8. Missing discriminating tests for two approximations.**
(a) The little-endian reset word (`0x00190603`, "approximation") has no test: assert
Config0 reads `0x6c190603` (R10000, product profile; `0x6c192603` in the spike's
register-test profile) and that a mode word with bit 15 set is refused or ignored
(see S3). (b) The "PCI views unchanged for a little-endian CPU" statement (3.5) is
an approximation with no test that could fail; either test that a byte and word read
of an AIC register through the CPU window differs from the DMA-side view as the 3.3
table says, or cite the existing view tests and say nothing new is claimed. Also the
UART "data position inside the doubleword" is listed as unknown in the table but
the wide-store row is rated observed; keep the rating on the split only, as written.

**S9. The manual-page list and the product-profile investigation are scope creep
for this change.**
Eight page edits (5) for a change with no device edits. `mace-ethernet.rst`,
`ds1685.rst`, `at29c040a.rst` and `aic7880.rst` are one sentence each restating
"descriptor words are big-endian" for devices that do not change, and
`bridge.rst` is "optional" and unrelated. The rule is "manual page before device",
not "a page per device the CPU can reach". Keep `crime.rst`, `mace.rst`, `ip32.rst`,
`r10000.rst` (and a GBE pixel note if the NT display needs it). Section 7.2 (the
product-profile investigation, 40 lines of procedure) is a separate investigation
that gates only step 7; move it to its own note or issue and leave a pointer.

### Nits

**N1. The firmware loader "takes the image byte-for-byte" (2.2, 3.6) is a no-op.**
`o2-rom.c` memcpy's the file into the ROM-device storage; `o2.c` reads no image
fields; `prom-image.c`'s big-endian header checks are used by the Altix flash, not
the O2. Drop "tells the firmware loader" and "accept a little-endian flash image"
from the machine hunk.

**N2. Section 4's converter, the three-row rule table and the mechanism table are
design for a rule that was not adopted.** The converter paragraph (the "client bus",
reentrancy guard, XOR formula) is speculative and uncosted; the "rewrite `mr->ops`"
and "choose ops at creation" rows are useful as rejected alternatives but could be
two lines. Keep the discriminating table in 3.2 (it is the test oracle); cut the
converter to one sentence.

**N3. "Agreement check" between CRIME's property and the CPU's (2.3, test 4) guards
nothing.** The design says so itself ("sets both from one value"). If CRIME's bit 8
is set from the CPU's property in one line (S2) there is nothing to disagree and no
refusal test to write.

**N4. CRIME 1.1 framing.** 1.1 says the R5000 O2 has the earlier CRIME, "the model's
legacy-software profile". The model's `o2` product (R10000) also runs
`crime-profile=legacy-software` (`o2.c` product defaults; `crime.rst` says published O2s
read `0xa1`, R10000 captures included). So the legacy profile is the product's CRIME
for either CPU, which is why both profiles need the bit 8 hunk; the R10000-versus-R5000
split by CRIME revision is the design's inference, not a fact.

**N5. Small spec statement slips.** (a) "CRIME 1.5 describes the R10000 and R12000
only": the spec still carries R5K text (Table 5-9 bits 13:12 "R5000 SysADC ... NOT USED
IN CRIME 1.5", bit 10 "as it was on R5K", ~20 R5K mentions, and the "Remove R5K/RM7K
references" to-do the design cites). "Is meant to describe" is accurate. (b) Table 5-9's
other fields omit bit 10 (soft reset, not used in 1.5). (c) p. 113's "?" is on the
rendering-engine sentence only, not on the memory-control one. (d) MACE Table 85 also
has SERR, parity-response and invalidate-on-interrupt bits, so "interrupt enables,
arbitration and read-ahead bits only" is incomplete (the conclusion, no byte order
control, stands). (e) 64-bit register citations "p. 62, 122" cover audio and ISA; the
same sentence is on p. 32 (video), 70 (Ethernet), 140 (PS/2) and 148 (timers) as well.

**N6. Rows in 3.3 that lump classes.** CRIME renderer parameter registers are
accepted at their own 4-byte width as well as the doubleword with a recorded
big-endian lane policy (`crime.c:3732`), so "other widths refused as today" is wrong
for that block (invariant under the rule, but the row should say it). The product
profile also routes cached CPU accesses at low addresses through `o2_private_ops`, a
big-endian I/O region, not direct RAM; the RAM row's "direct" holds for the register-test
profile only. Both are invariant under the rule; a one-line mention each.

**N7. Sequencing note is partly stale.** 4 asks the integration branch for three
things; the unpublished rework already provides two of them (`processor->mode_bits`
from the catalogue in one place; admission by offering in `o2_selected_processor`).
The third (one local bool) is the `big-endian` literal plus the R12000 check. Update
the section against the rework head, and say in 7.1 that the rework is unpublished
(`df1bab5d7ab`, no remote) so the dependency is on a branch the author could not
fetch.

## Spec facts: result

Verified correct (page given in the design): CRIME Table 5-9 bit 8, values and
reset "NA" (PDF p. 114-115); `Big_Endian` pin and the note (p. 29); MemEnd bit 15 and
the serial-ROM mode read (p. 216-219); "Remove Support for Little Endian" (p. 234);
CMI big-endian, no switch, high word first (p. 66-67, MACE p. 170); sub-block mask
numbering (p. 74, 76); PIO client 64-bit data, 8-bit mask, bit 0 = bits 7:0
(p. 102-105); doubleword-only CPU interface registers (p. 113); native/reverse
aliases (p. 51-52, MACE p. 159-160); MACE no byte-order register and the Table 82
access widths (p. 161-162); revision 0 versus 1 host bridge and the bug list
(p. 165, 167); serial DMA packing (p. 129); Ethernet descriptor layouts (p. 78-81);
video "big endian only" (p. 11); GBE big-endian link and 256-bit pixel sentence (p. 7,
14); Bridge `SYS_END` bit 9 reset 1, `IO_SWAP`, `MEM_SWAP` (p. 22), `DEV_SWAP`
(Table 36, p. 43), `SWAP_DIRECT`/`SWAP_PMU` (p. 42), tables 65-96 on p. 132-148 with
the little-endian system starting at Table 81, data-section figure (p. 87) and the
word-order paragraph (p. 99). The design's claim that the Library copies "have
identical page numbering" holds; they are not byte-identical files.

Not independently verified: the NEC VR5000 Table 15-14 statements (taken from the
feasibility note, which the design also did not re-read); the absence of a CRIME 1.1
specification in the Library.

## Conflicts with the integration branch (item 4)

- No `o2.c` conflict with the published tip (it has no `o2.c` change). Against the
  unpublished rework: the CPU-setup block was rewritten (`c26ff359580`, `4a9dfeaaa2f`),
  so the design's "place that forces `big-endian=true`" is now line 2065 inside a
  processor-driven block, and the R12000 validator (1664) must be kept consistent.
- `crime.c` conflicts with `34fc4d8b557` (S4) and with the generated catalogue/docs
  (`sgi-machines.json`, `settings.rst`, `running-ip32.rst`): regenerate, do not hand-edit.
- The rework's refusal of the R5000 under register-test-profile (S6) changes where the
  R5000 tests can run.

## Over-engineering summary (item 5)

Cut: the converter design (N2), the agreement check (N3), the byte-order offering field
in favour of a setting (S2), four of the eight manual pages (S9), the investigation
procedure (S9), the same-suites rerun and DMA round trips (S7), the R5000 full table
(S6). What remains is: CRIME `cpu-big-endian` property plus bit 8 and the
`configuration` bit; `o2.c` setting the CPU property, the reset word bit 15 and CRIME's
property from one value; one CPU-driven fixture with the discriminating rows; manual
pages for CRIME, MACE, ip32 and r10000.
