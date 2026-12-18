# Shared graphics architecture: what every SGI head shares and what stays per head

Status: design, with the first pieces of the shared layer landed. What runs is what [graphics](graphics.md) records: Newport's 2D DLL and ICD, the O2's 2D DLL and its ICD. The shared crates of section 15 now exist, each with host tests, and the chip crates for Express, IMPACT, VPro and InfiniteReality are added (section 15 has the commits). The graphics notebook records no boot of any other head: Express's DLL and ICD link and were not run ([notebook](../notebooks/graphics.md#2026-11-29-express-display-dll-and-icd-written-not-run)). The page sits above the per-family designs ([graphics-gr2](graphics-gr2.md), [graphics-mgras](graphics-mgras.md), [graphics-odsy](graphics-odsy.md), [graphics-kona](graphics-kona.md), [graphics-rad4](graphics-rad4.md)) and settles the pieces they each asked to share: which crate holds each piece, the interfaces between the shared layer and a head, what moves out of today's Newport and O2 code, and the order in which every family is built.

The owner's rulings stand: our own display DLL per head on `gdi-core` ([D-0033](../decisions/D-0033-own-display-dll-per-head.md)), modes from cited sources and the user's own video format files ([D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md)), generated register definitions ([D-0035](../decisions/D-0035-register-definitions-are-generated.md)), a full hardware ICD on every head but the RAD4 ([D-0036](../decisions/D-0036-full-opengl-icd-on-every-head.md)), and the names of [D-0037](../decisions/D-0037-graphics-driver-names.md). The owner has ruled on the crate names and the check scheme (section 17, item 1); any other new name below is a working name until ruled on.

## 1. Answer first

| Layer | Shared, and where | Per head, and where |
|---|---|---|
| Display DLL platform | `gdi-core`: the `Drv*` glue, the cached mirror, the dirty-rectangle push, the pointer conversion, the window and clip tracker, the OpenGL escape router, the pixel-format table plumbing, the STOP shared block's layout | the head's `Chip` in its chip crate: fill, copy, glyphs, push, pointer, fence; its pixel-format list |
| OpenGL front end | `gl-core`: API entry points and errors, all GL state and `glGet`, matrix stacks, display-list recording, evaluators, pixel-store and texture-object state, the CPU geometry stage (transform, lighting, clipping, viewport), the CPU rasteriser, the 336-entry ICD table and the fourteen `Drv*` exports | a back end: either a **geometry back end** (the board transforms: Express, IMPACT, VPro, InfiniteReality) or a **raster back end** under the CPU geometry stage (the board rasterises: Newport, CRM); the head's command encoder and texture residency |
| Command layer | new crate `cmd-core`: the bounded poll-then-burst FIFO writer, word accounting for the open command, the command ring and closed-range submit, a validator interface, the recorded-store stream format, bounded waits and reset sequences as data | the flow-control status read, the framing or wire-length table, the finish rule for a cut command, the allowed-slot table |
| ICD kernel half | `gdi-core` (`glesc` grows): context table with process-death cleanup, sub-escape router, range validation, board ownership and lazy switching, back-pressure, finish, clip delivery, swap dispatch | how a validated range reaches the board, the context-switch method, the swap method |
| Miniport | new crate `port-core`: video request helpers, the mode-table answers, `IOCTL_SAY`, the shared block's allocation and hand-over, command-buffer and pinned-memory services, user data file reading | find, map, mode set, palette, `HwResetHw`, the board's bring-up module |
| Data files | new crate `file-core`: the SDB video-format container reader, the firmware blob list and its hash check | the per-board conversion of a format file into timing writes; the known-hash list of each board's microcode |
| Register definitions | `tools/defs-pin` and the `crime-defs` layout | one `<repo>-defs` crate per repository, pinned |
| HAL | `hal-display` (`Head`, the post-driver path), the private HAL interface for XIO widget services | the head's text drawing |
| Tests | the ordered access recorder, sequence comparison against RE data, `gdiscene.exe`, `glscene.exe`, `gl-core::scene`, the store counters, the engine-crate replay bench | each head's sequences, budgets and checks |

The main calls:

- **The SGI Visual Workstation split, with one change.** SGI's NT 4.0 driver puts all of OpenGL in a user-mode ICD that writes commands into memory the kernel mapped for it; the display driver admits each submission by checking that its position lies inside that context's buffer; the miniport starts the engine (observed, cobalt `software/windows/nt-opengl-icd.md`, "The pieces"). Ours keeps the first two parts. The third differs: on every SGI head here but CRM the board takes commands as CPU stores to a FIFO or registers, so the display DLL writes the board itself under win32k's serialisation, and the miniport keeps the services that need kernel imports. Cobalt's own pages say its per-submission escape and scheduler follow from an engine that fetches packets by DMA (cobalt `devices/cobalt-graphics/family-comparison.md` section 5).
- **Two back-end cuts in `gl-core`, not one.** The four boards with geometry engines need the GL call before transform. Newport and CRM need window-space primitives. Both are traits; the CPU geometry stage implements the first on top of the second, and the CPU rasteriser implements the second. Today's `draw_tri`, `draw_line` and `draw_point` replacement point becomes the raster trait.
- **Three STOP-screen rules behind one block.** InfiniteReality pads the open command to its wire length (kona). Express, IMPACT and VPro reset and re-initialise the board, because IRIX never pads on those boards and a cut command's effect is unknown. Newport, CRM and the RAD4 rewrite registers. The shared block and the command writer's accounting serve all three; the rule is a per-head choice.
- **Escapes first, a mapped buffer second.** The first hardware ICD on every head submits through `ExtEscape` in chunks, the path `newptgl.dll` already runs on iris. A buffer mapped into the ICD's process, as SGI's miniport makes with two views of `\Device\PhysicalMemory` (observed, cobalt `nt-opengl-icd.md` "Command DMA in one place", item 2), works on NT 4.0 MIPS (spike S1, section 18: `VideoPortMapMemory` and `ZwMapViewOfSection` both map pinned memory into the calling process), so it follows the escape path without a further unknown.
- **Build order.** The shared layer in one pass, proved by Newport and the O2 keeping every hash and count; then all families in parallel, with the CPU rasteriser's optimisation beside them behind the raster trait (section 16).

## 2. Rules and sources

Ratings are those of [graphics section 2](graphics.md#2-rules-and-sources): **established**, **observed**, **software expectation**, **inferred**, **approximation**, **unknown**. What a shipped binary does, which our RE repositories grade established, is observed here. Nothing on this page is a hardware measurement. Design choices are marked as choices, not rated.

| Tag | Source and commit | Read |
|---|---|---|
| shoji | `shoji` `4b57abc2` | [graphics](graphics.md), [big-iron-graphics](big-iron-graphics.md), the five family designs, [nt-opengl-icd-era](../research/nt-opengl-icd-era.md), [hal-boot-display](hal-boot-display.md) section "What later heads need", D-0003, D-0013 and D-0033 to D-0037 with the amendment, the [graphics notebook](../notebooks/graphics.md); the crates and drivers of section 15 |
| cobalt | `cobalt` `ee393a3` (contains `630b409`, `4981b41` and the fix `add9b42`) | `software/windows/nt-opengl-icd.md` (shape, registration, entry points, command DMA, what carries over), `software/windows/opengl-escapes.md` (all), `devices/cobalt-graphics/nt-software.md` (start-up, commands), `devices/cobalt-graphics/family-comparison.md` sections 5 and 6 |
| kudzu | `kudzu` `e185912` | `software/video/video-format-files.md` (answer, per-board table, container, non-SDB files, run-time reading) |
| families | gr2 `5ebbaa1`, gr4 `origami-re` `ba189b7`, odsy `cbc235a0`, kona `c52b63b0`, psitech `08a2a1e` | through the family designs only, which cite them; no RE page of those repositories was opened for this page |
| ICD kit | Microsoft, *OpenGL Installable Client Driver Reference Guide* 1.101 | through [nt-opengl-icd-era](../research/nt-opengl-icd-era.md); no indexed copy in the Library, so the guide itself was not reopened |

Not opened: IRIX source, the RE repositories' source and decompiler trees, any SGI binary, leaked Windows source, the WRK. Exposure: the family designs restate facts some RE pages took from IRIX source; this page repeats only the facts those designs give in their own words (register offsets, word values, sequence order) and adds none.

## 3. Where the families agree and where they differ

What the shared layer has to cover, per head, with the family page that carries the rating.

| Head | Commands reach the board as | Geometry on | Context state kept by | A cut command | Pixel read-back | Microcode or firmware | Video format files |
|---|---|---|---|---|---|---|---|
| Newport | CPU word stores to REX3 registers | CPU | nothing to keep: the registers | no stream; `HwResetHw` rewrites the palette (built) | unknown for the ICD | none | NG1 `.u`, ASCII, not SDB; timing stays the PROM's |
| CRM | wide stores to rendering-engine registers through an interface buffer | CPU | a software shadow replayed per client (cobalt family-comparison 5, inferred) | registers rewritten: engine idle, boot window | the frame is host memory | none | O2 `CRM/vof`, SDB; GBE timing from published sources |
| Express | HQ2 FIFO token stores | GE7 | re-emitted state; microcode save tokens as fallback | the graphics reset empties the FIFO: full re-start ([gr2 9](graphics-gr2.md#9-the-stop-screen-hand-back)) | mailbox, operands unknown | required: console pair, `hq2.bin`, `ge7.bin` | GR2 `.u`, binary, not SDB |
| IMPACT | HQ3 or HQ4 FIFO: numeric packets, GL tokens | GE11 | a 63-word board context image | full take-back, no pad ([mgras 8](graphics-mgras.md#8-stop-screens-take-the-board-back)) | none: the mirror | host interface and GE11 for GL (request I1) | MGRAS `.sdb`, SDB |
| VPro | CPU stores to the command FIFO | the board | a board save record at a host address | full take-back, no pad ([odsy 7](graphics-odsy.md#7-the-stop-screen-hand-back)) | by descriptor DMA (V4) | built-in array; `buzz_xform.bin` for some GL (V7) | ODSY `.vfo`, SDB |
| InfiniteReality | X and GL tokens to the pipe's FIFO | the pipe | the pipe, into a 64 KiB host save area | pad to wire length, then mop-up ([kona 8](graphics-kona.md#8-the-stop-screen-and-the-hand-back)) | `X_PIX_READ` | four files from the user's media | KONA `dg4` `.vfo` and `.cmb`, SDB |
| RAD4 | CPU stores to the frame buffer; PLX DMA | none (no ICD) | none | none: mode restore | CPU reads | none | none; 13 cited modes |

The video-format column is kudzu's (observed: 486 of 487 SDB files on the 6.5 and 6.5.30 media parse with one reader; GR2 and NG1 files are other formats). Everything else in a row is the family page's.

Three things follow. A shared FIFO writer serves Express, IMPACT, VPro and InfiniteReality, and nobody else; CRM and Newport write registers and keep their current code. The cut-command rule has to be a per-head strategy, since the three answers rest on different evidence. And the back-end trait needs two levels, since four heads take untransformed vertices and two take window-space primitives.

## 4. The image split and who writes the board

| Image | Writes the board | Owns | Modelled on |
|---|---|---|---|
| ICD `<head>gl.dll` (user mode) | never | all of OpenGL; builds the head's command words in a host buffer | SGI's `sgcoicd.dll`: whole GL, about 2,300 of 3,633 routines generic, never touches a register (observed, cobalt `nt-opengl-icd.md`) |
| Display DLL `<head>.dll` (kernel, in win32k) | 2D drawing, GL submits, swaps, between start-up and a bug check | the mirror, the escape server, the context table, window and clip state, board ownership | SGI's `sgcodd.dll`: escape server and 2D driver; it also writes display registers itself (`DrvSetPalette` stores the colour map; observed, cobalt `nt-opengl-icd.md`) |
| Miniport `<head>.sys` | at start-up, mode set, `HwResetHw`; never while the DLL draws | mapping, modes, palette, the shared block, DMA and memory services, file reading, interrupts when used | SGI's `sgcomp.sys` without its scheduler |
| HAL head | before the miniport loads and after a bug check | the boot text | [hal-boot-display](hal-boot-display.md) |

**Why the DLL writes and the miniport does not (choice).** One writer at a time is what keeps a FIFO's word count meaningful. win32k serialises escapes (established, ICD kit) and drawing calls on a device (software expectation), so the DLL is single-threaded with respect to the board without a lock of its own. Spike S5 observed it on the O2 (section 18). The kona design's engine lock can go for the escape-against-GDI case; a re-entry counter in `begin_board` stays as a cheap check. Routing every submit through an IOCTL to the miniport, as the Express design proposed, adds a kernel transition per submit and a second writer to lock against the DLL's 2D path, which already writes the board directly on Newport and the O2. The miniport still serves requests that need imports a display DLL lacks: physical addresses, pinned memory, events, files.

**The HAL's private interface.** Cobalt's miniport refuses to attach unless the HAL answers a private HAL dispatch-table query, class `0x8100001` (observed, cobalt `nt-software.md` "Startup"). The XIO widget services that IMPACT, VPro and InfiniteReality need (link reset, physical to widget DMA address with the node bits, widget interrupt allocation) go through the same mechanism with a class of our own. The interface definition is shared (in `hal-common`, beside its other shared HAL items); each HAL implements it for its hub (HEART, Hub, Bedrock).

## 5. `gdi-core`: the display platform

What exists today serves Newport and CRM and stays: `Platform`, `Mirror`, `Dirty`, `Counted`, `Glyph`, `Pointer`, `Stats`, `nt::Driver`, `gdi_driver!`, `ESC_STATS`, `ESC_RESET`, `ESC_SAY` and `IOCTL_SAY`. The family designs reuse them unchanged ([gr2 10.1](graphics-gr2.md#101-reused-today), [mgras 10](graphics-mgras.md#10-what-reuses-todays-crates-and-what-is-new-and-shared), [odsy 11](graphics-odsy.md#11-what-is-shared-and-what-vpro-wants), [kona 11.1](graphics-kona.md#111-reused-as-they-stand)).

### 5.1 `Chip` and `Driver` additions

| Method | Called | Default | Heads that implement it |
|---|---|---|---|
| `push_many(mirror, rects)` | at the end of a call, with every dirty rectangle at once | calls `push` per rectangle | heads whose push is a queued transfer: CRM's engine push, IMPACT's page-list DMA, VPro's descriptor DMA, InfiniteReality above its DMA threshold, the RAD4's PLX chain |
| `fence()` | from `DrvSynchronize`, `DrvAssertMode(FALSE)` and before an escape reads the board | nothing | every head with queued work |
| `begin_board()` and `end_board()` | around every write sequence | nothing | heads with a STOP block: they set and clear the "may be mid-command" state there |
| `owner_changed(from, to)` | when the board passes between the desktop and a GL context | nothing | heads whose GL state disturbs 2D: Express (`INIT`), IMPACT (context transaction), InfiniteReality (GC, position and clip), VPro (state generation) |

`Driver` gains `prepare(hdriver)`, run in `DrvEnablePDEV` before the mode queries, for a head whose mode list exists only after a firmware load (kona 11.3 item 10; Express's microcode), and `pixel_formats()`, the head's list (section 8.5).

### 5.2 The mirror's memory

`Mirror::new` already takes caller memory. Today the mirror is an engine bitmap. A head that pushes by DMA needs it in memory with known physical addresses: the O2's engine push (the `crime` README lists it as not done for that reason), IMPACT, VPro, InfiniteReality (16 KiB aligned pieces) and the RAD4. The shared piece is a private request every such miniport answers with a block of non-paged memory, its page list and a cache write-back call; `gdi-core` builds the mirror's `SURFOBJ` over it with `EngCreateBitmap` and the block's address (software expectation for the call). Spike S2 answers which services give the memory: `MmAllocateContiguousMemory` with a 512 MiB limit and `MmGetPhysicalAddress`, both already imported by `crime.sys`, with the 16 KiB alignment made by over-allocating (section 18). The display DLL cannot import them, so the miniport's reply carries the kernel address.

### 5.3 Dirty rectangles, the push and GL windows

`Dirty` stays. Two changes, both from [graphics 5.4](graphics.md#54-gl-windows-and-the-mirror): the push subtracts the visible rectangles of GL windows, so GDI never overwrites board-drawn GL pixels; and a GDI read inside a GL window first refreshes the mirror through the head's read-back where one exists (CRM, InfiniteReality), and returns the mirror where none does (IMPACT, VPro; Express partly). The O2 result that a push per call writes about as many pixels as GDI draws (observed, 10.8 million for the spike scene) stands: the gain is in reads and coalescing.

### 5.4 Pointer and mode tables

The pointer conversion in `Platform` and `Pointer` stays; the cursor encoding is per head (VC2, GBE, VC3, DG, RGB561). Mode tables live in the miniport, so the shared type is in `port-core`: width, height, depth, refresh, colour masks or palette, and a **source** field (PROM, cited, user file and its name) so a mode list says why each entry is there, as D-0034 requires. The boot mode is always present and always first, since `HwResetHw` returns to it on heads that change timing.

### 5.5 Window and clip tracking

A real `WNDOBJ` consumer replaces today's empty callback: `DrvSetPixelFormat` makes the window object with `EngCreateWnd` (observed: without it `SwapBuffers` never reaches the driver, [graphics 5.1](graphics.md#51-what-the-era-did)), and the callback keeps a per-window record: client origin, visible rectangle list, the head's window id or display id, and a generation number. On a change it marks every context bound to the window as needing a clip resend, as SGI's display driver suspends and rebinds the window's rendering nodes (observed, cobalt `opengl-escapes.md` "Window and clip information"). The head receives the rectangles; how many it takes per command is its own (IMPACT four, VPro four, Express one through the scissor token, InfiniteReality through `VALIDATE_CLIP`).

### 5.6 Text-mode shadow frame

Setup's text mode draws through the frame buffer that `IOCTL_VIDEO_MAP_VIDEO_MEMORY` maps; a miniport that answers it with `ERROR_INVALID_FUNCTION` ends Setup with status `0xc0000002`. The IMPACT, VPro and InfiniteReality boards have no linear frame buffer, so they follow the Indy's and the O2's design: the stage reserves a firmware-permanent region of RAM and names it in the display node (the version 3 blocks of `mgras`, `odsy` and `kona`), the miniport maps it uncached for the request, and a 33 ms timer compares it a band of 16 rows at a time with a private copy and pushes the changed bands through the head's `Chip::push`. The part that does not depend on the board is the `shadow-refresh` crate (placement, band comparison, the scan budget) and `port-core`'s `frame` module (the timer, spinlock and mapping calls); each miniport supplies only its geometry and its `Chip`. The refresher starts when a client maps the frame and stops on unmap, on a reset and at a bug check, so a display DLL is never overdrawn by a stale shadow.

The stage places each frame on the TLB page `MmMapVideoDisplay` picks for its length and keeps the whole page pair behind it. The kernel chooses 4 KiB times a power of four from the length (read from the NT 4.0 MIPS kernel's code): 1 MiB for the Indy's 1.25 MiB frame, which matches the 0xC0000-byte early drawing seen there when the base was unaligned, and 4 MiB for a 1280 x 1024 x 32 frame, so a 5 MiB frame keeps 8 MiB starting on a 4 MiB boundary. It rounds the physical base down to that page, so a frame placed on a 1 MiB boundary only was drawn up to 2 MiB early on the IMPACT board, over the memory below it, and the first Setup run on the Origin 2000 bug-checked on a free-page list those writes had overwritten (the Octane was not run before the change). Frames go from the top of RAM down, one per board; the top drops to the pair boundary below it when RAM does not end on one. Open: whether the video port calls the miniport's start-I/O routine above dispatch level for a board with an interrupt (the frame code takes its lock at the current level and refuses a map there), the cost of a 5 MiB uncached scan per tick (the budget is four bands scanned and two pushed per tick, chosen without measuring), and the 5 MiB pool copy on a small guest.

`newport::refresh`, `crime`'s refresher and `gr2`'s still carry their own copies; moving them onto this crate is separate work.

## 6. `gl-core`: one front end, two back-end levels

### 6.1 The shared front end

Everything a head does not change stays in `gl-core`, and is written once:

- the API entry points, argument checking, the error state and every `glGet`;
- all GL state, including what `gl-core` now answers with `GL_INVALID_OPERATION`: display lists, evaluators, stencil, fog, clip planes, polygon modes and offset, stipples, bitmaps, `glDrawPixels`, `glPushAttrib` (odsy 11, mgras 10). The state belongs in the core; the encoding belongs in the head;
- matrix stacks, the current vertex attributes, client arrays and their walk into vertices;
- display-list recording as a list of front-end calls, with replay through the same path, and a hook that lets a head keep a compiled form (IMPACT's token buffer, InfiniteReality's DMA pool);
- evaluators, turned into vertices before any back end sees them;
- pixel-store and pixel-transfer state; texture objects, levels and host copies;
- the CPU geometry stage: transform, lighting, clipping to the view volume and user planes, perspective divide, viewport. Shared code, used by the heads whose boards have no geometry engine and as the fallback for those that do;
- the CPU rasteriser;
- the ICD entry table: the fourteen `Drv*` exports, the 336-slot dispatch table in `slots`, `DrvValidateVersion`, and the frame transport over `glesc`.

### 6.2 The two back-end traits

**Geometry back end** (the call level), for boards that transform: Express, IMPACT, VPro, InfiniteReality.

| Method | Receives | Called |
|---|---|---|
| `can(state)` | the full state | at validation, before a primitive; false sends the drawable's frame to the fallback (6.3) |
| `state(dirty, state)` | the groups changed since the last call (transform, lighting, material, raster operations, texture binding, viewport and scissor, clear values) and read access to the state | before the first primitive after a change |
| `begin(mode)`, `vertex(attrs)`, `end()` | object-space vertices with the attributes present | per primitive; arrays arrive already walked |
| `clear(mask)` | the buffers named | `glClear` |
| `pixels(op)` | draw, read, copy and bitmap operations with the unpacked or packed data | the pixel calls |
| `make_current(state)` | the whole state | when this context takes the board without a saved board state (8.3) |
| `flush()`, `finish()` | nothing | `glFlush`, `glFinish`, before a swap |
| `list(id)` | a recorded list | optional; a head that compiles lists returns a handle, otherwise the front end replays |

**Raster back end** (the primitive level), for boards that rasterise: Newport (spans and lines by REX3), CRM (triangles, Z and textures by the rendering engine), and the CPU rasteriser.

| Method | Receives | Called |
|---|---|---|
| `can(raster_state)` | the per-fragment state: depth, blend, alpha, texture environment, scissor | at validation |
| `state(dirty, raster_state)` | changed fragment state | before a primitive |
| `tri(a, b, c, flat)`, `line(a, b)`, `point(p)` | window-space vertices: x and y in 1/16 pixel, z, 1/w, colour, texture coordinates | per primitive, after the geometry stage |
| `clear(mask, rect)` | buffers and the scissored rectangle | `glClear` |
| `read(rect, out)` | the colour or depth buffer | `glReadPixels`, fallback composition |
| `flush()`, `finish()` | nothing | as above |

**Built: Newport's span stream.** `gl-core`'s `span` is the CPU raster back end with a recorder as its sink (`SpanRaster`, landed with the `Raster` trait in `3b621a0d`). It turns the rasteriser's colour-buffer writes into flat rectangles and pixel runs, a sub-escape (`0x42`) carries them and `gdi-core`'s `glstream` has the head draw them ([graphics 5.2](graphics.md#52-our-icds), [notebook](../notebooks/graphics.md#2026-11-27-rex3-draws-the-opengl-frame-on-the-indy)). The escape number is internal and is renumbered with the others in 8.1. The baseline to keep: the screen crop equals the pixel path's, with 12,293 frame stores down to 3,918 since the recorder keeps only each pixel's final colour. The earlier plan to restate the recorder as a raster back end is in `git show 9299e33b:docs/designs/graphics-shared.md`.

The CPU geometry stage implements the geometry trait over any raster back end, so a Newport or CRM ICD is the front end, the CPU geometry stage and the head's raster back end; a board-geometry ICD is the front end and the head's geometry back end. **As built (`crates/gl-core/src/geom.rs` and `raster.rs`).** The two traits differ from the tables above in these ways.

- `Raster` is generic: `Gl` takes it as a type parameter, so a primitive costs no indirect call and each ICD is built for one back end. `tri`, `line` and `point` also receive the bound texture (`None` when texturing is off or the texture has no texels), and the trait adds `resize`, `frame` (the whole colour buffer a frame transport ships) and `stats`. `read` takes a plane and a rectangle.
- `Geometry` is a trait object owned by the front end, so `Gl`'s type is the one every head shares, and only a context with a back end attached pays the indirect call per vertex (choice; not measured). `pixels(op)` takes only `PixelOp::Read`: the front end has no `glDrawPixels`, `glCopyPixels` or `glBitmap` yet. `make_current(hdc, state)` also receives the window, and two methods the tables do not list exist: `allows(name)`, which makes `DrvSetContext` point every other dispatch slot at a stub that raises `GL_INVALID_OPERATION`, and `delete()`, called once when the context goes. `list(id)` is not built; the front end replays recorded lists.
- A back end can be attached as a tap (`CpuPath::Also`: the CPU path draws every frame and the back end hears the same calls) or as the drawer of the frames it accepts (`CpuPath::Skip`). A back end that refuses a primitive in the middle of a board frame drops it with `GL_INVALID_OPERATION`.

Host-tested in `gl-core`; no board back end has run in a guest.

### 6.3 The fallback

A real ICD falls back to software for state the board lacks (established, ICD kit). The front end asks the back end's `can` at validation, as the kit's state picking does. Where a board cannot read back its pixels (IMPACT, VPro, Express until GR2-4) a fragment of CPU drawing cannot be merged with board drawing in the same buffer, so the fallback's unit is a drawable's frame: from one swap or finish to the next, a drawable is drawn wholly by the board or wholly by the CPU path, whose result goes up through the frame transport (today's `PIXELS` escape) into the window. Heads that read back (CRM, InfiniteReality) can fall back per primitive later. Both rules are choices, inferred to be correct and to be measured by the exact-coverage scenes. InfiniteReality, which lacks no known OpenGL 1.1 feature (kona 7.1, inferred), keeps the CPU path as a reference switch.

### 6.4 Textures

The front end keeps texture objects and host copies of every level (the kit keeps three copies; established). A **residency** trait lets the head decide what is on the board: admit, evict, bind to a unit. IMPACT places 16 KiB blocks under one base, VPro allocates tile extents, InfiniteReality uses its memory pools, CRM uses translation entries; a board without texture memory (plain SI and SSI) refuses, which makes textured state fall back.

### 6.5 What moves inside `gl-core`

| Today | Becomes |
|---|---|
| `raster.rs` (edge functions, fragment path) and the colour and depth buffers in `Gl` | the CPU raster back end, owning its buffers |
| `pipe.rs` (transform, lighting, clipping, viewport, primitive assembly) | the CPU geometry stage |
| `gl.rs` `Gl` (state, matrices, errors) and `tex.rs` (objects, sampling) | the front end; sampling moves with the CPU raster back end |
| `icd.rs` `present` (frame in 8 KiB escapes) | the frame transport, used by the CPU path and by every fallback |
| `icd.rs` `HeadInfo` (vendor, renderer, version) | a head descriptor that also names the back end and the pixel-format indices it serves |
| `scene.rs`, `slots.rs`, `math.rs` | unchanged |

The proof of the move is that `indy-gl-scene`'s read-back hash and the host test's hash do not change (section 16, phase 1).

## 7. The command layer (`cmd-core`)

`no_std`, chip-free, host-tested over `mmio::rec::Recorder`. Linked by the display DLL, the miniport and the HAL heads of the four FIFO boards.

### 7.1 The FIFO writer

| Piece | What it is | Per head |
|---|---|---|
| flow trait | reads the board's fill or ready status and returns how many words may be sent | the status word: the GR2 status word's FIFO count against depth 63 (gr2), the HQ3 or HQ4 level against thresholds `0x47` and `0x14` (mgras), status0 bit 17 (odsy), `HH_GFIFO_LEVEL` masked by `0x7fe` (kona) |
| writer | poll, then burst at most that many words; every poll bounded; on timeout the board is marked dead, the STOP block says so and the HAL's console gets a line | the burst limit: 1,024 words as a first value on VPro and InfiniteReality, a measurement target and not a derived limit (odsy 4.3, kona 4.3) |
| lane rule | which address a 32-bit store goes to, and the order of a 64-bit store's halves, from a little-endian CPU | chosen at open by the head's probe: Newport's XMAP9 read-back (built), CRIME's ID read (built), VPro's ready word `0x003d0046` at `+0x201594` (inferred to discriminate), InfiniteReality's textport round trip |
| sync | one `sync` per store or per burst | per word on VPro until measured (odsy 4.3) |

The lane rule becomes one type in `mmio` (pass-through, address XOR 4, reversed), replacing `newport::rex3::Lanes` and the rule part of `crime::rule`; the probes stay in the chip crates. Emulator runs cannot prove any probe: QEMU's VPro model accepts the ready-word sequence by match (odsy 4.3, approximation) and InfiniteReality's probe passes trivially on QEMU (kona 4.2).

Credits are not used. The host chips' flow control (HEART credits on IP30, the Bedrock block on IP35, the Hub's credit layer) is HAL business and unneeded for one writer (inferred, kona 4.3; odsy 4.3); OpenBSD's consoles run without it on real boards (software expectation).

### 7.2 Word accounting and the finish rule

The writer records the open command: its first word, the words still owed, whether a burst is open, and words sent since start-up. The counts live in the STOP block (section 12). The head supplies two things:

| Hook | Express | IMPACT | VPro | InfiniteReality |
|---|---|---|---|---|
| length of a command from its first word | slot table (operand counts per release; GR2-10) | the header's byte count; numeric packets are one 64-bit store | the class-1 count field (inferred framing, odsy 6.2) | the wire-length table of kona `command-cut-short.md` section 4 (`X_LOADGC` 13, `X_BOX` 2 and the rest) |
| finish rule after a bug check | take-back | take-back | take-back | pad, then mop-up if the accounting was lost |

Pad writes exactly the owed words as zeros; one too many is token 0 and loses the pipe's ARM (observed for the handler, kona). Take-back ignores the stream and runs the head's bring-up module from reset (section 12). The accounting is still kept under take-back, for diagnosis in the STOP check's log.

### 7.3 The command ring and submit ranges

One ring per context. The ICD writes whole commands and submits a closed range: start and end positions, the end on a command boundary. The kernel half checks the range lies inside that context's ring, as SGI's display driver does with `IsUserPktOffset` (observed, cobalt `opengl-escapes.md` "Transport"), then runs the head's validator over the words while copying them to the FIFO, so each word is read once.

At first the ring is the escape's own input: the ICD fills a heap buffer and sends closed runs in `OPENGL_CMD` escapes of at most 8 KiB, cut at command boundaries (the frame transport's chunk size, observed on iris). Spike S1 succeeded, so the miniport can allocate the ring in non-paged memory and map it into the ICD's process on the first make-current (`VideoPortMapMemory`, section 18), and the submit then names positions in it. The ring module does not change between the two, only where the words come from.

### 7.4 Validation

A trait with one check over a run of words, implemented per head from a table:

| Head | Refuses | Rating |
|---|---|---|
| Express | stores outside `+0x40000` to `+0x5ffff`, slots with no HQ2 word in the identified `hq2.bin`, counts above 63, a record that could overrun the FIFO | inferred (gr2 8.3) |
| IMPACT | headers the encoder's tables do not hold; context, DMA and swap words, which only the kernel half sends | inferred (gr4's tables are of what software sends) |
| VPro | DMA kick ids `0xe01`, `0xe03`, registers outside the pipeline, a range whose last command is cut short | inferred (odsy 6.2) |
| InfiniteReality | a range that is not a whole number of commands under the wire-length table; privileged tokens take effect only inside a kernel kick, so the pipe refuses them itself | observed for the handlers' refusal, inferred sufficient (kona 7.3) |

This is a safety net, not a security boundary: the era's kit trusts its ICDs, a bad stream can hang most boards, and on boards that master the bus it can DMA where it likes. That limit is stated, not solved.

### 7.5 The recorded-store stream

For a head whose commands are stores of 32-bit words to FIFO addresses and that has no framing of its own, Express's record format serves: a header word (word offset from the FIFO base, operand count, kind: store run, clear a finish flag, wait for a finish flag, end) and the operand words (gr2 8.3, our format). It records the same on a host test and in a guest. IMPACT, VPro and InfiniteReality keep their own grammars in the ring, since the board reads them as they are; the format is shared only where a head has none.

### 7.6 Bounded waits and reset sequences as data

A bounded wait helper (read, condition, limit, what to do on timeout) and a reset-sequence type: a list of register writes, polls and delays the bring-up module runs, the same on the host recorder and on the board. Every family's start-up and take-back is written in it, so a host test compares the sequence with the RE page's word for word (odsy 11, mgras 8, gr2 5.1). Delays are stalls through `mmio::Block::stall_us`, so the host clock is virtual.

### 7.7 DMA services

Three heads move pixels and textures by DMA in their later steps (IMPACT page lists, VPro descriptors, InfiniteReality map RAM) and the RAD4 by its PLX chain. The miniport provides: lock a user buffer and return its page list, map pinned memory, cache write-back and invalidate over a range (SGI's `CACHEOP` escape; observed), and on XIO hosts the HAL's widget DMA address. Descriptor building is the head's. The O2's engine push uses the same pinned-memory service with CRIME's linear translation entries.

## 8. The ICD kernel half

`glesc` in `gdi-core` grows from one pixel format and two sub-escapes into the kernel half every hardware ICD shares. SGI's display driver is the model for its jobs; cobalt's own reading of what carries over to a FIFO board is that the escape set shrinks to make-current and release, buffer allocation and binding, swap, clear if the FIFO does not, finish, pixel-transfer set-up, cache maintenance and the pixel-format and overlay queries (cobalt `nt-opengl-icd.md` "What carries over", inferred there).

### 8.1 The sub-escapes

`OPENGL_GETINFO` and `OPENGL_CMD` are Microsoft's (established); the sub-escapes and their layouts are ours. An ICD and its display DLL are built together, so the numbering is internal; the two that exist (`0x40` surface, `0x41` pixels) keep their numbers.

| Sub-escape | Does | Cobalt analogue (observed) | Heads |
|---|---|---|---|
| surface, pixels | size the window's surface; upload rows of the CPU path's frame | none: ours, built | every head (fallback) |
| create, delete, share | context record, `EngCreateDriverObj` for cleanup, ring and board save area where used | `0x42`, `0x43`, `0x46` | every ICD |
| first set, set, release | first make-current: allocate and map the ring, return its address and size; set: bind window, clip and buffers; release: unbind | `0x41`, `0x40`, `0x44` | every ICD |
| submit | a closed range of the context's ring | `0x4d` kick, restated | FIFO heads |
| finish | wait until the board has done everything submitted | `0x4c` | every ICD |
| clear | a board clear of the named buffers | `0x4e` | heads where the stream cannot clear |
| swap | the head's swap for the window's rectangles | `0x48` | every ICD |
| read pixels, draw pixels | by PIO or DMA of a locked user buffer | `0x4f`, `0x51` | heads with read-back or pixel DMA |
| buffer create, free, bind, unbind | board memory objects | `0x53` to `0x56` | VPro, IMPACT, InfiniteReality |
| cache op | flush or invalidate a user range | `0x50` | DMA heads |
| describe layer, layer palette | overlay planes, where offered | `0x47`, `0x4b` | later |

Return values follow SGI's: 1 success, -1 bad argument, 0 unsupported (observed, cobalt `opengl-escapes.md`). A bad submit fails the escape and marks the context lost. The ICD sends every request by `ExtEscape` and never opens the video device, as SGI's ICD imports no `DeviceIoControl` (observed).

### 8.2 Contexts and their lifetime

A context table in the DLL: handle, the owning process's driver object, pixel format, bound window, ring, the head's per-context record (save area, texture residency, window id), a "lost" flag. The ICD's handle is a counter value, not a pointer, as SGI's is (observed, cobalt `nt-opengl-icd.md` "Entry points"). First make-current runs once per context, the way SGI's ICD sends `FIRSTSETCONTEXT` only on the first make-current that completes (observed). Process death runs the driver object's cleanup: free the ring, release board memory, and for a context the board holds, the head's release (InfiniteReality's `CONTEXT_MOPUP`; the others need none because a run is never half-sent).

### 8.3 Board ownership and the context switch

The board has one owner at a time: the desktop (the DLL's own 2D work, the X server's role on IRIX) or one GL context. The kernel half switches lazily, at the first submit or GDI call from a party that is not the owner, as IRIX does at the next client's first access (observed, kona 7.4). Consecutive calls of one owner switch nothing, and the switch count per scene is a reported number.

The switch itself is the head's, by one of two methods:

| Method | What it does | Heads, first version |
|---|---|---|
| replay | the ICD supplies the whole board state from `gl-core`'s state, as a restore range the kernel half sends before the context's first run after a switch | Newport and CRM (no board context to keep), Express (re-emission; the microcode save tokens are the fallback, GR2-7), IMPACT (one resident GL context, the 63-word image transaction per owner change; mgras 7.3) |
| board save | the kernel half tells the board where to save the outgoing state and where the incoming state is, then waits, bounded | VPro (save record address to `+0x4004` and `+0x400c`, the request store to `+0x118000`, completion word; established as IRIX's sequence, odsy 6.4) and InfiniteReality (`CONTEXT_DEACTIVATE`, `CONTEXT_LOAD` or `CONTEXT_INIT`, the clip tokens; observed, kona 7.4) |

The one-resident-context choice for Express and IMPACT is decided (section 17, item 3).

A context's first switch-in always replays everything on every head, since no head's drawing-state reset values are known (odsy 6.4, unknown). The replay range lives in the ICD, not the kernel, which keeps GL state knowledge where `gl-core` has it (odsy 6.4).

### 8.4 Back-pressure and finish

On a FIFO head the submit copies the range into the FIFO before the escape returns, so the FIFO's own fill level is the back-pressure and the ICD needs no counter. Finish is a bounded poll inside the escape on the head's fence (VPro's block `0x05a` token in a host page, IMPACT's flag bit 16 after fence `0x000e0400`, Express's finish flag, InfiniteReality's sequence id). Escapes are serialised (established), so a poll inside one blocks only GL and 2D on that device.

Where a head queues work the board runs later (DMA chains, CRM's engine), SGI's rule applies: the ICD counts swap, clear and unbind escapes and sends a finish past a limit, 10 by default in SGI's driver (observed, `droplimit`, cobalt `opengl-escapes.md`). Sleeping on an event the ICD hands over at first make-current and the miniport signals is SGI's method for both finish and engine start (observed); ours adds it only when a measurement shows the in-escape poll costs too much. Spike S4 (section 18) shows the pieces work on NT 4.0 MIPS.

### 8.5 Clip, swap and pixel formats

- **Clip.** From the window record of section 5.5. A head that cannot clip to the window's region gets the run once per clip rectangle (established, ICD kit), or once per set of four on IMPACT and VPro. A submitted run carries no state across sets. IMPACT draws a window with five or more rectangles by the CPU frame path (mgras 7.4).
- **Swap.** `DrvSwapBuffers` runs the head's swap: a frame upload and conversion (the CPU path, built), a board copy of the window rectangle (VPro's first form, odsy 6.5), or a flip by display id at retrace (IMPACT, VPro, InfiniteReality after their window-id requests). The swap waits for the previous swap's completion before the window's next run is written (InfiniteReality's sequence id; kona 7.5).
- **Pixel formats.** `DrvDescribePixelFormat` answers from the head's list, each entry tied to a back end: the board, or the CPU path. Today's one format (double-buffered RGBA 8888, 24 depth) stays the CPU path's entry on every head. The first hardware formats per head are the families' (Express single-buffered, IMPACT the desktop's visual, VPro 24-bit RGBA double-buffered with depth and stencil, InfiniteReality one double-buffered RGBA). The goal on every head is the full pixel-format set, double buffering, depth and stencil where the hardware has them (section 17, item 5). The swap's pixel conversion is keyed by the chosen format.
- **Registration.** `OpenGLDrivers\<display driver> = <ICD>` (established, ICD kit), written by the display INF or setup; `OPENGL_GETINFO` answers version 2 and the display DLL's name. SGI's driver answers 2 and 2 and its registry name, and its `DrvValidateVersion` accepts only 2 (observed); ours accepts its own driver version.

## 9. Microcode and firmware

Four boards need SGI's code on the board before some or all drawing (graphics 4.3 to 4.6). None is shipped or committed; disk preparation copies it from the user's IRIX media.

| Head | Files | When needed | Where the design takes them from |
|---|---|---|---|
| Express | console microcode pair (HQ2, GE7); full `hq2.bin`, `ge7.bin` | before any drawing after our little-endian restart (gr2 5.1) | the display node, route A (gr2), or the PROM image at run time (owner question) |
| IMPACT | host-interface and GE11 microcode | board GL only; the desktop needs none | the user's media (mgras 4, request I1) |
| VPro | built-in array; `buzz_xform.bin` for some GL | bring-up loads the array; some GL needs the file (V7) | the user's media; the array is kept non-paged for the take-back |
| InfiniteReality | ARM firmware, slot table, distributor and engine programs | the desktop after the textport (kona 5.5) | the user's media |

Shared, in `file-core`:

- **A blob list.** Name, size, SHA-256 and where the bytes are: an address in the ARC display node's data (route A, Express's text head before NT runs) or a file in the driver's data directory (route B, every miniport). One record format serves both.
- **A checker.** Hash against the known list for the board, then the board's own magic and record sums where the RE page gives them. A file that fails is refused and the head offers what it can without it (the desktop on IMPACT and VPro, nothing on Express, the textport on InfiniteReality). The known-hash lists are facts about SGI's files and are committed; the files are not. A `no_std` SHA-256 is new code; none exists in the tree today.
- **The disk preparation step.** Extract `usr/gfx/ucode/<board>/` from the user's media or an installed root into one data directory on the NT disk, with a registry value naming it, as kudzu recommends: parse no EFS or inst archive in a driver (inferred recommendation, kudzu "Reading the files"). Launcher's media extractor is the reference reader for that container (kudzu). [setup-media-and-disks](setup-media-and-disks.md) owns the step.

Spike S3 (section 18) settles route B: the miniport reads at start-up by an ARC or device path, the display DLL reads through `EngLoadModule` and only under `\WINNT\system32`. The data directory therefore goes under `system32`. The ARC stage's hand-over (route A) stays for what the HAL needs before NT runs.

## 10. Video format files

Shared, in `file-core`: the SDB container reader. Big-endian XDR, magic `sdb `, a symbol directory at the end sorted by name; a reader opens the directory, looks a name up and decodes the value, and must not read by position, because offsets differ per file (observed, kudzu "The container", on 487 files of two releases). Types used: int, `u_short`, bool, string, float, double. About thirty lines, no board knowledge.

Per head: the conversion of named symbols into the board's timing writes, and a check of the board-identifying symbol (`VTGHardwareName`, `VCHardwareName`, `VofHardwareName`), since `VfoVersion` and `DisplayArchitecture` do not separate families (observed, kudzu).

| Head | Files | Converter | Status |
|---|---|---|---|
| CRM | `CRM/vof/*.vfo` | `FormatInfo_*`, `DacPll_*`, `OptionHardware` to GBE (crime `gbe.md`, via kudzu) | optional: GBE timing already comes from published sources |
| IMPACT | `MGRAS/vof/*.sdb` | VC3 tables, DAC words, display-buffer layout (gr4 `display-timing.md`, via kudzu) | after G5 for IMPACT |
| VPro | `ODSY/vof/*.vfo` | the 320-byte timing structure, offset by offset (odsy display README) | read in full (odsy 4.6) |
| InfiniteReality | `KONA/dg4/vfo`, `cmb` | DG4 state tables (kona `display-file-format.md`) | after K9 and K11 |
| Express, Newport | `GR2/vof/*.u`, `NG1/vof/*.u` | not SDB; layouts mostly undecoded (kudzu) | not planned: their timing stays the PROM's or the monitor code's (G4) |

A head that keeps the boot mode's timing for `HwResetHw` converts it at attach and keeps the result non-paged (VPro section 7, IMPACT's owner question 1).

## 11. Generated register definitions

One crate per RE repository, made by `tools/defs-pin` from the repository's `generated/rust` at a pinned commit (a `PIN` file with the commit and each file's SHA-256; `defs-pin check` in `tools/build check`). D-0035 governs. Gaps are from the [notebook](../notebooks/graphics.md#2026-11-29-pinned-register-definitions-for-newport-and-express); the crates' register constants are not yet used by the chip crates.

| Crate | Repository modules | Status from the family pages | Missing (request) |
|---|---|---|---|
| `crime-defs` | `re`, `mte`, `gbe` | pinned at crime `30abd3e` | CRIME's own registers, MACE |
| `newport-defs` | `rex3`, `rex1` | pinned at newport `5d07b57` | the colour map, VC2 and XMAP9 registers (G1 is answered for REX3 itself) |
| `gr2-defs` | `hq2`, `ge7`, `re3`, `xmap5`, `vc1_express`, `clock`, `bt457`, `bt475` | pinned at gr2 `6aded06` | the FIFO slot table (GR2-10, G6); RE3 register names and reset values |
| `mgras-defs` | `mgras`, `hq3`, `re4`, `pp1`, `te1`, `ge11`, `xtalk` | pinned at gr4 `e9f4087` | `vc3`, `cmap`: generated upstream, not copied (G6) |
| `odsy-defs` | the odsy `generated/rust` crate | pinned at odsy `ed2b34b` | none named |
| `kona-defs` | `hip`, `fm`, `xmap`, `voc`, `dac`, `dacidx`, `dispreq`, `query`, `token`, `words` | pinned at kona `c52b63b0` | XG, DG and GE: generated upstream, not copied; the token-name map is kona's `formats/token/format.toml` (K14), not copied |
| `rad4-defs` | `rad4` | pinned at psitech `08a2a1e` | none named |

Token and slot catalogues (Express slots, InfiniteReality tokens and wire lengths, IMPACT headers) are wanted as generated data in the same crates, so the validators and length tables of section 7 are pinned facts rather than hand-copied tables. That extends G6; it adds no new request.

## 12. The STOP-screen hand-back contract

The mechanism is [graphics 6](graphics.md#6-hand-off-and-stop-screens) and [hal-boot-display](hal-boot-display.md#handing-the-display-over): `HalAcquireDisplayOwnership` stores the miniport's `HwResetHw`, a bug check calls it, the HAL draws. What every head shares:

**The block.** Non-paged, allocated by the miniport at attach, handed to the display DLL by one private request at `DrvEnablePDEV`, as `IOCTL_SAY` is one request every miniport answers. A fixed common header and a head tail of bounded size:

| Field | Written by | Read by |
|---|---|---|
| layout version, head id | miniport | everyone |
| state: alive, dead, taken back | DLL, miniport, `HwResetHw` | `HwResetHw`, the STOP check's log |
| owner: desktop or a context handle | kernel half | kernel half, `HwResetHw` (InfiniteReality may make the desktop current first) |
| state generation | kernel half | DLL (resend 2D state after a GL owner) |
| open command: first word, words owed, burst open, words sent | the writer (7.2) | `HwResetHw` (pad), log |
| "may be mid-command" | `Chip::begin_board` and `end_board` | `HwResetHw` |
| lane rule, boot mode index, takeover count | miniport | `HwResetHw`, log |
| head tail | head | head: InfiniteReality's 13-word template; IMPACT's converted boot timing and window base; VPro's converted boot timing; Newport's console palette |

**The rule per head**, from section 7.2: rewrite (Newport, CRM, RAD4), pad (InfiniteReality), take-back (Express, IMPACT, VPro).

**One bring-up module per head.** The cold start from reset, the take-back in `HwResetHw` and the HAL head's cold path (a serial console, or a board the PROM never started) are one sequence in the head's chip crate, written with section 7.6's types and host-tested against the RE pages' order (odsy 7, mgras 8, gr2 9). `HwResetHw` runs at any IRQL with other processors stopped and no locks; it allocates nothing, touches no pageable code, and bounds every poll. On a timeout it gives up and the HAL falls back to its serial console.

**The HAL side.** The head learns that a driver ran through the one default method [hal-boot-display](hal-boot-display.md#what-later-heads-need) adds to `Head` (`Head::driver_ran`, a no-op default, `d6fb4703`). Under take-back and rewrite the HAL head needs nothing from the block, since `HwResetHw` left the board in the state its cold path expects. Under pad the InfiniteReality head needs the pixel mode and template; whether it receives a small copied record through the private HAL interface or reads the block is open (section 18, S6).

**Acceptance.** Per head, the STOP-over-desktop check twice, idle and mid-repaint, and for heads with an ICD a third run that cuts a GL run mid-command. The STOP text's crop hash equals the boot-time STOP's.

## 13. The shared test harness

| Piece | What it gives | Exists |
|---|---|---|
| `mmio::rec::Recorder` and `gdi-core::Counted` | every access in order, with counts per kind | the recorder logs in order; `Counted` only counts |
| sequence comparison | a head's bring-up, take-back or command stream compared word for word with a sequence recorded from an RE page, kept as data in our words in the chip crate's tests | new; one helper serves every head (gr2 10.2 item 8) |
| `gl-core::scene` and `glscene.exe` | the same OpenGL calls on the host and in the guest; read-back frame hash | built |
| `gdiscene.exe` | fixed GDI scene; counters out by `IOCTL_SAY` | built |
| exact-coverage primitives | a frame whose pixels OpenGL fixes, hashed against Microsoft's software GL | in `glscene`; the comparison is not run yet |
| store and switch counts | uncached bus writes per scene, context switches per scene, FIFO words per frame | stores built; the others new with the kernel half |
| engine-crate replay | a recorded command stream fed to iris's or QEMU's engine crates (`sgi-mgras`, `sgi-vpro`, `sgi-kona`, `sgi-gpu-core`) on the host, frame hashed | new; a bench only, never a driver dependency (graphics 7) |
| timing | elapsed time is recorded beside every count and never used to pass: emulator time is not hardware time | rule in force |
| rasteriser benchmark | host time and instruction count of `gl-core::scene` through the CPU back ends | new (section 14) |

Check names keep D-0037's `<machine>-gdi-scene` and `<machine>-gl-scene`. The scheme is `<machine>[-<head>]-<check>` (section 17, item 1), with the head part only on machines that carry more than one graphics option: without it `origin2000-gdi-scene` would name both the IMPACT and the RAD4-KM scene.

## 14. Optimising the CPU rasteriser

After the split of section 6 the CPU rasteriser is one raster back end and the CPU geometry stage one geometry back end, and both can be optimised without touching a head. It is every head's fallback and the RAD4's whole GL if that ICD is ever built (graphics-rad4 6), and its speed sets what a fallback frame costs.

Rules:

- **Bit-exact by default.** Every change keeps `gl-core::scene`'s host hash and `indy-gl-scene`'s read-back hash. A change that alters pixels (a rounding rule, a new interpolation) is its own commit, re-records the references and runs the exact-coverage comparison with Microsoft's software GL. The float helpers in `math` exist so the host and the guest give the same bits; an optimisation keeps that property.
- **Measured on the host and in the guest.** Host time and instruction counts for the scene through each back end, per change, and the guest's frame time on the emulator as a recorded number only. A claim of no cost needs paired runs.
- **One change at a time**, each with its measurement in the commit message.

Done, bit-exact, with 3 to 5 times fewer MIPS instructions a frame: triangles walked by row with 32-bit edge steps, pixel loops specialised by state, fills for clears, trimmed set-up and bilinear sampling ([notebook](../notebooks/graphics.md#2026-11-28-the-cpu-rasteriser-3-to-5-times-fewer-instructions)). Candidates left, none measured: rejecting 8 by 8 blocks wholly outside a triangle; a sampler specialised by format and filter; the swap's pixel conversion (`glesc::convert_row`) by a lookup per format. Incremental or fixed-point colour, depth and texture interpolation would cut the shaded and textured loops further but change rounding, so it waits on a decision on whether the reference hashes may move. Where a scene spends its time decides the order.

## 15. Crates, names and what moves

| Crate | Status | Holds |
|---|---|---|
| `gdi-core` | exists, grows: `Chip` hooks, pixel-format list and STOP block layout landed (`f17e8ce6`) | section 5 and the kernel half of section 8 |
| `gl-core` | exists; raster back end split out (`3b621a0d`) | section 6; the CPU raster back end and geometry stage stay modules of it unless the owner wants the rasteriser as its own crate |
| `shadow-refresh` | new | section 5.6: the text-mode frame's placement, band comparison and refresh budget |
| `cmd-core` | exists (`62b698a5`): the writer, word accounting and bounded wait | section 7 |
| `port-core` | exists (`0dc7db3a`); Newport's miniport uses it, and the `frame` module serves the IMPACT, VPro and InfiniteReality miniports; the O2's and the RAD4's keep their own copies | miniport helpers, mode tables, shared-block allocation, memory and file services |
| `file-core` | exists (`dc0b77fd`) | SDB reader, blob list, hash check |
| `mmio` | has the lane-rule type `Lane` (`d2fbea0b`) | |
| `hal-common` | has the private HAL interface's definition (`d6fb4703`) | XIO services, post-driver record |
| `hal-display` | has `Head::driver_ran` (`d6fb4703`) | the "driver ran" default method |
| `<repo>-defs` | all exist and are pinned | section 11 |
| chip crates | `newport`, `crime` exist; `gr2`, `mgras`, `odsy`, `kona` added on 2026-11-29 (the Express DLL and ICD link and are not run) | each head's `Chip`, back end, encoder, validator, bring-up module, mode conversion |

The three `-core` names follow the pattern the owner chose for `gdi-core` and `gl-core`; D-0003 rejected prefixes for chip crates, and these are not chip crates.

What moves out of today's code:

| From | To | Why |
|---|---|---|
| `in_buf`, `out_buf`, the mode-list answers and the `IOCTL_SAY` handler in `drivers/newport`, `drivers/crime`, `drivers/rad4` | `port-core` | three copies; Newport's is moved |
| `newport-dll`'s mapped word `Window` | `gdi-core::nt`, as the plain 32-bit window | the four FIFO heads need the same; `crime::nt_io::Window` stays, since CRIME needs doubleword accesses |
| `newport::rex3::Lanes`, the rule half of `crime::rule` | the `mmio` lane-rule type, which both now answer through | four more heads need one; the probes stay |
| `glesc::describe` (one fixed format) | the head's pixel-format list | every hardware ICD |
| `glesc::Surface`, `PIXELS`, `convert_row` | unchanged, as the CPU path's frame transport | the fallback on every head |
| `gl-core` `raster.rs`, `pipe.rs`, the buffers in `Gl`, `icd.rs` `present` and `HeadInfo` | section 6.5 | the two back-end levels |

Stays where it is: `newport::gdi` and `crime::gdi` (the heads' `Chip`s), `newport::refresh` (Setup's text mode and stock `framebuf.dll` still map the shadow), the boot heads in `newport::display` and `gbe::display`, `crime-defs` and its pin. The IMPACT, VPro and InfiniteReality heads take the shared refresher of [5.6](#56-text-mode-shadow-frame) instead.

## 16. Implementation order: every family at once

Each phase lands on `main` with its checks green; the desktop checks in `tools/bootcheck` stay green throughout.

| Phase | Work | Proof | Waits on |
|---|---|---|---|
| 0 | Done: the owner decisions of section 17, spikes S1 to S5 (section 18) and the pins of section 11 | `defs-pin check`; the spikes' results are in the notebook | owner |
| 1 | The shared layer in one pass: the `gl-core` split; `gdi-core`'s window tracker, kernel-half router, context table, pixel-format list, `Chip` additions and STOP block; `cmd-core`; `port-core`, with Newport's, the O2's and the RAD4's miniports moved onto it; `file-core`; the lane type; the private HAL interface's definition; the sequence-comparison helper | host tests for every new piece; `indy-gdi-scene`, `indy-gl-scene`, `o2-gdi-scene-8`, `-16`, `-32` and every desktop check unchanged, with the same hashes and store counts as before the move | phase 0 |
| 2 | Every family in parallel, one stream per family, in its own crates and drivers, following its own page's order: Newport hardware GL (REX3 spans and lines), CRM's ICD and engine push, Express, IMPACT, VPro, InfiniteReality, and the RAD4's step 0 measurement | each family page's checks | per family: Newport G1; CRM G2 and G7; Express GR2-1 to GR2-6 and an iris Indigo2 desktop; IMPACT I1, I2, I6, I7; VPro the lane probe and V8; InfiniteReality K1, K2, K7 and the onyx2-rack boot |
| 3 | The CPU rasteriser's optimisation (section 14), beside phase 2 | hash parity; host time and instruction counts per change | phase 1 |
| 4 | Across heads: STOP checks with a GL run cut mid-command; two GL processes drawing on every ICD head; modes from the user's format files on IMPACT, VPro and InfiniteReality | the STOP, switch and mode checks | the heads' phase 2 steps |

Within phase 2, the first steps of every family need no answered request: the chip crate over its defs, the writer with its lane probe, the bring-up module as data, the HAL text head, an all-punting display DLL, and the CPU-path ICD through the frame transport (the step Newport proved). Those land for every family first, so each has a desktop and a CPU-path `<machine>-gl-scene` before any board GL work starts. Hardware GL steps follow each family's requests; none of them may be replaced by CPU drawing and called done (gr2 14).

One writer per file: phase 1 is one stream, since the shared crates are one design and change together. In phase 2 a family stream owns its chip crate and its three drivers, and touches the shared crates only through a reviewed change to this page.

## 17. Owner decisions

The owner decided items 1 to 10 as written below.

1. **Names. Accepted:** `cmd-core`, `port-core`, `file-core`; the defs crates `gr2-defs`, `mgras-defs`, `odsy-defs`, `kona-defs`, `newport-defs`; the two back-end traits of section 6.2 (geometry and raster); and the check scheme `<machine>[-<head>]-<check>` of section 13. Recorded in [D-0037](../decisions/D-0037-graphics-driver-names.md)'s amendment.
2. **The board's writer. Accepted** (section 4). This replaces the Express page's submit by IOCTL to the miniport.
3. **One resident GL context on Express and IMPACT. Accepted** (section 8.3). It costs performance with several GL applications at once.
4. **The fallback's unit. Accepted.** A drawable's frame is the unit on boards that cannot read back (section 6.3).
5. **First hardware pixel formats. Accepted, and the scope is full support** (section 8.5). Express single-buffered and IMPACT's desktop visual, with the CPU path's double-buffered format beside them until display ids are decoded, is the first milestone, not the target.
6. **Where microcode and format files come from at boot. Accepted:** disk preparation copies them from the user's IRIX media to a data directory and the driver reads them (route B), and the ARC stage hands the PROM microcode pair to Express's text head (route A). The alternative, reading Express's console microcode from the machine's own PROM at run time, is the Express page's owner question; it is under the rule that SGI's code is not shipped.
7. **A converted copy of the boot mode's timing from the user's files** kept in non-paged memory for `HwResetHw` (IMPACT's question 1; VPro does the same). **Accepted.** D-0034 covers it.
8. **The trust model. Accepted, with a caveat.** Validate command streams, but keep the checks cheap enough not to cost throughput. Beyond the validator's safety net, command streams are trusted, as the era's kit trusts its ICDs; on boards that master the bus a bad stream can DMA anywhere. That limit is stated, not solved (section 7.4).
9. **The rasteriser rule** of section 14. **Accepted.**
10. **Phase 1 lands before any family's chip code** (section 16). **Accepted.**

## 18. Open questions and spikes

Software unknowns every head shares were each put to a short run on a machine that already boots to a desktop. S1 to S5 ran on QEMU's O2 (`o2-2416`, R5000, NT 4.0 under `crime.sys`) on 2026-11-28 with throwaway code on the branch `gfx-shared-spikes` (`drivers/spike`); the notebook entry has the logs, screenshots and the full results ([graphics notebook](../notebooks/graphics.md#2026-11-28-the-shared-graphics-spikes-on-the-o2)). Every answer is observed on that emulator. The Indy on iris was not run, and nothing ran on hardware.

| Spike | Answer | What it means here |
|---|---|---|
| S1. A buffer mapped into the ICD's process | Yes, two ways, both from the miniport's `HwStartIO` at PASSIVE_LEVEL in the calling thread: `ZwOpenSection` on `\Device\PhysicalMemory` with `ZwMapViewOfSection` into the current process, and `VideoPortMapMemory` with the in-space flag `VIDEO_MEMORY_SPACE_USER_MODE` and the process handle in `*VirtualAddress` on entry (a null address fails with status 87). The view is read-write, committed `MEM_MAPPED`, and its bytes are the kernel's | The ring can be mapped into the ICD at first make-current. Take `VideoPortMapMemory`: it is documented, already on the image check's list, and needs no `Zw` import. The view dies with the process, but the memory must outlive it, so the context's driver object frees both. CRIME's registers took a data bus error on a 32-bit load in the model (doubleword registers, inferred from how the driver reaches them: `ld` and `sd`); a user program cannot issue `ld`, so a view of CRIME is mapped, never read |
| S2. Pinned memory, known physical addresses | `MmAllocateContiguousMemory` (limit 0x1fffffff) gave 1, 4 and 16 MiB, physically contiguous; the 16 MiB request failed in two of six runs (STATUS_NO_MEMORY), so allocate at start-up. Alignment is 4 KiB: 16 KiB alignment is by taking 16 KiB extra and rounding. `HalGetAdapter` (master) and `HalAllocateCommonBuffer` work on our HAL and return an uncached alias. One 64 KiB block written by the miniport, the display DLL (through the kernel address) and a user process (through a view) read back with no difference in 16,384 words, both directions | The miniport hands the DLL a kernel address and the page list. The DLL cannot import `Mm*`. Cache coherence between the kernel's cached address and a user view cannot be seen on QEMU (no data cache): the ICD's cache-maintenance escape stays in the design |
| S3. Reading a file at boot | Miniport: `ZwCreateFile` and `ZwReadFile` work in `HwFindAdapter` at PASSIVE_LEVEL by `\ArcName\...`, `\Device\Harddisk0\Partition2\...` and `\SystemRoot\...`; `\DosDevices\D:` is not there yet. At run time `VideoPortGetRegistryParameters` delivered a 3,000-byte binary value whole, and with `IsParameterFileName` set it read the file a registry value names (65,536 bytes). Display DLL: `win32k.sys` exports `EngLoadModule`, `EngMapModule`, `EngFindResource`, `EngFreeModule` (no `EngMapFile`); they map the whole file at surface enable and later, and loaded files under `\WINNT\system32` but refused every file at the root of D: or in `\WINNT`, by every path form tried | The disk preparation puts firmware and format files in `\WINNT\system32` (a data subdirectory was not tried). The miniport reads them at start-up by ARC path or `\SystemRoot`; a miniport option that names a file is read for it by the video port (registry write at install time: not tried). The display DLL reads through `EngLoadModule`. `nt-bindings` and the image check gain the `Zw` file calls and `Eng*` names |
| S4. Signalling an ICD's event | Yes. The program's event handle, passed down an escape and an IOCTL, is valid in `HwStartIO`: `ObReferenceObjectByHandle` with `ExEventObjectType` (a data import) succeeded, and `KeSetEvent` from a DPC at IRQL 2 woke the program's `WaitForSingleObject` | An event handed over at first make-current works for finish and engine start. It stays off until a measurement wants it. Not tried: a device interrupt as the source (the model has none for the engine), and process death with the reference held; the driver object's cleanup releases it |
| S5. win32k's lock against `ExtEscape` | The calls are serialised: a second thread calling in 60 to 100 ms into a 300 ms hold waited until the first left, for escape against escape, `DrvBitBlt` and `DrvTextOut`, in both directions, 40 trials; the driver counted no entry that began while another was open. A call on a memory DC made with `CreateCompatibleDC(NULL)` waited too, so the wait is device-wide or wider | Drop the separate engine lock for escape against GDI and keep a re-entry count. Tested within one process; `DrvMovePointer` was never called, so the pointer path has no entry-counter result |
| S6. HAL private interface | not a run | see below |

What the runs do not show: any of this on hardware or on the Indy; coherence; a device interrupt; the miniport's start-up registry route; `EngLoadModule` in other directories; process death with a view or event held.

**S6, for the HAL owners (not a run).** Section 12's STOP block and the XIO widget services need three answers from the IP27, IP30 and IP35 HAL owners. First, how an XIO miniport learns its widget number and node: a HAL-defined bus-data type the miniport reads, or a registry value written from the platform words at disk preparation (kona's question 1). Second, the contents of the private HAL interface of section 4: link reset, physical address to widget DMA address with the node bits, widget interrupt allocation, each with its class number. Third, how the InfiniteReality head learns that a driver ran, and whether it gets a small copied record (the pixel mode and the 13-word template) through that interface or reads the STOP block (section 12). Nothing in the spikes changes these questions, and none can be answered from the O2 or the Indy.

Requests to graphics-arch that more than one family waits on: G6 extended with the token, slot and wire-length catalogues (section 11); G7 per head (the GL streams); G5 for IMPACT's format files. Family requests stay in the family pages: GR2-1 to GR2-10, I1 to I10, V1 to V12, K1 to K16, G-R1 to G-R3.

Not knowable from software on any head: the byte lanes a little-endian CPU's stores reach (each head probes at run time, and no emulator run proves a probe), what a cut command does on IMPACT and VPro, and the timing and DMA-coherence facts. Physical tests are a last resort under the owner's agreement; the Octane is an emulator-only target ([D-0013](../decisions/D-0013-octane-emulator-only.md)), and no SGI machine the owner has is recorded in shoji as carrying Express, IMPACT or InfiniteReality.

## Links

- [graphics](graphics.md), [big-iron-graphics](big-iron-graphics.md), [hal-boot-display](hal-boot-display.md)
- [graphics-gr2](graphics-gr2.md), [graphics-mgras](graphics-mgras.md), [graphics-odsy](graphics-odsy.md), [graphics-kona](graphics-kona.md), [graphics-rad4](graphics-rad4.md)
- [nt-opengl-icd-era](../research/nt-opengl-icd-era.md), [graphics notebook](../notebooks/graphics.md)
- [D-0003](../decisions/D-0003-crate-names-are-chip-names.md), [D-0033](../decisions/D-0033-own-display-dll-per-head.md), [D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md), [D-0035](../decisions/D-0035-register-definitions-are-generated.md), [D-0036](../decisions/D-0036-full-opengl-icd-on-every-head.md), [D-0037](../decisions/D-0037-graphics-driver-names.md)
