# Review: QEMU an earlier change, Bridge little-endian host mode

Reviewed revision: `sgi-origami-bridge-le` at `1b9acc48e7a` (5 commits on base
`sgi-origami` `31bd5b20a13`), QEMU an earlier change.
Reviewer did not write it and read no restricted source. Evidence sources: the
PR diff, the Bridge specification rev 4.0 page images
(`docs/library/cache/asic/sgi-bridge-asic-spec-rev4.0.pdf`, image-only, read as
page renders), QEMU `docs/system/mips/sgi/hardware/bridge.rst`, and runs below.

Verdict: **no blockers. Clear to land after the should-fix items**, none of which
changes model behaviour. Counts: 0 blockers, 5 should-fix, 7 nits.

Size: production `hw/pci-host/sgi-bridge.c` +107/-27; test +748; docs +143/-15;
one meson line. Added comment-ish lines in production code: about 30.

## What it does (read from the diff)

- `sgi_bridge_big_endian()` reads control bit 9 from `s->reg[]` on every access.
  There is no cached or migrated state; `reg[]` is already in the vmstate, and
  nothing is derived from bit 9 at `post_load` (window bases derive from the
  Device registers only). Correct for hot-toggle and migration.
- Programmed I/O and the `0x40000000` range, and DMA, swap the sense of the
  swap bit with `sgi_bridge_in_order(s, swap)` (`swap == bit 9`). With bit 9 set
  this is the old `swap` test exactly, so big-endian is unchanged by
  construction at all three sites (`sgi_bridge_window_pio`,
  `sgi_bridge_pio_xlate_pio`, `sgi_bridge_dma_placement`). `grep` shows no
  other consumer of `DEV_SWAP_PROGRAMMED` / `CONTROL_MEM_SWAP`.
- Config space skips the XOR correction and wraps the value in
  `sgi_bridge_le_view()` when bit 9 is clear. Big-endian path is the old code.
- Register slots: with bit 9 clear a 32-bit access at `slot offset` is forwarded
  to `slot offset + 4` with `le_view`; the `+4` address keeps answering.

Width correctness: `le_view` swaps 2 and 4 bytes and passes 1 (and 8) through.
The only regions that use it are the register block (valid size 4 only) and
config space (valid size 1 to 4), so 8 never arrives. Byte and halfword config
accesses are covered by tests at each offset. The PIO tables are indexed by
`size`, so 1/2/4/8 on 32- and 64-bit devices are all exercised in
`test_pio_little_endian`/`test_pio_writes`.

The test emulates a little-endian processor with `qtest_memread`/`ldn_le_p`.
I checked this is faithful: `address_space_read` dispatches with a host-endian op
and `stn_he_p`s the result, so the buffer holds the bytes in the region's
declared order; decoding them little-endian equals what a little-endian CPU
gets from the memory core (value reversed for a big-endian-declared region,
unchanged for a little-endian one). This is independent of the host.

## 1. Build and qtests

- Build: `tools/launcher build qemu --src <wt> --build build` exit 0, head
  `1b9acc48e7a`. Base built the same way for comparison.
- New test: `sgi-bridge-little-endian-test` OK, 15 subtests. `sgi-bridge-bus-test`
  OK, 5.
- Broad run: 100 qtest binaries, every SGI qtest that creates a Bridge
  (Octane, Origin 200/2000/Onyx2 machine tests, `sn0-bridge-*`, card tests,
  Kona, IOC3, Galileo, ISP, Tigon, Xframe, BCM570x, TSB12LV22, sonic, RAD1/RAD4,
  Origin PIC/shoehorn/gigachannel, plus the hub, router and fabric tests).
  The full list is in the appendix. Result:
  `Ok: 98, Fail: 0, Timeout: 2`.
  - The first attempt hit `fork: Resource temporarily unavailable` while
    linking, an exhausted host process limit at load average about 240, so its
    build failures are inconclusive and were discarded. Rerun at `-j4`.
  - The two timeouts, `sgi-sonic-hdsp-test` (150 s) and `sn0-r10k-test` (90 s),
    were SIGTERM from the harness timeout under that load. Rerun alone with
    `--timeout-multiplier 8`: both OK (51 s and 62 s, 61 and 50 subtests).
    Neither exercises anything changed here beyond the Bridge being present.
- Per commit: `f09102638d3` (7 subtests), `c9c0f5877ed` (9), `f371cbc9661` (12)
  each build and pass `sgi-bridge-little-endian-test` and `sgi-bridge-bus-test`;
  `60f7ce7b9ec` passes `scripts/ci/sgi-docs-lint.py`. The head passes all 15.
  Whole manual build with Sphinx did not run (not installed here).
- Final sanity after restoring the tree following mutation runs (section 5):
  new test 15/15, `sn0-bridge-test` 116/116, `sn0-widget-decode-test` 10/10,
  `sn0-pio-forward-test` 2/2, `sgi-bridge-bus-test` 5/5.

## 2. Big-endian guest regression runs

Same assets, same command, PR head vs base `31bd5b20a13`, both `build-fast`
(the `build` output relinked into the path `tools/launcher run` expects; the
link was removed afterwards).

| Run | PR head | Base | Compare |
|---|---|---|---|
| Origin 200 stock PROM 6.156 (`run prom --machine origin200`), reaches `System Maintenance Menu ... Option?`, "ALL DIAGS PASSED" | menu reached | menu reached | `diff` of the two `.terminal.txt`: one line differs, the PROM's own timing line `Found 1 objects ... in 1163 usec` vs `1168 usec` |
| Origin 200 IRIX 6.5.30 from `assets/irix/6.5.30/root.qcow2` (`,snapshot`, `run irix --shell`) | authenticated root shell | authenticated root shell | `hinv -v` identical, line for line: IP27, 1 R10000, Integral SCSI 0 and 1 (QL1040B), IOC3 serial, `ef0` Fast Ethernet at pci 2, ISP slots 0 and 1, `ifconfig` shows `ef0` UP with an address; 0 Bridge or PCI errors in `/var/adm/SYSLOG` on both |
| Octane stock PROM (`run prom --machine octane -p IP30prom.bin`) | stops after "Re-Initializing PDS" | identical | 200 s: terminals identical (4 lines). PR head at 540 s: still the same 4 lines |

Octane is **not** proven by a guest boot. With a fresh NVRAM the stock PROM sends
its console to the graphics head, so the serial console shows nothing past the
PDS line on either tree; the project's own Octane boots use a `console=d` NVRAM
image made by `install irix` (docs/irix-installation.md). No Octane IRIX disk is
local: `irix-images/find --machine octane --release 6.5.30` gives only
`ip30-6.5.30-registry-5b93f7df`, a forge registry package behind a token I did
not use (the Origin 200 disk was a local copy). The Octane evidence is therefore
indirect: the unchanged-by-construction argument above plus the Octane qtests
(`octane-test` 167 subtests, `octane-pci-boards-test`, `galileo-test`,
`octane-timer-test`, `octane-vpro-test`, `sgi-heart-cpu-test`, `ics1890-test`,
`sgi-ioc3-eth-test`, all OK). Onyx2 is covered by `sn0-onyx2-test` and the Origin
2000 tests, not by a guest boot.

Not directly measured: that no shipped big-endian guest ever clears bit 9. The
identical consoles above are consistent with it, and the manual page does not
say it either way (finding S4).

## 3. Manual page facts against the specification

Page numbers are the printed numbers (PDF page minus 14). I read each page image.

| Claim and rating on the page | Spec evidence | Result |
|---|---|---|
| Control bit 9 is the system byte order, 1 big, 0 little, resets 1, *established* (p. 22, Table 11) | Table 11: `SYS_END`, bit 9, reset 1, "System Endianess 1 = Big, 0 = Little" | Correct |
| Appendix A has one table set per order, p. 131-148 | Appendix A opens on p. 131; A.2 "Little Endian System" Tables 81-96 on p. 140-148 (Table 81 p. 140, Table 96 p. 148) | Correct |
| "That the bit chooses between the sets is *inferred*" | The spec names no control for it and Table 11 does not say what the bit does | Correct, the conservative rating |
| Rows: swap clear gives address order, swap set reverses within word/doubleword | Tables 89-96 (no swap) are lane-for-lane identity; Tables 81-88 (swap) put host byte 0 on PCI byte 3 of a word (31:24) or byte 7 of a doubleword (63:56). I checked Table 81 (byte, 32), 82 (half, 32), 83 (word, 32), 85 (byte, 64), 88 (dword, 64), 89, 92, 93, 94, 95, 96 against the stated `k`, `k XOR 3`, `7-k`, `o XOR (4-w)`, `o XOR (8-w)` | Correct; the 4-row table and the table numbers (89-92, 81-84, 93-96, 85-88) match. *established* for aligned accesses is right |
| Doubleword to a 32-bit device is two word cycles, lower address first | Tables 84 and 92 and their "lower address transfer is done first" note | Correct |
| Device(*n*) bit 13 selects the row (p. 43) | Table 36 `DEV_SWAP` bit 13 | Correct |
| Register slots: data bits 31:0 of an eight-byte slot, *established* (p. 15) | Chapter 3 opener: "located on data bits 31:0 of the double word", 4-byte-enable doubleword packets only | Correct |
| Those bits are the four highest-addressed bytes big-endian, the four lowest little-endian, *established* (p. 87, Figure 10) | Figure 10: little-endian B7..B0 left to right (B0 on bits 7:0), big-endian B0..B7 | Correct |
| LE processor finds a register at the slot offset, *inferred* | The spec does not describe processor access | Correct rating |
| DMA: low-addressed word of a 64-bit transfer in data bits 31:0 for little-endian, *established* (p. 99-100) | p. 99/100 text: big-endian puts the low word in bit[63:32], little-endian in bit[31:0], for both PCI-to-host collection and stores | Correct |
| DMA swap meaning reversed with bit 9, *inferred* via Table 36 | Appendix A intro says swapping is per device and "in both mapping modes"; there is no DMA table | Correct rating |
| `0x40000000` range follows the 32-bit rows with control bit 22 in place of bit 13, *inferred* (p. 22) | Table 11 `MEM_SWAP` bit 22, p. 55 text "MEM_SWAP controls swapping for accesses to PCI memory not mapped through the device windows" | Correct; p. 55 is the better citation (N5) |
| "A window takes its own swap bit, not the card's, *established* (p. 55-56)" | p. 55-56 are the widget address map and config-space layout. The window's swap bit comes from p. 43 (Table 36). Nothing on p. 55-56 states that a window may reach a card in another slot | Rating too strong (S5) |
| Config cycle placement, *unknown*; model ignores `DEV_SWAP`, *approximation* | Spec silent | Honest. The model's choice reproduces the existing big-endian behaviour (Linux aims a narrow access at offset XOR (4-size)), which fits a swap-clear window |

No fact on the page is contradicted by the specification. The register-slot
sentence added to the register-map paragraph (line 245: "A little-endian
processor finds the same bits at the slot's offset, which the model follows")
carries no rating of its own; it points to the new section, which rates it.

## 4. The approximations

| Approximation | Stated | Evidenced | Discriminated by a test | Cleaner choice |
|---|---|---|---|---|
| Registers answer at slot offset and offset+4 with bit 9 clear | Yes, page and commit message, with what would settle it (a read of the Identification slot at both halves) | Spec gives only data bits 31:0; the `+4` retention is for the model | Yes: `test_register_layout` reads both halves, `test_processor_clears_the_bit` clears the bit from the reset layout. Mutating `reg_at_slot` to also drop `+4` in LE fails `test_register_layout` | See N2 |
| Value order of the register block follows bit 9, not the processor | Yes | none, inferred | Yes (`test_register_layout`, `..._processor_clears_the_bit`) | None available: the model cannot see the processor's mode |
| Config space ignores `DEV_SWAP` | Yes, rated *unknown* and *approximation* | Spec silent; consistent with existing guests | Yes: `test_config_reads` runs swap clear and set in both orders, `test_config_writes` crosses orders so a symmetric error cannot hide. Mutation M3 and M6 below fail | It is the smallest change; applying `DEV_SWAP` would be a guess with no source either way |
| Translation table, flash, SSRAM, packet windows stay big-endian | Yes, on the page and in Model limits | No source, rated *unknown* | **No.** No test touches any of them in little-endian mode. The page's claim that a little-endian processor stores a table entry "byte-reversed" is not pinned by anything | S1 |
| DMA word-versus-doubleword reversal (existing approximation, reused) | Yes, existing | Existing | Yes, `test_dma_32bit_slot`/`64bit_slot` | n/a |

## 5. Test discrimination (mutation runs)

I mutated one site at a time in `hw/pci-host/sgi-bridge.c`, rebuilt, ran
`sgi-bridge-little-endian-test`, and restored the file with `git checkout`
(`git status` clean afterwards; the head was rebuilt and retested).

| Mutation | Result |
|---|---|
| M1 no little-endian slot answer (`reg_at_slot` false) | fails, first assertion in `test_pio_little_endian`: `0xef == 0x89` (cannot clear bit 9) |
| M2 DMA uses the raw swap bit | fails `check_dma_write` |
| M3 config always applies the XOR | fails `check_reads`: `0x5678 == 0x1234` |
| M4 `0x40000000` range ignores bit 9 | fails `test_translated_range` |
| M5 slot answer also drops the `+4` word in LE | fails `test_register_layout`: `0xffffffff == id` |
| M6 config write without `le_view` | fails `test_config_writes`: `0x400 == 0x6` |
| M7 in-order test inverted for swap set | fails `check_reads` |

Every mutation is caught. M1 and M7 die early in the first subtest, so they show
detection but not which later subtests carry the weight.

## Findings

### Blockers

None.

### Should-fix

**S1. The big-endian arrangement kept for the translation table, flash, SSRAM and
packet windows has no test.** The page states it as a model limit and rates it
*approximation*, which the project requires to come with a discriminating test.
A little-endian NT HAL will program translation entries with 64-bit stores, and
the model hands it the entry byte-reversed. Add one qtest that stores a 64-bit
entry from the little-endian side with bit 9 clear and checks it reads back
reversed from the big-endian side and that a DMA through it lands where the
reversed entry says. One test for the table is enough; say in the page that the
flash, SSRAM and packet windows are untested. If the maintainers would rather the
NT HAL not see a reversed table, apply `sgi_bridge_le_view` to the 8-byte table
accesses instead; that is a separate change with its own evidence.

**S2. Comment length.** The project rule is that a comment block over two lines is
cut or justified. The author flagged four; I count these added blocks:
`sgi_bridge_in_order` (4 lines, line 617), `sgi_bridge_le_view` (5, line 626),
`sgi_bridge_reg_at_slot` (5, line 1343) and the config-address comment (grows to
4). The placement comment above `SGIBridgePio` was already 10 lines and grows by
2. The test file adds about 85 comment lines. Suggested cuts, each to two lines:

- `in_order`: "Bytes stay in address order when a swap bit equals control bit 9."
- `le_view`: "A big-endian region reaches a little-endian processor reversed; with
  bit 9 clear, undo that first. Its own inverse."
- `reg_at_slot`: "With bit 9 clear a register also answers at its slot offset; the
  offset plus four keeps answering."
  Move the whole-word-write rationale to the commit message, where it already is.
- config address: drop the new sentence (the page says it).

For the placement block, move the table citations the commit already carries
into the commit body and keep two lines.

**S3. The first commit documents behaviour the tree does not have yet.**
`60f7ce7b9ec` adds a page section whose message ends "The behaviour and its
tests follow in later commits". At that commit the page claims behaviour that is
absent, which breaks "describe the current model only" and makes the manual wrong
at four bisect points. Fold each doc hunk into the behaviour commit that
delivers it (PIO into commit 2, config into 3, DMA into 4, registers into 5),
which also leaves each commit self-contained.

**S4. State what the big-endian invariance rests on.** The page and commits say
big-endian behaviour is unchanged, and by construction it is for a guest that
leaves bit 9 set. But a big-endian guest that clears bit 9 now gets different
placement, and the page does not say which shipped guests write it. I verified
indirectly (identical PROM and IRIX runs on Origin 200, section 2) but not by
capturing the control writes. Add one sentence to the page naming the guests
checked and how, rated *software expectation* if it comes from a shipped binary,
or *observed* if it comes from a model trace. The real consequence is small, but
it is the claim a reviewer of this PR would otherwise have to take on trust.

**S5. A citation and rating that overreach.** The sentence "A window reaches
whatever PCI address its own Device(*n*) register aims it at, so a slot's window
can reach a card in another slot and takes the window's swap bit, not the card's,
*established* (p. 55-56)" is not stated on p. 55-56 (widget map and config
layout). The swap bit comes from p. 43 Table 36. Cite p. 43 for the swap bit and
rate the cross-slot reach *inferred* from the Device register's
`DEV_OFF`/`DEV_IO_MEM` fields.

### Nits

- **N1.** `tests/qtest/sgi-bridge-little-endian-test.c` is not in `MAINTAINERS`;
  its sibling `sgi-bridge-bus-test.c` is listed by name (line 1606). checkpatch
  warns on it: `WARNING: added, moved or deleted file(s), does MAINTAINERS need
  updating?`. The `BSD-3-Clause` warning matches the sibling Bridge tests and is
  fine. Everything else: checkpatch `--branch 31bd5b20a13..HEAD` 0 errors.
- **N2.** The "also answer at offset + 4" approximation is justified by the existing
  `sn0-bridge-test` idiom `qtest_writel(REG(BRIDGE_CONTROL), 0)` followed by
  more `REG()` accesses, plus any guest that does the same. The hardware-faithful
  reading of Figure 10 is that with bit 9 clear `+4` is data bits 63:32 and
  undefined. A cleaner alternative is to drop `+4` when bit 9 is clear and change
  the two sites in `sn0-bridge-test` to write `CONTROL_RESET | x` instead of
  zero. I would not hold this PR for it: the approximation is stated, rated,
  tested, and cheap to retire; the page should say retiring it needs those two
  test edits.
- **N3.** `sgi_bridge_reg_read/write` forward to `sgi_bridge_read/write` with
  `addr + 4`, so an undefined register reached at the slot offset logs the `+4`
  address, not the guest's address. Cosmetic.
- **N4.** Added documentation lines over 80 columns: the access-aims paragraph
  (line 662), the DMA bullets (about lines 957 and 1087), the test-list line
  (about line 2003). Reflow.
- **N5.** For the `0x40000000` range cite p. 55 (the `MEM_SWAP` sentence) beside p. 22.
- **N6.** Commit `f09102638d3` has a body line well over 72 columns ("It also
  reads an ISP1040's little-endian mailboxes at their natural offsets. Expected
  values are literals...").
- **N7.** No end-to-end test runs a little-endian CPU through TCG against the
  Bridge; the tests prove the model against the memory core's contract (shown
  faithful above), not against a running little-endian guest. That belongs to the
  NT bring-up, not this PR.

## Conventions check

- QEMU conventions: no core QEMU change; the new code adds `qemu/bswap.h` only.
  Reset path is unchanged: bit 9 resets set through the existing register
  reset (`test_reset_restores_big_endian` passes). No migration state added.
  Hot-path cost is one load and a branch per register or window access.
- `checkpatch.pl --no-signoff --branch 31bd5b20a13..HEAD`: 0 errors, 2 warnings
  (N1).
- Commit shape: five commits, each one logical change with its test, lowercase
  component-prefixed subjects, no trailers, bodies explain why. Only S3 and N6
  mar it.
- Docs lint passes at the head and at the first commit.

## Release

Nothing was committed, pushed, or relabelled. The scratch directory and both
review worktrees were released with `tools/launcher release`.

## Appendix: qtest binaries run on the head

    bcm570x-test galileo-test ics1890-test octane-pci-boards-test octane-test octane-timer-test
    octane-vpro-test psitech-rad1-test psitech-rad4-test qlogic-isp-migration-test
    qlogic-isp2200-migration-test sgi-board-test sgi-bridge-bus-test sgi-bridge-little-endian-test
    sgi-dbrick-test sgi-debug-tools-test sgi-fc-board-test sgi-heart-cpu-test sgi-identity-props-test
    sgi-ioc3-eth-test sgi-machine-init-test sgi-machine-storage-test sgi-migration-roundtrip-test
    sgi-pci-expansion-ni-test sgi-pic-empty-slot-test sgi-pic-test sgi-rad1-pci-test
    sgi-sonic-hdsp-test sgi-synthetic-serial-test sn-builder-test sn-node-population-test
    sn0-address-map-test sn0-baseio-test sn0-bcm570x-test sn0-bridge-flash-test
    sn0-bridge-identity-test sn0-bridge-invalid-addr-test sn0-bridge-master-timeout-test
    sn0-bridge-test sn0-cross-node-test sn0-display-heads-test sn0-ds1685-test sn0-elsc-nvram-test
    sn0-elsc-test sn0-fabric-test sn0-forward-progress-test sn0-gigachannel-test sn0-hub-inbound-test
    sn0-hub-test sn0-i2c-test sn0-ioc3-kbc-routing-test sn0-ioc3-parallel-test sn0-ioc3-serial-test
    sn0-ioc3-test sn0-isp12160-test sn0-menet-test sn0-migration-test sn0-module-domain-test
    sn0-module-management-test sn0-mscsi-test sn0-mttcg-test sn0-onyx2-test sn0-origin2000-kona-3d-test
    sn0-origin2000-kona-bringup-test sn0-origin2000-kona-config-test sn0-origin2000-kona-context-test
    sn0-origin2000-kona-dma-test sn0-origin2000-kona-eeprom-test sn0-origin2000-kona-fill-test
    sn0-origin2000-kona-gl-test sn0-origin2000-kona-glyph-test sn0-origin2000-kona-pi-credit-test
    sn0-origin2000-kona-pixel-test sn0-origin2000-kona-record-test sn0-origin2000-kona-scanout-test
    sn0-origin2000-kona-test sn0-origin2000-kona-textport-test sn0-origin2000-kona-video-test
    sn0-origin2000-kona-xdma-test sn0-origin2000-pflash-test sn0-origin2000-test sn0-pci-carrier-test
    sn0-pci-shoehorn-test sn0-pi-error-test sn0-pi-gfx-test sn0-pi-link-test sn0-pio-forward-test
    sn0-qlogic-isp-test sn0-qtest-cpu-test sn0-r10k-perf-migration-test sn0-r10k-test sn0-router-test
    sn0-snapshot-test sn0-tigon-test sn0-widget-decode-test sn0-xframe-test tigon-test tsb12lv22-test
    usb-lucent-ohci-test xframe-test

## Re-check at 5589164

Head `5589164ca38`, four commits on `31bd5b20a13`: `7b248160c1b` (programmed
I/O), `1ceb879fdd8` (configuration), `a64521bb692` (DMA), `5589164ca38`
(registers). Only the changed claims were re-checked; the production code is the
same as the earlier head apart from the comment cuts.

| Earlier finding | Status | Evidence |
|---|---|---|
| S1 test for the translation table | Fixed | New `/sgi-bridge-le/dma/translation-table`. I mutated `sgi_bridge_ate_write` to byte-reverse the entry when bit 9 is clear, which is the alternative the page rejects. Only that subtest failed: `qtest_readl(at + 4) == bswap32((uint32_t)entry)`, `0xabcd0000 == 0x01100002`. File restored. Flash, SSRAM and packet windows remain untested and the page says so |
| S2 comment length | Fixed | New production blocks are one or two text lines each (`in_order`, `le_view`, `reg_at_slot`); the placement block is no longer than before; test comments 85 to 70 lines. No added doc line over 80 columns, no commit-body line over 72 |
| S3 doc hunks in the wrong commit | Fixed | The page section grows by commit: only "Device windows" at `7b24816`, plus "Configuration space" at `1ceb879`, plus "DMA" and "Translation table" at `a64521b`, plus the register-slot text at `5589164`. No page text describes behaviour its commit lacks |
| S4 big-endian invariance | Fixed in text, rating wrong | See R1. I reproduced the trace myself |
| S5 citation | Fixed | Swap bit now cites p. 43 (Table 36) *established*; cross-slot reach is *inferred* with p. 55-56; the `0x40000000` range cites p. 22 and 55 |
| N1 MAINTAINERS | Fixed | `F: tests/qtest/sgi-bridge-little-endian-test.c` added (line 1607); checkpatch now has only the BSD-3-Clause warning that the sibling Bridge tests share |
| N2 | Done | The page and commit now say retiring offset plus four means editing the two `sn0-bridge-test` cases |

Per commit, built and run with `tools/qtest --src` (it rebuilds the emulator
first):

| Commit | `sgi-bridge-little-endian-test` | `sgi-bridge-bus-test` | docs lint |
|---|---|---|---|
| `7b248160c1b` | OK, 7 subtests | OK, 5 | ok |
| `1ceb879fdd8` | OK, 9 | OK, 5 | ok |
| `a64521bb692` | OK, 13 | OK, 5 | ok |
| `5589164ca38` | OK, 16 | OK, 5 | ok |

`checkpatch.pl --no-signoff --branch 31bd5b20a13..HEAD`: 0 errors, 1 warning
(the licence note). The Sphinx build did not run (not installed here); the
earlier broad qtest run (98 OK, 2 load timeouts that pass alone) was on the
previous head and was not repeated, because the production diff since then is
comments only. I read that diff, not a hash comparison; a full rerun is the
queue's job.

Traced claim, reproduced. I added a temporary `fprintf` at the control-register
write (offset plus four) in a scratch build, ran the Origin 200 stock PROM 6.156
to its System Maintenance Menu, and an IRIX 6.5.22 disk
(`assets/irix/ip27/6.5.22.qcow2`, snapshot) to an authenticated root shell. The
PROM wrote the control register 10 times and IRIX 13 times; the values were
`0x700033f8`, `0x700043f8`, `0x7f0033f8`, `0x7f0043f8` and (IRIX) `0x7f2043f8`,
every one with bit 9 set. This matches the page's claim for those two guests.
The temporary change was reverted (`git status` clean).

### R1 (should-fix, one line): the rating is wrong

The page rates the trace *observed*. The index defines *observed* as "reported by
a published capture of a real machine", and `docs/devel/sgi-manual-pages.rst`
says a model run shows only what the model does and that what a stock PROM or
the kernel does is a *software expectation*, cited by firmware registry entry.
The fact is what two shipped guests write, not what hardware does, so rate it
*software expectation* and cite `ip27-prom-6.156` (already a registered source
on the page) for the PROM. Name the IRIX 6.5.22 disk by its `irix-images`
entry if one exists, otherwise say it was a local disk. Also record the trace
where it can be found: neither the commit message nor the page says how it was
taken, and the evidence directory I could see holds no trace. One sentence in
the commit message ("a debug print at the control-register write; 10 writes
from the PROM, 13 from IRIX, all with bit 9 set") would do.

No other new finding.

### Clearance

**Clear to land after R1.** It is a rating word and a citation in one sentence
and does not change behaviour or tests. The independent-review requirement
(build, run the affected qtests, check the page against the specification) is met
by this review at `1b9acc48e7a` and re-check at `5589164ca38`; renew only if R1's
fix touches more than that sentence. I did not touch labels.
