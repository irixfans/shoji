# SGI PROM knowledge inventory: O2 (IP32), Indy and Indigo2 (IP24, IP22), Visual Workstation 320/540 (PROM 1.1005)

Status: inventory, unreviewed. It maps what our permitted material documents about each PROM's
behaviour. It states no new facts. It does not rate the emulator or any plan.

Sources read: this worktree at `0f1bedf3799`; the chips repo at `700b9bdd` (`origin/main`, read with
`git show`); the VisWS evidence README at the evidence store, `evidence/visws-boot-images-20261122/README.md`;
Library searches (`tools/library-search --mode artifacts`). Iris is not in this worktree, and no iris
file was checked. Nothing was disassembled, and no file under `refs/irix-source/`, `assets/`,
the restricted software store or the Windows Research Kernel was opened.

Coverage scale: none, partial, substantial, complete. "Unsure" marks a rating I could not settle.

## 1. O2 (IP32)

Held images named in the material: the 6.5.30 image (`ip32prom.image`, sha256 `11230c35...`, cited by
`docs/research/windows-nt-mips/o2-feasibility.md`), and PROM rev4.18 (sha256 `a60e19b6...`, the only IP32 row in
chips `references/prom-images.md`). The two sets do not agree; see "Discrepancies" below.

| Area | Sources (path and heading) | Coverage | Missing |
|---|---|---|---|
| Reset and power-on tests | `docs/research/windows-nt-mips/o2-feasibility.md`: "1. Byte order at reset", "7. The PROM" (five sections, reset vector). `docs/datasheets/o2-prom-rom.md`: "Decode and reset view". chips `platforms/ip32/prom-rom.md`: "Reset fetch" | partial | Test list, order, failure display. Only section layout is named; no test is described in a permitted document. |
| Memory sizing and setup | `docs/datasheets/o2-prom-memory-probe.md`: "Bank-control contract". `docs/datasheets/o2-prom-probe-registers.md`: "CRIME memory-controller writes". `docs/datasheets/o2-crime-populated-banks.md`. `o2-feasibility.md`: "2. Memory map" (CRIME spec, established) | partial | The PROM's sizing algorithm and register values. Whether RAM survives a CRIME cold reset is unknown (`o2-feasibility.md`, "Unknowns that remain"). |
| Cache setup | `docs/datasheets/o2-cpu-cache.md`: "Hardware contract for this profile". `o2-feasibility.md`: "4. Interrupts, timers, DMA and cache" (R5000 geometry, NEC manual); "7. The PROM" lists "CPU and cache initialisation per module type" as a software expectation | partial | The PROM's cache init sequence and the Config value at hand-off. |
| Console (serial and graphics) | `docs/datasheets/o2-mace-serial-dma.md`, `o2-mace-uart-reset.md` (serial). `o2-feasibility.md`: "5. Display at boot" (GBE tiles, "Boot display state"). `docs/datasheets/o2-gbe-irix-display-setup.md` (its exposure note says no IRIX source was read; not read in full) | partial | Console selection order, text output path the PROM uses, and the mode it sets on GBE. GBE pixel order inside a 256-bit row is unknown. |
| Boot menu and commands | None in a permitted document. `o2-feasibility.md`: "7. The PROM" cites NetBSD `boot.8` and `sgivol(8)` for `boot -f` and the `OSLoader` variables (software expectation). | none | Menu layout, command set, syntax as the PROM implements it. |
| Hardware inventory (hinv) output | None. | none | Output format, fields and source of the inventory. |
| Environment variables and NVRAM layout | The layout doc (`platforms/ip32/prom-environment.md`) is skipped. Permitted hardware only: `docs/datasheets/o2-ds2502.md` (identity part), `o2-mace-i2c.md`. `o2-feasibility.md`: "7. The PROM" names `OSLoader`, `OSLoadFilename`, the "RTC and NVRAM environment" as duties. | none (layout); partial (hardware parts) | Variable names, offsets, checksum rules, write procedure. |
| ARCS call table and System Parameter Block | `o2-feasibility.md`: "7. The PROM", "ARCS" bullet (software expectation, citing Linux `sgiarcs.h` and `fw/arc/init.c` at `c9bace5bce3e`; notes SGI's memory-type numbering differs from ARC). `docs/datasheets/firmware-structures.md` covers the IP27 parameter block and vector only, not O2. | partial | SGI vector numbers, SPB offsets, which entries the O2 PROM implements or stubs. |
| Hardware configuration tree | None beyond the bullet naming "configuration tree" in `o2-feasibility.md`, "7. The PROM". | none | Component types, classes, identifiers. |
| Memory descriptors | `o2-feasibility.md`: "7. The PROM" (duty listed; no layout). | none | Descriptor types, ranges, which RAM is reported. |
| Boot device drivers (SCSI, network) | SCSI: `docs/datasheets/o2-aic7880.md`, `o2-aic7880-public-transport.md`, `o2-aic-*.md` (chip contract). Network: `o2-mace-ethernet.md`, `o2-mace-nic.md`. `o2-feasibility.md`: "7. The PROM" (PCI scan, AIC-7880, BOOTP/TFTP, NetBSD `boot.8`). | partial | How the PROM's own drivers probe, time out and select a device. BOOTP/TFTP client behaviour is not documented beyond the NetBSD reference. |
| Loading and starting programs (ELF, ECOFF, PE, arguments) | `o2-feasibility.md`: "7. The PROM", "Disk boot" and "Hand-over" bullets (ELF32 or ECOFF; argument count, vector and environment in registers; software expectation from NetBSD `boot.8`, Linux `prom_init`). | partial | Argument block layout, PE (no source), entry register contract in detail. |
| Restart and reboot paths | `o2-feasibility.md`: "1. Byte order at reset", rows "Cold reset from software" and "Cold reset also restarts the PROM" (CRIME spec p. 114-115, p. 48; Linux `ip32-reset.c`). | partial | PROM warm path, what it re-initialises, and whether a restart re-runs memory setup. |
| Endian handling at reset | `o2-feasibility.md`: "1. Byte order at reset" (table; CRIME spec p. 115-226, NEC VR5000 UM sec. 15.11 and p. 143). | substantial | R5000 module's endian source and BigEndian-pin wiring are unknown. The R10000 path is established. |
| Flash update | `docs/datasheets/o2-prom-rom.md`: "Photographed AT29C040A candidate" and "Proposed bounded writable diagnostic" (proposed). `docs/datasheets/o2-at29-partial-program.md` (proposed). `o2-feasibility.md`: "7. The PROM" ("no flash tool"; binary byte-order conversion ruled out). | partial | Any shipped update procedure, the flash tool, the image placement the PROM expects. Both flash docs are proposals, not reviewed behaviour. |

Adjacent, not a PROM reading: `software/firmware/readings/sbin-stand-symmon.IP32.md` (chips) holds
routine-level readings of the IRIX `symmon` debugger binary. It is not PROM code. Only its header was read.

## 2. Indy and Indigo2 (IP24, IP22)

Held images named in the material: IP24 5.3 Rev B10 (070-9101-011, sha256 `333a0b2e...`) and IP24 Indy
`d7ffc8e1...` (chips `references/prom-images.md`, which also lists IP22 070-8127-002 5.1 Rev B, sha256 `be6b22c3...`,
with a boot capture held). The feasibility note's IP22 image (5.3 Rev E, 070-1367-012, sha256 `7b3eb338...`)
is not in that table. See "Discrepancies."

| Area | Sources (path and heading) | Coverage | Missing |
|---|---|---|---|
| Reset and power-on tests | `docs/research/windows-nt-mips/ip22-ip28-feasibility.md`: "1.4 What the stock IP22/IP24 PROM does at reset" (reset vector, Config test, EEPROM routine; observed in the shipped images). | partial | The test list and order. Only the endian branch in the reset path is covered. |
| Memory sizing and setup | `ip22-ip28-feasibility.md`: "2. Memory map and reach of a 32-bit kernel"; "4. Interrupts, timers, DMA, caches, and the R10000 hazard". | partial | MC (memory controller) register values, sizing method, DRAM timing. The MC chip spec is named as held in iris `docs/datasheets/indy/mc.pdf`; not checked (iris not in worktree). |
| Cache setup | `ip22-ip28-feasibility.md`: "4. Interrupts, timers, DMA, caches" ("Cache geometry", "Cache coherency of DMA"). | partial | PROM cache init, secondary-cache sizing bits set in the EEPROM (named as a risk in "Hardware risk of the EEPROM write"). |
| Console (serial and graphics) | `ip22-ip28-feasibility.md`: "5. Boot display on Newport" (software expectation; iris notes). Serial: named only in experiment E3 (IOC Z85C30). The IP22 console doc `platforms/ip22/prom-console-input.md` is skipped. | partial | PROM console selection, serial path, whether the PROM brings up Newport (the note says it "often delays or skips" this, from iris notes). |
| Boot menu and commands | None in a permitted document. | none | Menu, command set, syntax. |
| Hardware inventory (hinv) output | None. | none | Output format and fields. |
| Environment variables and NVRAM layout | `ip22-ip28-feasibility.md`: "1.4" (EEPROM word 0 read and written; MC register at `0x1fa00030`); "9. Unknowns" (EEPROM endurance, part type). The environment layout doc `platforms/ip22/prom-environment.md` is skipped. | partial (EEPROM word 0 only); none (layout) | Variable names, offsets, checksum rules, write order. |
| ARCS call table and System Parameter Block | `ip22-ip28-feasibility.md`: "7.1 What the shim relies on" (SPB at physical `0x1000`, firmware vector at `0x1800`, from iris notes; "observed"). ARC specification 1.2 is cited in its "10. Sources and exposure" (Library cache path `arc/arc-specification-1.2.pdf`; not confirmed present in another run). | partial | Vector entry numbers and implementations on IP22/IP24. |
| Hardware configuration tree | Named only, in "7.1". | none | Component types and identifiers. |
| Memory descriptors | Named only, in "7.1". | none | Descriptor types and ranges. |
| Boot device drivers (SCSI, network) | SCSI: `ip22-ip28-feasibility.md`: "3. Device byte order from a little-endian CPU", "4." (WD33C93A on HPC3 channels; the HAL needs a miniport). Network: `docs/datasheets/hpc3-ethernet.md`, chips `devices/hpc3_enet/` (registers). | partial | PROM driver behaviour for SCSI and netboot. |
| Loading and starting programs (ELF, ECOFF, PE, arguments) | `ip22-ip28-feasibility.md`: "7.1" (volume-header `sash`, "sashARCS", ELF only; the "opposite endian" warning string, observed in strings). | partial | Argument passing, ECOFF support (unsure), sash ABI. |
| Restart and reboot paths | `ip22-ip28-feasibility.md`: "1.2 Can software change it", "1.4" (WR_ST keeps RAM; CPU restarts). | partial | Warm-reset behaviour on Indy and Indigo2. |
| Endian handling at reset | `ip22-ip28-feasibility.md`: "1. Byte order at reset" (1.1 to 1.5); observed PROM routine; 1993 usenet statement; HPC3 spec sec. 2.6.3.1. | substantial | Where the Indy R5000 gets its endian setting, the R4600 mode-bit layout, and whether the BigEndian pin is wired. Settled facts are in the note's "9. Unknowns". |
| Flash update | `ip22-ip28-feasibility.md`: "9. Unknowns" (mask, EPROM or flash; HPC3 write-enable "for future use of a FLASH PROM"). | none | Part type, programming sequence, update procedure. |

## 3. Visual Workstation 320/540 (PROM 1.1005)

The only held little-endian ARC firmware. It is x86, not MIPS. Its byte order is fixed by the CPU,
so the endian row is trivially complete. The ARC layout, hand-off and console are informative
models; the CPU, memory map and boot block are not transferable to MIPS.

Held images: 1.1005 (`prom1005.bin`, sha256 `3ee2ca7b...`), with 1.0002, 1.0004, 1.0005 and 1.0006 also held
(chips `software/visws/firmware.md`, "Release history table"; VisWS evidence README). 1.1002 to 1.1004 and
later releases are not held.

Grades in the chips pages: established (read in full from a shipped binary, public Linux source, or a
published document), observed, software expectation, inferred, unknown.

| Area | Sources (path and heading) | Coverage | Missing |
|---|---|---|---|
| Reset and power-on tests | chips `software/visws/boot-path.md`: "Reset to console, in order (1.1005)", "Reset mapping and the flash", "The boot block's protected-mode half". chips `software/visws/prom-console-path.md`: "How the self-test runs its tests". | substantial | Per-test failure codes are covered in `prom-console-path.md` only at the access level; unsure whether every test is listed. |
| Memory sizing and setup | chips `software/visws/prom-console-path.md`: "RAM probe". `boot-path.md`: "Memory controller and graphics memory". chips `platforms/visws/boot-and-detection.md`: "3. Memory". | substantial | Reset values of the memory controller registers and timing (chips `software/visws/boot-path.md`, "What no source settles"). |
| Cache setup | chips `software/visws/boot-path.md`: MTRR set-up (variable MTRRs 0 and 1, E bit only), "Main module entry" (CR0.CD|NW, wbinvd), "Processor state at the loader call". | substantial | Cache state beyond the MTRR and CR0 values; no cache-to-hardware check. |
| Console (serial and graphics) | chips `software/visws/prom-console-path.md`: self-test progress to COM1 (9600 8N1 polled). `boot-path.md`: "Serial output before the console", "Console selection (main module)". chips `software/visws/README.md` names the graphics pages (`devices/cobalt-graphics`). | substantial | 1.1005 display start-up and the 26-row mode table are named in the release history, not documented row by row; the graphics engine is outside this inventory. |
| Boot menu and commands | chips `software/visws/firmware.md`: "The firmware user interface", "The monitor" (command list from strings), "Updating the firmware". `boot-path.md`: "From the menu to the loader", F8 boot options (1.1005 notes). | substantial | Unsure how complete the monitor command list is; the chips page lists the commands named in strings. |
| Hardware inventory (hinv) output | chips `software/visws/firmware.md`: "The firmware user interface" (the "Hardware Inventory" panel). `firmware.md`: "What it is", item 4 (ARC nodes "SGI REV INFO", "SYS TYPE", "BOARD REV"); `nt-hal.md` reads them. | partial | Panel layout and fields; the source of the inventory data. |
| Environment variables and NVRAM layout | chips `software/visws/firmware.md`: "The flash part and its contents" (environment block, checksums), "The PROM 1.1005 update package". `boot-path.md`: "CMOS, the real-time clock and the extended bank". `prom-console-path.md`: CMOS and NVRAM tests. | substantial | Factory defaults (open per `firmware.md`, "Open"); variables beyond the ones named. |
| ARC call table and System Parameter Block | chips `software/visws/boot-path.md`: "The hand-off block (1.1005@0x1134635)", "The firmware vector (static table 0x11d6220, 35 dwords)", "Open, Read, Write, Seek and the file table". | substantial | Which vectors `arcldr.exe` calls (open per `boot-path.md`, "What no source settles"); the private vector's purpose. |
| Hardware configuration tree | chips `software/visws/boot-path.md`: "The configuration tree". `software/visws/nt-hal.md`: ARC nodes read by the HAL. | substantial | Component types, classes and keys beyond the named nodes (open per `boot-path.md`, "What no source settles"). |
| Memory descriptors | chips `software/visws/boot-path.md`: "Memory descriptors in the loader block"; 1.1005 changes in `firmware.md`, "Release history table" and "From 1.0006 to 1.1005". | substantial | Meaning of SGI-specific descriptor types (unsure). |
| Boot device drivers (SCSI, network) | chips `software/visws/boot-path.md`: "Boot devices and drivers (1.1005)" (PCI driver table; PIIX4, QLogic `ql1080` family as `scsi()`; "the network through a PXE-style BOOTP/DHCP" at item 3). `software/visws/nt-drivers.md`: driver inventory. | partial | Network driver's probe and timeout behaviour is named, not traced. |
| Loading and starting programs (ELF, ECOFF, PE, arguments) | chips `software/visws/boot-path.md`: "From the menu to the loader", "Processor state at the loader call", "Boot into NT" (PE loader), "Boot into Linux" and "Linux loader handoff" (ELF32, little-endian, `EM_386`). | substantial | The loader's parameter block and the memory-size units (open per `platforms/visws/boot-and-detection.md`, "Unknown"). |
| Restart and reboot paths | chips `software/visws/boot-path.md`: SMP start via warm-reset vector (CMOS `0x0f` set to `0x0a`). `software/visws/nt-hal.md`: `HalpReboot`, `HalpResetThisProcessor`. `platforms/visws/boot-and-detection.md`: "5. Reboot and power off". | substantial | The PROM's own reboot entry; Linux's reboot path is only the public source. |
| Endian handling at reset | Not a question: x86 is little-endian at reset. Chips `software/visws/firmware.md` uses little-endian checksums throughout. | complete (trivially) | Nothing to document. |
| Flash update | chips `software/visws/firmware.md`: "Updating the firmware", "The PROM 1.1005 update package", "The flash tool", "From 1.0006 to 1.1005". | substantial | The floppy-making script for the 1.1005 package (open per `firmware.md`, "Open"). |

## 4. Cross-PROM gaps

1. No permitted document describes a little-endian MIPS ARC firmware, or a MIPS PROM rebuilt
   little-endian. The only little-endian ARC firmware in the set is the VisWS (x86). It models the
   ARC layout and hand-off, not the MIPS side.
2. For the O2 and Indy/Indigo2, the detailed PROM knowledge (environment layout, console and inventory
   code paths, ARCS numbering and config tree) sits in documents that cite restricted or IRIX source.
   Those documents are on the skipped list, so the permitted map has no detail there.
3. Indy/Indigo2 memory and cache initialisation (MC register values, sizing, EEPROM cache-size bits)
   is not in any permitted document in this worktree or chips. iris holds it and was not checked.
4. Flash and update procedures for IP22/IP24 and the O2 are unknown or proposal-only. The O2's AT29C040A
   route is a proposal. Neither machine has a documented update procedure. Only VisWS has one.
5. ARC call tables and SPB offsets exist for VisWS only. For O2 and IP22/IP24 the permitted material
   names the vector and the parameter block but gives no numbers. The Library's ARC specification 1.2
   is the reference for the standard entries, and its presence was not confirmed here.

## 5. Discrepancies

- O2: the feasibility note reads the 6.5.30 image (sha256 `11230c35...`), but chips `references/prom-images.md`
  lists only rev4.18 (sha256 `a60e19b6...`) for IP32. Unsure which image is held as a file.
- IP22: the feasibility note reads 070-1367-012 (5.3 Rev E, sha256 `7b3eb338...`). chips `references/prom-images.md`
  lists IP22 070-8127-002 (5.1 Rev B) and no 5.3 Rev E row. Unsure which IP22 image the note's reading used.
- VisWS: the 1.1005 image hash (`3ee2ca7b...`) matches between chips `firmware.md` and the VisWS evidence README.

## 6. Library search

`tools/library-search` in the default mode returned `zoekt: hit repository is not a configured library root`
and reported `Status: degraded`. I used `--mode artifacts` for the document searches. Searches: "ARCS",
"PROM monitor", "O2 PROM", "Indy PROM", "IP22 PROM", "System Parameter Block", "hinv", "ARC firmware",
"Visual Workstation PROM", "ARC specification", "setenv console", "Indigo2 owner's guide", "Indy owner's guide monitor",
"Indigo2 PROM replacement", "power-on diagnostics".

- Excluded: every `irix-6.5.7:` hit (IRIX source tree, including `stand/arcs/IP19prom`, `IP21prom`, `IP28prom`
  and `irix/kern/ml/arcs.c`). Not opened.
- Library PDFs in `library/cache/prom/` (108-0117-002, 108-0130-001, 108-0131-002, 108-0132-002, 108-0144-005,
  108-0165-005, 108-0167-002, 108-7039-020, 108-7042-020) came up under "IP22 PROM" and "Visual Workstation
  PROM". Titles not confirmed; not opened.
- "Indigo2 owner's guide" and "Indy owner's guide monitor" returned no Library document.
- The rest of the hits were boot logs and this repo's docs.

## 7. Skipped: cites restricted or IRIX source

These documents claim to derive from vendor or IRIX source, or are marked as derived from it. I did not
use their content for any rating.

- `docs/datasheets/ip22-boot-chime.md`: its author read restricted source, per the feasibility note's
  "10. Sources and exposure". Only its first three lines were piped through a command during the
  classification check, and the output was discarded.
- chips `platforms/ip22/prom-console-input.md`: grades rest on "source" for the controller and PROM routines.
- chips `platforms/ip22/prom-environment.md`: cites "IRIX software (source not cited)".
- chips `platforms/ip32/prom-console-input.md`: grades cite "source header" and "source: constants".
- chips `platforms/ip32/prom-environment.md`: cites "IRIX software (source not cited)" and "the kernel source".
- `docs/library/prom-inventory.md`: tabulates readable IRIX leaked PROM source (`refs/irix-source/`).
- `docs/library/firmware-release-provenance.md`: states the only PROM source held is the IRIX 6.5.7 tree.
- `docs/library/reset-halt-is-a-call-that-returns.md`: "Source-derived" in its own header (IP27 scope).
- `docs/library/irix-kernel-arcs-vector-usage.md`: reasons about the IRIX kernel's ARCS use (IP27 scope).
- chips `platforms/ip32/boot`, `platforms/ip32/sash.ARCS`, `platforms/ip32/prom.image`: symlinks into the
  IRIX root tree (`root/IP32/usr/cpu/sysgen`, `root/sbin/stand`, `root/firmware`). Not followed.
- chips `devices/crime/readings/IP32-crime.a-*.md`: readings of IRIX `sysgen` build objects. Only the
  header of one was read; not used.

Read before classification, disclosed for the exposure record: the grep excerpts of the four
`platforms/ip22` and `platforms/ip32` documents above; `docs/library/prom-inventory.md` (most sections, before
its source status was clear); the headers of `reset-halt-is-a-call-that-returns.md` and
`firmware-release-provenance.md`; the headers of the `symmon.IP32` and `IP32-crime` readings; and the
Role section and a few grep excerpts of `docs/datasheets/firmware-structures.md` (IP27 scope, excluded
from the map). No fact from any of these is used in the ratings above.

Out of scope and not opened: the IP27, IP30, IP35 and Origin/Octane PROM documents (`docs/library/ip27prom-*`,
`prom-internal-tables.md`, `nvram-inventory-characterization.md`, `boot-flash.md`, `ip35-boot-flash.md`).
