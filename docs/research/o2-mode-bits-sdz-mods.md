# What the sdz-mods O2 projects show about CPU byte order at reset

Status: research note, unreviewed. Two public hobbyist hardware projects were read
(source and schematic text only). Nothing was built, flashed or run, and no SGI machine
was touched.

Ratings: **established** (their source or schematic states it, or a specification we hold
does), **inferred** (follows from cited facts, nobody states it), **unknown**.

## Answer

1. **On a stock O2 nothing in software can make the CPU come up little-endian.** The byte
   order is a mode bit latched at power-on or cold reset. On the R5000 family it arrives
   from a mode PROM on the CPU module. On the R10000 and R12000 it arrives from module
   hardware over the system bus. Config.BE is read-only on the R5000, and the reverse-endian
   bit in Status only flips user mode. Established, except the O2-specific wiring of one R5000
   pin (below).
2. **The sdz PROM emulator can choose big or little per boot, but only by a person
   (or a script) talking to its USB serial port**, and only for R5000-class modules. It
   has no jumper and no input from the running O2. Established.
3. **It does not cover the R10000 or R12000 at all.** Its own text says those modules are
   configured by SysAD bus straps, not a PROM. Established as the authors' statement;
   unverified by anything in their repository.
4. **Dual-boot IRIX and NT on one O2 is therefore possible only on an R5000-class module,
   and only with a hardware modification** (desolder the module's mode PROM, fit the
   emulator). Ruling 11 forbids that, and its text names "O2 mode PROM" as the case it
   means. Whether the O2 chipset then runs a little-endian CPU is separately unknown.

The ISP project programs the 512 KiB system flash and is useful for the PROM-layout work, but
it says nothing about CPU mode.

## Sources

Both repositories were fetched into the Library as individual files, pinned to a commit
(the tooling takes web documents, not clones). Neither repository carries a licence file, and
GitHub reports none, so by default all rights are reserved: the files are for reading, and
nothing from them is copied here. Each row's note records "licence: none stated". Project decision, 2026-11-26 (relayed by the maintainer): leverage sdz-mods directly and
treat its licence as fine, so the O2 control channel extends its firmware and board with attribution ([authentic-firmware, section 11.8](../designs/authentic-firmware.md#118-o2-choosing-the-byte-order-from-the-running-machine)). That is our policy, not a grant from sdz. This note itself still copies nothing.

| Repository | Commit | Files held (under `docs/library/cache/prom/sdz-mods/`) |
|---|---|---|
| `sdz-mods/SGI_O2_CPU_PROM_EMULATOR` | `810009d1c483` (2026-04-02) | README, both schematic PDFs and Eagle schematics, bill of materials, firmware source and build files |
| `sdz-mods/SGI_O2_PROM_ISP` | `2507af6fd810` (2026-04-30) | README, schematic PDF and Eagle schematic, bill of materials, firmware source and build files, host tool |

Not held: board layouts, gerbers, pick-and-place files, prebuilt firmware images and the
installation photographs (large, and nothing in them answers these questions). Both
landing-page rows stay `candidate` in the manifest; the file rows carry the fetched state.

Citations below are `E:` for the emulator tree and `I:` for the ISP tree, with a file and
line. The firmware file is `E:O2_CPU_PROM_EMULATOR.c`.

## 1. CPU modules covered

| Module | Covered | Evidence |
|---|---|---|
| R5000 | yes, three stock profiles plus custom | E:README.md:3, 49; E:O2_CPU_PROM_EMULATOR.c:2283-2291, 2294-2299 |
| RM5200 family (as RM5271) | yes, four stock profiles plus custom | same menu; the part is named RM5271, not RM5200 |
| RM7000, A, B, C | yes | same menu |
| RM7900 (RM7965 mode bits), SR71010A | yes (beyond what any O2 shipped) | same menu |
| R10000, R12000 | **no** | E:O2_CPU_PROM_EMULATOR.c:1149 |

Established. The firmware's own `info` text says R10000 and R12000 modules are "configured
through SysAD bus strapping", set by an FPGA on older module revisions and by resistor
straps on later ones with an ASIC. That is one line in a help string. The repository holds no
schematic or photograph of an R10000 module to back it, so treat it as the authors'
statement.

This disagrees in mechanism with the CRIME 1.5 specification we hold, which designs the
R10000 word as a 64-bit serial ROM on the CPU board, read by CRIME through two mode pins and
replayed over SysAD (`docs/library/cache/sgi-hw/o2-CRIME-spec.pdf`, PDF pages 217-218,
Figure 8-1, and page 226). That document is a June 1997 design spec and calls the R12000 case
"anticipated". The hardware reports are later and hands-on. Either way the word comes from
the module, not from a register. `o2-feasibility.md` rates the CRIME mechanism
"established"; it should read "design intent, shipped modules reportedly differ".

## 2. What supplies the mode bits, and in what format

On the R5000-class modules it is a small serial mode PROM.

- **Part and socket.** The emulator replaces an eight-lead PROM: its flex-cable adapter board is
  named for an 8-pin small-outline package and exposes data, clock, enable, output-enable
  and supply nets (E:`1.SCH&BRD/O2_CPU_PROM_EMULATOR_FFC_A00.sch`, nets `PROM_DATA`,
  `PROM_CLK`, `PROM_CE`, `PROM_OE`, `PROM_VCC`). E:README.md:6 calls the originals one-time
  programmable parts. Established. The exact manufacturer part number is not stated.
- **Wire format.** A fixed 256-bit stream. The first bit out is stream bit 0
  (E:O2_CPU_PROM_EMULATOR.c:60). The CPU supplies a clock of about 700 kHz (header comment,
  line 8), and an output-enable line from the system gates the transfer. When that line drops, the
  emulator stages bit 0 and turns on its data driver. When it rises again, the emulator
  advances to the next bit on every rising clock edge and parks the data line low after bit
  255 (lines 1246-1270, 4000-4040). The data driver is on only during a transfer. Established.
- **Endian bit.** Stream bit 8 for R5000, RM5271, RM7000 family and SR71010A; stream bit 1
  for RM7900 (lines 556, 729, 786, 843; the RM7900 prompt at 2092 calls it "preBigEndian").
  Value 1 is big-endian. Established. I decoded all 29 stock profiles in the source: every one
  has the endian bit set, so little-endian exists only through the "custom" path.
- **NEC cross-check.** The NEC VR5000 manual says the R5000 reads this stream at power-on,
  that stream bit 8 selects byte order, and that the bit is ORed with a separate `BigEndian`
  input pin (`docs/library/cache/mips/nec-vr5000-user-manual-200104.pdf`, PDF page 220, field
  table; page 267, section 15.11). To get little-endian, bit 8 must be 0 **and** the pin
  low. Whether the O2 module ties that pin high is unknown from anything held here (see
  section 4).

On the R10000 and R12000 the format is the CPU's own: 25 mode bits taken from `SysAD[24:0]`
during reset, with bit 15 the memory endianness and bits 24:0 copied into Config
(`docs/library/cache/mips/r10000-users-manual-v2.0.pdf`, section 8.5, Table 8-1; section 14.14,
Table 14-15). This is already recorded in `docs/datasheets/o2-r10000-module.md` in the
Launcher repository. Established. Who drives those bits on a shipped module is the
disagreement in section 1.

## 3. Can the emulator pick the mode word per boot

Yes, but only through its USB serial console. Established, from E:README.md and the firmware.

- **How.** The emulator appears as a USB serial port. Typing `setup` walks a menu: pick a CPU
  type, then either one of the stock profiles or "custom", where each mode field is a separate
  prompt, with endianness the first prompt for the RM7900 and the third for the others
  (E:README.md:48-169; firmware prompt text, e.g. lines 1482-1485 and 2092). The result is
  saved to the RP2040's flash (lines 1104-1145) and sent at the next reset
  (E:README.md:14, "piped out immediately").
- **What is stored.** One active CPU type and profile, plus one custom bit string per CPU
  type (the saved record at lines 385-408). There is no second slot and no toggle, so
  switching byte order means re-running a menu path each time. Established.
- **Triggers.** The only hardware inputs the firmware reads are the CPU's clock and the
  output-enable line (pins at lines 49-54; used at 4000-4090). A tactile switch on the
  board is wired to the flash chip-select, which looks like the boot-select button (schematic
  net `QSPI_SS`; inferred). The `CFG1`-`CFG3` nets belong to the power regulator, not to
  mode selection (inferred). No jumper, no input from the O2's running software, no signal
  that depends on what the system last booted. Established for the firmware as published.
- **Power.** The USB cable can stay connected, or be removed, with the O2 on or off
  (E:README.md:12). So a host script could re-configure it between boots. Inferred: the
  README describes hand use; no script exists in the repository.
- **Unverified.** Neither README nor firmware says anyone booted a little-endian O2. The
  menu offers the choice because the CPU defines it.

## 4. Any software path on a stock O2

None found. Ratings per piece:

- **CPU Config.BE.** Read-only; "software cannot change the endianness of the System
  interface" (NEC VR5000 manual, section 15.11, PDF page 267). For the R10000 the Config
  endian field is set from the reset-time mode word, and the manual lists no write path
  (section 14.14). Established.
- **Status reverse-endian bit.** Flips byte order for user mode only; exceptions and the
  kernel keep the reset-time order (R10000 manual, CP0 Status description; NEC manual
  likewise). So it cannot give a little-endian NT kernel. Established.
- **CRIME cold reset.** A CRIME control-register bit restarts the system through a power-on
  reset, which re-reads the same module-held mode word and returns the same order
  (`o2-feasibility.md`, citing CRIME spec pages 114-115). Established. It does not select a
  different word.
- **PROM and OS.** The shipped PROM is a consumer of the already-latched state. Nothing in
  the sdz material shows firmware or an OS influencing the CPU's reset inputs. Inferred
  from absence; I did not search the PROM image for this.
- **The R5000 `BigEndian` pin.** The one loose end. The NEC pin exists "to change the
  addressing mode without rewriting the mode ROM". If the O2 module routes it to a signal
  the system drives, a system-side switch would exist. No document held here shows the
  module wiring; the sdz emulator board sees only the PROM socket. Unknown. Checking that
  needs an R5000 module's schematic or continuity checks on one, neither of which this
  research can do.

## 5. What the ISP project shows about the system flash

The ISP is a USB bridge to the O2's 512 KiB parallel flash (an 8-bit-wide, 5 V Atmel part).

- **Device and size.** AT29C040A, 512 KiB, 256-byte pages (I:`7.FIRMWARE_SRC/O2_PROM_ISP.c`
  lines 4, 36-38; bill of materials `AT29C040A-12TC`). This matches the AT29C040A U203
  photographs recorded in `docs/datasheets/o2-prom-rom.md` of the Launcher repository.
  Established.
- **Programming.** Each page write is preceded by a three-byte software-data-protection
  unlock sequence (firmware header, lines 18-19, and `flash_unlock_for_write` at line 214). The firmware accepts text commands (version,
  flash, verify, dump, reboot-to-loader) with 4 KiB binary chunks, acknowledged one at a
  time (header lines 6-16; I:`8.HOST_TOOL/O2_FLASH_PROM.py:31-32`). A whole-chip rewrite is
  always 128 chunks; short files are padded with 0xFF (host tool lines 140-143).
  Established.
- **Bus isolation.** Four bus-switch chips isolate the flash from the O2 bus unless the
  programmer owns it. A schematic note says the switches follow which side is powered (board
  on, USB attached, programmer idle gives system access). I:`2.SCH_PDF/O2_PROM_ISP_A00.pdf`.
  The README says dump and flash work "with the system on or off" (I:README.md:3).
  Established for the stated behaviour; the electrical detail was not checked.
- **Image layout.** The host tool treats the flash as a chain of segments (host tool lines
  335-415). Each segment starts at a 0x100-aligned offset with a 0x40-byte header that holds
  the text tag `SHDR` at byte 8, a big-endian 32-bit segment length at byte 12, a name length
  at byte 16, a type byte at byte 18 and the name from byte 20. The header's 32-bit big-endian
  words sum to zero, and each segment body's words also sum to zero. The tool locates the
  segment named `env` and rewrites it. Established, in the sense that the tool works on dumps
  of "IP32_418_dump.bin", i.e. PROM 4.18, per I:README.md:28. I did not validate the layout
  against a real dump.
- **Environment segment.** NUL-terminated `key=value` strings, zero-padded to the old length
  with the last four bytes holding the checksum correction (host tool lines 417-470). The
  tool refuses if the new text will not fit, so the segment does not grow. Established.
- **Caveat the author records.** After flashing, `setenv -p` and `resetenv` from the PROM
  prompt probably stop working, even when two working boards swap flash chips
  (I:README.md:92). That suggests a board-specific piece outside the flash (the Dallas part
  the install steps tell the user to move). Inferred; the authors do not say what.
- **Nothing about CPU mode.** The flash holds firmware and environment text. The ISP never
  touches the CPU module or the mode PROM.

## 6. Is a dual-boot O2 possible

| Route | Possible | Why |
|---|---|---|
| Stock hardware, R10000 or R12000 module | **No** | The word is a reset-time bus protocol driven by module hardware (CRIME's serial ROM per spec, FPGA or straps per sdz). No register changes it. Status reverse-endian is user-mode only. |
| Stock hardware, R5000-class module | **No** by evidence | Only the mode PROM and the CPU's `BigEndian` pin decide it; nothing held shows that pin being driven by software. A software path exists only if the module routes that pin to something the system can drive: unknown. |
| sdz emulator fitted, R5000-class module | **Mechanically yes** | Per-boot choice by USB serial (section 3). It needs the module's `BigEndian` pin low, a rebuilt PROM that behaves in either order (the existing byte-order notes cover the reset-vector point), and a little-endian-capable CRIME/MACE/GBE path: documented as unsupported, B3 in `o2-feasibility.md`. **This is a hardware modification, which ruling 11 forbids.** Ruling 23 also says the goal is hardware-authentic models, not running on real hardware. |
| Emulator, same rebuilt PROM | **Yes, as a model parameter** | The byte order is the machine's reset input, not something the PROM chooses. That matches how `o2-little-endian.md` already treats it. It is a declared divergence from what a stock module offers. |

For the owner: the conflict is narrow and explicit. "Same PROM, IRIX big-endian and NT
little-endian, on one real O2" needs an R5000-class module and a fitted mode-PROM emulator,
which is exactly the modification ruling 11 excludes. Either ruling 11 gets an exception for
the O2 mode PROM (the replan's open question 11 names it), or "boots both" means the
emulator model only.

## What would settle the unknowns

- Whether the O2's R5000-class module ties the CPU's `BigEndian` pin: a module schematic,
  or a high-resolution photograph with traced pin; not available.
- Whether shipped R10000 modules use a serial ROM, an FPGA or resistor straps: a module
  photograph showing the mode part (ruling 23 defers this) or an SGI service sheet.
- Whether CRIME/MACE work with a little-endian R5000 in hardware: nobody has shown it; only
  a hardware experiment (which ruling 11 and the machine-access rules gate) can.
