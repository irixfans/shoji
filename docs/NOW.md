# Where things stand

As of 2026-12-20. This page is for whoever starts a session in this repository next: what is done, what is in flight and what to do first. It links the documents that own each topic and does not repeat them. Update it in the same change as the work it describes.

Everything below runs in emulation (QEMU's `sgi-origami` branch and the iris emulator). Nothing has run on real hardware.

## First steps in a new session

1. Read [AGENTS.md](../AGENTS.md), then this page, then [the release plan](release/plan.md).
2. Source the test bench env for the family you will touch and check it: `. "$TESTBENCH/ip32/ip32.env"; tools/bench/check ip32`. [tools/bench/README.md](../tools/bench/README.md) says what each variable is. Without an env, the PROM differentials skip and no boot check can run.
3. Work in a worktree, build and check with `tools/build`, and land the way [AGENTS.md](../AGENTS.md#landing) says. An Launcher checkout is needed only to make the worktree and scratch directories and for the PROM trace captures ([what still needs Launcher](../tools/bench/README.md#what-still-needs-origami)).

## Release status

The first preview covers four families, each shipped as initial, roughly working versions ([plan](release/plan.md#scope), [per-machine results](release/features.md)). The tech preview has a lower bar than later releases.

| Family | Route that ships | Where it stands |
|---|---|---|
| Indy (IP24) | Our little-endian PROM, built over the user's own IP24 5.3 image | Desktop, Setup, restart, disk, network, input, crash dump, profile and STOP screen work on iris. Shut down, serial, graphics and sound are partial; the R5000 board does not start. Held until a usable iris build carries the changes under review (see iris below) |
| O2 (IP32) | Our little-endian PROM, built from the user's own 4.18 image | Desktop, Setup (8, 16 and 32 bits), network, input and shut down work. Crash dump is missing (the dump hangs; an emulator fix is not in) |
| Origin 300 family (IP35) | SGI's PROM plus our chain loader; our own PROM also reaches the desktop on all five machines | Desktop works on the Origin 300, Fuel, Origin 350 and Tezro; the Onyx 350 passes in some runs and not others. Setup passes through the PROM on the Origin 300; the other machines' Setup passes only on the bring-up stage. No machine has a display of its own in the emulator, so graphics rows are a VGA stand-in |
| Origin 200 and 2000 (IP27) | SGI's PROM plus our chain loader | One-processor desktop works on both. Two processors and two nodes fail in some runs (the launch race below). Our own PROM reaches the Origin 200's desktop; the Origin 2000's did not start and has not been rerun |

The Indigo2 is not a release family; its Setup and switch results are in the Indy rows. [The status pages](status/README.md) and [the gap pages](status/gaps/README.md) hold the per-machine detail and the open checks.

## The PROM pipeline

The goal is that our own build produces every PROM image from our source: no SGI image as an input and no SGI instruction sequence in the result, while resources (chime, boot art) match SGI's exactly and SGI-derived test data may be committed. [The design](designs/prom-from-scratch.md) has the method and the seven stages; [the program plan](plans/program.md) tracks the work. Today every PROM is still a hybrid:

- **Origin 200, Origin 2000, Origin 300 family.** `naked_asm` blocks hold SGI's instructions, built over SGI's payload.
- **Indy and Indigo2.** About 260 routines are Rust, overlaid on the user's SGI image; most of the code is still SGI's.
- **O2.** The code is translated (all 91 modules) and the build still packs SGI's modules and reads bitmaps and sound from the user's image.

Every `naked_asm` copy of SGI code must be gone before the repository is published, and the history is rebuilt before then ([publication](release/plan.md#publication)). [The spike on the gap to an SGI-free build](research/sgi-free-gap.md) (2026-12-20) measured it. The O2 is nearly there on code: 91 of 91 modules are ours, with 19 SGI instructions left in `naked_asm!` and `global_asm!` blocks, and the rest of its SGI input is data it may keep (fonts, icons, tunes) plus 1,696 bytes of SCSI sequencer microcode that needs a ruling. The Indy is the other end: 99 percent of its code is still SGI's. A tool alone, with no human judgement, turns instruction-level Rust into structured Rust for 58 percent of the O2's routines and 55 percent of the Indy's; names, types and idioms are the part that is not mechanical. One code binary for both byte orders is not possible, so one source and one flash holding both builds stays. What the end state commits to is still the owner's decision ([open questions](release/plan.md#open-questions)).

## iris

The Indy and Indigo2 run on iris branch `indy/nt`, which is not in iris's main branch. [The review of the changes NT depends on](status/iris-dependencies.md) (2026-12-20) keeps most of them as model fixes, found one real bug (a cold reset that changes byte order did not take effect for the rest of its batch; the fix is three lines), dropped the PROM patch that only served our own code, and judged the low-memory alias unneeded. The Indy ships once a usable iris build carries the changes and [the independent-emulator cross-check](research/indy-emulator-crosscheck.md) contradicts none of them. shoji does not build or ship iris.

## In flight

- **IP27 launch race.** On the Origin 200 with two processors and the Origin 2000 with two nodes, `origin200-mp-prom-desktop` and `origin2000-mp2-prom-desktop` pass in some runs and fail in others ([features](release/features.md#origin-200-ip27)). The suspect is that our layer lays its firmware pages over the stock PROM's launch blocks before a second processor has taken its launch request. The fix waits for the processor to take it, as the Origin 300 family's PROM already does (`ec7c3627`); it is being written and has not landed.
- **Firmware path against SGI's and IRIX's.** [The audit](status/firmware-divergences.md) (2026-12-20) lists 15 places where our path replaces or works around SGI's PROM instead of calling it as IRIX does, which are forced and which are our layout, and the fixes ranked by size. The first two are moving the layer off the PROM's low memory and starting processors through the PROM's launch call from the HAL; both are written up and not started.
- **After the SGI-free gap spike.** The numbers are in. What remains is the owner's decision on what "SGI-free and native" commits to for each machine, and then the tool-driven translation from [the PROM design](designs/prom-from-scratch.md).
- **`sgimkiso` and per-family CDs.** The NT install CD builder (`tools/ntiso`) is being renamed `sgimkiso` and made to work per IP family (`--family ip35`), with no machine aliases and no extra driver options: Setup picks the right drivers. Until the rename lands the tool and its checks still say `ntiso`.
- **Bench QEMU refresh.** The bench env files pin QEMU commits and are being moved to a newer build. Re-run `tools/bench/check` and the family's desktop check after each move; the env file's comments record which checks passed on which commit.
- **A doubled console character in `origin200-rad4-prom-setup`.** The Setup check passed once and failed once; in the failing run an OS Loader line read `dissk(1)` for `disk(1)`. The cause is being looked for ([features](release/features.md#origin-200-ip27)).

## Deferred

- **Dual boot back to IRIX.** The `*-return` checks mostly pass on the Origin 300 family and fail or are refused elsewhere (no dual-order image on the Origin 200 and 2000, the Indy's way back crashes on iris, the O2 only with the harness setting the byte order). It comes after the single-boot routes.
- **Indigo2 Express graphics.** The Express checks are off until our PROM loads that board's console files.
- **Octane and Octane2.** Not in the first preview; their status is in [the Octane page](status/ip30-octane.md).
- NT Server support, USB on the Origin 200 and 2000, and the Indigo, Everest and Altix families are not in the first preview ([open questions](release/plan.md#open-questions)).
