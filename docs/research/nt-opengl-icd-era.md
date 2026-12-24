# Hardware OpenGL drivers on Windows NT 4.0 and Windows 2000: how they were built

Research for [graphics](../designs/graphics.md) (decision [D-0036](../decisions/D-0036-full-opengl-icd-on-every-head.md)). Question: how were hardware OpenGL drivers for NT 4.0 and Windows 2000 structured in their time, so ours follows the era's real architecture?

Ratings: **established** (a published document says so), **software expectation** (shipped or public driver software relies on it), **inferred** (reasoned, or from a secondary account), **unknown**. The cobalt repository grades what a shipped binary does as "established"; here that is a software expectation.

## Sources

Held in the project's document library under `graphics/nt-opengl/` unless a message id is given. Nothing here is a hardware measurement.

| Tag | Source |
|---|---|
| MS-ICD | Microsoft, *OpenGL Installable Client Driver Reference Guide*, version 1.101, for Windows NT 4.0, NT 5.0, 95 and 98 (the driver kit's manual; portions by SGI). Copy: `ms-opengl-icd-doc-pudn-wayback-2020.doc` |
| KB-124034 | Microsoft KB Q124034, *OpenGL Interface in Windows NT 3.5* |
| KB-154877 | Microsoft KB Q154877, *OpenGL 1.1 Release Notes & Components* |
| DDK-RN | The NT 4.0 DDK release notes, graphics drivers section, quoted in Usenet `<8ev8ets3f2p7kcq0ho412ae2drc8mftbn8@4ax.com>` (2001-04-23; the original is not held) |
| MCD-swarm | retro.swarm.cz, *NT4 OpenGL Mini-Client Driver Model* (an enthusiast's account that cites the NT 4.0 and Windows 2000 DDKs): `retro-swarm-nt4-mcd-model.html` |
| 3DL-README | 3Dlabs Windows NT 4.0 driver README, 2D build 2.16.0454, ICD build 4.10.01.2105, 2000-11-15: `3dlabs-nt4-driver-readme-2.16.0454.txt` |
| SPEC | SPEC OPC Viewperf configuration pages: 3Dlabs Oxygen GMX (Nov 1998) and Intergraph RealiZm II ZX13-T (Oct 1997) |
| FAQ | *PC 3D Accelerators FAQ* part 2, about 1995-96: `pc-3d-accelerators-faq-part2.html` |
| ReactOS | `dll/opengl/opengl32/icdload.c` at `3e6033a6` (LGPL; facts only): `reactos-opengl32-icdload-3e6033a6.c` |
| Cobalt | `cobalt` at `c3bb019` (notes on SGI's Visual Workstation 320 and 540 Windows drivers, version 5.2.4): `software/windows/nt-opengl-icd.md`, `opengl-escapes.md`, `w2k-opengl-driver-comparison.md`, `w2k-swap-path.md`; `devices/cobalt-graphics/graphics-engine.md`, `nt-software.md` |
| Inventory | [nt4-mips-symbols-inventory.tsv](nt4-mips-symbols-inventory.tsv) |
| Usenet | `comp.graphics.api.opengl` threads in the Library mail root, by message id below |

Not opened: leaked Windows source, the WRK, cobalt's reverse-engineering submodule or any SGI binary. The ICD manual is Microsoft's published driver-kit text.

## 1. The ICD model on NT 4.0

| Claim | Rating | Source |
|---|---|---|
| `opengl32.dll` supplies the GL entry points; for a device pixel format they are redirected through the ICD interface to the vendor's client DLL. Generic pixel formats stay on Microsoft's software GL. | established | MS-ICD overview |
| The ICD reaches the display driver only through `ExtEscape`. Two escapes are Microsoft's and every ICD-capable display driver must answer them: `OPENGL_GETINFO` (sub-escape `OPENGL_GETINFO_DRVNAME`: output version 2, the vendor's driver version, the display driver's name as a wide string) and `OPENGL_CMD` (header `ulSubEsc`, `fl`, `pwo`, `pxlo`, the rest private). | established | MS-ICD |
| `opengl32` finds the ICD by that name: value `<display driver name> = <ICD name>` under `HKLM\Software\Microsoft\Windows NT\CurrentVersion\OpenGLDrivers`; the display applet's INF carries `[OpenGLDrivers]` and `[Files-DisplayOpenGLDrivers]`. | established | MS-ICD, Registry and Setup |
| The loader asks `QUERYESCSUPPORT` for `OPENGL_GETINFO`, sends the sub-escape, loads the DLL, then calls `DrvValidateVersion` with the driver version. | software expectation | ReactOS; MS-ICD |
| NT 4.0 ICD exports, fourteen `Drv` functions: `DrvCreateContext`, `DrvCreateLayerContext`, `DrvDeleteContext`, `DrvCopyContext`, `DrvShareLists`, `DrvSetContext` (its return value is the GL dispatch table, per ReactOS), `DrvReleaseContext`, `DrvGetProcAddress`, `DrvDescribeLayerPlane`, `DrvSetLayerPaletteEntries`, `DrvGetLayerPaletteEntries`, `DrvRealizeLayerPalette`, `DrvSwapLayerBuffers`, `DrvValidateVersion`; the manual adds the optional `DrvSetCallbackProcs`. Pixel-format and swap calls (`DrvDescribePixelFormat`, `DrvSetPixelFormat`, `DrvSwapBuffers`) are display-driver DDI entry points on NT 4.0. | established | MS-ICD; Cobalt (SGI's NT 4.0 ICD exports the fourteen and `DllMain`, nothing else) |
| Windows 2000 (NT 5.0) added a registry subkey form (`DLL`, `Flags`, `Version`, `DriverVersion`); with `Flags` bit 0 set `opengl32` calls the ICD's own `DrvDescribePixelFormat`, `DrvSetPixelFormat` and `DrvSwapBuffers` instead of the display driver's. SGI's Windows 2000 ICD exports the same plus those three. | established | MS-ICD; Cobalt `w2k-opengl-driver-comparison.md` |
| Display driver side: `DrvDescribePixelFormat(dhpdev, ...)`, `DrvSetPixelFormat(pso, iPixelFormat, hwnd)` (once per window, never changed), `DrvSwapBuffers(pso, pwo)`; window tracking by `WNDOBJ` (`EngCreateWnd`, `WNDOBJ_bEnum`, `WNDOBJ_vSetConsumer`); per-process cleanup by `EngCreateDriverObj`. | established | MS-ICD |
| NT 4.0 does not let a user process map hardware registers. The kit's approach: build DMA packets in user space and dispatch them through the kernel graphics driver. Best case, the miniport allocates a non-paged, user-accessible buffer, the ICD fills it and passes a pointer through `ExtEscape`. | established | MS-ICD, Hardware Acceleration |
| `ExtEscape` serialises: one thread is inside a graphics escape at a time, so the surfaces need no lock for DMA-packet rendering. | established | MS-ICD |
| Hardware that cannot clip to a complex window region gets each packet dispatched once per clip rectangle; packets are atomic (no state carried between them). | established | MS-ICD (S3 ViRGE sample) |
| `OPENGL_CMD` and `OPENGL_GETINFO` run in an enhanced kernel environment: floating-point state saved and restored (on x86; "so floating point is usable on all platforms") and a 60 KB stack. | established | MS-ICD, Kernel Mode Issues |
| The kit carries a generic software pipeline (`glcore`, rasterisers), a null device and an S3 ViRGE sample driver; a driver overrides state validation ("picking") per context and falls back to the generic path for states the hardware lacks. | established | MS-ICD |
| The kit uses DirectDraw as drawable and texture surface manager; NT's DirectDraw gives no exclusive lock, so it cannot serialise hardware access. Textures have three copies (application, internal, resident). | established | MS-ICD |
| A context is single-threaded and bound to one drawable; a drawable can have several contexts and is multi-threaded. | established | MS-ICD, Interactions |

## 2. SGI's Visual Workstation driver (Cobalt): how SGI split it

The 320 and 540 are x86, Windows NT 4.0 (and a Windows 2000 build), version 5.2.4 of December 2001 (Cobalt `nt-software.md`). Three images:

| Image | Role | Rating |
|---|---|---|
| `sgcoicd.dll` (user mode, 1,069,328 bytes) | The whole OpenGL 1.1 implementation. Of 3,633 functions, about 2,300 are generic OpenGL machinery from SGI's base code (state, display lists, evaluators, span and image fallbacks); about 570 are the Cobalt back end. It writes the engine's packets directly into packet-buffer memory the kernel side mapped for it and never touches an engine register. | software expectation (Cobalt `nt-opengl-icd.md`, `graphics-engine.md`) |
| `sgcodd.dll` (display driver) | The GDI hooks, the pixel-format and swap hooks, and `DrvEscape` answering `OPENGL_GETINFO` (version 2, its own file name) and `OPENGL_CMD`. Private codes `0x40` to `0x64` (33 call sites in the ICD): create, set and delete context, share lists, buffers and bind, pixel DMA, swap, finish, clear, pixel buffers, layer planes. Each queued request carries the position of a closed packet node, checked to lie inside that context's own packet buffer, then becomes a typed work item ("drop") for the miniport. | software expectation (Cobalt `opengl-escapes.md`) |
| `sgcomp.sys` (miniport) | Maps the engine, takes interrupts, schedules the drops of every context's render node in software, loads each context onto the engine in turn and builds the chain and table-load packets. | software expectation (Cobalt `nt-software.md`) |

What carries over to a MIPS port, as architecture and not as code: the three-image split; packet buffers in host memory mapped to the ICD; escapes as the only user-to-kernel channel; the display driver validating positions and queuing, the miniport owning the board; swap done on the kernel side (copy of partly covered tiles plus a tile flip on the Cobalt). The Cobalt ICD's run-time x86 code generators and its engine packets do not carry over.

Other Cobalt facts: the NT 4.0 ICD has no swap export, so SGI's build catches `SwapBuffers` by finding `wglSwapBuffers` from its `glFinish`; the Windows 2000 build exports `DrvSwapBuffers`, and `opengl32` calls it only when the driver's registry `Flags` bit is set, which SGI's patch installers do not do (software expectation, Cobalt `w2k-swap-path.md`). Windows 2000's own frame-buffer drivers for the machine (`sglfb`) draw in software and never touch the rendering engine (Cobalt `w2k-display-drivers.md`).

## 3. MCD and why vendors moved past it

| Claim | Rating | Source |
|---|---|---|
| NT 4.0 (1996) introduced the Mini Client Driver as a simpler way to accelerate OpenGL; it shipped with a Matrox Millennium MCD; a Windows 95 MCD was promised and the Windows 95 support never arrived. | established | KB-154877; Usenet `<36E8A103.1353FD23@sgi.com>` (SGI, 1999) for the Windows 95 part (inferred) |
| The NT 4.0 DDK advised mid- to high-end 3D vendors to consider MCD and high-end vendors to move to the ICD model. | established (quoted) | DDK-RN |
| Split: Microsoft's software renderer keeps all transformation and lighting; the user-mode `mcd32` and the system-supplied `mcdsrv32` carry commands and validate; the vendor's MCD driver rasterises into video memory and falls back per primitive. | inferred | MCD-swarm; Usenet `<73v5a2$71c$1@nntpd.lkg.dec.com>` (Compaq, 1998) |
| MCD gave no hardware transformation or lighting, no multitexture and no vendor-chosen feature set. | inferred | MCD-swarm; Usenet `<7c9eef$p54$1@geraldo.cc.utexas.edu>`, `<73v5a2$71c$1@nntpd.lkg.dec.com>` |
| In June 1998 a DEC OpenGL engineer wrote that MCD was "now dead" as a technology and that the ICD was Microsoft's way of supplying hardware acceleration on NT and 95. | inferred | Usenet `<357E4E12.9EF3DCE@digital.com>` |
| Overhead was low (a well-written MCD and ICD performed alike on a Pentium II); the weak point was per-draw-call cost. | inferred | MCD-swarm |
| Windows 2000's DDK still carried an MCD sample (S3 ViRGE), shipped in retail Windows 2000. | inferred | MCD-swarm |
| The NT 4.0 MIPS CD ships `mcd32` and `mcdsrv32` symbol files, `opengl32` and `glu32` symbols and the display drivers `mga`, `s3`, `tga`, `cirrus`, `weitekp9` and `jzvxl484`. Whether any MIPS display driver exports an MCD is unknown. | observed (inventory); unknown (MCD export) | Inventory |

## 4. Era examples

| Vendor and board | What public documents show | Rating |
|---|---|---|
| 3Dlabs GLINT and Permedia, on NT 4.0 | Three parts: a 2D display driver, a user-mode OpenGL ICD and the miniport `glintmp.sys`. One DMA buffer is assigned to each OpenGL rendering context; each buffer is split into sub buffers for queued DMA (setting two sub buffers turns queueing off); when the buffers run out the driver falls back to a slower hardware path. A Nov 1998 benchmark used 16 buffers of 128 KB and 5 sub buffers. | established (3DL-README; SPEC). Same shape as Microsoft's kit and SGI's driver |
| Intergraph RealiZm II and Intense3D Wildcat | The OpenGL renderer string reads "Intergraph GLZICD.DLL", driver 04.03.00, OpenGL 1.1, NT 4.0. Internals not documented. | established (SPEC) for the name; unknown for the structure |
| ELSA GLoria (GLINT MX or 500TX plus GLINT Delta) | NT 4.0 drivers for x86 and for DEC Alpha on the vendor's driver pages; built on 3Dlabs chips. No architecture document found. | established for the drivers; unknown for the structure |
| DEC PowerStorm 3D30 and 4D20 (TGA2), Alpha NT | Driver kit for Windows NT 3.51 and later on Alpha. A user report describes a full ICD. No primary architecture document found. | inferred (a forum thread and a quick-specs sheet seen in search results; the thread refused our fetch, so it is not held) |
| Diamond FireGL 3000 (GLINT 500TX plus Delta) and 4000 | NT 3.51 and NT 4.0 drivers including an Alpha build; OpenGL 1.1. No architecture document found. | inferred (search-result summaries of Wikipedia, DOS Days and an Internet Archive disc listing; not held) |
| SGI Visual Workstation (Cobalt) | Section 2. | software expectation |

PowerStorm, FireGL and GLoria give an existence proof of full ICDs on a non-x86 NT 4.0 (Alpha). None gives a structure document. The only public structure documents are Microsoft's kit manual, 3Dlabs' README and SGI's own binaries as read in cobalt.

## 5. Any ICD for MIPS NT?

| Claim | Rating | Source |
|---|---|---|
| Microsoft's OpenGL for NT 3.5 ran on Intel, Alpha and MIPS, with an ICD slot for vendor accelerators. | established | KB-124034 |
| Microsoft's `opengl32`, `glu32` and the `ss3dfo` and `ssmyst` OpenGL screen savers ship on the NT 4.0 MIPS CD. | observed | Inventory |
| In 1995-96 four vendors announced OpenGL drivers for MIPS NT 3.5: Oki TrianGL, Evans & Sutherland Freedom Graphics, Dynamic Pictures V192 and AccelGraphics AG300 and AG500. | established that they announced; unknown that any shipped | FAQ |
| Whether any hardware ICD ever ran on a MIPS NT 4.0 machine, and whether any MIPS display driver carried an MCD. | unknown | no public source found |

So there is no known MIPS ICD to follow; ours would likely be the first on MIPS NT 4.0, built on the era's x86 and Alpha structure. The MIPS CD's `opengl32` is the loader we target; whether it loads an ICD on MIPS is unknown until a probe runs ([graphics section 8](../designs/graphics.md#8-order-of-work-and-proofs), step 7).

## 6. What this changes in the design

- The ICD's channel is public: Microsoft's two escapes and header are defined; only the sub-escapes are ours. The earlier design called this "a private protocol we must invent, since the kit is not public" and found no ICD document in the Library. Both are corrected.
- The kernel half of an ICD is the display DLL's `OPENGL_CMD` handler plus the miniport, as on every era example. It is not a third driver.
- A real ICD carries a software fallback for states the board lacks, as Microsoft's kit and SGI's driver do. Software OpenGL is a fallback inside each ICD, not a separate route.
- Pixel formats that name hardware belong to the display driver on NT 4.0 and to the ICD on Windows 2000. Our NT 4.0 target puts them in the display DLL.
- Commands travel through host memory mapped to the ICD, and the board's registers stay kernel-only. That fits [D-0007](../decisions/D-0007-ip27-hal-patches-nothing.md), which gave up user mappings of device memory, not of host memory.
- MCD is dropped: no source shows a vendor that wanted board geometry choosing it.
