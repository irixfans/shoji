# Independent review: windo2 NT platform design

Reviewed: `docs/designs/windo2-nt-platform.md` at Launcher `d2ab338ffc7` (the Launcher branch that first held these documents), 940 lines. Reviewer did not write it. Model: Sonnet (broad design
review). Nothing was built or booted. No QEMU run was made.

Severity: **blocker** stops a milestone as written; **should-fix** is a wrong or missing fact
or a test that cannot decide its milestone; **nit** is wording or a cheap correction.

## Counts

| Severity | Count |
|---|---|
| blocker | 2 |
| should-fix | 16 |
| nit | 6 |

Verdict: the HAL half (sections 2 to 3) is mostly sound and well hedged. The install path
(section 5) has two defects that stop milestones 4 and 5 as written, and a stock Microsoft
binary removes one whole driver. The document is about 300 lines longer than it needs to be.

## What I checked, and how

- CRIME 1.5 spec: Table 5-5 (interrupt assignments), Tables 5-7 to 5-17 (register map, control,
  status, hard interrupt, timer, error registers). MACE 2.0: Table 90, Tables 91 to 93, Table 52
  and section 5.1.3 (ISA interrupt bits), section 6 (PS/2), section 9.3 (PCI address spaces and
  figure). GBE 1.1: section 2.2 only (tile format). No HDL passages were read.
- NEC VR5000 manual: CACHE operation table (printed pp. 73 to 74), interrupt chapter, Config
  TmrIntEn bit. All six operation codes in design section 3.6 are right (0x00, 0x01, 0x0d, 0x10,
  0x11, 0x15, 0x17), and the way select is vAddr bit 14.
- NT 4.0 DDK (Jan 1997, ISO read in scratch): `NTDDK.H` (IRQL values, `HAL_DISPATCH`, MIPS
  `KPCR`), `src/comm/serial`, `src/video`, `src/input`. PCR offsets, `IrqlMask`/`IrqlTable`
  layout and the DDK IRQL values (IPI/POWER 7, PROFILE/HIGH 8, SYNCH 6) match the design.
- Shipped binaries, parsed with pefile in the `shoji-toolchain` container: Library
  `aic78xx.sys`, `halfxs.dll`; from the NT 4.0 Workstation SP1 media `SETUPDD.SYS`, `SETUPLDR`,
  `I8042PRT.SYS`, `SCSIPORT.SYS`, `VIDEOPRT.SYS`, `FLOPPY.SYS`, `FRAMEBUF.DLL`, `TXTSETUP.SIF`.
  `halfxs.dll` `INIT` section disassembled with the container's binutils (`mips:4000`).
- chips `815f5956`: `devices/crime/README.md` (reset lines) and `devices/mace/README.md`
  (PCI error, config cycle, RTC sections) via `git show` on the bare mirror.
- Launcher datasheets `o2-mace-base.md`, `o2-gbe-dma-addressing.md`.
- Confirmed correct: interrupt map (CRIME bits and Table 5-5 line grouping, MACE ISA bits 8, 9,
  11, 13 to 15, 20, 26), MACE address map and KSEG1 addresses, CRIME register offsets
  (`0x10`, `0x18`, `0x28`, `0x38`, `0x40`), cold-reset bit 11, PS/2 register block, the 69
  `halfxs` exports, `KeNumberTbEntries` 48 / `KeNumberProcessIds` 256 /
  `KeSetTimeIncrement(100000, 10000)` (all three read in `halfxs` `HalInitSystem`), the
  `aic78xx.sys` device-id table (includes `8078`), its import list (it imports nothing but
  `scsiport.sys` entries, and only `ScsiPortRead/WritePortUchar`), and the `kernel exports
  memcpy/memmove/memset` claim.

Not verified: the magnum trace, the chips pages for the flash `env` segment and `r5000`, the
`SETUPDD.SYS` code path behind B1, whether the kernel calls `KdPortInitialize` before
`HalInitSystem(0)` (the design's UART code should not depend on HAL state either way), the CRIME
revision on the owner's O2, anything about a running guest.

## Blockers

### B1. The OEM floppy baseline cannot work in setup's kernel phase (milestones 4, 5)

Design 5.2 to 5.4 and 6.1 item 6 make an OEM disk, presented by the firmware as ARC
`multi(0)disk(0)fdisk(0)`, the baseline. That serves `SETUPLDR` only.

Evidence: `SETUPDD.SYS` (the text-mode setup kernel component) contains the strings
`\device\floppy0`, `\device\floppy0\txtsetup.oem` and `\device\floppy%u`, and imports
`ZwCreateFile`/`ZwReadFile` on them; `SETUPLDR` loads `floppy.sys` for this purpose. `FLOPPY.SYS`
imports `HalGetAdapter`, `IoMapTransfer`, `HalTranslateBusAddress` and
`IoGetConfigurationInformation` and drives an ISA floppy controller. The O2 has none
(design table 2 lists none), and slave DMA returns NULL in the design's own `HalGetAdapter`.
So choosing OEM display, keyboard or mouse in setup, and the file copy that follows, would look for
`\Device\Floppy0` and find nothing. The ARC `fdisk` node never becomes an NT device.

I have not traced the exact `SETUPDD` code path, so this is high confidence, not proven.
It is cheap to avoid.

Fix: make the patched CD (design 5.3 "optional shortcut") the baseline. It needs no floppy in the
firmware, no `nt oem-disk`, no second SCSI target (6.2 item 10 shrinks to disk plus CD), and
no OEM entry in setup. Add the `SGI-IP32`, display, keyboard, mouse and SCSI lines to
`TXTSETUP.SIF` (`[Map.Computer]`, `[Hal]`, `[Map.Display]`, `[Map.Keyboard]`, `[Map.Mouse]`,
`[Map.SCSI]`, `[SCSI.Load]` and file lists). Keep the OEM floppy as a later, optional route.

### B2. Stock `aic78xx.sys` will not be "detected" (milestone 5)

Design 4.1, 5.2 (`[Scsi]` "not needed") and step 3 ("SCSI detected (stock)") assume setup
finds the driver on its own.

Evidence: `TXTSETUP.SIF` `[Map.SCSI]` (media lines 3125 to 3136) has no `aic78xx` entry.
`SETUPLDR` matches the ARC `ScsiAdapter` node identifier against `[Map.SCSI]` (strings
`SlDetectScsi`, `EnumerateSCSIAdapters`, `FoundUnknownScsi`, `PromptOemScsi`). `aic78xx` exists
only in `[SCSI.Load]` and `[SCSI]`, which is the manual "S, pick from list" route. With no match
the setup kernel starts with no disk driver and the partition screen is empty.

Fix: add `aic78xx = *<identifier>` to `[Map.SCSI]` in the patched `TXTSETUP.SIF` and fix the
identifier string the firmware gives each `ScsiAdapter` node (design 6.1 item 4 leaves it
unspecified). Put the string in one place shared by the firmware design.

## Should-fix

### S1. Stock `framebuf.dll` removes the new GDI driver

Design 1.1 and 4.4 write a new Rust display DLL; its only stated job in the first version is to
report dirty rectangles ("removes the polling" later).

Evidence: `TXTSETUP.SIF` line 586 lists `framebuf.dll`, and it is in `[files.vga]` ("always copied",
lines 3195 to 3199). `[Display]` entries `g300` and `g364` name only a miniport (`jazzg300.sys`,
`jazzg364.sys`) and no DLL, so they use `framebuf.dll`. The shipped `FRAMEBUF.DLL` is machine
`0x166` and imports only `WIN32K.SYS` (`EngCreateBitmap`, `EngAssociateSurface`,
`EngDeviceIoControl`, `EngCreatePalette`). That matches the DDK sample under
`src/video/displays/framebuf`: no drawing hooks, it draws into the mapped linear buffer, supports
8, 16, 24 and 32 bpp, and declines pointer shapes so the engine draws a software cursor.

Fix: use the stock `framebuf.dll`. Delete the display DLL from 1.1 and 4.4, the DLL dependency from
milestone 7, and the `[Display]` DLL entry from the OEM section. The miniport plus shadow plus
poll refresher is what the design already needs for the first version.

### S2. PCI memory window translation is wrong (3.8, table in 2)

Design: PCI memory `physical = 0x1a000000 + address` "below 32 MiB", firmware "must place BARs in
the low 32 MiB windows".

Evidence: MACE spec 9.3.1 and the address-mapping figure (printed pp. 159 to 160): PCI memory
`0x00000000` to `0x7fffffff` is host RAM (two views); device memory lives at `0x80000000` and
above. The low CPU alias `0x1a000000` is PCI `0x80000000`: CPU = PCI - `0x80000000` +
`0x1a000000`. The high window is `0x2_0000_0000 + PCI`, so the design's high formula is right.
Launcher `docs/datasheets/o2-mace-base.md` lines 241 to 248 and 329 to 336 say the same, and warn
that the low alias span is CRIME-revision-sensitive (16 MiB on Petty Crime).

I/O is right (`0x18000000 + addr` below 32 MiB). Not milestone-blocking, because `aic78xx` only
uses I/O ports, but `HalAssignSlotResources` (S10) reports BAR1.

Fix: translate memory as above, tell the firmware to assign BARs at `0x80000000` and up, and
prefer the high window so the revision-sensitive span does not matter.

### S3. GBE tile entries: the "full alias" form is revision-dependent (3.9)

Design: entries are `0x4000 + (offset >> 16)` because "GBE reads RAM through the full alias".

Evidence: Launcher `o2-gbe-dma-addressing.md`: CRIME 1.5 gives GBE the `0x40000000` view only,
but public Linux (`gbefb.c`) and NetBSD (`crmfb.c`) program low values without the prefix,
and which CRIME revision is fitted is unknown. The same note defines a separate `legacy-software`
profile for it.

Fix: the HAL does not build tile lists; it reads what the firmware left. State that it converts
each entry with the firmware's declared view (one config-data field), not a constant.

### S4. CRIME error registers: revision offsets and missing memory error (3.3)

Design reads CRIME `0x40` and `0x48` in the bus-error routines.

Evidence: CRIME 1.5 Table 5-7: CPU error status moved from `0x14000048` (CRIME 1.1) to
`0x14001048` (1.5); address stays at `0x40`. The design assumes the R5000 board has 1.1 elsewhere
(3.4.2) but cites 1.5. chips `devices/crime/README.md` shows IRIX also reads the memory error
status (`0x250`) and address (`0x258`) on a bus error and clears them. The design omits both.

Fix: key the offset on the CRIME ID revision (the design already reads it in phase 0), and add
`0x250`/`0x258` to the decode and clear list.

### S5. An IRIX-internal identifier is in the document (3.10)

`crm_hardreset` appears in the restart table. CLAUDE.md hard rule: a lone internal identifier is
source, even from inference of a public sibling. It appears nowhere else in Launcher (`git grep`).
Also line 487 leans on "that IRIX uses" for the calendar power-off.

Fix: cite the CRIME spec bit 11 and Linux `ip32-reset.c` (public, already cited in
`o2-feasibility.md`) and drop the identifier. Same pass for "IRIX's bus-drain routines" and
`badaddr` (line 147, 286): describe the behaviour in words.

### S6. "HalInitializeProcessor sets StallScaleFactor" is not what the cited HALs do (3.2)

Design: per-processor step sets `PCR.StallScaleFactor`, "halfxs and the NEC HAL both do this".

Evidence: in `halfxs.dll` the export `HalInitializeProcessor` (`0x800188f8`) is `jr ra; nop`, an
empty function. The NEC reading (`halr98b-reading.md` 3.1) also says it is empty and that
calibration is in phase 1. The `StallScaleFactor` stores in `halfxs` (`0xfffff4cc`, at
`0x80018420`, `0x800184c8`, `0x800186e0`) are in the `INIT` section, in the init path.

Fix: calibrate in `HalInitSystem` and keep `HalInitializeProcessor` empty. The ordering row can
drop its "verify on first boot" caveat.

### S7. Milestone 7 and 8 acceptance cannot work by font-cell decoding (5.6, 7)

Design: screen dumps are decoded by matching 8x16 OEM font cells. That works for text-mode setup
and the blue screen only. The GUI wizard pages and the taskbar "Start" use GDI fonts
(MS Sans Serif), so "decoded text from each wizard page" and "taskbar and "Start" decoded" cannot be
matched against `vgaoem.fon`.

Fix: for GUI milestones use reference-crop template matching or a pixel golden per page, or an
OCR pass with a stated tolerance. Say which in the design.

### S8. Milestone 1, 3 and 6 acceptance details

- M1 says the smoke driver "loads on magnum as a boot-start driver as before". The spike only
  ran a demand-start driver (`Start`=3, `net start`). Boot-start via `osloader`'s own loader is
  new, which is good to test, but is not "as before".
- M1's `.pdata` test (forced exception in a "HAL call") runs on magnum under the Jazz HAL, so it
  tests driver `.pdata` only, not the windo2 HAL. A discriminating offline test exists:
  regenerate `.pdata` for `halfxs.dll`/`halr98b.dll` from their `.dbg` symbols and sizes plus the
  prologue scan, and diff against the shipped `.pdata` section (all 15 HALs are in the Library).
- 3.6 promises a recording `o2hw` backend asserting cache operations per DMA call; M1's host
  test list omits it. That is the only defence against a missing flush, because QEMU is coherent.
- M3 "tick lines advance in step with guest time to within a tolerance" has no tolerance and no
  clock reference. State one: for example the banner's measured Count rate within 1 percent of
  the model's rate, and 100 ticks per DS1685 second within 1 tick.
- M6 offers "GUI setup's first window (or the logon screen on a prebuilt image)". Pick one.
- M5 and M8 have no timeout budget for a TCG install.

### S9. Shadow frame buffer plumbing is unspecified and partly wrong (4.4)

The design says the miniport returns a cached linear shadow as "video memory". `videoprt.sys`
maps video memory through `MmMapVideoDisplay`/`MmMapIoSpace` as physical ranges, and the
miniport cannot allocate RAM through video-port calls alone (`VIDEO.H` offers
`VideoPortMapMemory` for device ranges; no allocator). Mappings made for the display driver will
be uncached, so the refresher reading the shadow through cached KSEG0 sees stale lines on real
hardware while QEMU hides it. Dirty-band detection is also unstated: stock `framebuf.dll` (S1)
reports nothing, so the refresher must diff against a copy.

Fix: say where the buffer comes from, map and read it through one cache attribute (KSEG1), and
name the diff method and refresh budget (full 1024x768x32 is 3 MiB per pass).

### S10. `HalAssignSlotResources` is on the M5 path and under-specified (3.8)

`scsiport.sys` imports `HalAssignSlotResources`, `HalFreeCommonBuffer`, `IoFreeAdapterChannel`
and `IoFreeMapRegisters`, which design 4.1 omits from its import list. The design treats
`HalAssignSlotResources` as "no card exists, unknown". The two on-board controllers both call it.
It must build the I/O and memory ranges and the interrupt (vector and IRQL from the slot table) and
may need to enable decode in the command register.

Fix: put it in the HAL feature list for milestone 5 with its inputs and outputs; add the four
missing imports to 4.1.

### S11. Interface contracts with the firmware are not pinned

Display configuration-data layout (mode, depth, tile list address, view), the `ScsiAdapter`,
keyboard and pointer identifier strings, and the CD-ROM node shape are required by the HAL and
setup but defined nowhere. One table, shared with the firmware design, avoids two guesses.

The OEM font offset the design leaves "inferred, not yet read" is settled: `HalpInitializeDisplay`
in `halfxs.dll` (`0x80017904`, called from `HalInitSystem` phase 0) reads the font pointer at
`LoaderBlock + 0x50` and `ConfigurationRoot` at `+0x30`, then reads bytes at `+0x56` and `+0x58` of
the font pointer directly (the FNT header's pixel width and height fields, so the loader hands the
HAL the FNT resource, not the `.FON` file). That fits requirements-note offsets `+0x4c` (disk
information list) just before it.

### S12. Interrupt entry convention is not described

Phase 1 and the clock ISR call `KeUpdateSystemTime(TrapFrame, ...)`, and the dispatch design
installs raw handlers in `InterruptRoutine[3..7]`. How the kernel enters those slots
(which registers carry the trap frame, what the HAL stub may clobber, interrupt stack switch)
is not in the DDK. It must be read from the `halfxs` handlers before M3. Rust needs a
`global_asm!` entry stub for it. Say so, and list it with the other hand-written assembly
(cache routines, `ld`/`sd` helpers, TLB writes).

### S13. Count/Compare on IP7 is not unconditional (3.4.1, 3.5)

NEC VR5000 manual: mode bit 11 `TmrIntEn` decides whether the timer interrupt reaches IP7,
and the Int*[5] pin is ORed in. `o2-feasibility.md` already records "enabling needs boot-mode
bit 11 clear". The design drops the condition. Add it as a risk row and as a QEMU requirement
(6.2 item 5), with the failure signature (no `tick` lines) and a fallback (MACE compare timer, at
IRQL 3, too low for a clock but enough to bring up).

### S14. The `Single`/`Grouped` line map is over-built (3.4.2, 3.4.3, 8 row 3)

Report the `Grouped` IRQL for every source always. A source that really arrives on IP2 (IRQL 3)
then runs at a lower IRQL than its driver synchronises at, which is safe, and the unsafe direction
(reporting low, arriving high) disappears. This removes the second IRQL column, the
registry override, the CRIME-ID switch, the QEMU requirement to model both wirings, and unknown 3.

### S15. PCI config address wording (3.8)

"Device n selects as a one-hot bit in the address word" contradicts MACE 9.3.3: `CONFIG_ADDRESS`
is the standard mechanism-1 word (bus 23:16, device 15:11, function 10:8, register 7:2) and the
bridge turns the device number into a one-hot on `AD[17:11]` (device n at bit `11 + n`, which is what
the chips page describes for the error address). Writing the one-hot word would select nothing.
Devices 7 to 31 have no `AD` bit and master-abort; return "no device" without touching the bridge
for those slots (scsiport scans all 32).

### S16. Length

See "Cuts". About 300 of the 940 lines are duplication, firmware and QEMU requirements that belong
in their own plans, or later-stage detail.

## Nits

- N1. The rating words (derived, inferred, unknown) differ from the repo's six
  (established, observed, software expectation, inferred, approximation, unknown). Use the
  repo's; the research notes already do.
- N2. 3.4.2 says "the R5000 module carries an older CRIME". CRIME is on the system board, not the
  CPU module. The fitted revision is a board fact either way; reword.
- N3. 4.2 "transmit offset inferred": MACE Table 70 states it (`+0x00` write-only transmit, `+0x08` receive,
  `+0x10` control, `+0x18` status). The driver also needs control bit 1 (transmit enable) and
  bit 4 (clock inhibit, resets to 1); the byte state machine should name them.
- N4. 4.3 infers register contiguity. The DDK sample (`src/comm/serial/SERIAL.H`) defines
  `SERIAL_REGISTER_STRIDE` as a compile-time constant, default 1, so a shipped binary has the
  stride baked in. Cite that and drop "inferred".
- N5. 3.4.3 "the chips MACE page confirms IRIX uses ISA bits 8, 9, 11, 1" is garbled; the chips page says
  status bits 8 and 1 are tested. Delete or reword.
- N6. 3.8 "any other not supported" skips PCI I/O above 32 MiB (full I/O window at `0x1_0000_0000`).
  Harmless; mention it or cut the sentence.

## Gaps for milestones 1 to 4 (the requested list)

HAL exports: none missing. All 69 names match `halfxs.dll`. The kernel's UP import list needs
nothing else.

PCR fields: complete for the offsets the design uses. Add that `InterruptRoutine` handlers have a
calling convention (S12), and that the HAL checks the PRCB version (`halfxs` bugchecks
`MISMATCHED_HAL`, `0x79`, if `Prcb->MajorVersion != 1`); the design should at least say it
does or does not.

Loader block: `+0x30` configuration root, `+0x50` OEM font (S11). The kernel stack, PRCB and cache
sizes are the kernel's. Nothing else the HAL needs is missing from the requirements note.

Restart path: `HalReturnToFirmware` writes CRIME control `0x800` (bit 11). CRIME 1.5 Table 5-9
documents bit 11 as cold reset and marks the soft reset (bit 10) unused; CRIME 1.1 had both, and
whether bit 11 behaves the same there is the design's own unknown. A full-register write also
clobbers the other control bits (watchdog enable bit 9, juice mode 7:5, bits 13:12, which chips
shows IRIX sets for CPUs of implementation `0x23` and above); a read-modify-write is safer, and
the cache flush before the write should be stated. QEMU rejects the write today (6.2 item 4,
correctly listed).

## Contradictions with the owner's rules

- Rust for shipped code: no contradiction. Note the tool for `.pdata` generation is unnamed;
  say it is build tooling in the shoji repo's own language, not shipped. Hand-written assembly is
  unavoidable (cache, TLB, 64-bit MMIO, interrupt entry) and should be one `global_asm!` module.
- Containers: consistent (build in the shoji toolchain container, `mtools` there).
- Firmware as a Rust rebuild of SGI's PROM: section 6.1 asks for divergences (ARC numbers, 256 MiB
  RAM descriptors, colour SGR, FAT and ISO 9660 readers, byte-granular I/O, a virtual floppy). All
  fit the plan's "declared divergences" except the virtual floppy, which B1 removes. Say that
  `hinv` and the stock configuration tree are unchanged apart from the listed divergences.
- Hard rule on internal identifiers: S5.
- Plan: "real hardware does not drive design choices until the emulated system works". The design
  builds per-class lane policies, two interrupt maps and a revision switch to hedge hardware it
  cannot test. Choose the QEMU behaviour, label it an approximation in one function, move on
  (S14, and 3.1 below).

## Acceptance tests by milestone

| M | Concrete and testable on QEMU's O2? | Note |
|---|---|---|
| 1 | Mostly. Export, import and PE-flag checks are good. | Fix the `.pdata` test and "as before" (S8). |
| 2 | Yes, if the firmware and R5000 LE model exist. | Banner line is precise. |
| 3 | Partly. Bugcheck `0x7B` is a good marker. | Tolerance missing (S8). |
| 4 | Yes for text decode and keystrokes. | Blocked by B1, B2. |
| 5 | Yes for partition screen and restart. | Blocked by B2; no timeout. |
| 6 | Weakened by the "or". | Variables written by HAL must be read back by firmware: the one real test here. |
| 7, 8 | No: decoding by font cell fails on GUI text. | S7. |
| 9 | Yes (ARP). | Out of scope for this design (cut). |

## Cuts

About 300 lines, in order of size:

1. 6.1 and 6.2 (82 lines): move to the firmware design and the QEMU manual page. Keep a 15-line
   table of what each milestone needs from each. Several items have no milestone use at all.
2. 3.6 (59 lines): the VR5000 operation table repeats the manual. Keep the decision (secondary cache off)
   and the per-call table; cite the manual for codes. Save about 25.
3. 5.2 and 5.3 OEM disk (37 lines) plus `nt oem-disk` plus the firmware virtual floppy: replace with
   the patched CD (about 15 lines). Save about 25 (B1).
4. Section 8 risks (20 lines) restates inline "unknown" markers; keep the top five. Section 7's
   "discriminating tests" paragraph repeats 3.1. Section 9 exposure notes: shorten to five lines. Save about 40.
5. 3.1 table of five lane classes and a build-time `LanePolicy` per class (14 lines): one `o2hw`
   rule: 64-bit helpers for the 64-bit blocks, `lw`/`sw` for the rest, one constant per unknown.
   Save about 10.
6. 3.4.2 and 3.4.3 second IRQL column and `Single`/`Grouped` (S14). Save about 20.
7. 4.3 serial and 4.5 Ethernet (22 lines) and milestone 9: one "later" paragraph. Save about 20.
8. 4.4 display DLL (S1) and 3.5 profile row, `HalGetAdapter` bounce-buffer branch (3.7), 36-bit PCI
   window mapping, "Optional after the desktop" list. Save about 20.
9. "How to read the ratings" (16 lines): use the repo's six. Save about 14.

Do not cut: the interrupt table (3.4.3), the cache decision, the DMA flush table, the milestone
table, the unknowns that really block (lane, DMA view, GBE pixel order).

## What would change my verdict

If a trace of `SETUPDD.SYS` shows the OEM disk is read only through ARC after the loader phase,
B1 drops to should-fix and the patched CD is still the simpler baseline. B2 does not depend on a
trace: `[Map.SCSI]` has no entry that loads `aic78xx`, and an existing entry's identifier would
load a different driver.
