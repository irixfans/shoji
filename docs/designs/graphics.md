# Graphics under NT 4.0: display drivers, modes, OpenGL and the boot display

Status (2026-11-30; the Express, IMPACT, VPro and InfiniteReality lines below revised 2026-12-18), all on emulators. Three spikes of the software unknowns ran on 2026-11-27 on the O2 under QEMU ([notebook](../notebooks/graphics.md#2026-11-27)).

- Newport, on iris's Indy: steps 1, 2 (fill, copy, text, packed image push, VC2 cursor), 7 and the first part of 8 are built ([notebook](../notebooks/graphics.md#2026-11-27-the-indy)). `indy-gdi-scene`'s screen hash equals `framebuf.dll`'s, and its register stores fell from 11.1 million (every call written from the mirror) to 1.6 million, then to 0.61 million with packed image pushes ([notebook](../notebooks/graphics.md#2026-11-27-the-vc2-cursor-and-packed-image-pushes)). The ICD chain runs end to end ([notebook](../notebooks/graphics.md#2026-11-27-the-opengl-chain-on-the-indy)): `gl-core`, `newptgl.dll`, the escapes in `newport.dll` and `glscene.exe` draw a lit, depth-tested, textured scene through MIPS `opengl32` with a CPU rasteriser, and `indy-gl-scene` passes with the read-back frame's hash equal to the host test's. On REX3 (step 8, first part, [notebook](../notebooks/graphics.md#2026-11-27-rex3-draws-the-opengl-frame-on-the-indy)) the rasteriser's pixels go to `newport.dll` as flat rectangles and pixel runs, drawn by block fills and packed host pixels, with the screen identical and the frame's stores 12,293 down to 3,918. RGB shading and dither on REX3 are not built ([why, in 5.2](#52-our-icds)). A hard error from a user program makes the kernel bug-check with the display driver loaded, and the HAL's STOP screen replaces the desktop, pointer included (`indy-stop`, [notebook](../notebooks/graphics.md#2026-11-28-the-stop-screen-over-the-indy-desktop-and-the-recorders-cost)). Drawing through the driver that `indy-setup` installs is not shown ([Indy status](../status/ip22-indy.md)).
- O2, on QEMU: steps 4 and 5 are built and step 9 runs. `crime.sys` sets GBE at 8, 16 and 32 bits and `crime.dll` draws with fills and copies on the rendering engine ([notebook](../notebooks/graphics.md#2026-11-27-the-o2)); `o2-gdi-scene-8`, `-16` and `-32` passed on 2026-11-29. At 1280x1024 the scene's stores are 398,279, 764,135 and 1,504,775 at the three depths, then 9,890, 764,135 and 14,385 with the push by the engine ([notebook](../notebooks/graphics.md#2026-11-27-the-o2s-engine-push)). The OpenGL ICD (`crimegl.dll`) passes `o2-gl-scene`, its screen crop hashing to gl-core's host frame ([notebook](../notebooks/graphics.md#2026-11-29-o2-gl-scene-on-qemus-o2)), and `o2-setup` installs `crime.dll` ([notebook](../notebooks/graphics.md#2026-11-29-o2-setup-installs-crimedll)).
- Express: `gr2.sys`, `gr2.dll` and `gr2gl.dll` are built, and `indigo2-express-gl-scene` passed on 2026-12-18 on the Setup disk `indigo2-express-setup` made (CPU-path OpenGL; no board OpenGL). The Express desktop, drawing and STOP checks have no recorded pass ([graphics-gr2](graphics-gr2.md)).
- IMPACT, VPro and InfiniteReality run on QEMU's models, which need no microcode or firmware. IMPACT: `origin2000-impact-desktop` and, on the Octane's `octane-setup` disk, `octane-impact-gdi-scene`, `-gl-scene` and `-stop` passed, as did `octane-impact-stop-cut` and `origin2000-impact-stop-cut` (the last two on 2026-12-18). VPro: `octane2-vpro-desktop` and `octane2-vpro-gl-scene` passed on 2026-12-18 on the `octane2-setup` disk. InfiniteReality: `onyx2-kona-desktop`, `-gdi-scene` and `-stop` passed on 2026-12-12, `onyx2-kona-gl-scene` and the Onyx 350's `onyx350-kona-desktop` on 2026-12-18. The board's own OpenGL, the microcode and firmware paths have run on host tests only.

The owner's decisions of 2026-11-27 ([D-0033](../decisions/D-0033-own-display-dll-per-head.md) to [D-0037](../decisions/D-0037-graphics-driver-names.md); section 9) fix the shape. This page
gives the layers, the per-head facts, how OpenGL fits, the hand-off to the HAL's STOP screen and the order of work with a measurable
proof per step. How hardware OpenGL drivers were built in their time is in [nt-opengl-icd-era](../research/nt-opengl-icd-era.md).

What every head shares (the `gdi-core` platform, the `gl-core` front end and its two back-end levels, the command layer, the ICD kernel half,
microcode and format-file loading, register definitions, the STOP-screen contract and the test harness), what stays per head, and the
order for building every family at once are in [graphics-shared](graphics-shared.md).

It supersedes the driver-shape, order and milestone parts of [big-iron-graphics](big-iron-graphics.md), which keeps the register
facts, ratings and reverse-engineering requests for IMPACT, VPro and InfiniteReality. The HAL's text screen stays in
[hal-boot-display](hal-boot-display.md).

## 1. Answer first

| Head | Machines (shipped product) | Drawing engine the DLL uses | Modes beyond the PROM's | OpenGL (ICD) | Bench |
|---|---|---|---|---|---|
| Newport | Indy XL8, XL24; Indigo2 XL | REX3: block fill, screen copy, stipple text | depth only (8 on XL8, 8 and 24 on XL24); timing stays the PROM's | CPU geometry, depth, texture and shading; REX3 draws flat spans as block fills and the rest as packed host pixels (built); RGB shading and dither wait for an RGB visual | iris Indy |
| CRM (CRIME + GBE) | O2 | CRIME rendering engine and memory transfer engine | yes: GBE timing and pixel clock, 8, 16 and 32 bits | CPU geometry; rendering engine draws triangles, Z and textures | QEMU O2 |
| Express (GR2) | Indigo XS, XS24, XZ, Elan; Indy XZ; Indigo2 XZ, Elan, Extreme | HQ2 FIFO tokens (needs SGI microcode) | none: the monitor code fixes it | board geometry through the HQ2 token stream | iris Indigo2 |
| IMPACT (MGRAS) | Indigo2 Solid, High, Maximum IMPACT; Octane SI, SSI, MXI; Origin 2000 SI Viz Console | RE4 fills and block writes through the HQ3 or HQ4 FIFO | none at first; other formats need SGI format files | board geometry through the FIFO | QEMU Origin 2000 with an SI |
| VPro (Odyssey) | Octane2 V6 to V12; Fuel, Tezro V10, V12; Onyx 350 | command FIFO quads and PIO rectangle writes | none at first; as IMPACT | board geometry through the FIFO | QEMU Octane2, then Fuel |
| InfiniteReality (KONA) | Onyx2, Onyx 350, Onyx 3000 | X tokens: boxes, image writes | none at first | board geometry through the pipe | QEMU Onyx2 |
| RAD4 | Origin 200 (RAD4), Origin 2000 (RAD4-KM), PsiTech's cards | none known: stays `rad4.sys` on `framebuf.dll` | 13 modes, already | Microsoft's software OpenGL | QEMU Origin 200, 2000 |
| Onyx4 (ATI) | Onyx4 UltimateVision | out of scope (section 4.8) | | | none |

Every head shares one structure (section 3): a cached copy of the screen GDI can always draw into, our DLL hooking the calls the chip
can do, and an exact push of dirty rectangles for the rest. The order is the table's, minus Onyx4 (section 8). The first proof is on Newport and changes no drawing path: our DLL draws exactly
what `framebuf.dll` draws (same screen hash) but tells the miniport which rectangles it touched, and the count of uncached REX3 writes
per scene falls. Acceleration follows one hook at a time, each with its own screen hash and write count. OpenGL follows the 2D DLL on
each head; step 7 on Newport proves the whole ICD chain before any board path exists.

## 2. Rules and sources

Ratings are the six of the other designs: **established** (a published document says so), **observed** (a shipped binary, capture or
run shows it), **software expectation** (a public driver or shipped SGI software relies on it), **inferred**, **approximation**,
**unknown**. Our RE repositories grade what a shipped binary does as established; here that is observed. Nothing here is a hardware
measurement, and every run named is on an emulator.

Sources follow ruling 24 ([D-0016](../decisions/D-0016-driver-sources-ruling-24.md)): our RE repositories, then BSD drivers (adaptable
with attribution), Linux (facts only), shipped binaries (behaviour), published documents and PROM behaviour. QEMU and iris are test
benches. Read for this page, at these commits (branch `origami-re` for gr2 and gr4, `main` otherwise):

| Tag | Repository and commit | Read |
|---|---|---|
| gr2 | `gr2` `b47e9b4` | `platforms/express/README.md`, `host-contract.md` sections 1 and 2, `microcode.md` (head), `ip22-slot-comparison.md` (head) |
| newport | `newport` `cf1b3c4` | the REX3 pages (`devices/rex3`: registers, byte lanes, host pixels, colour and patterns), XMAP9, CMAP, VC2 and the board page `platforms/newport`; the first read (`1496704`) found LG1 and REX1 pages only |
| crime | `crime` `326e127` | `README.md`, `devices/re/README.md`, `de-2d-drawing.md` (head), `memory.md` (head) |
| gr4 | `gr4` `433bc0c` | `README.md`, `devices/mgras/board-facts.md` (head); the rest through [big-iron-graphics](big-iron-graphics.md) at `5914884` |
| odsy | `odsy` `be520c2` | `questions/README.md` (head); the rest through big-iron-graphics at `e4a086c7` |
| kona | `kona` `0ed78ed` | `platforms/ir/command-cut-short.md`, `x-state-words.md` (sections 1 and 4), `ir2e-ir3-products.md` (head) |
| cobalt | `cobalt` `c3bb019` | the Windows driver notes named in [nt-opengl-icd-era](../research/nt-opengl-icd-era.md): how SGI split its NT 4.0 OpenGL driver |
| ICD kit | Microsoft, *OpenGL Installable Client Driver Reference Guide* 1.101 | the escapes, entry points, registry and hardware-access sections; held in the Library |
| Emulators | QEMU `sgi-origami` `b5d0e2ed2d`, iris `main` `d4fea4a2` | file lists only; QEMU's `docs/system/mips/sgi/hardware/graphics.rst` |
| NT media | the NT 4.0 MIPS CD's symbol inventory, [nt4-mips-symbols-inventory.tsv](../research/nt4-mips-symbols-inventory.tsv) | which display DLLs and OpenGL files ship for MIPS |

Not opened: IRIX source, the RE repositories' source and decompiler submodules and trees, SGI binaries, leaked Windows source, the
WRK. Exposure: gr2's `host-contract.md` quotes a line of IRIX's PROM graphics library in
its HQ2 revision note, read in passing; nothing here rests on it. The cobalt notes describe SGI's x86 Visual Workstation drivers and
are used for architecture only (ruling 25 governs that port, not this one).

## 3. The display driver

### 3.1 Layers and names

| Layer | What it is | Image |
|---|---|---|
| Shared platform crate | `gdi-core`: the display driver interface glue (`DrvEnableDriver`, `DrvEnablePDEV`, `DrvEnableSurface`, `DrvAssertMode`, `DrvGetModes`, `DrvSetPalette`, `DrvSynchronize` and the hooks of section 3.2), the mirror, the dirty-rectangle push, the punt paths, the OpenGL escape plumbing and the pixel-format and swap hooks (section 5). Chip-free. Tested on the host against a recording backend | a crate |
| Per-head module | The head's drawing code in its chip crate (`crates/newport` and the other chip crates), not in `gdi-core`: fill, copy, glyph run, image write, cursor, wait idle, and the head's modes. It does what the chip does well and returns "not handled" for the rest. Register layouts come from generated definitions (section 3.4) | a module |
| Display DLL | `gdi-core` plus the head's chip crate, linked as a kernel-mode display driver importing only `win32k.sys`, like the shipped `framebuf.dll` | `<head>.dll` |
| Miniport | Finds the board, maps its registers, mode set, palette, `HwResetHw` for the bug check, the shared state block of section 6 and the command-buffer and board services of section 5.3. No refresher timer | `<head>.sys` |
| OpenGL ICD | A user-mode DLL: the whole OpenGL 1.1 implementation, one shared GL core crate, `gl-core`, with one back end per head | `<head>gl.dll` |
| ICD kernel half | Not a separate image: the display DLL's escape handler and pixel-format and swap hooks, plus the miniport | in `<head>.dll` and `<head>.sys` |

Names, from [D-0037](../decisions/D-0037-graphics-driver-names.md):

| Head | Miniport | Display DLL | ICD |
|---|---|---|---|
| Newport | `newport.sys` | `newport.dll` | `newptgl.dll` |
| CRM (O2) | `crime.sys` (was `gbe.sys`) | `crime.dll` | `crimegl.dll` |
| Express | `gr2.sys` | `gr2.dll` | `gr2gl.dll` |
| IMPACT | `mgras.sys` | `mgras.dll` | `mgrasgl.dll` |
| VPro | `odsy.sys` | `odsy.dll` | `odsygl.dll` |
| InfiniteReality | `kona.sys` | `kona.dll` | `konagl.dll` |

The ICD is found by a registry value under `HKLM\Software\Microsoft\Windows NT\CurrentVersion\OpenGLDrivers`, `newport = newptgl`
(established, ICD kit), written by the display applet's INF or by setup. The O2 spike registered both this plain-value form and a subkey
with `Dll`, `Version`, `DriverVersion` and `Flags`, under both `Windows NT\CurrentVersion` and `Windows\CurrentVersion` (both spellings are in
`opengl32`'s strings), and the ICD loaded; which one `opengl32` read was not told apart. The NT 4.0 MIPS CD ships six accelerated display DLLs with a
miniport of the same base name (`cirrus`, `jzvxl484`, `mga`, `s3`, `tga`, `weitekp9`; observed in the symbol inventory), so a DLL and
a `.sys` sharing a name is the era's practice. The head modules live in each chip crate, not in `gdi-core` behind features ([D-0037](../decisions/D-0037-graphics-driver-names.md), amendment of 2026-11-27).

### 3.2 The mirror model and the calls hooked

The DLL creates a device-managed surface and keeps a **cached system-memory copy** of the visible screen (the mirror). Every hooked
call does two things:

1. it draws into the mirror with the engine's own routine (`EngBitBlt`, `EngCopyBits`, `EngTextOut`, `EngStrokePath`, `EngFillPath` on
   the mirror's `SURFOBJ`), so the mirror is always the truth,
2. it puts the same result on the screen: by the chip's engine when the head handles that call, or by writing the touched rectangle
   from the mirror through the head's image-write path when it does not.

Consequences, all inferred until measured:

- **Reads never touch the board.** On every head but the O2 and the RAD4 the CPU cannot address pixels at all (big-iron section 1,
  inferred from a negative), so a read can only come from the mirror.
- **The push is exact.** Each call knows its bounding rectangle, so the band comparison and pool copy of today's refreshers and their
  33 ms timers go away. A change appears when GDI returns.
- **The mirror is cached.** Today `videoprt` maps the shadow uncached, so GDI draws at uncached speed (windo2 4.3, observed).
- **Hardware is optional per call.** A head ships with every hook punting to the image push, which is correct from day one; each
  hardware path is added and checked against the punt by screen hash.
- **Nothing else draws on the board** but the HAL (before the DLL loads and after a bug check, section 6) and OpenGL windows (5.4).

The engine requires certain hooks once a surface is device-managed (`DrvCopyBits` at least). The O2 spike confirms the model: with
`DrvBitBlt`, `DrvCopyBits`, `DrvTextOut`, `DrvStrokePath`, `DrvFillPath` and `DrvPaint` hooked and no stretch or PlgBlt hook, NT 4.0 booted
to the desktop with the same pixels as `framebuf.dll` (observed on QEMU's O2); unhooked calls arrive as `DrvCopyBits`. A push per call
writes about as many frame-buffer pixels as GDI draws (10.8 million for the spike's scene, 14.4 times its distinct pixels), so the gain
is in reads and in coalescing pushes, not in per-call pushes.

| Call | Hardware path on a head that has one | Punt |
|---|---|---|
| `DrvBitBlt` | solid and pattern fills; screen copies with `SRCCOPY`; mono-to-colour expansion for text and icons | `EngBitBlt` on the mirror, then push |
| `DrvCopyBits` | host-to-screen image writes; screen-to-screen copies | same |
| `DrvTextOut` | opaque rectangle plus glyph rows (stipple or bitmap expansion) | same |
| `DrvStrokePath`, `DrvFillPath`, `DrvPaint` | horizontal and vertical one-pixel lines, rectangular regions and solid fills as fills | same |
| `DrvSetPointerShape`, `DrvMovePointer` | hardware cursor where the chip has one and its RE repository documents it (VC2 on Newport, GBE on the O2 first); otherwise decline | engine cursor |
| `DrvRealizeBrush` | 8 by 8 patterns the chip can fill with | engine brush |

Not hooked: `DrvStretchBlt` and `DrvPlgBlt`; the engine draws them on the mirror and the push follows.

### 3.3 Modes without the PROM's mode

The miniport owns modes. A head offers only what it can set from cited sources ([D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md)),
and every head keeps the PROM's mode as the boot mode the HAL's text uses (section 6). Depth changes need no timing change on Newport,
Express and IMPACT, where pixel format is a per-window mapper setting (XMAP9, XMAP5, XMAP on IMPACT; inferred from the chips' roles).
New resolutions need timing tables per head: SGI ships them as video format files on the user's IRIX media for IMPACT and VPro, and in
kernel data for Express (VC1 images per monitor code, gr2). Those are read from the user's media at disk preparation and never shipped
(ruling 21). The O2 is the exception: GBE timing and its pixel clock are written out by published sources (section 4.2).

### 3.4 Register definitions

Register layouts are generated from the reverse-engineering repositories' generated definitions (`generated/rust` in gr2, newport,
crime, gr4, odsy, kona) at a cited commit, never copied by hand ([D-0035](../decisions/D-0035-register-definitions-are-generated.md)).
The output builds `no_std` for MIPS. A layout is fixed in its own repository and the pinned commit moves. Where a repository has no
definitions yet, the driver waits (REX3: request G1; the rest: request G6).

### 3.5 Build and check

The DLL builds with the existing toolchain (`tools/toolchain`, rustc to MIPS COFF, `LINK32.EXE` under Wine) as a `.dll` linked against
`win32k.sys`; the ICD builds as a user-mode DLL against `gdi32` and `kernel32`. A check like `check-videoport.py` (machine `0x166`,
imports from `win32k.sys` only, no doubleword store) is new (the spike extended `check-videoport.py` with `--allow win32k.sys:...`, `--subsystem` and `--export`). The toolchain does build a display
DLL, a user-mode program and a user-mode DLL (observed in the spike): an import library made from names, not the kit's `.lib`
(`tools/toolchain/winimp.sh`, the `winddi` subset of `nt-bindings`), the display DLL's one required resource, RT_RCDATA 1, written by
`tools/toolchain/mkdisplayres.py` (user32 faults in csrss at logon without it), and DLL exports from `LIB32 -def` linked as a `.exp`, since
`LINK32` 2.42 ignores `-export:`.

## 4. Per head

Each subsection gives the machines, what the RE repositories hold, the emulators, the 2D driver work and the first proof. The OpenGL
work for every head is in section 5.2.

### 4.1 Newport (XL), first

| | Fact | Rating and source |
|---|---|---|
| Machines | Indy: XL8 and XL24, both Newport; Indigo2: XL | Indy XL8 and XL24: observed (owner reports, Usenet `<41DAC393.7EEF6EBA@fotoni.at>`, `<87oebo4wc7.fsf@tjahns.news.arcor.de>`); Indigo2 XL: inferred |
| Drawing engine | REX3: block and span fills, screen-to-screen copy, stipple patterns, host writes through HOSTRW0 | established (REX3 specification 3.1 and 3.13, as `crates/newport` cites) |
| RE repository | `newport` holds the REX3 pages (registers from the public Linux and NetBSD headers, byte lanes, host pixels, shade formats and the 24-bit formats), XMAP9, CMAP (8K by 24; the three RGB ramps at `0x1D00`, `0x1E00` and `0x1F00`, inferred from the part's data sheet and XMAP9's tag rule), VC2 and how software finds the depth | observed, newport `cf1b3c4`; the page ratings are the page's own |
| Emulators | iris models Newport and runs NT to the desktop on it; QEMU has no Indy | observed ([windy notebook](../notebooks/windy.md)) |

**Driver work.** Fills by REX3 block draw (a handful of register writes per rectangle against 20480 word writes per pushed band today),
copies by REX3's copy mode, text as stipple rows (the boot head in `crates/newport` does this; a glyph wider than a 32-column stipple word goes in strips of 32), image pushes by packed host writes
(RWPACKED, four 8-bit pixels a word; done), the cursor on VC2 (done for black, white and transparent images up to 32 by 32; the rest is GDI's). Modes: 8 bits on XL8; 8 and 24 on XL24, by XMAP9 mode and plane configuration;
the PROM's timing stays. An owner posting says neither Newport nor Express has reprogrammable video modes
(`<nicoya-7C6575.11180923122004@shawnews.wp.shawcable.net>`), a claim not evidence, so request G4 asks the software. How an XL24 differs
beyond plane count, and iris's XL24 support, are **unknown**. The plane count is read from colour map 0's revision register where it says (`cmap::planes`: board revision above 1, bit 7 set for 8 planes; the driver reports it as `planes`, 0 where the register does not say, which is revision 0 and 1 boards and iris's); the 12-bit write-and-read test for those is built (`newport::probe::depth`) and the 24-bit mode is built and not run: the engine draws it with the shipped X server's sequences (`DRAWMODE1` `0x3000f319`, stipple `0x9106`, copy `0x327`, packed colour with red in bits 7:0 of `COLORI`), and only the shade registers' red field stays unknown.

**Unknowns that decide correctness.** Which bytes of DCBDATA0 and HOSTRW0 REX3 takes from a word store on a little-endian CPU: the newport page `devices/rex3/byte-lanes.md` establishes that the memory controller and GIO path swap no bytes and infers that a 32-bit register takes the numeric value, but rates the rule for `DCBDATA0` and `HOSTRW0` data wider than a byte **unknown** (three candidate rules, no shipped software or source runs REX3 from a little-endian CPU). The newport REX3 pages are the cited source for every register the DLL adds (request G1, answered).

### 4.2 CRM: GBE and CRIME (O2), second

| | Fact | Rating and source |
|---|---|---|
| Machines | O2, its one graphics option, CRM: CRIME's rendering engine drawing into tiled frame buffers in main memory, GBE scanning them out | established (CRIME 1.5 and GBE 1.1 specifications; crime `README.md`) |
| Drawing engine | Rendering engine: points, lines, rectangles, triangles, copies, through an interface buffer; frame buffers through three translation groups of 64 KiB tiles; linear translation groups for host buffers; memory transfer engine for clears and copies | established for the primitives and coordinate rules (spec, crime `de-2d-drawing.md`); observed for the TLB loaders (crime `memory.md`) |
| RE repository | crime: register maps for CRIME, the rendering engine, MTE and GBE; the kernel's ioctls, the X module and libGLcore's command stream | crime `326e127` |
| Other sources | NetBSD `crmfb.c` drives the rendering engine for console drawing (BSD, adaptable); Linux `gbefb` programs GBE timing and the pixel clock (facts only) | software expectation; Linux not re-read here |
| Emulators | QEMU models CRIME, its rendering engine and GBE, and NT runs to the desktop there; iris models CRIME and GBE, NT not run on it | observed ([windo2 notebook](../notebooks/windo2.md)) |

**Driver work.** The O2 is the head where the push itself can be hardware: the mirror is host memory, so a dirty rectangle is a
rendering-engine or MTE copy from a linear translation entry into the tiles, with no CPU pixel stores (inferred, with NetBSD's use as
precedent). Fills, copies and text go to the rendering engine. Modes: GBE timing and the pixel clock at 8, 16 and 32 bits for 640x480
to 1280x1024, from the crime GBE pages and Linux's facts. The 1600SW flat panel (crime `devices/gbe/flat-panel-1600sw.md`) is later.

**Unknowns that decide correctness.** CRIME's revision history lists "Remove Support for Little Endian"; the 64-bit register byte rule
shoji uses is an approximation ([architecture section 4](../architecture.md#4-byte-order-per-machine)), and every rendering engine
command is a wide register write. The pixel order inside a GBE fetch is a software expectation, not measured (`gbe::PIXEL_ORDER`; crime `devices/gbe/gbe.md`, "Tile and pixel layout by depth" (2026-11-27)). Request G2 pins the byte rule
before the DLL draws through the engine; until then it punts and pushes by CPU stores, today's path made exact.

#### 4.2.1 CRM OpenGL on the rendering engine

**Today (observed, `drivers/crime-gl`, `crates/gl-core`).** `crimegl.dll` is `gl-core` with a name. The CPU transforms, lights, clips, rasterises into its own colour and depth buffers, and sends the pixels it wrote to `crime.dll` as a span stream (flat rectangles and pixel runs). `crime.dll` ([`crates/crime/src/gdi.rs`](../../crates/crime/src/gdi.rs)) draws the rectangles with engine fills and pushes the runs from its mirror by the engine's transfer. The engine draws no triangle, Z or texel; `o2-gl-scene` passes this way.

**What IRIX does (established, crime `software/opengl/opengl.md`, "Where the work happens", "One flat triangle").** CRIME has no geometry engine. Transform, lighting and clipping run on the CPU; one set-up routine per triangle then stores the primitive word, three window-coordinate pairs, the colour or the shade and depth steppers, and the last store goes through the start alias (`+0x800`). The routine is chosen by flat or smooth, depth test and alpha (the sixteen-entry table in "Which triangle routine is chosen"). Window coordinates are the raw bits of 135168.0 plus the coordinate, one unit in 1/64 (`CRIME_RE.h`, "GL vertex encoding", inferred); colours are 0 to 255 times 4096 truncated (9.12); depth is window z (0 to `0x3fffffff`) times 64, truncated, with no half-unit added (`CRIME_RE.h`, "Depth slopes", established).

**This slice (`crates/crime/src/tri.rs`, `Gdi::gl_triangle`, `Gdi::gl_clear_depth`).** Flat and Gouraud triangles, with and without Z, at 32 bits, from vertices the CPU has already transformed, lit and clipped, and a frame goes to the engine only if every primitive in it is one the engine takes. The writes are those of crime 24123b8 ("Driver first-slice facts", established unless noted). The vertices are sorted by y into V1, V2, V3 and `D = (x1-x3)(y2-y3) - (x2-x3)(y1-y3)`; D = 0 on the engine's 1/64 grid (the vertices are snapped first) draws nothing, and the chip reports it as drawn, so a sliver never refuses the frame; the edge type is 0 for `x1-x3 >= 0, D > 0`, 1 for `< 0, D < 0`, 2 for `< 0, D > 0` and 3 for `>= 0, D < 0`, with the start vertex V3 for edges 0 and 1 and V1 for 2 and 3. Primitive (`0x02000000 | edge << 16`) goes first, then Vertex.GL for V1, V2, V3 (`+0x2080`, `+0x2088`, `+0x2090`, the raw bits of 135168.0 plus the coordinate). Starts are the plane's value at the floor of the start vertex, scaled by 64 for depth (window z 0 to `0x3fffffff`) and 4096 for colour, truncated. The last write commits through the start alias: `fgColor` `+0x28d0` for flat (flat with Z writes dzdx, dzdy and plain Zs first), `Bs` `+0x28e8` for smooth RGB, `Zs` `+0x29c8` for every smooth Z (the smooth RGB routine, then dzdx, dzdy, plain Bs). Widths are the shipped ones: 64-bit for the vertex pairs, Zs and the depth slopes; 32-bit for DrawMode, Primitive, Depth.func, fgColor and the shade registers. Depth.func is stored once as LESS with the clear value. The depth buffer is translation group C (`load_depth_table`, loaded by `crime.sys`, which allocates 80 more 64 KiB tiles for 1280 x 1024; software expectation, crime ce687c1: the shipped GL driver asks the kernel to load the depth tiles into slot 2, and no engine register names the group; the table is 16 tiles wide and 256 entries, which `load_depth_table` enforces), 24-bit depth in bits 23:0 and stencil above (inferred from the specification's figure), big-endian by byte address. The depth buffer is a buffer of its own with 256 translation entries and a 32 MiB aperture at 0x12000000 (established, crime 2698e9eb); the aperture is unused here and how it maps to tiles is unknown. The depth clear is the driver\'s: Depth.func with ALWAYS ORed in, DrawMode `0x400006`, Primitive `0x03020000`, the rectangle as four word stores of `(coord + 0x21000) << 6` (the far corner unchanged, as the clears send it, crime f24b5e1; the model's rectangle edges are inclusive, so the model paints one row and column past the window, which is a question for the model), dzdx = dzdy = 0, then `Zs` alias = `trunc(float32(trunc(0x3fffffff * d)) * 64)` (2^36 for 1.0, which the model clamps to 24 bits), then DrawMode and Depth.func put back; whether a rectangle's far corner is inclusive is open on the page (`FastRect` sends the last pixel inside). The CPU store clear stays behind `with_cpu_depth_clear`. Alpha test (DrawMode bit 11) and fog (bit 14) stay off: the QEMU model refuses them, and a frame that needs either has no engine op and goes by spans.

**The frame's path (`crates/gl-core/src/span.rs`, `icd.rs`; `crates/gdi-core/src/glstream.rs`).** The ICD asks the display driver, by `OPENGL_CMD` sub-escape `0x43` (once at creation, and again at each frame it would send as engine ops), whether its chip draws triangles; the reply is the screen's size, width | height << 16, or 0. Where it does, the span sink also collects an op list: `ENG_CLEAR` (a whole-window colour clear, with the depth value if it was cleared too) and `ENG_TRI` (flags, then x, y, z and colour per vertex, in window coordinates). A frame is eligible when it has at least one triangle and every primitive is untextured, unblended, unscissored, depth LESS (or off), inside the part of the window that is on the screen, and every clear covers the window with colour; a depth-tested triangle also needs a depth clear earlier in the frame. An eligible frame is sent as its ops and its span ops are dropped; any other frame, whole, goes as spans (a window that hangs off the screen draws its triangles by the CPU, since the engine would write outside the frame buffer). Engine frames are the default on the O2 (a head sets `HeadInfo::engine_frames`); they were opt-in from 2026-12-10 until the mirror followed them, because a later GDI push over the window, such as a menu or a window dragged across it, would have written the old pixels back over the triangles. `glOrigamiHardware(1)` sends spans, which is how `o2-gl-tri` gets the software path in the same program, and `glOrigamiHardware(2)` turns engine frames on again. Every other head keeps spans by default. The CPU rasteriser still draws every frame, so `glReadPixels` is unchanged. The stream runner turns window coordinates into screen ones (row flipped, 0.5 taken off both axes as IRIX's window bias does in GL_RENDER mode; software expectation) and names the window's screen position to the chip, which loads both WinOffset words with it less 4096 per axis for each draw and zeroes them after (the vertices and clear corners carry a +4096 bias that the model does not remove; software expectation, inferred for the silicon), and the engine draws the triangles. When the stream ends, the display driver waits for the engine and copies the tiles under each triangle's vertex box (widened by a few pixels, since the engine's sampling point is unknown) into the mirror by CPU loads, so a later push or a GDI read under the window sees what the engine drew. The chip offers engine frames only where the platform's mirror is the chip's own memory, which that copy writes (not under the pass-through byte rule, where the platform keeps its own).

**Limitations of this slice.** (1) The window's y flip omits the 1/64 pixel term the page infers (`H - 1/64`, crime f24b5e1, "Coordinates"); it may be part of the edge pixels that differ from the software rasteriser. (2) The mirror follows an engine frame by reading the tiles back after the stream, which costs one uncached load per two pixels of each triangle's box. (3) ClipMode stays at the 2D value the miniport sets (0, no window clipping); IRIX's kernel loads it with the window's rectangles. (4) The depth slot of BufMode is not programmed: depth goes through translation group C, which is inferred, since no register names it. (5) The flat colour is `fgColor` with each channel truncated like the shade starts; the page does not say how the chip or the driver rounds a flat colour, and `o2-gl-tri` pins the model's result for one pixel. (6) The idle wait reads the engine status word, one `lw` at `+0x4000`: every status load in the shipped kernel `crime.o` and `libGLcore.so` has that width and address (software expectation, read from those shipped binaries: crime `memory.md`, "Shipped reads of the engine status word"; no shipped load at `+0x4004`). What the word holds for a little-endian processor is unknown, so the idle and level bits are read as the model returns them, swapped under the reversed rule (approximation: the model's convention, and the chip's is unknown; one read of `+0x4000` on a real O2 under the reversed rule would settle it). A read at `+0x4004` bus-errors in the model and returns an unknown value on the chip, so nothing issues one, and the wait gives up after a bounded number of reads (`IDLE_READS`) instead of hanging on a word that never reads idle. The counters `o2-gl-tri` prints mean this: `stores` is the display driver's bus writes (engine register stores and CPU stores into the tiles) since the last reset; `eng_frames` and `eng_tris` are the frames and triangles the ICD sent as engine ops, slivers included; `chip_tris` is the triangles the chip was given since the same reset (`ESC_RESET`, which `glscene.exe` sends before each frame), so it leaves out the slivers the ICD counted.

**Later, in order.** (1) Built, host-tested; `o2-gl-tri` passes on QEMU (see the notebook). (2) Textures: the `Texture.*` registers, the texture TLB filled by CPU stores into kernel-mapped tiles, and `crmComputeTexLevelSize`'s format table (`opengl.md`, "Texture format selection"). (3) The memory transfer engine push of the whole frame, replacing the span stream. Not planned: fog, antialiasing and stencil, which `opengl.md` shows the driver doing partly in software.

**Byte order (unknown).** What CRIME does for a little-endian processor is unknown (crime `memory.md`, "Candidate rules"); `crates/crime/src/probe.rs` is the three-register run-time test from that page (`ld` of the ID, `lw` of the engine status at `+0x4000`, `lw` of GBE `DEVICE_ID`). The miniport runs only its first reading (`rule::init_at`) at start-up; the full probe is a diagnostic, run by the private request `IOCTL_PROBE` when the display driver's stats escape (`ESC_STATS`) asks for it (`glscene.exe` and `gdiscene.exe` send it), so start-up reads the CRIME ID and no engine or GBE register. QEMU's O2 returns big-endian values (ID 0xa1 in the low byte of a doubleword, status 0x1e000000, GBE ID 0x666) and swaps nothing itself, so the little-endian driver sees them byte-reversed and picks `Reversed`; that shows the model's convention and says nothing about the chip. The probe reads the status word once, at +0x4000, the only width and address shipped code uses (crime 81fe81b); what a read of +0x4004 returns is unknown and nothing here issues one. The probe is host-tested against a fake of each rule and runs in `o2-gl-tri` on the model.

**Unknowns this slice rests on.** Where inside a pixel the engine takes its own sample for pixel (X, Y): unknown for the chip. The start is the plane's value at the floor of the start vertex (established), and the window bias takes 0.5 off both axes (software expectation). That the engine adds WinOffset to a biased vertex, and whether the sum wraps at 13 or 16 bits: inferred (crime `opengl.md`, "Coordinates"). The edge pixels of a triangle differ from the software rasteriser's by 8 of 49152 in the crop on the model, and the flat triangle's interior colour by one in every channel, the CPU rounding where the engine truncates (notebook). The bits above 18 of a vertex word: inferred. The commit register of the smooth-Z variants and the order of the alpha test against depth and stencil are not cited. Draw states the QEMU model refuses are in `crime.rst`, "Draw states".

### 4.3 Express (GR2), third

The detailed driver design is [graphics-gr2](graphics-gr2.md).

| | Fact | Rating and source |
|---|---|---|
| Machines | Indigo: XS, XS24, XZ, Elan; Indigo2: XZ, Elan, Extreme; Indy: XZ | Indigo boards established (Elan Technical Report, inventory decode; gr2 `platforms/express/README.md`); Indy and Indigo2 software: observed (the same GL token stream ships for IP22, gr2 `ip22-slot-comparison.md`); Indigo2 board topology unknown (gr2) |
| Drawing engine | HQ2 command FIFO feeding GE7 geometry engines and the RE3 raster engine; text-port tokens (colour, point, rectangle, character draw, rectangle copy) at `+0x40644` onward; no host-addressable pixels | observed (gr2 host contract, NetBSD `grtwo.c`); no pixel aperture: inferred |
| Microcode | nothing draws without it: the kernel downloads a built-in console image, the PROM carries its own console images, user space loads `hq2.bin` and `ge7.bin` | observed (gr2 `microcode.md`, `README.md`) |
| RE repository | gr2: host window, FIFO depth 63 and thresholds, finish flags, probe record, loaders, token slots, first microcode decode | gr2 `b47e9b4` |

**Driver work.** Drive the text-port tokens (rectangle fill, character draw, rectangle copy) for the desktop, as NetBSD's console does,
with the microcode the PROM left running when the console was graphics. Pixel pushes need the GL's image tokens or pixel DMA through the
MC; both depend on microcode entry points gr2 has only partly decoded. Modes: none beyond the monitor code's (1280x1024, or 1024x768
for code 6, observed in the probe record). The HAL head is the same token set.

**What blocks it.** Whether the PROM's console microcode survives the Indy-style hand-off to the little-endian restart, and the byte
order of GIO32 word registers toward a little-endian CPU ([windigo risk 4](windigo-nt-platform.md)), are unknown. If the microcode does
not survive, the driver loads SGI's from the user's media (ruling 21). The Indigo waits for a machine model; its entry board, LG1
(REX1), follows Express on the same route, from the newport repository's REX1 pages.

### 4.4 IMPACT (MGRAS), fourth

The detailed driver design is [graphics-mgras](graphics-mgras.md); it amends the STOP-screen rule of section 6 for this head (a full take-back, no pad).

| | Fact | Rating and source |
|---|---|---|
| Machines | Indigo2: Solid, High, Maximum IMPACT (HQ3); Octane: SI, SSI, MXI and the E-series (HQ4); Origin 2000 and SGI 2100: the SI Viz Console | Indigo2 boards established (Indigo2 IMPACT Product Guide, owner's guide 007-2849-004; gr4 `board-facts.md`); Octane boards: software expectation (QEMU's graphics page lists them); SI Viz Console established, Solid IMPACT inferred (big-iron 4.6) |
| Drawing engine, host side | [big-iron section 4](big-iron-graphics.md#4-impact-mgras): six-write rectangle fill, character rows, PIO block write, burst write, page-list DMA | software expectation (OpenBSD `impact.c`, gr4) |

**Driver work.** The miniport keeps the PROM's 1280x1024 visual switched to 24-bit RGB (big-iron 4.4). The DLL fills by the six-write
fill, draws text by character rows and pushes images by the burst write (two pixels a store) once big-iron 4.2's microcode question is
settled, by rectangle runs until then. Screen-to-screen copy is not hooked: OpenBSD says board copies are unreliable (software
expectation), and the mirror makes copies a push. The bench is the Origin 2000, where the IP27 HAL runs NT. Indigo2 IMPACT needs an iris
Indigo2 with the windy HAL, not planned.

### 4.5 VPro (Odyssey), fifth

| | Fact | Rating and source |
|---|---|---|
| Machines | Octane2 (V6, V8, V10, V12), Fuel (V10, V12 at widget 13), Tezro (widget 12), Onyx 350 | widget placement established from published `hinv` captures (odsy `widget-placement.md`); board list: software expectation (QEMU's graphics page) |
| Drawing engine | [big-iron section 5](big-iron-graphics.md#5-vpro-odyssey): quad fills, the PIO rectangle write in cells of at most 16 pixels, descriptor DMA | software expectation and observed (OpenBSD `odyssey.c`, odsy) |

**Driver work.** Fills as quads, text and pushes as PIO rectangle writes, cursor through the display FIFO, 1280x1024x32 from the PROM's
install. VPro waits for a desktop on a VPro host: the Fuel runs NT on QEMU with a VGA fixture ([ip35-family](ip35-family.md)), and the
board's state across the shim's node reset is unknown there.

### 4.6 InfiniteReality (KONA), sixth

| | Fact | Rating and source |
|---|---|---|
| Machines | Onyx2 (InfiniteReality, IR2), Onyx 350 and Onyx 3000 (IR3, IR4) | observed (kona `ir2e-ir3-products.md`, captures and SGI's posted product table); QEMU's Onyx2 deskside puts the pipe on XIO 4 |
| Drawing engine | [big-iron section 6](big-iron-graphics.md#6-infinitereality-kona): textport for text only; X tokens for boxes and image writes after the four-file firmware load | observed (kona) |

The detailed design is [graphics-kona](graphics-kona.md).

**Driver work.** Largest of the set: the miniport loads the ARM firmware, slot table, distributor and engine programs from the user's
media, sets its pixel mode and records the 13-word graphics-context template that kona decodes for the plain 8-bit and 24-bit visuals
(`x-state-words.md`, answering big-iron request 18). The DLL fills with `X_BOX` and pushes with `X_PIX_WRITE`, DMA above the module's
threshold. Every command carries its wire length for the bug-check pad (section 6).

### 4.7 RAD4 (PCI stand-in), seventh

PsiTech's RAD4 (Origin 200) and RAD4-KM (Origin 2000): the pairing is established (PsiTech owner's guide, release 1.3). The drawing
engine is not identified (the run tool's graphics inventory leaves the GPU, memory and DAC unresolved; `crates/rad4` drives only the PLX 9060
and IBM RGB561), so its row stays unknown. Today `rad4.sys` runs under `framebuf.dll`, drawing straight into BAR2 with 13 modes at 32
bits (observed, [origint 5.5](origint-nt-platform.md#55-display)). **No DLL, no ICD** ([D-0033](../decisions/D-0033-own-display-dll-per-head.md)):
the CPU addresses the pixels, so `framebuf.dll` already draws without a shadow, and with no identified engine our DLL could only add a
cached mirror. OpenGL there is Microsoft's software GL. If the engine is identified (a board photograph or PsiTech's package), this row
reopens. The detailed design, with what reopening would cost and the order to measure in, is [graphics-rad4](graphics-rad4.md).

### 4.8 Onyx4 (ATI): out of scope

The Onyx4 UltimateVision is an Onyx 350 host plus G2 graphics bricks with two ATI FireGL X2-256 pipes each (established: SGI
*UltimateVision Graphics Porting Guide* 007-4297-001, printed page 8). Out of scope: the Onyx 350 does not yet run NT
([ip35-family](ip35-family.md)), the brick's bridge is unknown, no emulator models the brick, and the pipes are ATI GPUs whose bring-up
is ATI's (inferred: it starts from an x86 option ROM a MIPS machine cannot run). It reopens if the Onyx 350 runs NT and someone supplies
the bridge facts.

## 5. OpenGL

### 5.1 What the era did

Ratings and sources are in [nt-opengl-icd-era](../research/nt-opengl-icd-era.md). What it fixes here:

- `opengl32` redirects a device pixel format's GL calls to a vendor ICD DLL, and the ICD talks to the display driver only through
  `ExtEscape`. Microsoft defines two escapes, `OPENGL_GETINFO` and `OPENGL_CMD` (a header of sub-escape, flags, window object and
  translation object, then vendor data). The framework is Microsoft's (established, ICD kit); the sub-escapes are ours.
- NT 4.0 lets no user process map hardware registers: the ICD builds command packets in host memory and the kernel graphics driver
  dispatches them (established, ICD kit). Command buffers are host memory mapped to the ICD and board registers stay kernel-only, which
  fits [D-0007](../decisions/D-0007-ip27-hal-patches-nothing.md): it gave up user mappings of device memory, not of host memory.
- SGI split its own NT 4.0 driver three ways: a user-mode ICD holding the whole of OpenGL (about two thirds of it generic code), a
  display driver that answers the escapes and queues work, and a miniport that schedules each context's work on the engine (software
  expectation, cobalt `c3bb019`). 3Dlabs gave each context a DMA buffer split into sub buffers for queued DMA (established). Section
  3.1's layers follow.
- A real ICD falls back to software for states the board lacks (established, ICD kit). MCD moved only the rasteriser, and vendors with
  board geometry moved to ICDs (inferred), so no MCD.
- No hardware ICD is known on MIPS NT. Four vendors announced MIPS drivers for NT 3.5; whether any shipped is unknown. We may be first,
  and whether MIPS `opengl32` loads an ICD was the probe of step 7.
- **Observed (O2 spike, a stub ICD).** MIPS `opengl32` loads an ICD. `win32k` asks the display DLL's `DrvDescribePixelFormat` for the format
  count and `mcd32` is asked once (`ExtEscape(0xC04)`); with a driver format chosen, `DrvSetPixelFormat` runs and `opengl32` sends
  `QUERYESCSUPPORT(OPENGL_GETINFO)` and `ExtEscape(OPENGL_GETINFO)` (4 bytes in, value 0; room for 532 out: interface version, driver
  version, UTF-16 name). It reads `OpenGLDrivers`, loads the DLL, then calls `DrvValidateVersion` (with the driver version),
  `DrvSetCallbackProcs(3, ...)`, `DrvCreateLayerContext(hdc, 0)` for `wglCreateContext`, `DrvSetContext` for `wglMakeCurrent` and
  `DrvDeleteContext`. Pixel formats and `SwapBuffers` are the display DLL's DDI entries (`DrvDescribePixelFormat`, `DrvSetPixelFormat`,
  `DrvSwapBuffers`), not the ICD's. A DLL with no export table loads and then fails with `ERROR_PROC_NOT_FOUND`. Tried later (Indy, a real ICD, 2026-11-27): `DrvSetContext` returns
  a table of 336 function pointers (a size word, then the entries) and every `gl*` call then goes through it, in the slot order of [gl-core's `slots`](../../crates/gl-core/src/slots.rs), which
  was read from the stubs of the NT 4.0 MIPS `opengl32.dll` (those stubs jump through the thread's table, and 336 is OpenGL 1.1's entry count). `SwapBuffers` reaches `DrvSwapBuffers` only if
  `DrvSetPixelFormat` made a `WNDOBJ` with `EngCreateWnd`; without one the swap fails and the driver is never called. `ExtEscape(OPENGL_CMD)` reaches `DrvEscape` with the sub-escape in the header's first word.
  Not tried: any MCD past `mcd32`'s first escape. The VisWS ICD note (cobalt `630b409`,
  `4981b41`, fix `add9b42`) has the registry value `SGI=<dll>` with no `Flags`, `DrvValidateVersion` accepting 2, and a first
  `FIRSTSETCONTEXT 0x41` then `SETCONTEXT 0x40` for that board; the note itself was not opened here.

### 5.2 Our ICDs

One **GL core crate**, `gl-core`, holds what no head changes: the OpenGL 1.1 state machine and API entry points, display lists,
evaluators, the texture manager, pixel transfer, state validation with function picking (as the ICD kit does it) and a CPU rasteriser
for the fallback. Each head adds a **back end**: how this board draws what the core hands it. The ICD DLL is the core plus one back end.
Built on Newport (2026-11-27): `gl-core` has the immediate-mode pipeline, matrices, lighting (no spot lights), texturing, depth, blending, culling, client arrays and the CPU
rasteriser; display lists, evaluators, stencil, fog and the rest answer `GL_INVALID_OPERATION` ([the crate's README](../../crates/gl-core/README.md) lists them).
The back end is a **span stream**. Newport has no host-addressable pixels and no hardware depth, so, as SGI's own OpenGL did on this board, the CPU does transform, lighting, depth,
texturing and blending, and REX3 only paints what the CPU decided. Every colour-buffer write of the rasteriser is also recorded in a stream of two ops (`gl-core`'s `span` module):
a flat rectangle (rows of one colour and extent merge into one) and a run of pixels (a flat stretch of eight pixels or more inside a row is cut out as a rectangle). The ICD
sends the stream to `newport.dll` in `OPENGL_CMD` escapes (sub-escape `0x42`, at most 8 KiB each, after a `0x40` that names the window and says the surface is drawn by the stream);
the display driver (`gdi-core`'s `glstream`) clips each op to the window, writes it to the mirror in the screen's format, and has the head draw it: a block fill, or a packed host-pixel
block of one row. The stream is inside one display-driver call, so the head keeps the draw state (`DRAWMODE1`, `DRAWMODE0`, `COLORI`) between ops and stores only what changed. The ICD keeps its own
colour buffer too, for `glReadPixels` and as the fallback: a display driver that refuses the stream gets whole frames as pixels, as before. `glOrigamiHardware(0)` forces that path, which is
how `indy-gl-scene` measures both on one scene. The pixel format is one: double-buffered RGBA 8888 with 24 depth bits; the stream draws straight to the screen, so `DrvSwapBuffers` has nothing to
do for it; on the 8-bit screen each colour is mapped to the nearest of the screen's 256 palette colours (the 3-3-2 cube of RGB, matched to the palette as it stands), with no dithering.
Which GL formats an XL8 can really show stays unknown.

**What the stream sends.** The recorder keeps, per row, the columns the rasteriser wrote, and reads the pixels from the colour buffer when the stream is flushed (at `glFinish`, and before a colour clear), so a pixel drawn over twice is sent once in its final colour. On the test scene that is 1,260 ops down to 828 (507 fills and 321 runs of 1,824 pixels) and the frame's register stores 4,520 down to 3,918.

**The CPU rasteriser's cost.** It is the fallback for every head and card feature the hardware lacks, and the whole pipeline on a head with no engine, so [`tools/glbench`](../../tools/glbench/README.md) counts its MIPS II instructions under Unicorn next to its host time. Walking triangles by row with 32-bit edge steps, a pixel loop specialised on depth, texture and per-pixel colour, filled clears and cached normal matrices took the fixed scene from 22.4 to 4.8 million instructions and the other five scenes 3.1 to 5.5 times lower, every pinned frame unchanged; the guest's draw time on `indy-gl-scene` fell 4.2 to 4.5 times ([notebook](../notebooks/graphics.md#2026-11-28-the-cpu-rasteriser-3-to-5-times-fewer-instructions)). Interpolating by increments would go further but changes pixels, which needs a decision on the hashes.

**What REX3 does not draw yet.** Shaded (Gouraud) spans, dither and REX3's own lines. On the 8-bit colour-index screen the colour map is the desktop's palette, so REX3's colour
registers could only ramp a colour index, which is no ramp of colours; the engine's RGB mode writes a 3-3-2 byte whose bit-interleaved layout (REX3 specification table 22) is a colour
only under a colour map built for it, and the pixel's window ID would have to select that mapping (XMAP9 mode-table entry, VC2's display-ID tables). That is the RGB visual of step 3's neighbourhood (decision below). Lines are drawn
as the spans and rectangles the CPU rasteriser's pixels make: its DDA line is not REX3's Bresenham, so an engine line would change pixels the host hash fixes, except for the horizontal, vertical and 45-degree lines where they agree.

*Decision, 2026-11-28: not built, and what would settle it.* The newport repository now has REX3 pages for the byte lanes and host pixels (`devices/rex3/byte-lanes.md`, `host-pixels.md`), the XMAP9 and the board, and none for shaded spans, dither or lines: its REX1 pages are the Indigo Entry board's chip and
say so. So the only source for those draw modes is the published REX3 specification, which gives the registers and not what the colour map does with a 3-3-2 RGB byte on this board: the XMAP9 page rates the ramp addresses (0x1D00, 0x1E00, 0x1F00) *inferred* and the colour map's reading of them *unknown*, because no colour-map
specification is held there. An RGB visual for the GL window also needs a display-ID entry in VC2's line table (RAM from 0x1000, written by the PROM and kernel) kept in step with the window as it moves, resizes and is covered, which the stream does not track (it clips to the window rectangle only), and a mode-table entry (`rgb8`, entry 4 in the diagnostics' table) that no code here writes.
iris would accept any of it and prove nothing about the board. Request G1 stays open for exactly this: the draw modes and the colour map's ramp rule. Until it is answered the head draws what the CPU decided, flat fills and host pixels, which are exact on every board.

*Update, 2026-12: what the newport repository answers since.* `devices/rex3/colour-and-patterns.md` gives the shade registers' printed formats (COLORRED `o12.11`, the others `o8.11`, slopes sign-magnitude on write and two's complement on read; the in-word bit positions are inferred and the red integer position in RGB mode is unknown because the specification conflicts with itself), the dither, and the 24-bit formats (PLANES 1, DRAWDEPTH 3, RGBMODE 1; host pixels at HOSTDEPTH 32 are red-low). `devices/cmap/README.md` rates the ramp addresses above as inferred. So the colour map's ramp rule is no longer unknown, but the display-ID entry in VC2's line table that an RGB visual needs is still not tracked here and the red-integer unknown blocks Gouraud spans, so the decision stands: not built. Not run: this describes the pages, not any guest.

Exports, NT 4.0 form: `DrvCreateContext`, `DrvCreateLayerContext`, `DrvDeleteContext`, `DrvCopyContext`, `DrvShareLists`,
`DrvSetContext`, `DrvReleaseContext`, `DrvGetProcAddress`, the layer-plane and palette calls, `DrvSwapLayerBuffers` and
`DrvValidateVersion`. The display DLL carries `DrvDescribePixelFormat`, `DrvSetPixelFormat` and `DrvSwapBuffers`. A Windows 2000 build
would export those three from the ICD too and set the registry `Flags` bit (established, ICD kit); NT 4.0 is the target.

| Head | Back end: what the board does | Command-stream sources | Needs besides the 2D DLL |
|---|---|---|---|
| Newport | REX3 draws flat spans as block fills and the CPU's other pixels as packed host pixels (built); shaded and dithered spans and lines wait for an RGB visual; the ICD does transform, setup, Z and texture on the CPU | REX3 specification 3.1, 3.5, 3.8 and 3.9 (a published manual; request G1 asks the newport repository for a REX3 page) | which GL pixel formats an XL8 can show is unknown |
| CRM | the rendering engine rasterises triangles with Z and textures; the ICD does transform and lighting on the CPU | crime `326e127` (the X module and libGLcore command stream) | request G2; the engine's little-endian behaviour |
| Express | HQ2 token stream to GE7 geometry engines and RE3 | gr2 `b47e9b4`, host contract | microcode from the user's media (ruling 21) |
| IMPACT | the HQ3 or HQ4 FIFO takes GL commands; geometry on the board | gr4 `software/opengl/gl-commands.md` | whether GL needs microcode (big-iron 4.5) |
| VPro | command FIFO and descriptor DMA; geometry on the board | odsy `software/opengl/opengl.md` | the board's DMA contract (big-iron 5) |
| InfiniteReality | the pipe takes GL commands; geometry on the board | kona `software/opengl/gl-command-map.md` | the four-file firmware load |

The pages in the command-stream column exist in the repositories' file lists; they were not re-read for this page. Request G7 asks for
the per-head sequences an ICD needs, graded.

### 5.3 The kernel half

It is the display DLL's `OPENGL_CMD` handler and the miniport, not a third driver.

- `OPENGL_GETINFO` answers version 2, the driver's version and the display driver's name; `DrvValidateVersion` checks the pair.
- `OPENGL_CMD` carries the private sub-escapes: context create, set, release and delete; map a command buffer; submit a closed run of
  commands; finish; clear; swap; pixel upload and readback; buffer and texture memory. A submit names a position in the context's own
  command buffer; the display DLL checks it lies inside, as SGI's does, and queues it to the miniport.
- Command buffers are non-paged host memory the miniport allocates and maps to the ICD; the board never sees a user address. The stream
  is trusted (a bad one can DMA anywhere on boards that DMA): the era's trust model, stated as a limit.
- One thread is inside a graphics escape at a time (the kit's implicit serialisation), so a first version needs no scheduler; contexts
  share the board by serial submission. A scheduler, as SGI's miniport has, comes only if a measurement asks.
- `EngCreateDriverObj` frees a context's resources when its process dies. A window's clip changes arrive through a `WNDOBJ`.
- Floating point: the escapes run with floating-point state saved and a 60 KB stack (established, ICD kit), but the ICD builds the
  stream in user mode, so the kernel half needs no floating point of its own.

### 5.4 GL windows and the mirror

A window with a device pixel format is drawn by the board, not by GDI, so the mirror is stale there. Two rules, both inferred until
step 7 measures them:

- The push of dirty rectangles is clipped by the regions of GL windows (from their `WNDOBJ`s), so a GDI push never overwrites GL pixels.
- GDI reads inside a GL window come from the mirror and may be stale. Where the board can read back, a GDI read of a GL window first
  refreshes the rectangle through the head's readback path; where it cannot (the big-iron boards), the read returns the mirror. Which
  applications read their own GL windows through GDI is unknown.

### 5.5 Software fallback

Software OpenGL has two forms and both stay. Windows with a generic pixel format use Microsoft's `opengl32` software GL, which draws
through our display DLL's `DrvCopyBits` and needs nothing else (software expectation). A device pixel format whose state the board cannot draw falls back
inside the ICD to the core's CPU rasteriser and pushes the result through the display DLL's image path. The screensavers on the MIPS CD
(`ss3dfo`, `ssmyst`) exercise the first form; `glscene.exe` exercises the second.

## 6. Hand-off and STOP screens

The HAL owns the screen before the miniport loads and after a bug check; the drivers own it between. The mechanism is unchanged from
[hal-boot-display](hal-boot-display.md#handing-the-display-over): `HalAcquireDisplayOwnership` stores the miniport's `HwResetHw`, and
the next `HalDisplayString` calls it and reclaims the console. Per [big-iron 3.4](big-iron-graphics.md#34-stop-screens-after-logon), the
head's backend switches to a post-driver drawing path after a driver has run. What our DLL changes:

- **The DLL writes to the board too.** A bug check can land inside a DLL command, and now inside an ICD submission. The DLL and the
  miniport share one block in non-paged memory, made by the miniport and handed to the DLL by a private IOCTL at `DrvEnablePDEV`
  (display DLLs run in kernel mode). It records the command in flight and the words still owed. `HwResetHw` pads the open command to
  its wire length and no further, then marks the DLL dead. On InfiniteReality the pad rule and lengths are kona's
  `command-cut-short.md` section 4 (one word too many becomes token 0 and loses the ARM: established for the handler); the VPro and
  IMPACT halves are open (big-iron request 17).
- **Drawing state.** `HwResetHw` restores what the HAL's head needs: the 16 text colours and the hidden VC2 cursor (Newport, since 2026-11-28; the hardware pointer is not part of the framebuffer, so without that it stayed over the STOP text), window ID 0's visual
  (IMPACT), the 13-word template (InfiniteReality, recorded at mode set), and on the O2 the rendering engine idle and the boot mode's
  window settings. If the user picked a mode other than the boot mode, `HwResetHw` sets the boot mode back first, as `rad4.sys` does.
- **No timer to stop.** With the refreshers gone, the race between a refresher tick and the HAL's text (a "half sent block draw",
  newport README) goes away. Only the in-flight command remains.
- **Order on a mode change.** `DrvAssertMode(FALSE)` waits for the board idle and leaves the mirror intact; `DrvAssertMode(TRUE)`
  pushes the whole mirror. Neither involves the HAL.

The acceptance is the per-head STOP-over-desktop check (section 8), run twice: once idle, once stopped during a repaint.

## 7. Shared knowledge with the iris and QEMU engines

Drivers drive hardware; engines model it, and our models are never a driver's specification (ruling 24). So: register facts are shared
as generated definitions from the RE repositories (section 3.4); engine crates (`sgi-mgras`, `sgi-vpro`, `sgi-kona`, `sgi-gpu-core`) are
not shared as code, because a driver built on a model would encode the model's guesses; they are shared as a bench, where a host test
feeds a recorded command stream into an engine crate and hashes the frame (a pass shows the stream and the model agree, never that a
board accepts it). A driver that disagrees with a model files the disagreement against the model with the driver's source. Microcode
and video format files are SGI's and never shared or committed: disk preparation copies them from the user's IRIX media (ruling 21;
big-iron 6.6).

## 8. Order of work and proofs

Every proof is a boot check under `tools/bootcheck` plus a host test, and each states its number. Emulator time is not hardware time,
so speed proofs count **uncached bus writes** to the board per scene, from the recording backend on the host and from the emulator's
trace on the bench. Elapsed time is recorded but not used to pass.

`gdiscene.exe` is a small Win32 console program drawing a fixed scene: 1,000 solid `PatBlt` fills of 64x64, 1,000 `BitBlt` screen
copies of 64x64, 500 lines of `TextOut` in the system font and one full-screen `SetDIBitsToDevice`, then writing its counters to a
file. `glscene.exe` draws a fixed OpenGL scene on a double-buffered device pixel format: a clear, flat-colour axis-aligned quads whose
pixel coverage OpenGL fixes exactly, overlapping depth-tested quads, lines and a swap; it then reads the frame back with `glReadPixels`,
prints `GL_RENDERER` and writes its counters. The toolchain builds a user-mode MIPS program (observed in the 2026-11-27 spike, whose
`scene.exe` is a smaller scene). The checks are `<machine>-gdi-scene` and `<machine>-gl-scene`.

| # | Step | Bench | Proof (measurable) |
|---|---|---|---|
| 1 | `gdi-core` and the Newport head with every call punting; miniport refresher removed | iris Indy | `indy-gdi-scene`: final screen hash equals `framebuf.dll`'s; `indy-desktop` stays green; REX3 writes for the scene recorded as the baseline and lower than the refresher's |
| 2 | Newport fills, copies, text, packed image push, VC2 cursor | iris Indy | same hash; REX3 writes per 64x64 fill at most 20 (against 4,096 pixel writes pushed); total scene writes against step 1 |
| 3 | Newport XL24: 24-bit mode | iris Indy, if iris models XL24 (unknown) | crop hashes of the logon dialog at 24 bits. Not built: only the plane count's register rule is (reported as `planes` by `indy-gdi-scene`); the mode needs the colour-map ramp rule, the display-ID entry and the host depth-32 lanes, all unknown (XMAP9 and board pages) |
| 4 | GBE modes 8, 16, 32 bits, 640x480 to 1280x1024, without the PROM's mode | QEMU O2 | `o2-gdi-scene-8`, `-16`, `-32` at 1280x1024: crop hashes (built; the other three sizes are offered, not run); the mode shows in the scene's geometry line |
| 5 | O2 DLL (`crime.sys`, formerly `gbe.sys`): CPU push first, then rendering-engine fills and copies, MTE push (after request G2) | QEMU O2 | scene hash equal to the same DLL with every call punting; CPU stores to tiles for the scene go to zero with the MTE push. Built: engine fills and copies, and the push by the engine's transfer from the mirror at 8 and 32 bits (scene stores 9,890 and 14,385, [notebook](../notebooks/graphics.md#2026-11-27-the-o2s-engine-push)); 16 bits and the pass-through rule keep CPU stores; text is a push, lines are not on the engine; not built: the MTE push |
| 6 | STOP over the desktop on Newport and the O2 | both | STOP text crop hash equals the boot-time STOP's, idle and mid-repaint. Newport, idle: built as `indy-stop`, whose crops are the kernel's own `c000021a` text and plain blue where the desktop, pointer and taskbar were (the boot-time STOP is a different bug check, so its text cannot be the same crop); the O2 has `o2-stop`: the blue text screen appears on the GBE with nothing of the desktop left (captured 2026-11-28; no notebook entry records a verdict, and the mid-repaint probe is not run there). Mid-repaint is a probe, `STOP_BUSY=1 tools/bootcheck/boot indy-stop`: it **fails** on iris in four runs of six, with pieces of the second thread's last fill and image push left on top of the STOP screen (notebook, 2026-11-28); unresolved, no source says how REX3 leaves a primitive that is waiting for host pixels |
| 7 | OpenGL plumbing on Newport: `gl-core`, `newptgl.dll`, the escape handler, pixel formats, the registry value; the CPU rasteriser pushes through the DLL | iris Indy | `indy-gl-scene`: `glscene.exe` reports our `GL_RENDERER`, so MIPS `opengl32` loaded the ICD (the probe); the read-back frame's hash equals the host test's, the counters show the frame crossed to the display DLL, and the window's screen crop hashes to the recorded value; exact-coverage primitives hash equal to Microsoft's software GL; `ss3dfo` runs 60 s with no STOP. Built: all but the last two (not run) |
| 8 | Newport hardware GL: spans and lines by REX3 | iris Indy | same scene; REX3 writes per frame against step 7. Built for flat spans and pixel runs: the screen crop equals the CPU path's, the frame's stores 12,293 down to 3,918 (recorder of final pixels, 2026-11-28), and the part REX3 changes (`glFinish` and `SwapBuffers`) takes 0.37 and 0.49 of the time it did in the two runs of the pair (the whole frame 0.85 and 0.91, the rasteriser being the rest); `indy-gl-scene` checks all of it; shaded, dithered spans and lines are not built (decision in 5.2) |
| 9 | O2 ICD: rendering-engine triangles, Z, textures (after G2 and G7) | QEMU O2 | `o2-gl-scene`: exact-coverage hash equal to step 7's reference; engine commands per frame reported. Built and run (2026-11-29): the screen crop hash equals gl-core's host frame, and the frame hash `c1d1247616676e7` equals the Indy's; the escapes are 29 a frame and the span pass stores 2,588 registers against the pixel pass's 139, so the engine path is not yet cheaper on the O2 |
| 10 | Express text head and desktop, then its ICD | iris Indigo2 XZ | HAL banner and STOP 0x7B screen hash (as `origin300-stop7b`), the desktop crop hash, then `indigo2-gl-scene` (after G3) |
| 11 | IMPACT text head, DLL and desktop, then ICD | QEMU Origin 2000 with an SI | `origin2000-mgras-stop7b`-style banner and STOP crop hash; the same image with no board reaches the same serial markers; `origin2000-gdi-scene` with FIFO writes reported, rectangle runs against burst writes; then `origin2000-gl-scene` |
| 12 | VPro text head, DLL, desktop, then ICD | QEMU Octane2, then Fuel | as 11 |
| 13 | InfiniteReality textport head, the four-file load, desktop, then ICD | QEMU Onyx2 | as 11; the cut-command pad test: a bug check forced mid-`X_PIX_WRITE` still draws the STOP |

Step 11's boot is the one-node Origin 2000 with the SI at IO3 (`-device sgi-mgras,slot=io3,product=si`), the NT ARC stage and the
system disk with `ql10wnt.sys` disabled so NT prints its banner and stops at 0x7B, the method of `origin300-stop7b` (not yet run on the
Origin 2000). If OpenBSD's sequences do not draw on QEMU's board, the model is checked against OpenBSD and gr4, not the backend bent to
it. Steps 11 to 13 carry big-iron's milestones over, with our DLL as the desktop driver. Steps 1 to 4 depend on no open RE request;
step 5 waits for G2.

## 9. Decisions made

The owner's five decisions of 2026-11-27 are recorded and drive this page.

| Decision | Record |
|---|---|
| Own display DLL per head on a shared platform; RAD4 stays on `framebuf.dll` (amends ruling 20) | [D-0033](../decisions/D-0033-own-display-dll-per-head.md) |
| Modes from cited sources; SGI video format files read at run time (ruling 21 covers them) | [D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md) |
| Register definitions generated from the RE repositories at a cited commit | [D-0035](../decisions/D-0035-register-definitions-are-generated.md) |
| Full OpenGL ICD on every head; software GL only as the fallback | [D-0036](../decisions/D-0036-full-opengl-icd-on-every-head.md) |
| Names | [D-0037](../decisions/D-0037-graphics-driver-names.md) |


## 10. Unknowns and requests

Open, each blocking the step named:

Answered by the 2026-11-27 spikes ([notebook](../notebooks/graphics.md#2026-11-27), on QEMU's O2): the toolchain links a display DLL and builds
user-mode programs and DLLs; a device-managed surface with a cached mirror boots to the same screen as `framebuf.dll`; MIPS `opengl32` loads
an ICD (section 5.1). Still open:

- whether a MIPS MCD runs, and how GL windows and the mirror interact (section 5.4): the swap writes the whole window rectangle into the
  mirror, with no clip to the window's visible region yet (an ICD runs GL through `DrvSetContext`'s dispatch table: answered, section 5.1);
- REX3 byte lanes from a little-endian CPU (every Newport step): unknown (newport `62aaf71`, `2bfd18c`, `bfc2d03`, fixes `e963134`, `fb008fe`).
  Our `<<24` stores are right only under the "fixed lanes" candidate; the start-up probe is a word write of 0x5A to the XMAP9 cursor MSB
  read back. XL24 detection and configuration are on `devices/xmap9`; iris's XL24 support and which GL pixel formats an XL8 can show are
  still unchecked (steps 3 and 7);
- CRIME's behaviour for a little-endian CPU on wide registers (steps 5 and 9; GBE's pixel order is a software expectation, `gbe::PIXEL_ORDER`): the HAL's "byte-swap the 64-bit
  doubleword" is not confirmed (crime `0073fce`, `1d14181`, `82fc697`, `d674ce4`, fixes `6a8a9da`, `967281d`). The inferred rule is lanes
  passed through (`sd` leaves the value unswapped, narrow accesses use `addr^4`), tested at run time by `ld` of the CRIME ID at +0 and `lw`
  of GBE DEVICE_ID (0x666, or 0x66060000 if reversed); the 2D fill, copy, line and push sequences are in `devices/re/de-2d-drawing.md`;
- whether Express console microcode survives the little-endian restart, and GIO32 byte order (step 10);
- the VPro and IMPACT halves of the cut-command question (big-iron request 17) and the rest of big-iron's open gaps (steps 11 and 12).

Requests for the graphics reverse-engineering notes:

- **G1, newport: a REX3 page.** The registers the DLL and ICD use (block draw, copy, stipple, span and line draw, HOSTRW packed modes,
  DCB access), graded from the REX3 specification, NetBSD and the shipped IP22 PROM, with the byte lanes a word store sets.
- **G2, crime: a little-endian host.** What the rendering engine and interface buffer accept from a CPU whose 64-bit stores arrive in
  little-endian order, and the GBE pixel order inside a fetch, from the specification's revision history, NetBSD and Linux. If no
  source settles it, say so, and the DLL keeps the CPU push.
- **G3, gr2: console microcode across a restart.** What the PROM's console images leave in the HQ2 and GE7 stores, and whether a CPU
  restart without a graphics reset keeps them.
- **G4, newport and gr2: Newport and Express timing.** Whether the shipped software ever programs a VC2 or VC1 timing other than the
  PROM's, and where the tables are.
- **G5, video format files.** The layout of SGI's video format files for IMPACT and VPro, and how the shipped software turns one into
  board timing, so the miniport can read them from the user's media ([D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md)).
- **G6, generated definitions for every head.** That each repository (newport, crime, gr2, gr4, odsy, kona) publishes `generated/rust`
  covering what the DLLs touch, building `no_std` for MIPS, with a tagged commit to pin ([D-0035](../decisions/D-0035-register-definitions-are-generated.md)).
- **G7, GL command streams per head.** The sequences an ICD must emit for each head: context set-up, state, primitives, clear, swap,
  pixel and texture transfer, and what the board expects across a context switch, graded, from the RE repositories' OpenGL pages.
