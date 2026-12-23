# Review: the Origin little-endian plan

Reviewed: `docs/plans/origin-little-endian.md` at `origin/le-plan` `ae1b5a7c`, against shoji `main` `48ae838c`.
The reviewer did not write the plan. No IRIX source, leaked Windows source or Windows Research Kernel was opened, and nothing
from SGI's payloads is quoted here. Severity: blocker (a package cannot meet its acceptance as written), should-fix
(wrong fact, weak check, missing work), note.

## What was re-measured

Built in the toolchain image from a scratch copy of each crate, with `-Clink-arg=--noinhibit-exec` and the repo's own
rustflags, `.text` sections summed with `readelf -S`.

| Plan claim | Result here |
|---|---|
| IP27 little-endian build, no source change: 350,396 | 350,396 (1,335 `.text` sections) |
| IP35 little-endian build: 403,984 | 403,984 (1,481 sections) |
| IP27 out-of-line reversal in the `rd*`/`wr*` helpers: 389,420 (+11.1%) | 389,452 (+11.1%); my helper differs in detail |
| IP27 little-endian after big-endian code, word-swapped, LZMA lc 1 lp 2 pb 2: 217 | 217 (129,470 alone, 129,687 together) |
| IP27 out-of-line, alone / after big-endian / *r*: 131,883 / 49,972 / 0.379 | 131,665 / 49,887 / 0.379 |
| `naked_asm` functions: 404 and 561 (190+214, 370+191) | 404 and 561 (`unsafe(naked)` count) |
| Data-touching `naked_asm`: 190 and 370 | 189 and 368 by my own scan (non-`$sp` load or store); within 1% |
| `rd*`/`wr*` calls 3,951 and 3,053; `read_volatile` 345 and 205; `write_volatile` 165 and 200 | exact |
| Section 4.2 arithmetic (big-endian half, little-endian half, free columns, 0.88 crossover, decode instruction counts) | recomputed, all consistent |
| Unicorn has a little-endian MIPS64 mode | yes: `lw` of the bytes 11 22 33 44 gives `0x44332211` (LE) and `0x11223344` (BE) |

Not reproduced: `$gp` loads on the IP27 (plan 187; I count 211 inside `naked_asm`, 306 in all, 78 of them `gp_slot!` uses; the IP35's 782 matches);
115 and 164 flash-window constants (no method given, my greps give other numbers). Not re-measured: everything that
needs SGI's payload (payload sizes, SGI's code bytes, the 430,714 and 697,252 streams, relocation counts), because no
payload is configured here. The functions.txt sizes sum to 489,104 on the IP27, which fits 369,836 of code only if the
five data rows total 119,268 bytes (fn_5dfe8 alone is 93,408), which is plausible but unchecked.

## Findings

1. **Blocker. Package 5 (free link) cannot meet its acceptance with the files it lists.** The comparer places every
   trace pc in SGI's flash offsets: `ramframe`, `ramown`, `ramfn`, `skip` lines are flash-offset ranges, the frame size is read
   from the function's prologue in `--ours-image` at that offset, and overflow code is mapped with `--ovf-map`
   (`tools/compare/SPEC.md:60-73`, `tools/compare/promtrace.py:795,870,1182,1235`; `ip27/prom/divergences.d/frames.txt`).
   Once code is linked freely none of that finds our functions. The plan names `build.rs`, `overlay.py` and a new declared
   class, but not a full address map out of the link, nor the comparer, `tools/copycheck.py`, `ovf_layout.py` or the
   `pre_copy.txt`/`pinned.txt` consumers. Add a package that emits the map and teaches `promtrace.py` to use it (the
   `--ovf-map` is the precedent), and run it for the little-endian image too (package 6 lists `promtrace.py` but not this work).

2. **Blocker. "Code is linked freely" has no list of what must stay put.** Some code has fixed places. The reset vector is
   `.text.k1.fn_00000` (`ip27/prom/src/reset.rs:141`), calls go through a reset-vector alias `k1_fn_<offset>`
   (`ip27/prom/build.rs:3`), the vector table is re-entered and a second processor jumps to `0xbfc00010`
   (`docs/designs/chain-load.md:60`). The 118 pre-copy functions run from flash before the copy and read 9,044 bytes of flash as
   data (`ip27/prom/pre_copy.txt`, `pinned.txt`; `docs/designs/ip27-compressed-prom.md` section 7a). The IP35 copy runs from two
   fixed TLB pages (`ip35/prom/README.md` overflow rules). Package 5 and section 2.4 say none of this. State a pinned class
   (vectors, aliases, pre-copy code, anything copied by length rather than pointer) and test it.

3. **Should-fix. Pre-copy is a measured set, and the plan treats it as closed.** `pre_copy.txt` follows the longest stock
   capture (`ip27/prom/README.md` Status: "follow the longest capture"). About 900 of 1,335 functions are never executed by a
   slice, so whether one runs before the copy is unknown. A function in the compressed region that runs before the unpacker
   would crash. Package 7 needs a static call-graph closure from the reset vector, not the capture list. The IP35 set is not
   captured at all (plan section 4.2 says so), yet package 7 acceptance for the IP35 assumes it.

4. **Should-fix. Package 3 cannot pass in the order given.** Inputs are package 1 only and it runs in parallel with 1 and 4, but
   its acceptance ("scenarios of one IP27 module pass") needs reversing helpers, which are package 2. With the helpers unreversed
   the little-endian function diverges, which is the positive control itself. The harness is also not a switch: it hard-codes
   big-endian at `tools/ip27prom-diff/harness.py:220` (Uc mode), `:283,286` (instruction decode by `>I`, used to answer each
   load and store), `:369` and `:398` (load and store values) and `:711-716` (mutation). Resize package 3 and make it
   follow package 2.

5. **Should-fix. The byte-order rule exempts out-parameters.** Section 2.2 leaves "locals ... that never leave a function" in CPU
   order. Many locals do leave: the PROM passes `&mut x as *mut u16/u32/u64` to callees that fill them (35 sites on the IP27, 48 on
   the IP35 for that one pattern, `grep -hoE '&mut [A-Za-z_0-9.]+(\[[^]]*\])? as \*mut (u|i)(16|32|64)'`; more as
   `as_mut_ptr() as u64`). A callee writing through a reversing helper leaves the caller's cell reversed. The O2 hit this and
   needed `be_cell` (`ip32/prom/firmware/src/be.rs:29`). There are also repr(C) frames shared with SGI-layout callees beyond the
   one in `boot.rs` (`Nofault` at `ip27/prom/src/diag.rs:165`, `UpdateFrame` at `ip27/prom/src/flash.rs:1048`). Add a cell
   class to package 2 and a rule for shared frames. The comparer will flag a CPU-order store to non-stack RAM
   (`promtrace.py:202-216` reverses every wide `io` and `ram` value), so this is catchable, but only after the code exists.

6. **Should-fix. The access inventory in section 1 is incomplete.** It counts helpers, `read_volatile`, `naked_asm` and `$gp`
   sites. Not counted: inline `asm!` loads and stores through a non-`$sp` base (105 on the IP27, 51 on the IP35, e.g.
   `uart.rs:45-61`, `cpu.rs:2163`, `xtalk.rs:912`), `gp_slot!` (78 uses on the IP27, a 64-bit `ld` of a pointer through
   `$gp`, `cache.rs:968`), the IP27's three `global_asm!` blocks (they load through `$28` and store frames at SGI offsets,
   `l1.rs:1483-1540`, `boot.rs:4318`), and plain pointer casts and `ptr::read`/`copy`/`slice::from_raw_parts` (189 and 174 casts
   not on a helper line, 26 and 69 pointer calls). Make package 2 end with a ratchet that fails on any load or store outside
   `hw.rs`, the pattern of `tools/lint-mmio` (baseline that only goes down). Without it the harness is the only net.

7. **Should-fix. The reset and exception entries are misdescribed.** Section 2.3 says the IP27's three `global_asm!` blocks are the
   reset and exception entries. They are the main routine's prologue and two error-text dispatcher cases (`boot.rs:4318`,
   `l1.rs:1483,1534`). The reset vector is a `naked_asm` stub (`reset.rs:141-146`). The IP35 has no `global_asm!`. This also
   matters for the count of data-touching assembly, which leaves these out.

8. **Should-fix. The per-module table is mislabelled.** Section 5.2 lists "modules with data-touching assembly" as `cpu.rs` 166,
   `reset.rs` 26, `error_report.rs` 25, `router.rs` 23. Those are all `naked_asm` blocks. My scan of the data-touching ones gives
   `router.rs` 23, `error_report.rs` 21, `monitor.rs` 17, `util.rs` 11, `klconfig.rs` 11, `hub.rs` 10, `reset.rs` 10, `cpu.rs` 9
   (189 in all, `cpu.rs` is mostly CP0). On the IP35 the work sits in `pk_c` to `pk_r` (7 to 38 each, 16 files). The "about 30 functions
   per package" sizing and the module order need redoing from the real distribution.

9. **Should-fix. Conversion in Rust before the free link risks the IP27's layout.** Section 5.2 says functions "still fit until
   package 5 has landed". The IP27 has 9,764 free bytes in holes of 472 or less, and 281 functions are already overflow
   sections in the BE build. Each of the 190 conversions can grow past SGI's span. Put the free link (with finding 1 fixed)
   before the bulk of 5.2 on the IP27, or budget the holes per module.

10. **Should-fix. Instruction-counted functions have no plan.** The IP27 keeps hand assembly where a timed wait needs SGI's count
    (`0x2826c`, `0x28290`, `0x2b948`, `0x5a908`, `ip27/prom/README.md`), and on the IP35 QEMU schedules the processors by
    instruction count (`ip35/prom/README.md`). Section 5.2 converts all data-touching assembly to Rust "for both builds".
    Those functions need a `cfg`-selected twin: the big-endian body byte-identical, a little-endian assembly body with its
    own swaps. Say so.

11. **Should-fix. The data map's acceptance cannot fail on the thing that matters.** Package 4: "Regenerated data equals the
    payload byte for byte" passes for any classification, since a builder that copies the bytes round-trips. "Relocation
    counts reconciled with section 1" is circular, because section 1's counts come from a heuristic (aligned, high half
    `0xc0000000`). The heuristic misses the reset-vector alias form (high half `0xffffffff`, `build.rs:3`) and 32-bit forms.
    Slice 6 runs 433 of 1,335 functions, so a missed code pointer to unexecuted code (monitor command tables) passes
    package 5 and breaks later. Add a static check: every pointer-shaped value in the data, in all three forms, is either a map
    entry that lands on a function entry in `functions.txt` or is declared a non-pointer. Also check the map carries no
    values (word tables) so that nothing SGI-derived is committed.

12. **Should-fix. Package 6 is satisfied by code that already exists.** `--ours-le` is in `promtrace.py:1458`, `dev le` is emitted by
    `tools/compare/scenario.py:301`, and the "hand-made reversed trace compares identical, a one-byte change diverges" test is
    `tools/compare/test_promtrace.py:208-222`, machine-independent. Acceptance can pass with no change. Require a real
    capture on `origin200` and `origin300` of a little-endian image compared with stock (it follows package 7), and say what is new
    (the address map of finding 1, Origin profiles for Config handling).

13. **Should-fix. The Launcher dependency is understated.** Package 6 waits only on the `dev le` patch. The IP35 README says its
    comparison needs `dev foldcache`, `dev timer`, a repeated-poll fold, a stop text over a range and a one-line change to
    boot a hybrid on the Origin 300, "in a private Launcher worktree until they are proposed" (`ip35/prom/README.md`
    "--steady"). If that text is current, every IP35 slice acceptance depends on it, and D-0026 notes the IP35 stock capture
    is not identical to itself. Slice 4 stock twins differ from record 26,226,037. Package 5 names slice 3 for the IP35;
    say why not 4 and what the one-processor limit means for "identical".

14. **Should-fix. The IP35 little-endian start under QEMU contradicts section 7.** Package 7 acceptance says the CPU is made little-endian by
    the mode-word replay, but section 7 says QEMU's IP35 model overwrites bytes `0x60` to `0xaf` so a written word never reaches the latch
    (RE-7; `docs/designs/authentic-firmware.md` section 3.4 and 11.2.4), and that the latch is tested "only with the bring-up
    property". A rebuilt little-endian PROM also compares the word at `0x64` with Config and stops with `0xb4`
    on a mismatch, so the word QEMU supplies decides whether the IP35 image runs at all. Make RE-7 an explicit input to the
    IP35 side of packages 7 and 14, or state which property it uses. (I did not read QEMU.)

15. **Should-fix. The little-endian half is stored for one flash reading.** Package 7 stores the pre-copy code "for the flash
    reading". The start-up block is lane-neutral (`Lane::Either`), the rest is not, so the little-endian half runs only if the
    hardware (unknown) matches the chosen reading. No acceptance runs the other reading (the design wants QEMU's `swap`/`follow` option,
    `authentic-firmware.md` section 11.2.3). State it as an approximation with a limit, and test both readings in package 14.

16. **Should-fix. The ARC layer departs from the design and does not say so.** `authentic-firmware.md` section 4 says each little-endian PROM
    links the library into the image behind a build option, and "inside a PROM the PROM's own device code does that work". Plan section 3
    keeps an o32 segment with devarc's ISP1040 and ISP12160 drivers. That may be right while the base I/O PROM is not rebuilt, but it
    is a change to the design (and to step 3 of section 3.3, where the IP27 reuses the PROM's driver) and needs the owner's or the design's
    sign-off, not a silent choice. Package 9 changes `crates/arcfw/src/promsvc.rs`, which the O2 PROM builds. Add "the `o2prom` image is
    byte-identical" to its acceptance.

17. **Should-fix. Boot variables break the design's separation.** Design section 11.1 item 7: the little-endian PROM keeps NT's set in
    its own store, the big-endian PROM's set stays untouched. Plan section 3.3 uses `Ip27Nvram`, whose fields are the PROM's own
    environment variables (`crates/arcfw/src/env.rs:269-272`), so NT would write SGI's store and IRIX would see `OSLOADER`. This
    also bears on the plan's "persistent stores byte for byte" rule. Decide and say which.

18. **Should-fix. No package owns the way back, or the persistent-store check.** Missing work: (a) the little-endian PROM's return
    command (flash rewrite from RAM, D-0032). The plan cites `devarc/src/ip35_irix.rs` for it, but `devarc/src` has no IP27
    equivalent, and the HAL's restart-to-firmware path needs a service on the PROM side. Package 14 tests a round trip nothing
    builds on the IP27. (b) The `nt` volume-header program (ruling 3) for the IP27 if it differs from the IP35's. (c) A check that the flash
    record, log sectors and NVRAM come out byte for byte (section 2.6 calls it the sharpest). No acceptance mentions it, and
    the stock slices end at the banner, before any flash write.

19. **Should-fix. The timing windows are reported, not declared.** Sections 2.3 and 2.6 say the O2's divergence list declares 19 timing
    windows. `ip32/prom/divergences-le.txt` has 8 lines, two declarations (`lewrite`, `ram`) and says windows are "reported ...
    by --resync". The 19 windows of 15 requests are in the notebook (`docs/notebooks/prom.md`, the O2 little-endian
    entry). Acceptance wording in package 7 ("timing windows declared") needs the same mechanism, plus a bound on window size,
    or "identical" is weaker than stock.

20. **Should-fix. The little-endian unpacker needs scratch RAM the plan does not budget.** Decoding the big-endian prefix as
    dictionary (section 4.3: 1,314,383 bytes on the IP27, 2,289,230 on the IP35, or 820,240 for the interim IP35) needs that much
    resident output before the copy. Section 2.5's own limit (IP35 RAM image under 2 MiB, two 1 MiB pages) is smaller than the
    final IP35 prefix. `ip27-compressed-prom.md` unknown 5 (RAM usable before the copy) was only answered for the first proof. Add it to
    section 7 with where the scratch goes. Nothing in section 4 says the IP35's pre-copy region is mapped for it.

21. **Note. The data-sharing figure is the wrong scale.** 5,028 of 29,487 (`docs/designs/dual-boot-image.md:114`) is the O2's
    compiled-in Rust data (29,487 bytes alone against SGI data of 194,317 and 381,564 bytes), with 83% shared. The Origin data is SGI's bytes in one layout, so sharing should
    be better, but the cost is the relocations: about 182 (IP27) and 1,883 (IP35) doublewords at a few bytes each, which
    could exceed 5,028 on the IP35. The margins can take it (IP35 free is over 800 KB), so nothing breaks, but the source of the number is
    wrong.

22. **Note. The double count in the flash budget is conservative.** Section 4.2 adds the pre-copy code raw (32,016) to a stream that
    appears to include it (572,897 raw is the whole hybrid less the monitor). The arithmetic otherwise checks. Confirm and
    say whether it is counted twice.

23. **Note. Displayed strings and the standalone-image goal.** `docs/designs/prom-rust-pipeline.md` rule 4 puts displayed
    strings in Rust source, and `ip27-compressed-prom.md` section 5.3 wants an image with none of SGI's bytes. The plan keeps 91,482
    and 115,912 bytes of SGI's strings in the data taken from the user's payload. This is consistent with the big-endian half
    keeping SGI's bytes, but the plan should cite rule 4 and say it is deferred, so the two do not read as in conflict.

24. **Note. Hub and Bedrock register swap.** `crates/hub/src/lib.rs:9-12` says hardware "probably preserves the doubleword (inferred)" and the
    swap is "until that is settled". The plan swaps by default and says the choice lives in one place, which is right. The
    PROM crates have no dependencies (`ip27/prom/Cargo.toml`), so the switch is a third copy beside `crates/hub` and
    `crates/bedrock`. Say which is the source of truth, or the three can disagree. The comparer's `by_address` reverses every
    wide access, so agreement shows consistency with that rule, not what the chips do (the plan says this for the O2, add it here).

25. **Note. Package 9's and 10's table-first ordering, and package 11's check.** Fine as stated, but package 11's "no chain loader or reset-vector
    stage" should be a negative marker in the check (its `origin300-prom-desktop` marker list matches the shim's own lines today), or
    the check can pass through the old route.

26. **Note. Files shared by "parallel" module packages.** Section 5.2 says modules are separate files so packages run in parallel. A
    typical rebuild commit also edits `subsystems.tsv`, a registry line in `tools/ip27prom-diff/scenarios_ip35.py` (or
    `scenarios.py`), and often `lib.rs`, `README.md` and the IP35's `hand.txt` (`git show --stat 48ae838c`; 128, 74, 52 and 50 touches
    of those files since 2026-11-25). They are one-line conflicts, but a "disjoint files" claim is false and each package needs a rebase
    step. `ovf-layout.txt` is shared global state when functions grow (finding 9).

27. **Note. CI wiring.** Nothing builds or tests the little-endian ELFs in CI or `tools/build` once package 1 lands. Add the job to
    package 1 or the "builds little-endian" claim has no guard.

## Risks to keeping the big-endian build identical to stock

- Findings 1, 2 and 3 are the real risk. The free link changes every code address, and the new "code addresses stored in RAM"
  class is only safe if the comparer can place a store's value, which today it cannot (finding 1). Return addresses stored
  through any base other than `$sp` (the `Nofault` jump buffer) are not covered by the frame class, which is `$sp`-only.
- Code that copies or flushes code by length or by cache line (the cache-line walk at IP35 `0x4980` and the data it jumps into)
  depends on position and alignment. Free linking can change cache aliasing in the run. The class cannot show that, only the
  slice comparison can, and only for the slices that run it.
- Package 2's "ELFs byte-identical" is sound only for packages that change nothing the linker orders: the README warns that moving
  a function between modules changes LTO's output even with no source change (`ip27/prom/README.md`, "A move changes the compiler's output"),
  and 5.2 moves code. After package 2, "byte-identical" must be replaced by the slice comparison, as the
  plan's 5.2 acceptance does. Say so in package 2 for the modules it touches.
- Converting the 190 and 368 assembly functions removes the only parts of the big-endian image that are SGI's instructions. Counts on
  timed paths move (finding 10), and the IP35's two-processor interleaving moves with them.

## Held up

- The little-endian size, helper cost, delta and *r* figures reproduce (table above), as does the section 4.2 arithmetic.
- The byte-address rule, the `Lane` names, the `HUB_REG_SWAP` and `REG_SWAP` switches, `devarc/flash-lane.py`, the O2 precedent files and the four
  existing desktop checks exist as the plan describes. The design's section 1.1 rule and section 11's order (rebuild, little-endian
  with the library, dual image) match the plan's sequence.
- The plan marks its unknowns honestly (section 7), including the Unicorn question, which a trial here answers in favour.
