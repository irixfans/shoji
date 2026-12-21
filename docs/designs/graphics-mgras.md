# IMPACT (MGRAS) drivers: miniport, display DLL, OpenGL driver and the STOP-screen take-back

Status: design, 2026-11-27; status lines revised 2026-11-30. Built so far: `mgras-defs` (pinned register definitions, gr4 `077eb45`) and the chip crate `crates/mgras` (identity and lane probe, numeric packet writer, six-write fill, glyph rows, read-only state check), host-tested on a recording double ([graphics notebook](../notebooks/graphics.md), 2026-11-29; [crate README](../../crates/mgras/README.md)). Built since (2026-12-04, [graphics notebook](../notebooks/graphics.md)): `mgras.sys` and `mgras.dll` in [`drivers/mgras`](../../drivers/mgras) and [`drivers/mgras-dll`](../../drivers/mgras-dll), the stage's board scan and display node, and the boot check `origin2000-impact-desktop`, which boots NT to the desktop on QEMU's `sgi-mgras` SI board (step 2 of section 12, without `mgras-punt.dll`'s hash comparison; the gdi-scene, OpenGL and STOP checks and the HAL head came after, as the later sentences say). Built since: `mgrasgl.dll` in [`drivers/mgras-gl`](../../drivers/mgras-gl), the CPU path of section 7.1 drawing through the board's solid fills (check `origin2000-impact-gl-scene`, [notebook](../notebooks/graphics.md), 2026-12-04), not the board's own GL (requests I1, I2, I6, I7). Built since 2026-12-10, host-tested and not run on a guest: the user's microcode load by the miniport (host-interface and engine images, the revision probe from SGI's program in the user's copy of IRIX, the five table-load destinations from the listing), the install step that copies those files from the user's IRIX media ([`irixfw`](../../tools/ntsetup/irixfw)), the `TOKENS` sub-escape through `mgras.dll`, and an `mgrasgl.dll` head that sends each context's GL tokens to the board with the CPU still drawing the frame. Built since 2026-12-18: the STOP take-back, done by the HAL's head (`mgras::take_back`, section 8) rather than by `HwResetHw`, with the checks `octane-impact-stop-cut` and `origin2000-impact-stop-cut`, both passed on 2026-12-18. Not built: the board's frame output and swap, texturing and the rest of this page. This page is the detailed design of the
IMPACT row of [graphics](graphics.md#44-impact-mgras-fourth): the miniport `mgras.sys`, the display DLL `mgras.dll`, the OpenGL installable
client driver (ICD) `mgrasgl.dll` and the kernel half between them ([D-0033](../decisions/D-0033-own-display-dll-per-head.md),
[D-0036](../decisions/D-0036-full-opengl-icd-on-every-head.md), [D-0037](../decisions/D-0037-graphics-driver-names.md)). The register facts and
their older ratings stay in [big-iron-graphics section 4](big-iron-graphics.md#4-impact-mgras); where this page and that one disagree, this one is newer and says why.
It is written for real board drivers: command FIFO and DMA, microcode loading, context switching and the ICD's kernel half. The CPU rasteriser in
[`gl-core`](../../crates/gl-core) appears only as the safety net under them.

## 1. Answer first

- **One board, three levels of what the host can use**, set by which SGI microcode is loaded (section 4). Level A needs none, B needs the host-interface microcode and C the geometry-engine microcode as well. Everything the NT desktop needs is level A. Board OpenGL is levels B and C.
- **The desktop driver is level A and is ready to design to code.** Fills, pushes and copies are in section 6 (copies are not hooked). The first proof needs no open RE request.
- **The ICD is the long pole and it is gated on microcode, not on the CPU.** `gl-core` as it stands gives a working level-A OpenGL (CPU geometry and raster, frame sent
  to the board by burst write) on the day the DLL works. Board OpenGL needs SGI's host-interface and geometry-engine programs loaded from the user's own IRIX media
  ([D-0015](../decisions/D-0015-graphics-scope.md): a driver may load SGI's microcode as IRIX does), and no gr4 page yet gives the load sequence (request I1).
  I do not recommend an intermediate "CPU geometry, board raster" back end; section 7.1 says why and names the gate that would reverse that.
- **STOP screens use IRIX's own take-back, not a pad.** gr4 shows IRIX never pads or abandons a cut command: after a crash it resets the board and runs the whole start-up again
  (gr4 `0402d98`). The HAL's head does that on `driver_ran`, bounded (`HwResetHw` only stops the refresher), and then draws in the PROM's text mode. This amends the pad-to-wire-length rule in
  [graphics section 6](graphics.md#6-hand-off-and-stop-screens) for IMPACT, and removes the separate "post-driver" drawing mode that
  [big-iron section 3.4](big-iron-graphics.md#34-stop-screens-after-logon) asked for on this family.
- **No IMPACT board can be read for this work.** The owner's SGI systems are an Origin 350, an Octane2 and an O2; none holds an IMPACT board. Every claim stays a reading
  of gr4, OpenBSD and published documents, and QEMU's `sgi-mgras` is a bench, not a source ([D-0016](../decisions/D-0016-driver-sources-ruling-24.md)).
- **New shared pieces this family wants** (section 10): a HAL service for XIO widgets, a STOP-screen block, a hardware-ICD kernel half in `gdi-core` and a fine-grained back-end trait in `gl-core`. The generated-definitions crate exists.

## 2. Rules, sources and what was not opened

Ratings are the six of the other designs: **established** (a published document says so), **observed** (a shipped binary, capture or run shows it), **software expectation**
(a public driver or shipped SGI software relies on it), **inferred**, **approximation**, **unknown**. gr4 grades what a shipped binary does as established; here that is observed.
Nothing in this page is a hardware measurement.

| Tag | Source and revision | Read |
|---|---|---|
| gr4 | `gr4`, branch `origami-re`, `ba189b7` (the take-back page is `0402d98`) | the prose pages: `devices/mgras/` (`board-facts`, `board-identity`, `prom-handoff`, `packed-colour`, `two-re`, `visual-buffers`, `raster-reference`), `devices/re4/2d-transactions.md`, `devices/te1/texture-path.md`, `devices/hq3` and `ge11` READMEs and `ge11/GE11.h` and `hq3/HQ3.h` comments, `software/kernel/` (`hq4-host-interface`, `hq4-image-write`, `ioctl-requests`, `display-timing`), `software/opengl/gl-commands.md`, `software/xsgi/default-video-format.md`, `questions/README.md` (by heading) |
| cobalt | `cobalt` `ee393a3` (descends from `630b409`) | `software/windows/nt-opengl-icd.md`, `opengl-escapes.md`, `nt-display-driver-video.md` (head), `devices/cobalt-graphics/nt-software.md`, `family-comparison.md` sections 1, 5 and 6 |
| OpenBSD | `the-machine-hall/openbsd-sgi` `2df91d80c104`: `impact.c`, `impactreg.h`, `impact_xbow.c` | through gr4's pages and the Library's `openbsd-sgi` root (the `impact_cmd_fifo_write` hit confirms the revision) |
| Published | OCTANE Technical Report, Indigo2 IMPACT Owner's Guide 007-2849-004, *OpenGL on Silicon Graphics Systems* 007-2392-002, Octane IDE Reference Guide 108-0217-002 | through gr4's `board-facts.md` and `visual-buffers.md`, which cite page numbers; not re-read |
| ICD kit | Microsoft, *OpenGL Installable Client Driver Reference Guide* 1.101 | through [nt-opengl-icd-era](../research/nt-opengl-icd-era.md), which cites the Library copy; not re-read |
| This repository | `3f90790d`: `gdi-core`, `gl-core`, `newport`, `crime`, `mmio`, `hal-display`, `drivers/newport*`, `drivers/crime*` | read, to fit the design to what exists |
| Bench | QEMU `sgi-origami` `ef0dfe233d2`: `docs/system/mips/sgi/hardware/mgras.rst` | the page only |

Not opened: IRIX source, gr4's source submodule and its `decomp`, `disasm` and `asm` trees, any SGI binary, leaked Windows source, the WRK, cobalt's submodule. Exposure:
gr4's prose pages carry facts their writers took from restricted source and shipped binaries (the take-back and PROM pages name source files). I read the pages only. This page
repeats no source path, routine name or table from them, only register offsets, word values and field facts, which gr4 states as hardware facts. A page that rests on source and not on a shipped image
is rated software expectation here, not observed. The cobalt notes describe SGI's x86 Visual Workstation drivers and are used for architecture only (the Visual Workstation port has its own translation method, which this page does not use).

## 3. The boards and where they sit

| Board | Host | Parts | Ratings and source |
|---|---|---|---|
| Octane SI | Octane (IP30), widgets 9 to 12 | 1 GE11, 1 RE4, 2 PP1, 12 MB pixel memory, no texture | established (OCTANE report Table 4.1; gr4 `board-facts` 25) |
| Octane SI with texture | same | + 1 TE1, 4 MB texture RAM | established (same) |
| Octane SSI | same | 2 GE11, 2 RE4, 4 PP1, 24 MB | established |
| Octane MXI | same | SSI plus 2 TE1, 8 MB texture RAM (4 MB each) | established |
| E-series (SE, SSE, MXE) | same | same counts, later parts; report as ESI, ESSI, EMXI | established for the names (007-3852-001); inferred for the parts |
| SI Viz Console | Origin 2000, SGI 2100 (IP27), XIO slots 3 to 12, one a system | inferred to be a Solid IMPACT set | established that it shipped; inferred which board (gr4 `origin-xio-slot`) |
| Solid, High, Maximum IMPACT | Indigo2 (IP22 or IP28), GIO64, HQ3 | one, two or three boards; texture option board | established (007-2849-004). **Not a target**: see below |

Every board is one XIO widget with part `0xc003` (software expectation, the diagnostic's probe) and manufacturer `0x2aa`, a 2 MiB window, no host-addressable pixels (inferred from a negative:
no aperture in any map, OpenBSD's `mmap` entry fails). Counts of engines are read from the board: GE count from the word at `0x072488`, RE count and product from `0x072408`, texture fields per raster path,
HQ revision from the word at `0x000000` (inferred, gr4 `board-identity`). A plain SI's product value is unknown (no capture decoded); the miniport reads counts, never infers them from a name.

**Indigo2 IMPACT is outside this design.** Its host interface is the HQ3 offset group (`0x070000`; software expectation, OpenBSD `has_hq4`) that no page lists, its host is a GIO machine with the windy HAL, and the
Indigo2 IMPACT R10000 (IP28) is not plausible for NT at all ([ip22-ip28-feasibility](../research/ip22-ip28-feasibility.md)). Everything here says HQ4. The seam is one place: the register-offset set
the chip crate selects by revision. If an Indigo2 host ever runs NT, request I9 reopens it.

**Benches.** QEMU's Origin 2000 with `-device sgi-mgras,slot=io3,product=si` (NT already boots there with a serial console; the IP27 HAL hands out the widget window), then QEMU's Octane
(NT there is emulator-only). The Octane is the authentic host of these boards and the Origin 2000 the only host where NT runs today, so the bench order is the Origin 2000 first.

## 4. What the host can reach: three levels

| Level | Loaded | The host can | Rating |
|---|---|---|---|
| A | nothing (what both PROMs leave) | write numeric register packets (a nine-bit register selector in bits 48:40, an execute mark in bit 50, a 32-bit value) to the command window: block fills, glyph rows, the block and burst writes of section 6, raster state | software expectation (OpenBSD runs this on an Octane; gr4 `2d-transactions`); the PROMs' own console uses it with no microcode (established from source, gr4 `prom-handoff`) |
| B | host-interface (HQ4) microcode (the HQ3 header gives a 6K-word microcode RAM; HQ4's size is not stated) | additionally: GL command tokens (header classes, state, begin/end), DMA from host memory (descriptor bank, kick), the context-switch transaction, the swap command, queries and fences, display-list DMA | observed that IRIX loads it and uses these (gr4 `gl-commands`, `hq4-host-interface`); whether any of DMA needs it is request I2 |
| C | + geometry-engine (GE11) microcode, `ge11.bin` (0xE800 twelve-byte words) | additionally: matrix stacks, lighting, clip, viewport and primitive assembly on the board; pixel format conversion | observed (gr4 `GE11.h` notes; the client sends application values unconverted) |

The PROMs load no microcode at all; the PROM library compiles its download routines out (software expectation, source). So A is what a PROM-started board gives for free, and B and C are the
miniport's job. Only A needs nothing SGI-copyrighted. B and C read SGI's files from the user's IRIX media at run time ([D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md),
[D-0015](../decisions/D-0015-graphics-scope.md)), copied by disk preparation next to the other microcode ([setup-media-and-disks](setup-media-and-disks.md)); nothing is embedded or committed.

**The load sequence is not written down.** gr4's `GE11.h` records an inferred sequence (word `n` to a diagnostic window as three 32-bit stores, word 0 written again to reset the program counter,
then a GO write; the read-back mask and latency are unknown) and the host-interface microcode RAM at `0x40000` with its program counter at `0x46000` and a stall bit in the config word. No page
gives the host-interface sequence, which file the kernel picks for HQ3, HQ4 and each GE revision, or how it verifies. Request I1.

**Byte order and lanes, the worry for a little-endian CPU.** The board decodes its window big-endian (software expectation; QEMU's page says so too and is not evidence). gr4 records two bits in the
GIO configuration word IRIX writes, `host_big_endian` (bit 0) and `display_bus_big_endian` (bit 1), both inferred, and says the formatter converts host pixel formats "with hardware endian and byte swizzling"
(inferred, header comment). What a little-endian R10000 or R5000 produces on the wire for a 32-bit store at offset `n` or a 64-bit `sd` through the Hub, Crossbow or HEART is
unknown for every XIO board ([octane-nt-platform](octane-nt-platform.md): HEART's and Crossbow's registers for a little-endian CPU are unknown). Design response: the chip crate holds one lane rule, as
`crime::rule` does, chosen by a probe at attach: read the 32-bit identity word at `+0` (revision in bits 31:28, part `0xc003` in 27:12, manufacturer `0x2aa` in 11:1; its relation to the widget identification word at `+4` is unknown) under the candidate rules and take the one that matches.
A 64-bit store's lanes cannot be probed by reading, since a packet executes; request I8 asks whether the `host_big_endian` bit is the lever and what the formatter does. Until it is answered the
numeric packet path rests on the same "lanes passed through" approximation as the CRIME driver ([architecture section 4](../architecture.md#4-byte-order-per-machine)) and says so.

## 5. The miniport `mgras.sys`

A VideoPort miniport like `newport.sys` ([drivers/newport](../../drivers/newport)): it finds the board from the display controller node's configuration data
(`VideoPortGetDeviceData`; a block of little-endian words, version first, then widget number, window address, size, mode and the lane rule the stage found), maps the 2 MiB window
through the address the HAL wired (no kernel patch, [D-0007](../decisions/D-0007-ip27-hal-patches-nothing.md)), sets modes, answers the standard video requests and exposes three private ones
to the DLL: the register window and lane rule (as `IOCTL_REGS`), `IOCTL_SAY`, and the STOP block of section 8. It has no refresher and no timer. It never touches pixels.

### 5.1 Attach, identity and refusing

1. Read the identity word at `+0` and check part `0xc003`. Read the board words of section 3 and keep the engine counts. A board that does not answer within a bounded time makes the miniport refuse to start; the
   machine stays on the HAL's serial console, as every other head does. (software expectation: OpenBSD attaches only when the firmware reports the board alive.)
2. Run the lane probe (section 4).
3. Read what the firmware left, bounded: FIFO level at `+0x020008` (low byte; zero is empty), host status at `+0x020000`. Do not assume a PROM ran. On an Origin with `console=d` the IO6 PROM returns before touching any
   board (observed in the shipped image's console test, gr4 `prom-handoff`), so the board is at power-on state; on an Octane the PROM initialises it and blanks it (software expectation, source). Both are handled by section 5.2.

### 5.2 Bring-up and what the PROM leaves

When a PROM started the board (graphics console on an Origin, any console on an Octane) it has done: link reset, host-interface set-up with **zero** geometry engines, DAC, raster and pixel-processor synchronisation, video timing for the
monitor ID (1280x1024 at 60 Hz; 72 Hz for monitor IDs 1, 9 and 11), colour map identity ramp, raster state, screen cleared, and the textport: window ID 0 in 8-bit colour index, display enabled (established from source,
gr4 `prom-handoff`). It left FIFO thresholds equal to OpenBSD's, scan-out pointers at main buffer page `0x240`, the cursor on, and the DMA and page-list registers untouched. A driver that wants 24-bit RGB must rewrite only the XMAP
main mode of window 0 (OpenBSD writes `0x7a4`), the PP1 fill mode and fill mode per draw, the packed colour, and the cursor control if the cursor should stay off (gr4 `prom-handoff` and `packed-colour`; software expectation).

The miniport does exactly that for the desktop, and no more at level A. It records what it found so `HwResetHw` can compare.

The **cold path** (serial console on an Origin) is the same sequence IRIX runs after a crash, section 8, plus the timing load. It needs a timing record. The PROM's own are in kernel data and the format
files are on the user's media (`usr/gfx/ucode/MGRAS/vof/*.sdb`, gr4 `default-video-format`, `display-timing`); both are SGI data. The first version therefore **does not do a cold start**: it refuses, as big-iron says, until
the owner rules on where a timing record may come from (section 13, question 1).

### 5.3 Modes

| Mode | Source | Notes |
|---|---|---|
| 1280x1024 at 32 bits | the PROM's timing, window 0 switched to the RGB visual | the first mode; the visual OpenBSD drives (format field 4, colour-map block 29); that format 4 is an ordinary single-buffered display format is only inferred |
| 1280x1024 at 8 bits, palette | the PROM's own state, no write | the textport's mode. Palette through the colour maps (8,192 entries per map, block 0). How host pixels pack in this mode for the burst write is unknown (request I4) |
| other resolutions and rates, 16 bits | the video format files on the user's media (D-0034), after request G5 | none offered before G5 |

Colour depth is a per-window mapper setting on this family (inferred from the chips' roles, [graphics section 3.3](graphics.md#33-modes-without-the-proms-mode)), so changing depth at the boot timing needs no timing change.
The mirror's pixel format is set to the board's word: red in bits 7:0, green in 15:8, blue in 23:16 (`BI_BITFIELDS` masks `0x0000ff`, `0x00ff00`, `0xff0000`), so a push copies words and never swaps channels (packed colour order: software
expectation, OpenBSD and gr4 `packed-colour`).

### 5.4 Interrupts: poll first

The board raises four crosstalk interrupts (general, low-water, retrace, error) at a destination the driver programs into three words at `0x011060` to `0x011070` (target widget, address, three packed vectors) and two more at window
offsets `0x30` and `0x38` (observed in what IRIX writes; the roles are inferred, gr4 `hq4-host-interface`). Nothing in the desktop path needs one: the FIFO is polled and the DLL waits on status words. The first version masks everything,
as [big-iron section 7](big-iron-graphics.md#7-cross-family-decisions) says. The interrupts that a hardware ICD needs are the context-switch handshake (status bits 19 and 28), the swap finish (bit 10), retrace, FIFO low-water, and the error sources.
Whether those status bits read without their enables is unknown (request I9); if they do, polling covers all but retrace. Retrace needs a vector, so the HAL service of section 10 allocates widget interrupts. Error interrupts are logged, never fatal to the machine.

### 5.5 DMA

Not in the first version. The sequence is written down for both hosts (gr4 `hq4-image-write`, summarised in [big-iron 4.2](big-iron-graphics.md#42-frame-buffer-and-dma)): translation table of 4 KiB pages, three mode words at `0x040918`, `0x040920`,
`0x040928` that the PROM never writes, control commands in the privileged window `0x130400`, cache flushes, the kick. The host address a widget presents is the physical address unchanged with the node number inside it
(established for IRIX's rule; IP27 entries are 64 bits, IP30's 32, selector probably bit 22 of `0x040918`, inferred). Three things block it: whether the scan-width and DMA-type control commands need microcode (I2), what the unwritten mode-word bits mean, and
the HAL helper that turns a physical address into the widget form (section 10). DMA is the push that costs no CPU stores per pixel, so it is a later optimisation of the desktop and the transport of GL display lists.

## 6. The display DLL `mgras.dll` on `gdi-core`

`mgras.dll` is [`gdi-core`](../../crates/gdi-core)'s `Platform` over a new `Chip` in the chip crate `crates/mgras` (`mgras::gdi`, laid out like `newport::gdi` and `crime::gdi`). The mirror, dirty-rectangle merge, `Counted` store counter,
the `Drv*` glue and `IOCTL_SAY` are used as they are. A build with every hook punting (`mgras-punt.dll`, like `crime-punt.dll`) is the reference whose screen hash the accelerated build must equal.

**The one thing the chip must provide is `push`**, and here it is the burst write. A rectangle of 32-bit pixels is: raster-engine set-up once (transfer masks all ones, transfer size and counters, pixel format with component order ABGR,
corners, pixel-processor command 3, fill mode block type 5, window origin, transfer control with start last), then per row a pixel-command header and 64-bit stores of two pixels (software expectation, gr4 `hq4-image-write`; it is the diagnostic's
no-DMA, no-geometry-engine path). A frame is 655,360 stores and 1,024 headers. Rectangle runs (six staged stores per run of one colour) are the cheaper form for flat areas and are chosen by the push per row when a run is long. Which of these needs
host-interface microcode is request I2: the PROM sends only the formatter-mode write, so it is **unknown** that the burst write works at level A. The fallback that is known to work at level A is rectangle runs, one per run of equal pixels, and the push uses it
until I2 or a bench run shows the burst write works; the bench proves only that the model accepts it.

| DDI call | Board path | Punt |
|---|---|---|
| `DrvBitBlt`, solid brush, `PATCOPY` | the six-write fill: pp1 fill mode, fill mode, packed colour, the two corners (inclusive, x in the high half), the alias write `0x18` with execute (software expectation) | `EngBitBlt` on the mirror, then push |
| `DrvBitBlt`, other brushes and ROPs | none: the fill-mode logic-op field (3 copy, 6 xor) is known, patterns are not | same |
| `DrvBitBlt`, `SRCCOPY` screen to screen | **not hooked.** OpenBSD repaints rather than copying because board copies are unreliable; no gr4 page documents a copy path (request I5). The mirror copy is pushed | same |
| `DrvCopyBits` host to screen | the burst write above | same |
| `DrvTextOut` | opaque rectangle by fill, then glyph rows: CHAR_H and CHAR_L stores after the armed rectangle, widths 1 to 8 one arm and a row byte per execute, 9 to 16 an arm and two stores per row (software expectation, gr4 `2d-transactions`). **Gated on I4**: the background is written as a 4:8:4 component word whose board-side expansion is unknown, and no transparent glyph mode is documented, so exact backgrounds are not guaranteed. Widths over 16 are not described | push the text rectangle |
| `DrvStrokePath`, `DrvFillPath`, `DrvPaint` | horizontal and vertical one-pixel lines and rectangular regions as fills | same |
| `DrvSetPointerShape`, `DrvMovePointer` | VC3's 64 by 64 two-bit cursor engine, loaded through its SRAM; `Pointer` (AND/XOR up to 32 by 32) maps onto it. The cursor is on from the PROM; control is one index word. **Gated on I7**: no VC3 register page exists, only a header | engine cursor into the mirror, cursor off |
| `DrvRealizeBrush` | none yet | engine brush |
| `DrvSetPalette` | colour-map block 0 loads at 8 bits (the 8,192-entry maps, PROM leaves an identity ramp) | n/a at 32 bits |
| `DrvAssertMode(FALSE)` | wait, bounded, for FIFO empty and the busy and idle status bits; the mirror stays | |
| `DrvAssertMode(TRUE)` | rewrite window-0 state (section 5.2), then push the whole mirror | |
| `DrvStretchBlt`, `DrvPlgBlt` | not hooked | engine on the mirror, push |

Completion of an execute is not signalled and a FIFO that reads empty is not a finished primitive (unknown, gr4 `2d-transactions`; waits test separate status bits, `hq4-host-interface`). The DLL's rule: never read the mirror
back from the board, never rely on completion except at `DrvSynchronize`, `DrvAssertMode(FALSE)`, an ICD finish and a STOP, where it polls FIFO level zero, then status bit 1, then the busy word, each bounded.

Predicted board stores for `gdiscene.exe`'s scene, arithmetic from the sequences above and to be replaced by counted values: 1,000 fills of 64 by 64 cost 6,000 stores; one full-screen `SetDIBitsToDevice` costs about 656,000; the 1,000 screen
copies, pushed, cost about 2.1 million (64 rows of a header and 32 stores each), which makes the copy the number to beat and request I5 the first acceleration question after fills.

**State the GL path leaves behind.** The raster registers are not saved per context by the board (gr4 `hq4-host-interface`, context image words 18 to 39 are the X server's screen-wide registers, re-sent from its shadow). After any ICD
submission the DLL rewrites its screen-wide registers before its next call; the DLL keeps a "board is GL's" flag in the shared block and clears it by doing so.

## 7. The OpenGL driver `mgrasgl.dll` and its kernel half

### 7.1 Three back ends, and the one not recommended

| Back end | Geometry | Raster | Needs | Verdict |
|---|---|---|---|---|
| L0 | CPU, `gl-core` as it is | CPU into the ICD's own RGBA buffer | the DLL's push; the existing frame-upload escapes ([`gl-core::icd`](../../crates/gl-core/src/icd.rs), [`glesc`](../../crates/gdi-core/src/glesc.rs)) | **Build first**: works the day `mgras.dll` works, no RE. Pixel format is the ICD's choice. It is the fallback under every later level |
| L1 | CPU | RE4 and PP1, triangle set-up written by the host as numeric packets | the plane-equation set-up: window X and Y as floats biased by 49151.5, colour as `c * 0xFFF000`, Z times `0x1000`, edge slopes as signed 64-bit s.24 values; most of it inferred (gr4 `raster-reference`, the diagnostic's host set-up) | **Not recommended.** It buys hardware raster at level A, but the set-up arithmetic is inferred from a diagnostic, the pixel rules at shared edges are unknown, and it needs its own double-buffer and clip work that level B replaces. Its one virtue is no microcode |
| L2 | board (GE11) | board (RE4, PP1, TE1) | levels B and C, the kernel half of 7.3 to 7.5 | **The product.** What D-0036 asks for |

The gate that reverses the L1 verdict: request I1 comes back saying the host cannot load or start the microcode from a driver (or the model run in step 7 of section 12 shows the load cannot be made to work). Then L1 is the only hardware
OpenGL, and its set-up arithmetic gets its own requests. Until then L1 is not built.

### 7.2 Command stream format (what the ICD builds)

The ICD builds the board's own stream in a host buffer; no user process ever touches the board (NT 4.0 maps no device memory into a user process; the stream is host memory, as the kit and SGI's Visual Workstation driver do,
[nt-opengl-icd-era](../research/nt-opengl-icd-era.md)). The format is gr4 `software/opengl/gl-commands.md`, all of it **inferred** there (what software sends, not what the board does with it) and **observed** only as stores:

| Item | Form |
|---|---|
| Word | 32-bit; the client uses only 32-bit stores; a 64-bit store is two words, high first |
| General header | bit 31 clear: class in 31:16 (zero for opcodes), opcode in 15:8, payload bytes in 7:0; the payload takes `ceil(bytes/4)` words |
| Inline block | bit 31 set: payload bytes in 19:0, first-byte offset in 23:22 |
| Zero word | `0x00000000`, class 0 opcode 0, no payload |
| Attribute headers | vertex, colour, normal, texcoord, index per type and component count (gr4's table, dozens of forms): the application's values as written, no conversion on the host |
| State | `glViewport` `0x00003310` and four ints; `glScissor` `0x00003910`; matrix tokens; enables `0x66xx` to `0x6fxx`; lighting, material, fog, stencil, blend, logic op words (gr4 tables) |
| Primitives | begin `0x1600` (points) to `0x1f00` (polygon), end `0x2000` to `0x2900`, zero length |
| Context | opener `0x00000600`; five table loads (`0x00008204`, a size word, an inline block, a zero word); the buffer format words `0x00009a08` |
| Queries | clear a flag, write the query header and arguments, poll flag bit 17, read `0x028004`; fence `0x000e0400` and poll flag bit 16 |
| Swap | `0x00003700`, sent by the kernel after it enables status bit 10 |

Two decodes are open and matter to an encoder: whether the board reads bits 20:8 or the client's class and opcode fields as the command (they agree only for class zero, gr4 "Reconciling"), and what any header does on a word where a
header was expected. The encoder is therefore a table-driven writer whose host tests compare against gr4's tables, which proves the driver matches the notes and nothing about the board.

**What the kernel half does with the stream.** Submit = the ICD names a closed range in the context's own mapped buffer; the display DLL checks it lies inside, as SGI's does (cobalt `opengl-escapes.md`, "The table"), and copies it into the FIFO window by 32-bit stores, polling the FIFO level against the thresholds (high `0x47`, low `0x14`, delay `0x64`; software expectation) before each burst. IRIX's own client also stores each word by CPU, so this adds one
read and one escape per flush and no extra bus traffic. DMA of display lists (the board fetches a list by page list, about four times the bus rate with a set-up cost, established as a claim in *OpenGL on Silicon Graphics Systems* p. 384, for lists of direct-form calls, nesting at most eight, every texture resident)
is the later optimisation and waits on section 5.5.

### 7.3 Contexts and the switch

The board holds a 63-word context image per GL context that the kernel writes at each switch, and GE memory slots for saved GE state (gr4 `hq4-host-interface` "Context-switch transaction", `gl-commands` "Kernel context image").
The transaction is established from the shipped kernel as: prelude saves five words, waits for the old context to drain, writes `0x4fc` to the start register at `0x130500`, waits for status bit 19, writes the new context word to `0x011008`,
writes exactly 63 image words to `0x120400`, waits for status bit 28, restores. Whether the board or its microcode counts the 63 words, and what each flag bit in image word 1 does, is unknown.

**Design: one resident GL context.** The board runs one GL context at a time, and the ICD replays the whole GL state from `gl-core`'s shadow when a different GL context becomes current, as the CRIME driver does with its
per-client shadow (cobalt `family-comparison.md` section 5, inferred). This removes GE-memory eviction and per-context texture-RAM save and restore from the first hardware version; a second
application's textures are re-uploaded from its host copies. The cost is thrash with several GL applications, which IRIX avoids with hardware contexts. This is a design choice to be measured, not a hardware fact, and it assumes the board accepts GL state tokens
under one image that stays loaded (unknown; request I6).
The board then has two owners: the default context, which the 2D DLL uses (the X server's), and the GL context. The kernel half does the switch lazily: a GL submit takes the board (the transaction, 63 words), the first GDI call after it takes it back (the transaction
again, then the DLL's register rewrite of section 6). Consecutive calls of one owner switch nothing. The count of switches per scene is a reported number.

A new image is: all zero, word 0 set to -1 (no GE slot), the two flag bits `0xc0000000` ORed into word 1, then the clip words (below) and the bank words (gr4 `gl-commands`, "Allocation"; established as what the kernel does).

### 7.4 Windows, clip, swap and pixel formats

**Clip.** The image carries four visible rectangles per window: word 3 is `(mode << 4) | enables`, rectangles in words 5 to 12, each word `first << 16 | last` with rows counted up from the screen's bottom; mode 1 means inside, mode 2 the null clip (established
as what the kernel writes; board meaning inferred). The kernel half builds this from the window's `WNDOBJ` rectangles. A window with five or more visible rectangles has no documented form (the kernel sets mode 1 with no enables; what bounds the draw is unknown, request I10), so such a window is
drawn by L0: the frame is written by the push, clipped by the DLL, which is exact. L0 is therefore not only a first step but the answer for complex clips.

**Pixel formats.** `DrvDescribePixelFormat` lists the board's published visuals for the product: SI and SSI offer colour-index 12 (double-buffered), 4/4/4/4 and 5/5/5/1 (double-buffered, depth 24 and stencil 8), 12/12/12 (no double buffer on SI, double on SSI), 8/8/8/8 with depth 24 and stencil 8
single-buffered (both, needing a 32-bit video format), and 8/8/8/8 double-buffered with **no depth** on SI, depth 24 and stencil 8 on SSI (established, OCTANE report Table 4.3 via gr4 `visual-buffers`; the report contradicts itself on 1600 by 1200 and that row is not used).
So an SI cannot offer a double-buffered 8888 visual with depth: the first hardware format on an SI is 5/5/5/1 double-buffered with 24 depth and 8 stencil, or 8888 single-buffered. A visual other than the desktop's needs the window mapper to know the window
and the video controller's display-ID tables to paint it per window (inferred; gr4 has `VC3.h` and no register page): until I7 gives those, hardware GL windows use the **desktop's visual** (8888, single-buffered) and double buffering is emulated by the ICD
(L0 frame) or absent. Whether that visual has depth and stencil planes at the PROM's timing is itself unknown: the report reaches its 8888 rows with depth only through a 32-bit video format (`1280x1024_xx_32db`, gr4 `visual-buffers`, footnote 2),
while OpenBSD runs 32 bits at the default timing with no depth use. If the planes are not there, a depth-tested hardware window needs the video format files (G5, step 6 of section 12). This is the largest known limit of the first hardware ICD and is stated as one.

**Swap, hardware double buffering.** Established as what the kernel does: enable status bit 10, write `0x3700` to the command window, on bit 10 acknowledge with `0x401`, wait for display-bus room (`0x020100` bits 4:0), write the window's swap mask to `0x071d80` after selecting XMAP index 0 at `0x071c88`;
the retrace handler then reprograms the XMAP registers at `0x071c88`, `0x071d80`, `0x071e00`, `0x071e80`. The retrace interrupt is enabled by VC3 register `0x1e` (written through `0x072038`). Open: which of two mask readings (XMAP index 0 or a second word under index 4 for windows 32 and up) the board follows. Needs a retrace vector (section 10).

### 7.5 Textures

Texture RAM exists only with the option: SI with texture 4 MB, MXI 8 MB (4 MB per texture engine; each path holds the whole texture, inferred). **Plain SI and SSI texture in software on IRIX** (established, 007-2392-002 Table 16-4), so on them the ICD's texturing is the CPU's: texturing state
makes the context draw by L0. On textured boards: texture state is registers numbered in the raster register space, reached as commands (no memory-mapped texture register; established as the absence, gr4 `texture-path`), loaded through the loader registers and the host-transfer machinery:
DMA slot kicks and a geometry-engine upload routine (gr4 `gl-commands` "Texture transfers"), all level B and C. Memory is 256 blocks per path of 16 KiB at 4 MB; a level occupies `max(w'>>5,1) * max(h'>>5,1)` blocks (the client's arithmetic). Texel formats are 4, 8 or 12 bits a component;
with one texture RAM the admission is limited (16 bits a texel; secondary, gr4 `board-facts` 6). The base register is per context and the kernel places blocks; under section 7.3 the ICD owns one base. A programmed-I/O texture load does not appear in any page (request I6).

### 7.6 What the board does and what the CPU does

| GL feature | Board (level C) | Without it | Rating |
|---|---|---|---|
| Transform, lighting, clip, viewport, matrix stacks | GE11; modelview stack 32 deep, projection 2 (the values the client reports) | `gl-core` | observed (client sends values as written; limits are the library's own) |
| Rasterisation, 24-bit depth, 8-bit stencil, blend, logic op, alpha test, dither | RE4 and PP1 | `gl-core` | observed (tokens); pixel rules inferred (gr4 `raster-reference`) |
| Antialiased points and lines | yes; antialiased lines always full quality; wide antialiased lines not in hardware | `gl-core` does not do them either | established (007-2392-002 p. 379) |
| Antialiased polygons, multisample | not supported | not supported | established |
| Texturing | TE1 on textured boards only | `gl-core` texture path | established |
| Fog | microcode module exists; arithmetic undecoded | `gl-core` does not do fog yet | unknown for the arithmetic |
| Display lists | compiled direct-form lists replay by DMA; the rest replay by CPU | `gl-core` has none yet | established (p. 384) |
| Pixel transfer, convolution, histogram, colour matrix | board assisted (convolution tuned for 3x3, 5x5, 7x7) | none in `gl-core` | established (guide pp. 380-383) |
| Selection and feedback | board with host read-back of hit records | not in `gl-core` | observed (gr4 `client-selection-feedback`) |

### 7.7 Escapes and the ICD's exports

`OPENGL_GETINFO` answers version 2, the driver version and `mgras`; the registry value is `OpenGLDrivers\mgras = mgrasgl` (NT 4.0 form; D-0037). The ICD exports the fourteen NT 4.0 `Drv` functions (as [`gl-core::icd`](../../crates/gl-core/src/icd.rs) does), and the display DLL carries
`DrvDescribePixelFormat`, `DrvSetPixelFormat` and `DrvSwapBuffers`. Private sub-escapes, ours, in the shape SGI's use (cobalt `opengl-escapes.md`), cut down for a FIFO board that needs no packet scheduler:
create, set, release and delete context; first-set-context (map the command buffer, return its address and size); submit (a position range, validated); finish; swap (rectangles); texture residency; pixel upload and read-back; query support. The ICD uses `ExtEscape` only and never opens the video device. The escapes run with floating-point state saved and a 60 KB stack (established, ICD kit); the kernel half uses no floating point.

## 8. STOP screens: take the board back

**What IRIX does** (established from the shipped kernel's objects, gr4 `hq4-host-interface` "Taking the board back"): a panic, and the loss of the board's manager, run the console start-up again. It resets and initialises the first board whatever its state: reset the widget's Crossbow
link (or the widget reset service), restore the widget control word, wait on the bus-status word, store `0x40000000` to `0x072408`, `0x108d` to `0x011000`, `0x765b900f` to `0x011008`; then host-interface set-up with no engines (the six FIFO thresholds), the raster back end (DAC, synchronisation, timing, VC3, XMAP, raster state, screen cleared), then the text-port state: screen masks to the
full screen, window 0 in 8-bit colour index, PP1 fill mode for colour index, the display-enable bit. IRIX never pads or abandons a command: its exit, suspend and destroy paths write nothing to the command window, and a stream that stops draining ends in a 15 second countdown, a kill of the board's users and a retrace re-initialisation.

**What a cut command does is unknown.** Numeric packets are single 64-bit stores, so only a staged-then-execute sequence can be cut, and every primitive rewrites its corners and fill mode before its execute (inferred): a cut leaves staged state the next primitive overwrites. A GL token with a byte count can be cut inside its payload and nothing
says what the board then does. Decoding the host-interface microcode would settle it (request I3). **Design consequence, from gr4: do not pad, do not resynchronise, treat the stream as lost and reset the board before drawing.**

**Design.**

1. The miniport allocates a **STOP block** (non-paged, shared with the DLL by a private request at `DrvEnablePDEV`, the piece `gdi-core` lists as not done): a "DLL may be mid-command" flag the DLL sets around every board write sequence, the boot-mode timing record
   (copied at attach from the user's media, section 13), the lane rule, the window base, and a count of takeovers.
2. `HwResetHw` (called by the HAL through `HalAcquireDisplayOwnership`'s stored routine, at any IRQL, other CPUs stopped, interrupts off, no locks) runs the take-back: link reset by the HAL service, the `0x072408`, `0x011000` and `0x011008` stores, host-interface set-up with no engines,
   the raster back end with the saved timing, the text-port state. **Every poll is bounded** (the IRIX polls on bus status and FIFO level have no limit; ours give up and the HAL draws anyway). It marks the DLL dead.
3. The HAL's head then draws as the PROM's textport does (window 0 in 8-bit colour index, two colour-map entries, fills and glyph rows), so **one colour model serves both the pre-driver and post-driver screen**. This replaces the "post-driver mode" row for IMPACT in
   [big-iron 3.4](big-iron-graphics.md#34-stop-screens-after-logon), and the 24-bit switch of [big-iron 4.4](big-iron-graphics.md#44-boot-display-backend) for the HAL (the miniport keeps the RGB switch for the desktop). Fallback if a bench shows the textport state wrong: the HAL switches to OpenBSD's RGB visual itself.
4. A board the driver never touched takes the same path with the boot-mode state. The HAL's first screen on a PROM-started board needs no take-back, and the take-back is also the cold start of section 5.2.

**Built (2026-12-18).** The HAL's head does steps 2 and 3 in `driver_ran` (`crates/mgras/src/takeback.rs`), as the VPro head does, and `HwResetHw` only stops the refresher: the Crossbow link reset (the kernel's save, write 0, wait for the port up, restore), the widget control word, the display-bus control words, the bounded bus-status wait, the three reset stores, then the desktop start-up. No timing is written and the raster back end's DAC and synchronisation steps are not run.

**Unknown, and how to settle it.** Whether the board needs the whole re-initialisation (DAC, RDRAM synchronisation, timing, the full-screen clear) or only the reset and the text-port set-up; IRIX always does all of it and its time was not measured. A model run can compare the orders but cannot say what a board needs.
There is no board to read (section 1), so the answer is a decoder of the host-interface microcode and the Octane diagnostic's behaviour, the graphics reverse-engineering notes' call. Until then the full path is the conservative, established one.

## 9. RE facts: status and requests to the graphics reverse-engineering notes

Facts the design leans on, each with where it stands. "Written" means a gr4 page states it with a rating; "none" means no page.

| Fact needed | Status | Rating | Blocks |
|---|---|---|---|
| Numeric packet form, six-write fill, glyph rows | written (`2d-transactions`) | software expectation | step 3 of section 12 |
| Burst and block write sequences, DMA sequence | written (`hq4-image-write`) | software expectation; whether they need microcode unknown | push, DMA |
| What the PROM leaves, minimum rewrite for RGB | written (`prom-handoff`, `packed-colour`) | established (source), software expectation for the rest | steps 2, 3 |
| Take-back sequence, cut-command facts | written (`hq4-host-interface`, 0402d98) | established for IRIX; hardware outcome unknown | STOP |
| Context switch, swap, interrupts, status waits | written (`hq4-host-interface`) | established as software; board side inferred | level B |
| GL stream: headers, state, primitives, queries, DMA, textures | written (`gl-commands`, `texture-path`) | inferred (stores only) | level B and C |
| Microcode download (host interface and GE) | **none**; GE load inferred in `GE11.h` | inferred | **everything in level B and C** |
| What runs with no microcode | **none** | unknown | I2 |
| VC3 cursor, display-ID tables, window mapper programming | **none**; `VC3.h` and `CMAP.h` headers only | unknown | pointer, GL windows, double buffering |
| Generated definitions | `mgras-defs` is pinned to gr4 `077eb45` with `mgras`, `hq3`, `re4`, `pp1`, `te1`, `ge11`, `xtalk`; `vc3` and `cmap` are generated there but **not copied**; no GE11 token constants | n/a | D-0035 |
| Video format file layout | written (`display-timing`: the container, the symbols, the two tables) | established (a parser reproduces 51 files) | modes (G5 is mostly answered; the miniport side is not) |
| Board-to-board copy, transparent glyphs, glyph over 16 wide, 8-bit packing | none | unknown | copy, text, 8-bit mode |
| Little-endian host rule, the config endian bits | none | unknown | every store |

Requests I1 to I10 add to [graphics section 10](graphics.md#10-unknowns-and-requests)'s G1 to G7. Three of those apply here: G5 (video format files) is mostly answered for IMPACT by `display-timing.md`, which reads the container; G6 (generated definitions) is open for `vc3` and `cmap`, which gr4 now generates and `mgras-defs` does not yet copy;
G7 (GL command streams) is answered for the stream by `gl-commands.md` but not for context set-up, which I1, I3 and I6 cover.

- **I1, microcode download.** The exact sequence for the host-interface program and for each GE11 (window, word order, verification, program-counter reset, start, waits), how the kernel chooses the file for HQ3, HQ4 and each GE revision, and the file names on the 6.5.22 and 6.5.30 media. Graded, for a driver that is not IRIX.
- **I2, what works with no microcode.** Which of the numeric packets, burst write, block write and DMA path the hardware decodes without the host-interface program. Settled by decoding the held host-interface listing (the route gr4 names) or from the PROM/diagnostic order.
- **I3, a cut command.** What the host interface and the microcode do with a token whose payload stops short; whether the whole take-back is needed or only reset and text-port set-up.
- **I4, text and 8-bit.** A glyph mode that leaves the background alone, glyphs over 16 wide, the board's expansion of the 4:8:4 background word, and how 8-bit colour-index pixels pack in the burst write.
- **I5, copy.** Whether any board-to-board copy is documented (the diagnostic has a block-transfer test), and what "unreliable" in OpenBSD's driver means.
- **I6, GL under one context and texture load without DMA.** Whether the board takes state tokens under one resident image after a replay; whether a programmed-I/O texture load exists; whether pixel read-back by PIO exists without microcode (the diagnostic reads back by PIO).
- **I7, VC3 and the window mapper.** Cursor image and control, display-ID table programming for a second window format, the window-ID assignment and clip-ID plane, as a register page and generated definitions (G6).
- **I8, little-endian host.** What the `host_big_endian` and `display_bus_big_endian` bits do, what a little-endian 32-bit store and a 64-bit `sd` look like on the wire for each host, and the formatter's behaviour for host pixel data.
- **I9, interrupts, status and Indigo2.** Whether status bits 10, 19 and 28 read without their enables; the interrupt destination words for an IP27 host (the page records the Octane's, HEART widget 8, offset `0x80`); if an Indigo2 host is ever wanted, the HQ3 offset group.
- **I10, clip.** What bounds a window with five or more visible rectangles; how mode 2 behaves.

The model-versus-driver rule applies: a bench disagreement is filed against QEMU's model with the driver's sequence, never "fixed" in the driver ([D-0016](../decisions/D-0016-driver-sources-ruling-24.md)).

## 10. What reuses today's crates, and what is new and shared

| Piece | Today | This family |
|---|---|---|
| [`gdi-core`](../../crates/gdi-core): `Platform`, `Chip` (`push`, `fill`, `glyphs`, `set_pointer`), `Mirror`, `Dirty`, `Counted`, `nt::Driver`, `gdi_driver!` | built, serves Newport and CRM | **reused as is.** `Chip::copy` returns false; `glyph_accel` follows I4 |
| `gdi-core` STOP-screen state | listed "not done" | **new, shared by every head**: the block of section 8, one layout with a head-specific tail. Proposed as a small module in `gdi-core` plus one private request every miniport answers (like `IOCTL_SAY`) |
| `gdi-core::glesc`: one pixel format, `SURFACE` and `PIXELS` escapes, `DrvSwapBuffers` as a conversion | built for Newport | L0 uses it unchanged (the ICD's frame upload). Hardware ICDs need more: |
| hardware-ICD kernel half | none | **new, shared by Express, CRM, VPro, InfiniteReality and this family**: context table with `EngCreateDriverObj` cleanup, `WNDOBJ` tracking and rectangle lists, mapped command buffers with range validation, finish and fence events, `DrvDescribePixelFormat` from a per-head table, a swap that takes rectangles. The per-head part is a trait: how a validated range reaches the board |
| [`gl-core`](../../crates/gl-core): state, matrices, lighting, textures, client arrays, CPU raster, 336-entry table | built | state and API reused. A board that takes GL-level commands cannot use `Gl::draw_tri`/`draw_line`/`draw_point` (it needs the vertices and state words before transform) |
| `gl-core` fine-grained back end | none | **new, shared**: split `Gl` into the state and a back-end trait with coarse methods (draw a window-space triangle, today's) and fine ones (state changed, begin, vertex, end, texture bound, flush), the fine ones defaulting to the CPU pipeline. The CPU rasteriser is then one back end and the MGRAS token writer another. Display-list recording (not in `gl-core` yet) is generic over this trait: a list is the recorded fine calls, and a head may keep a compiled form (MGRAS: the token buffer) |
| `gl-core` texture manager | built (levels, formats, bilinear) | **a residency trait**: the manager keeps host copies, the head decides what is on the board (MGRAS: 16 KiB blocks, one base) |
| chip crate `crates/mgras` | built in part (2026-11-29): identity read, lane probe, numeric packet writer, fill, glyph rows, read-only state check, `Chip` head | the rest is new: board words, burst push, take-back, microcode loader, token encoder, context image builder; `no_std`, over `mmio::Io` and tested on `mmio::rec::Recorder` |
| definitions | `mgras-defs`, built 2026-11-29 | copied from gr4's `generated/rust` at `077eb45` by the existing `tools/defs-pin`, with the layout of [`crime-defs`](../../crates/crime-defs); modules `mgras`, `hq3`, `re4`, `pp1`, `te1`, `ge11`, `xtalk`; `vc3` and `cmap` wait for G6. The name follows the existing pattern; the owner confirms |
| HAL services for XIO widgets | the IP27 HAL hands out windows; no link reset, DMA address or interrupt call | **new, shared by IMPACT, VPro and InfiniteReality** (and any Crossbow widget), reached by a HAL dispatch-table query of a private class, as SGI's Visual Workstation miniport asks its HAL for one (cobalt `nt-software.md`, "Startup"), because a miniport may import only a fixed list of names: link-reset a widget (IMPACT's take-back, and VPro's and KONA's resets), physical to widget DMA address with the node bits (IP27 shift 31 or 32 by mode, IP35 bit 33), widget interrupt allocation returning destination words and a vector. Octane's HEART and the Origin's Hub differ behind one call |
| bounded polled FIFO writer | per-head code | **shared with VPro and KONA** (and the HAL heads): write a word after polling a fill level against a limit, give up after a bound. A trait in `mmio` or `hal-display`; the three boards differ only in the status word |
| microcode files | none | the disk-preparation step copies the host-interface and GE11 files and the video format files from the user's media; a registry value names each ([setup-media-and-disks](setup-media-and-disks.md)) |

The rest of this table is not built; the owner names new crates and the kernel-half module (naming goes to the owner, [D-0037](../decisions/D-0037-graphics-driver-names.md)).

## 11. Test plan

Every proof is a host test plus a boot check, and speed proofs count uncached bus writes to the board (the recording backend on the host, `Counted` in the DLL, the emulator's trace on the bench), as [graphics section 8](graphics.md#8-order-of-work-and-proofs) does. Names follow
[D-0037](../decisions/D-0037-graphics-driver-names.md) and the existing `tools/bootcheck/checks` (`octane-stop7b`, `origin300-stop7b`, `<machine>-gdi-scene`, `<machine>-gl-scene`).

**Host tests (`tools/build check`, no kits).**

- The numeric packet writer: exact 64-bit words for a fill, a block copy of the fields, a glyph row of each width class, against the sequences in gr4 `2d-transactions` (staged writes in order, the alias write with execute last).
- The burst and run push: store counts and order for a rectangle, row headers, an odd width, a rectangle cut at the screen edge; the choice between runs and burst.
- Identity and lane probe: the recorder serves the identity word under each rule; the probe picks the right one and refuses when none matches.
- Take-back: the recorder replays a stuck FIFO and a status word that never settles; every poll gives up; the stores come in the established order; the timing record is replayed from the saved copy.
- Context image builder: all zero, word 0 `-1`, word 1 flags, clip words for one to four rectangles and the null clip; five or more is refused (I10).
- Token encoder: every header of gr4's tables for the GL calls `glscene.exe` makes, against the table; chunking at flush; the zero word after table loads. These prove the driver matches the notes.
- Microcode loader: synthetic words (SGI's files are never committed), the stores in the I1 order once I1 is answered.
- Kernel half: submit range validation (inside, outside, wrapped), context cleanup, rectangle lists from a `WNDOBJ` double.
- `gl-core`: a scene recorded through the fine-grained trait produces the same CPU frame as today (the existing hash), so the split cannot change L0.

**Boot checks on the QEMU Origin 2000 with `sgi-mgras,slot=io3,product=si`** (the bench; NT, the NT ARC stage and the one-node Origin 2000 as `origin2000-desktop`). The checks exist as `origin2000-impact-desktop`, `-setup`, `-gdi-scene`, `-gl-scene`, `-stop` and `-stop-cut`, and as `octane-impact-*` on the Octane; the names below are the proposals they replaced, and `origin2000-stop7b` and `origin2000-gl-switch` were never written.

| Check | Proof |
|---|---|
| `origin2000-stop7b` | the HAL's banner and STOP 0x7B screen drawn on the board before any driver (the method of `origin300-stop7b`, not yet run on the Origin 2000); a crop hash; with no board the same image reaches the same serial markers |
| `origin2000-gdi-scene` | `gdiscene.exe`'s final screen hash equals `mgras-punt.dll`'s; the DLL's board store counts for the scene are reported and fall against the punt build as hooks are added: fills first (budget 6 stores a fill), text after I4, copies after I5 |
| `origin2000-gdi-stop` | a STOP forced idle and again mid-repaint after the DLL has run: the crop hash equals the boot-time STOP's; the DLL reports the board was taken back; the take-back's store sequence is the established one; run twice with a stuck-FIFO fault injected through the recording backend (host test) |
| `origin2000-gl-scene` | L0: `glscene.exe` loads `mgrasgl.dll`, the read-back hash equals the host test's, exact-coverage primitives hash equal to Microsoft's software GL (the Newport check's form). L2: the token stream `glscene.exe` produces equals the recorded expected stream in the host test; the frame hash is recorded as a model baseline and is not a pass by itself |
| `origin2000-gl-switch` | a GDI repaint interleaved with a GL frame: the counts of context switches and DLL register rewrites are reported, the screen hash equals the GDI-only run outside the GL window |
| `octane-gdi-scene`, `octane-gl-scene`, `octane-gdi-stop` | the same on the Octane model once `octane-desktop` carries the board and a display capture, as a second host (IP30 numbers: 32-bit page-list entries, HEART widget 8) |

The bench's rasteriser is QEMU's own and is not the specification: a hash from it says the stream and the model agree, never that a board accepts it ([graphics section 7](graphics.md#7-shared-knowledge-with-the-iris-and-qemu-engines)).

## 12. Order of work

Each step names its proof and what it waits on. Steps 1 to 3 wait on no open request.

| # | Step | Proof | Waits on |
|---|---|---|---|
| 0 | Settle section 13's questions; file I1 to I10; HAL services for XIO widgets; the STOP block in `gdi-core`; `mgras-defs` is pinned (2026-11-29) | the pin check; the HAL's calls host-tested | owner for the timing question and names |
| 1 | `crates/mgras` (the chip-crate parts are built, 2026-11-29): identity, lane probe, numeric packet writer, fill, glyph, bounded waits; the HAL head (check state, never initialise, textport colour model); `origin2000-stop7b` | host tests; the check | nothing |
| 2 | `mgras.sys` and `mgras.dll` with every hook punting (the burst push or rectangle runs, whichever I2 allows); the 32-bit mode; `mgras-punt.dll` as the reference | `origin2000-desktop` stays green with the new driver; `origin2000-gdi-scene` hash equals the reference | nothing for runs; burst waits I2 |
| 3 | Take-back by the HAL head (`HwResetHw` only stops the refresher; built 2026-12-18) | `origin2000-gdi-stop` idle and mid-repaint | step 0's timing ruling for the full path; the bounded polls need none |
| 4 | Fills by the six-write fill; horizontal and vertical lines; `DrvAssertMode` | same hash; the fill budget | nothing |
| 5 | L0 ICD: `mgrasgl.dll` = `gl-core` plus the existing frame upload, registry value, `OPENGL_GETINFO`; complex-clip windows | `origin2000-gl-scene` L0 | nothing |
| 6 | Pointer (I7), text (I4), copies (I5), 8-bit mode, other resolutions (G5 and the miniport side) | per hook: same hash, lower counts | I7, I4, I5 |
| 7 | Microcode load (host interface, then GE) from the user's files; the first level-B tokens: context opener, viewport, clear, a flat triangle, the fence and the query | host tests; a stream check on the bench; **the decision gate of section 7.1** | I1, I2 |
| 8 | The fine-grained back end in `gl-core` (host-tested against the CPU hash first), the hardware-ICD kernel half in `gdi-core`, then the L2 token writer and the context switch with one resident context | `origin2000-gl-scene` L2, `origin2000-gl-switch` | step 7, I6 |
| 9 | Swap and double buffering (retrace vector), textures on a textured board, display lists by DMA, DMA push for the desktop (section 5.5) | per feature: stream equality, then a model baseline | I7, I6, I2, HAL services |
| 10 | The Octane as a second host | the three Octane checks | the Octane model carrying the board and a capture |

## 13. Questions for the owner, and unknowns

1. **Where may a timing record come from for the take-back and the cold start?** The take-back after a link reset must rewrite video timing. The boot-mode record is SGI data (in IRIX kernel data and in the `vof/*.sdb` files). The miniport can copy the user's `1280x1024_60.sdb` from the media into
   the STOP block at attach (D-0034 covers reading it at run time; copying it into driver memory for a bug check is the same data in a new place), or the first version can skip the link reset and keep the PROM's timing. I would copy it at attach; the owner confirms it is inside D-0034.
2. **Is "one resident GL context, state replayed" an acceptable first hardware ICD?**
3. **Is hardware GL on the desktop's visual (8888, single-buffered, depth only if the planes exist at the boot timing) acceptable until I7 and the video format work land?**
4. **The name of the shared kernel-half module, the fine-grained back-end trait and `mgras-defs`.** Naming goes to the owner.

Unknowns that stay open and what would settle each: the table in section 9; the board's side of DMA and its mode-word bits (a decoder of the host-interface microcode, then nothing short of a board); retrace routing on an IP27 host; the entry-size selector of the page list. No physical test is proposed.
