# Gap list: finishing Windows NT 4.0 on SGI MIPS

[Status overview](../README.md) · [Features by machine](../features.md)

What is left before Windows NT 4.0 is finished on the 13 SGI machines this repository covers. It replaces the gap list of 2026-12-10, which was stale: a week of landings had closed many entries, a few had opened, and one commit (`8f1a10f2`, 2026-12-12) rewrote about 80 desktop and Setup checks, so most passes recorded on 2026-12-11 no longer count. This list comes from an audit of 2026-12-17 against `main` `daec8cc4` and a second reading of that audit that corrected it. Nothing was booted for it. Every "passed" below is a pass recorded in a status page, a commit message or an evidence folder; none was observed.

The machines: Indy, Indigo2, O2, Octane, Octane2, Origin 200, Origin 2000, Onyx2, Origin 300, Fuel, Origin 350, Tezro and Onyx 350. The Visual Workstation (Windows 2000 and XP on x86) is a separate port and is not part of this list.

Everything runs in emulation (QEMU or iris). Nothing has run on real hardware.

## Definition of done

A machine is finished when all four hold:

1. **It boots NT from our rebuilt little-endian PROM**, with the chain loader (`chainload/`) only installing that PROM, and the switch to IRIX and back works. "Rebuilt" means every PROM function is rebuilt in Rust and NT boots from the result. SGI instruction sequences kept in `naked_asm!` blocks are allowed for now. On the Indy and Indigo2 "installed" means the rebuilt image loaded by iris (on hardware, a burned chip); they have no chain-loader rung.
2. **Every row of the machine's table in [features](../features.md) works**, or is marked "the product has none" or "not supported" with a reason.
3. **Every guest check passes on current `main`**, and each failure has a confirmed cause.
4. **The status page is regenerated** from the results (TOOL-STATUS).

### The one done rule

One rule marks an item `done` in every stream. An item is `done` when a boot check passed on or after 2026-12-10 and:

- the check file has not been edited in a later commit than the pass,
- no `needs_code` item for the behaviour is open, and
- no later run of the same check failed or stopped unfinished.

A pass and an edit on the same day count as in order unless a report or commit says otherwise. A check that runs on every build (a host test, `dualpack.py check`) counts as done while it passes. Code changed outside the check file is not tracked per row: TOOL-CAMPAIGN reruns every check on one `main` before anything is called finished.

Everything else whose code and check exist is `needs_guest_run_only`, with the prerequisite named as "After ...". A multiprocessor check that stops with STOP 0xA in NT's own image-mapping race (D-0040) has failed with a known cause: it is never retried (IP27-09 found no HAL-side avoidance).

### Status labels

| Label | Meaning |
|---|---|
| done | Passes the one done rule, with the evidence cited |
| done_by_host_test | The proof is a host test, rated on the board's or chip's manual page (ruling 6): cache-error handlers, graphics microcode hand-over, board OpenGL tokens. The emulator does not execute these paths |
| needs_code | Something must be written or changed. Carries a size (S: under a day, one file or a few lines; M: several files in one crate or directory; L: a new subsystem or several crates) and the crates or directories touched, so no two agents share one |
| needs_guest_run_only | The code and the check exist; a run on current `main` is missing, or an earlier pass no longer counts |
| blocked_fact | A hardware fact nobody has. The item names the fact and the reverse-engineering repository that should hold it |
| product_has_none | The product has no such part |
| not_supported | The product has it, and this pass does not support it (ruling 7 or 14), with the reason |
| dropped | Not wanted, with the reason (fidelity-only, superseded, or no features row depends on it) |

There are no open decisions: every decision item of the first audit was settled by the rulings below.

## Rulings

Numbers 1 to 12 are the owner's rulings of 2026-12-17. The last three rows are earlier rulings this list applies.

| # | Ruling | Applied in |
|---|---|---|
| 1 | Octane switch to IRIX is in scope. Blocked on where HEART gets its reset byte-order word (repository chips, `platforms/ip30/reset-byte-order.md`); if that cannot be obtained, the byte order is chosen at emulator launch | FW-OCT-07 |
| 2 | O2 switch back is proved; IRIX disks come from the existing images the tezro-iris work made, and none are built (amended 2026-12-17) | FW-O2-06, FW-O2-07, FW-X06 |
| 3 | Indy and Indigo2 "installed" means the rebuilt PROM image loaded by iris; no chain-loader rung | the Indy and Indigo2 ladders in [firmware](firmware.md) |
| 4 | The iris branch `indy/nt` lands on iris main through upstream pull requests (owner the iris upstreaming effort) | IP22-01 |
| 5 | NT 4.0's own multiprocessor STOP 0xA race: a check that hits exactly that stop is a failure with a known cause, never retried; one item looks for a HAL-side avoidance | IP27-09 |
| 6 | Cache-error handlers and graphics microcode are proven by host tests, rated on the manual page | IP22-21, IP27-28, IP30-16, IP32-22, IP35-18, GFX-EX-07, GFX-IM-12, GFX-VP-11, GFX-KN-05, TOOL-RATE |
| 7 | Not supported in this pass: O2 1600SW flat panel and PCI slot, Octane parallel port and Dual Channel Display, Indy parallel, VINO and GIO slots, Indigo2 EISA slots, flat-panel Express boards, IP27 USB, Onyx 3000 | IP32-23, GFX-O2-09, IP30-14, GFX-VP-12, IP22-22, IP22-23, GFX-EX-04, IP27-20, GFX-KN-06 |
| 8 | Headless IP35 console: stock `vga.sys` at 640 x 480 (on `main` since `4b1ae2b6`) | GFX-IP35-01 |
| 9 | RAD4 OpenGL is NT's software OpenGL; the row says so | GFX-RAD-04, GFX-RAD-05 |
| 10 | The IP35 HAL reads the L1 brick type to name Origin 350, Tezro or Onyx 350 | IP35-04 |
| 11 | Newport: its boot mode only counts as works | GFX-NP-01, GFX-NP-02 |
| 12 | O2 PROM fonts and logo copied from the user's image at build time count as rebuilt | FW-O2-16 |
| 14 of the program plan | NT Server only on server products: Indy, Indigo2, Octane, Octane2, O2 and Fuel are not_supported for Server | IP22-13, IP30-10, IP32-05, IP35-47 |
| program plan | USB only where the plan lists it ([program plan](../../plans/program.md) section 1) | IP22-12, IP35-46, IP35-56, IP35-66, IP35-74 |
| 2026-12-10 | The RAD4 display DLL is `rad4disp.dll`; the Setup owner placeholders are decided (yes to all); both are code or done, not decisions | GFX-RAD-06, TOOL-OEM |

James also decided (2026-12-17): audio installs through the Multimedia applet, as a real user would; the Fuel's DM8 sound option is `needs_code`; USB is in scope on all five IP35 machines, as the program plan lists it; no IRIX disk is built, the switch proofs use the existing IRIX images (FW-X06).

## How the list is organised

Each piece of work lives in exactly one stream; other streams point to it by id.

| Stream | Owns |
|---|---|
| [firmware](firmware.md) | Rebuilding PROM functions, little-endian images, flash layout, installers, moving checks onto the PROM route, retiring the stage, the switch to IRIX and back, and a six-rung ladder for each of the 13 machines |
| [graphics](graphics.md) | Every board driver and every check that draws, runs OpenGL or ends in a STOP screen: Newport, Express, IMPACT, VPro, KONA, RAD4, CRIME and GBE, the headless console |
| [ip22](ip22.md) | Indy and Indigo2: the rest of each machine |
| [ip27](ip27.md) | Origin 200, Origin 2000 and Onyx2 |
| [ip30](ip30.md) | Octane and Octane2 |
| [ip32](ip32.md) | O2 |
| [ip35](ip35.md) | Origin 300, Fuel, Origin 350, Tezro and Onyx 350 |
| this page | Status-page regeneration, install and probe tooling, the final campaign |

An item has an id, the machine, a title, a status, a size for code, the crates or directories it touches, the evidence (a commit, a file and line, a fact entry), and the checks that prove it. Checks are the files in `tools/bootcheck/checks`; each of the 197 appears once in the "Checks owned by this stream" table of one stream, with its last recorded result and what the done rule says about it. "New" marks a check that does not exist yet.

## Summary

Items by stream and status. Generated from the tables of this directory.

| Stream | done | done_by_host_test | needs_code | needs_guest_run_only | blocked_fact | product_has_none | not_supported | dropped | total |
|---|---|---|---|---|---|---|---|---|---|
| [firmware](firmware.md) | 51 | 0 | 29 | 3 | 1 | 1 | 11 | 5 | 101 |
| [graphics](graphics.md) | 47 | 6 | 1 | 2 | 4 | 0 | 9 | 4 | 73 |
| [ip22](ip22.md) | 15 | 1 | 2 | 0 | 0 | 2 | 8 | 1 | 29 |
| [ip27](ip27.md) | 36 | 1 | 1 | 1 | 0 | 0 | 4 | 1 | 44 |
| [ip30](ip30.md) | 22 | 2 | 0 | 0 | 0 | 1 | 4 | 1 | 30 |
| [ip32](ip32.md) | 22 | 1 | 1 | 0 | 0 | 4 | 4 | 2 | 34 |
| [ip35](ip35.md) | 63 | 1 | 3 | 1 | 1 | 0 | 2 | 4 | 75 |
| this page (TOOL) | 5 | 0 | 1 | 2 | 0 | 0 | 0 | 0 | 8 |
| **all** | **261** | **12** | **38** | **9** | **6** | **8** | **42** | **18** | **394** |

Code items (`needs_code`) by size. S is under a day, M is several files in one crate or directory, L is a new subsystem.

| Stream | S | M | L | total |
|---|---|---|---|---|
| [firmware](firmware.md) | 11 | 7 | 11 | 29 |
| [graphics](graphics.md) | 0 | 1 | 0 | 1 |
| [ip22](ip22.md) | 1 | 0 | 1 | 2 |
| [ip27](ip27.md) | 0 | 0 | 0 | 0 |
| [ip30](ip30.md) | 0 | 0 | 0 | 0 |
| [ip32](ip32.md) | 0 | 1 | 0 | 1 |
| [ip35](ip35.md) | 1 | 2 | 0 | 3 |
| this page (TOOL) | 0 | 1 | 0 | 1 |
| **all** | **13** | **12** | **12** | **37** |

## Guest-run sweep

The rows that only lacked a guest run were run once from [guest-run-sweep.toml](guest-run-sweep.toml) and [guest-run-sweep-stop.toml](guest-run-sweep-stop.toml) with `tools/checkrun`. A run key names the shoji commit, the QEMU release and the iris tag. No failure was rerun.

## Cross-cutting items

| Id | Machine | Item | Status | Size | Touches | Evidence | Checks |
|---|---|---|---|---|---|---|---|
| TOOL-STATUS | all | Run results on the status pages come from the sweep records in `docs/status/runs/`: `tools/statuspages` rewrites the row states and counts in `features.md`, the overview and each machine page, and the build fails while a page is stale. Prose is still written by hand, and the generator does not apply the done rule's void-after-edit clause. Machine items add a record instead of editing states by hand | done | - | tools/statuspages, docs/status | records of the two guest-run sweeps (`shoji-guest-sweep-20261227` in the evidence store) | `tools/statuspages/test_statuspages.py`, `statuspages --check` |
| TOOL-CAMPAIGN | all | The final rerun of every check on one `main` through `tools/bootslot/bootslot`, after the code items close. It feeds TOOL-STATUS and settles every `needs_guest_run_only` item. A failure gets a confirmed cause before it counts; a STOP 0xA race hit is recorded, never retried | needs_guest_run_only | - | none expected | the one done rule | all 200 checks |
| TOOL-NETADDR | all | The harness half of the net-address checks: every net check compares the guest's source address with the machine's configured one (`--guest-mac`, `tools/bootcheck/bootcheck:1217`) and a variant sets a user `NetworkAddress` and expects it to win. Machine items: IP22-05, IP27-31, IP30-06, IP32-07, IP35-06 | needs_guest_run_only | - | tools/bootcheck/boot, tools/bootcheck/bootcheck | Harness and override checks exist. 2026-12-28: 23 of 25 net checks passed; `origin2000-mp2-net` hit D-0040 and `origin350-net` stalled in the chain loader before NT (a QEMU flash-write deadlock); evidence `netaddr`. The ten IP35 checks and `origin2000-mp2-net` ran again the same day: eight passed, `origin300-net` lost typed characters, and its override and `origin2000-mp2-net` hit D-0040; evidence `chainstall`. 2026-12-30 on `ba16b9846`: the 15 QEMU net checks of the Origins, the Onyx2, the Fuel, the Tezro and the Onyx 350 ran once each and 14 passed, those three among them; `origin350-net-address-override` failed in its 1400-byte ping; evidence `net-guest-mac`. After it passes | the net checks of every machine |
| TOOL-PROBE | all | One guest probe disk for the NT 4.0 behaviours the answer sets rely on: `tools/ntsetup/probe behaviour` on the Origin 200, run 2026-12-29. Observed in emulation, recorded in [the OEM install design](../../designs/oem-driver-install.md#results-of-the-behaviour-probe): the Display applet refuses an INF with `AddService` in the install section (`bochsvga`, `rad4`, `gr2` and `mgras` changed; only `bochsvga` run); stock `Serial` skipped both ports at the first boot; the adapter service is `ioc3net1` and the `[Network]` keys bind it; `NdisMQueryAdapterResources` returns not-supported; a `[Config]` section in `TXTSETUP.SIF` wrote no `Device0` value, and that run does not show why. Not run on the O2, Indy or Octane | done | M | tools/ntsetup/probe, tools/ntsetup/probes, tools/ntsetup/probecheck | evidence store `oem-probes-behaviour-20261229`; [run record](../runs/2026-12-29-tool-probe.toml) | `tools/ntsetup/probe behaviour`, `tools/ntsetup/test_probecheck.py` |
| TOOL-OEM | all | OEM disk tooling: `ql12160` comes from the CD's `TXTSETUP.SIF` through a `[[driver]]` table of class `scsi` in the `ip35/setup*` sets and in `ip35/family`, with no OEM disk entry left; `fuel-setup`, `fuel-isp-setup` (the CD's `ql10wnt` installs beside it), `fuel-iso-setup` (the family CD) and `origin300-setup`, whose set has no ISP12160, pass; the other 21 `setup*` sets with the driver and the other 11 IP35 family CD Setup checks pass on 2026-12-30, shoji `9e9a4c82d`, one run each, the three Origin 300 ones asserting that the driver is not installed; the family CD passes predate `14806b9d4`, which moved `ioc4kbd` ahead of `usbohci` in `ip35/family`, so the final rerun covers them again ([run record](../runs/2026-12-29-ql12160-txtsetup.toml), [family run record](../runs/2026-12-29-ql12160-family.toml), [sweep](../runs/2026-12-30-ql12160-ip35-sweep.toml)); the recorded update by layout (`tools/ntsetup/update:34`, `LAYOUT_CLASSES = {}`); the checkinstall assertions: the O2 Server service-pack level (`csdversion = 0x100`) and the rest of the answer set's assertions pass on `o2-server-setup`, and the Workstation set's on `o2-setup` ([run record](../runs/2026-12-29-o2-checkinstall.toml)); the bench Run value, `BusType` and display `Device0` assertions pass on the eleven Setup checks of 2026-12-28, shoji `d5845f83e`, [run record](../runs/2026-12-28-setup-checks.toml)); the Origin 300 autorun-window flake and the winnt32 oracle (`tools/bootcheck/boot:213` still waits for it); the owner's 2026-12-10 install names are applied: one OEM disk per family with the label and its tag file in every `txtsetup.oem`, the `ComputerType` shape in every answer set, and the label on every driver INF's source disk, all held by `mkoem lint`; `indy-setup`, `origin200-setup`, `octane-setup`, `o2-setup` and `fuel-iso-setup` pass with the relabelled INFs ([run record](../runs/2026-12-29-oem-disk-labels.toml)) | needs_code | M | tools/ntsetup, tools/bootcheck/boot | audit of 2026-12-17 | `test_mkoem.py`, `test_mktxtsetup.py`, `test_checkinstall.py` (host) |
| TOOL-NDIS | Octane, Indy, Indigo2, Origin 200, Origin 2000, Onyx2, Origin 300, Fuel | Network driver details: a note and a test for a `NetworkAddress` that is absent as against malformed; a bus with more than one one-wire part. `crates/seeq8003/src/enet_cfg.rs:81` already uses `ndis_eth::addr::from_resource_list` | done | - | crates/ndis-eth, drivers/ioc3net, crates/seeq8003 | `crates/seeq8003/src/station_tests.rs` (absent falls back, malformed is refused; fails with the length check removed); the note is in `crates/ndis-eth/src/addr.rs`; `crates/ioc3-eth/src/onewire_tests.rs` `finds_the_ethernet_part_among_three_on_the_bus_and_never_sends_skip_rom`; run 2026-12-28, evidence `netaddr` | host tests |
| TOOL-RATE | all | Manual-page rating rows for the host-test-only proofs (ruling 6). Cache-error handlers and graphics microcode are rated, with their test names, on QEMU's `ip27`, `ip30`, `ip32`, `ip35`, `hardware/gr2`, `hardware/mgras`, `hardware/odyssey` and `hardware/kona` pages (QEMU `sgi-origami` commit `1077e9538540`, "rate what only shoji's host tests cover"). The IP22 handler is rated on IP22-21, because QEMU has no IP22 machine | done | - | docs/system/mips/sgi (QEMU sgi-origami), docs/status | ruling 6; QEMU `1077e9538540`; IP22-21 | none |
| TOOL-GLUE | all | Audit of the glue the original list named, finished 2026-12-29. Already right: every directory under `crates/` and `drivers/` is a workspace member; `stage-build` copied everything a check installs. Fixed: four lock files were out of date (`cargo metadata --locked` refused `ip30`, `ip35` and `tools/odsy-modes`; `ip27` listed a crate nothing uses); `drivers/test.sh` left four drivers' tests unrun (`newport-drv`'s run from `drivers/newport/build.sh`); `origin200-mp-setup`'s run line started the two-node Origin 2000's Setup; `boot` had dead case arms and `installed/` a manifest with no check; `stage-build` copied seven display DLLs no check installs; `test_mkoem` linted only the sets in its table and had no `ip30` row. Each of these is now held by a host test | done | - | - | second reading of the audit of 2026-12-17 | `test_workspaces.py`, `test_boot_cases.py`, `test_stage_build.py`, `test_mkoem.py` (host) |

Install and probe tooling is only here; machine streams name it when a check waits on it. Everything outside shoji (`irix-images`, the QEMU `sgi-origami` branch, the iris repository) is named in the item that needs it.

## Facts to find, by repository

The `blocked_fact` items, grouped by the reverse-engineering repository that should hold the fact. A fact lands there first; the machine item then moves to `needs_code`.

| Repository | Items |
|---|---|
| chips | IP35-05 |
| gr4 | GFX-IM-11 |
| kona | GFX-KN-04 |
| odsy | GFX-VP-08 |

## Checks, by verdict

The verdict is what the one done rule says about the last recorded result of each check. It is not a run.

| Stream | pass stands | pass void | old pass | never run | failing | refused by the harness | no verdict | no verdict recorded | not passing | no run record kept | no recorded result | total |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| [firmware](firmware.md) | 12 | 8 | 11 | 31 | 9 | 1 | 0 | 0 | 0 | 0 | 0 | 36 |
| [graphics](graphics.md) | 27 | 2 | 14 | 43 | 4 | 1 | 1 | 0 | 1 | 1 | 0 | 61 |
| [ip22](ip22.md) | 10 | 4 | 0 | 14 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 14 |
| [ip27](ip27.md) | 5 | 14 | 7 | 26 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 33 |
| [ip30](ip30.md) | 17 | 0 | 1 | 18 | 3 | 0 | 0 | 0 | 0 | 0 | 0 | 22 |
| [ip32](ip32.md) | 5 | 5 | 0 | 10 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 11 |
| [ip35](ip35.md) | 11 | 2 | 5 | 18 | 5 | 3 | 1 | 1 | 0 | 0 | 0 | 45 |
| **all** | **80** | **34** | **38** | **38** | **21** | **6** | **2** | **1** | **1** | **1** | **0** | **222** |
