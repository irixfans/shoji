# Release plan

Status: plan. The owner has decided what is stated as decided below. What is not settled is under [Open questions](#open-questions). [The guide](README.md) is what a user of the preview reads. This page is for the people preparing it.

## Scope

The first public preview covers four families:

- Indy
- O2
- the Origin 300 family (IP35)
- the Origin 200 and 2000 family (IP27)

It ships as initial, roughly working versions, followed by incremental releases. The tech preview has a lower bar than later releases. What works on each machine is in [the feature table](features.md), and every result in it comes from an emulator.

The Indigo2 is not a release family. Our PROM stages the Express board's console files from the flash, so its Newport and Express boards install on a blank disk like the Indy's. Its IMPACT board is blocked ([the notebook entry](../notebooks/shared.md)), and its Express graphics checks other than the blank-disk install are still off.

Release archives are per IP family, not per machine.

## A ladder of boot routes

Every route that works is shipped and labelled with what it is. A machine can offer more than one.

| Route | What starts the machine | State |
|---|---|---|
| Bring-up firmware | A small firmware of ours (`devarc`) that does what the PROM would do and then starts NT's loader | Runs on all four families. It does the installs on the Origin families today. It ships as a release asset. On the Indy it is the PROM itself (`ip22rom`) and holds nothing of SGI's |
| SGI's PROM plus our chain loader | SGI's own PROM, from the user's machine or archive, boots our loader, which switches the processors to little-endian and starts NT | Proven on the Origin 200 and the Origin 300 family for Setup and the desktop (below). Retired on the Indy and Indigo2: SGI's reset code flips back to big-endian before any of our code runs |
| Our own little-endian PROM | Our PROM replaces SGI's. A tech preview, shipped on each machine once its checks pass | Proven on the Origin 200, on the Origin 300 family (below) and on the Indy. The O2 reaches the desktop from a little-endian PROM that is built with the user's own SGI image, which is an interim form. It fails on the Origin 2000, not rerun since the Origin 200 fixes |

The bring-up firmware and SGI's PROM plus our loader ship as rungs of this ladder. The third route takes over as each machine's PROM is [built from our own source](../designs/prom-from-scratch.md), and each machine enters the preview when its own checks pass.

### What is proven

Check names are those in [the status pages](../status/gaps/README.md).

- **SGI's PROM plus our loader.** Origin 200: `origin200-prom-setup`, `origin200-prom-setup-desktop`, `origin200-prom-desktop`. Origin 300: `origin300-prom-setup`, `origin300-prom-setup-desktop`, `origin300-prom-desktop`.
- **Our own little-endian PROM, to the NT desktop.** `origin200-le-prom-desktop` (Origin 200), and `origin300-le-prom-desktop` (both processors), `fuel-le-prom-desktop`, `origin350-le-prom-desktop`, `onyx350-le-prom-desktop` and `tezro-le-prom-desktop`, all on 2026-12-20, one run each.
- **The Indy on our little-endian PROM image.** `indy-le-prom-desktop` and `indy-setup` (the Setup check starts from that image).

## Windows NT

No Microsoft file is in the repository or in a release. The user brings an NT 4.0 for MIPS CD.

A Rust ISO builder, `sgimkiso` (renamed from `ntiso`), takes that CD and our OEM drivers and produces an install CD. The user's CD is never modified.

The builder works per IP family (`--machine ip35`; the value is the family, not a machine name). It has no machine aliases and no extra driver options. Setup itself picks the right kernel, HAL and drivers on every machine of a family from the firmware's identifiers (the display drivers of a family are all installed, and each starts only where its own board is), and `tools/release` makes one OEM driver set archive per family (`ip22`, `ip27`, `ip32`, `ip35`; the Octane family is not in the first preview).

Unattended Setup will not start on a disk that only `arcinst` has partitioned ([the probe](../research/setup-unattended-probe.md#9-a-blank-disk-cannot-start-unattended-setup-even-after-arcinst-2026-12-21)). A blank disk instead takes the attended route: the SGI CD built without `--disk` edits Setup's own files so Setup finds our HAL and displays with no answer file, and the user answers the screens by key. That reaches the desktop on the Indy, the O2 (bring-up firmware only), the Origin 200, the Origin 2000 with IMPACT, the Onyx2, the Origin 300 and the Fuel with VPro ([features](features.md), [every install route](../install-paths.md)). The unattended install, with the OpenGL driver and the Ethernet adapter, still needs the `--disk` CD.

The final NT 4.0 MIPS build and its service pack are the supported ones: Workstation, kernel 4.0.1381.1, Service Pack 1. Any other build gets a warning and is never blocked.

## Emulators

QEMU binaries come from a QEMU `sgi-origami` release. shoji does not build or ship them.

The boot checks last passed on `sgi-origami` trunk e37f28b74fa3 (2026-12-20), with shoji 862f7d97. Setup, the disc Setup and the desktop passed on the O2, Origin 200 and Origin 300, network and serial on the O2 and Origin 300, and the PROM desktop on the Octane, Octane2, Fuel (little-endian) and Tezro (little-endian). That is the QEMU build the preview names. Later shoji commits are not rerun on it.

shoji does not ship iris builds either. The Indy route depends on iris changes that are under review ([the review](../status/iris-dependencies.md)).

The Indy ships once a usable iris build carries those changes, upstream or as a tagged build, and [the independent-emulator cross-check](../research/indy-emulator-crosscheck.md) contradicts none of them. The little-endian changes rest on manual citations, since no other emulator models little-endian mode. Until then the Indy runs only on a build that carries the changes.

## Licence

One `LICENSE` file covers the repository. Third-party files keep their own notices, and release assets carry them in a `NOTICES` directory. The QLogic ISP12160 firmware is shipped.

Per-file licence lines are not added. [AGENTS.md](../../AGENTS.md#what-may-be-committed) says one `LICENSE` file covers the repository.

## Publication

shoji becomes a public GitHub preview. Before that happens:

1. Every `naked_asm` block that copies SGI's code is gone. The [PROM design](../designs/prom-from-scratch.md) replaces them.
2. The history is rebuilt into a smaller logical history without the intermediate states. Authorship and dates are kept.

The publication rules live in `AGENTS.md`.

## Open questions

- **The rules in `AGENTS.md`.** The publication rules now sit in [its "What may be committed" section](../../AGENTS.md#what-may-be-committed). The checklist of files and links that broke them is gone. Which fixes come before publication is not decided.
- **The scope of the project.** What the project covers beyond NT on these families is not decided.
- **Routes that touch an SGI image.** They are allowed for now ([the PROM design](../designs/prom-from-scratch.md#interim-routes)). What the end state commits to waits for the spike on [the SGI-free gap](../research/sgi-free-gap.md) (pending).
- **Server.** The ISO builder treats NT Server as a warning, not as supported. Which Server installs the release supports is not decided.
- **The licence itself.** `LICENSE` is the BSD 3-Clause licence. The PROM design allows the repository to become GPL if its tools need it. No change is made.
