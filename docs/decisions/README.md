# Decision records

One short record per significant decision: the context, the decision, its date, who made it, what was rejected, the consequences and links to the design and evidence. Numbers are in order of writing, not of importance.

Project decisions of 2026-11-23 were first written in the [replan](../plans/replan.md) (section 10.1, numbered 1 to 27). That text stays as the original record; each ruling has a record here. The [program plan](../plans/program.md#decisions-log) lists every record with its date.

"maintainer's call" means a decision the coordinating session made inside the owner's direction and left open to the owner's change. Names, wherever they appear, are the owner's.

| Record | Date | Decided by | Status |
|---|---|---|---|
| [D-0001](D-0001-shoji-repository-and-port-names.md): The Windows side lives in a repository called shoji, with Win-plus-SGI port names | 2026-11-22 | owner | in force |
| [D-0002](D-0002-emulator-first-and-devarc.md): Emulators first; devarc is a development-only ARC loader, never shipped | 2026-11-22 (emulator first), 2026-11-23 (devarc) | owner | in force; devarc retires machine by machine as ntarc and the PROM rebuilds land |
| [D-0003](D-0003-crate-names-are-chip-names.md): Crates take plain chip names | 2026-11-23 | owner (replan ruling 1) | in force |
| [D-0004](D-0004-driver-names-are-device-names.md): Drivers are named for their device, in 8.3 form | 2026-11-23 | owner (replan ruling 2) | in force, names open to the owner's correction |
| [D-0005](D-0005-one-arc-identifier-per-board.md): One ARC identifier per board | 2026-11-23 | owner (replan ruling 3) | in force |
| [D-0006](D-0006-stock-drivers-stay.md): Stock Microsoft drivers stay where they work | 2026-11-23 | owner (replan ruling 4) | in force |
| [D-0007](D-0007-ip27-hal-patches-nothing.md): The IP27 HAL patches no NT code; user-mode device mappings are given up | 2026-11-23 (ruling), 2026-11-24 (built) | owner (replan rulings 5 and 6) | in force |
| [D-0008](D-0008-origin-2000-display-and-input.md): Origin 2000 display and input: RAD4 in the XIO PCI carrier, IOC3 PS/2 on an authentic BaseIO | 2026-11-23 | owner (replan rulings 7, 8 and 9) | in force; built 2026-11-25 |
| [D-0009](D-0009-byte-order-trace-approved.md): Reading the shipped IP35 setmodebits writer and the IP27 and IP35 reset paths is approved | 2026-11-23 | owner (replan ruling 10) | done; its answers are partial |
| [D-0010](D-0010-no-hardware-modification-amended.md): No hardware modification; amended to allow socketed or plug-in part swaps, then the sdz mod for both PROMs | 2026-11-23, amended 2026-11-25 and 2026-11-26 | owner (replan ruling 11) | in force as amended |
| [D-0011](D-0011-indy-firmware-patch-at-load.md): Indy firmware: patch the stock PROM at load time (interim) | 2026-11-23 | owner (replan ruling 12) | in force as amended by ruling 27 (D-0020); this is the Indy's primary route and it is built |
| [D-0012](D-0012-origin-firmware-order-and-two-nodes.md): Origin firmware: rebuild the IP27 CPU PROM first, the IO6 PROM after; the rebuilt PROM elects the boot CPU | 2026-11-23 | owner (replan rulings 13 and 14) | in force as amended |
| [D-0013](D-0013-octane-emulator-only.md): The Octane is an emulator-only target | 2026-11-23 | owner (replan ruling 15) | in force |
| [D-0014](D-0014-setup-and-test-policy.md): Setup and test policy: unattended Setup in tests, Jazz disks retire, fixture NICs stay until real ones exist | 2026-11-23 | owner (replan rulings 16, 17, 18 and 19) | in force; ruling 16 deferred |
| [D-0015](D-0015-graphics-scope.md): Graphics scope: framebuf.dll everywhere, no accelerated 2D, deferred microcode, no O2 module photograph | 2026-11-23 | owner (replan rulings 20, 21, 22 and 23) | in force |
| [D-0016](D-0016-driver-sources-ruling-24.md): Driver sources (ruling 24): our RE repositories first, then independent sources, never the emulator models | 2026-11-24 | owner (replan ruling 24) | in force |
| [D-0017](D-0017-visws-translation-ruling-25.md): Visual Workstation port: translate SGI's HAL and drivers by the spec route | 2026-11-24 | owner (replan ruling 25) | in force; the vixnt work is a separate effort |
| [D-0018](D-0018-wrk-quarantine-ruling-26.md): Windows Research Kernel notes: one quarantined writer, reviewed into a clean directory | 2026-11-24 | owner (replan ruling 26) | in force |
| [D-0019](D-0019-authentic-firmware-ladder.md): Each machine reaches NT by the same four steps: rebuild, little-endian build, ARC layer, hardware latch | 2026-11-24 | design adopted in the replan; the owner's direction is that an invented ARC firmware is the last resort | in force as the rebuilt-PROM route, the later rung since ruling 27 (D-0020) |
| [D-0020](D-0020-firmware-order-ruling-27.md): Firmware order (ruling 27): chain loader first, rebuilt PROMs second, and every route uses a real hardware mechanism | 2026-11-26 | owner (replan ruling 27) | in force; the design is docs/designs/chain-load.md, which was not on main when this record was written |
| [D-0021](D-0021-one-image-dual-boot.md): Dual-boot is one PROM image, never two full copies; LZMA or better; the BaseIO monitor stays in the big-endian half | 2026-11-25 | owner (authentic-firmware section 11.6, items 2 and 3, and the direction in section 11) | in force; nothing built yet |
| [D-0022](D-0022-os-choice-is-the-latch.md): The OS choice is sticky, set with setenv, and is a live view of the byte-order latch | 2026-11-25 (sticky, setenv), 2026-11-26 (live view) | owner | in force; the variable name `OSBOOT` and the values `irix` and `nt` are placeholders |
| [D-0023](D-0023-two-disks-baseline.md): Disks: two disks (one per OS) is the baseline; an NT disk inside the SGI volume header is the stretch goal | 2026-11-25, window placement 2026-11-26 | owner (authentic-firmware 11.6 item 4; setup-media-and-disks section 8) | in force; the stretch goal is designed, not built |
| [D-0024](D-0024-sdz-mods-leveraged.md): The O2 mode-PROM channel extends sdz-mods' own firmware and board; its licence is treated as fine | 2026-11-26 | owner, relayed by the maintainer | in force; policy only, not a grant from sdz |
| [D-0025](D-0025-origin-latch-modelled-as-replay.md): QEMU models the Origin's flash-word replay at cold reset, rated inferred, with a strap setting beside it | 2026-11-25 (maintainer), settled 2026-11-26 by ruling 27 | maintainer's call, open to the owner's change; the chain loader of ruling 27 depends on it | in force; QEMU an earlier change is open |
| [D-0026](D-0026-one-to-one-means-behavioural.md): 1:1 means behavioural: a poll is compared by the values it read, not the number of passes | 2026-11-25 | maintainer's call (implemented in tools/compare, commit 02db0b31) | in force |
| [D-0027](D-0027-boot-badge-variant-7.md): The rebuilt PROMs' boot screen carries a period "powered" badge, variant 7 | 2026-11-25 (plaque chosen), 2026-11-26 (variant 7) | owner, 2026-11-26 | in force for the design; nothing is built |
| [D-0028](D-0028-port-and-driver-names.md): Names for the Visual Workstation port, the QLogic and Broadcom chip crates, USB, and the PIC crates and drivers | 2026-11-24 to 2026-11-26 (vixnt, usbohci.sys; the 2026-11-26 names) | owner (naming always goes to the owner) | in force; the IP35 design's section 13 lists the superseded proposals until its owner updates it |
| [D-0029](D-0029-multiprocessor-stop-3b.md): The multiprocessor STOP 0x3B is a win32k start-up race, not a HAL fault; no HAL change was made | 2026-11-25 | maintainer's call, on the Origin 200 notebook evidence | in force; the cause is inferred |
| [D-0030](D-0030-ip35-stage-three-decisions.md): IP35 PIC machines: build on rule R as an approximation, ship QLogic's public ISP12160 firmware, one HAL for XBridge and PIC | 2026-11-25 | owner (ip35 design section 13, items 1, 3, 6 and 8) | in force; the PIC machines are designed, not built |
