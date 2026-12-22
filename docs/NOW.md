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

Restart, halt and power-off follow IRIX on the Origin boards (the restart word, then the Hub or Bedrock reset; module controller or L1 power-off) and on the Indy, Indigo2 and Octane (our little-endian layer's Reboot entry, the clock chip's power-off). The Origin and Octane power-off sequences are host-tested only; no emulator check runs them. The O2 still resets through CRIME, because a jump to the PROM's re-entry did not come back on the rebuilt PROM. [Item 15 of the firmware divergences](status/firmware-divergences.md#15-hal-restart-halt-and-power-off-now-irixs-paths-with-what-stays-unknown) has the evidence and what stays unknown.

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
- **Firmware path against SGI's and IRIX's.** [The audit](status/firmware-divergences.md) (2026-12-20) lists 15 places where our path replaces or works around SGI's PROM instead of calling it as IRIX does, which are forced and which are our layout, and the fixes ranked by size. The first three are done (2026-12-21): the layer keeps off the PROM's low memory, on the little-endian PROM route NT's HAL starts each processor through the PROM's launch call while the PROM keeps running, and that route's layer gives the PROM its exception vectors back (BEV on) before it starts NT's loader. The two-node `origin2000-mp2-le-prom-desktop` reaches NT on two processors, the second launched on node 1 through the PROM (it had stopped in the PROM's memory test on trunk as well, until four byte-order reads in the PROM's two-node start-up were fixed).
- **After the SGI-free gap spike.** The numbers are in. What remains is the owner's decision on what "SGI-free and native" commits to for each machine, and then the tool-driven translation from [the PROM design](designs/prom-from-scratch.md).
- **`sgimkiso`: one install CD per IP family.** `tools/sgimkiso` (renamed from `ntiso`) takes `--machine ip22|ip27|ip30|ip32|ip35`, the machine's IP family, and has no machine names, display or driver options. Setup picks the kernel and HAL, SCSI, display, keyboard and pointer drivers from the firmware's ARC identifiers: a machine with more than one processor reports `_mp` after its board identifier, so a single-processor machine gets the uniprocessor kernel. Every display miniport the family can have is registered (the Origin family's RAD4, IMPACT and InfiniteReality, the IP35 family's VPro and InfiniteReality, the Indy and Indigo2's Newport, Express and IMPACT) and each looks for its own board, with stock VGA as the fallback ([the tool](../tools/sgimkiso/README.md#displays-and-kernels-by-detection)). `tools/release` makes one `oem-ipNN` archive per family (ip22, ip27, ip32, ip35). Each machine with a bench installs from its family's CD to the desktop with its own display as `\Device\Video0` and no second video device: `indy`, `indigo2`, `origin200`, `origin200-mp`, `rad4`, `origin2000`, `origin2000-mp2`, `origin2000-impact`, `onyx2`, `o2`, `origin300`, `fuel`, `fuel-vpro`, `origin350`, `tezro`, `tezro-vpro`, `onyx350`, `onyx350-vpro` and `onyx350-kona` `-iso-setup` ([verdicts](../tools/sgimkiso/README.md#proofs)). The same CD without `--disk` is the SGI CD, built from the Microsoft NT 4.0 ISO as SGI built its own NT 4.0 CD: it edits `TXTSETUP.SIF`, `LAYOUT.INF`, `DOSNET.INF`, the `SYSTEM` hive template and `DISPLAY.INF` in place, so Setup picks the machine and finds our display drivers with no answer file. It installs on a blank disk, answered by key, to the desktop on the O2, the Origin 200 and the Origin 300 (`o2-blank-iso-setup`, `origin200-blank-iso-setup`, `origin300-blank-iso-setup`; [every install route](install-paths.md)). Not done: the Indy and Indigo2 have no blank-disk check, and the other machines of the Origin 2000 and Origin 300 families were not run on a blank disk. The Octane family (ip30) has a CD set and no Setup check and is not in the release.
- **Bench QEMU refresh.** The bench env files pin QEMU commits and are being moved to a newer build. Re-run `tools/bench/check` and the family's desktop check after each move; the env file's comments record which checks passed on which commit.
- **A doubled console character in `origin200-rad4-prom-setup`.** The Setup check passed once and failed once; in the failing run an OS Loader line read `dissk(1)` for `disk(1)`. The cause is being looked for ([features](release/features.md#origin-200-ip27)).

## Deferred

- **Dual boot back to IRIX.** The `*-return` checks mostly pass on the Origin 300 family and fail or are refused elsewhere (no dual-order image on the Origin 200 and 2000, the Indy's way back crashes on iris, the O2 only with the harness setting the byte order). It comes after the single-boot routes.
- **Indigo2 Express graphics.** The Express checks are off until our PROM loads that board's console files.
- **Octane and Octane2.** Not in the first preview; their status is in [the Octane page](status/ip30-octane.md).
- NT Server support, USB on the Origin 200 and 2000, and the Indigo, Everest and Altix families are not in the first preview ([open questions](release/plan.md#open-questions)).
