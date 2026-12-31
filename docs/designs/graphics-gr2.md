# Express (GR2) drivers: miniport, display DLL and OpenGL ICD for the Indigo, Indigo2 and Indy XZ

Status: design, built through the CPU-path ICD. `crates/gr2` (step 1: probe, image checker, loaders, text start as data, token encoders, FIFO flow control, the 2D head's fill and push) is built and host-tested. `drivers/gr2-dll` (`gr2.dll`) and `drivers/gr2-gl` (`gr2gl.dll`) and `drivers/gr2` (`gr2.sys`) are built and have run on iris's Express board: `indigo2-express-gl-scene` passed on 2026-12-18 on the Setup disk that `indigo2-express-setup` made (13 of 13 install assertions), with the CPU rasteriser's frames pushed through the board's FIFO. `gr2.dll` replays a recorded token stream (section 8.3), but nothing starts the full microcode and the ICD records none, so the board draws no OpenGL; no pass is recorded for the Express desktop, drawing and STOP checks. It is the Express chapter of [graphics](graphics.md) (step 10 of its order of work), written against what the reverse-engineering repository and the existing Newport and O2 code give us. The shape is settled in [D-0033](../decisions/D-0033-own-display-dll-per-head.md) to [D-0037](../decisions/D-0037-graphics-driver-names.md): our own display DLL per head, a full OpenGL ICD per head, generated register definitions, names `gr2.sys`, `gr2.dll`, `gr2gl.dll`.

The rule of this page is **real hardware paths, not CPU rendering**. The mirror and the CPU rasteriser stay as the fallback every head has; they are never the design.

## 1. Answer first

| Question | Answer | Rating |
|---|---|---|
| Does anything draw without SGI microcode? | No. The HQ2 and the geometry engines run downloaded microcode; a reset empties them. | established (kernel loaders, gr2 host contract section 10) |
| Does the PROM's console microcode survive our little-endian restart? | Plan on no. The flip that starts our little-endian layer comes after the PROM's graphics start-up and asserts the graphics reset. | flip code established; effect on the board inferred (gr2 host contract section 11, windy section 7) |
| So who brings the board up? | The text head in the HAL does, from SGI data copied off the user's media at disk preparation: console microcode, VC1 timing image, clock bytes. The same code serves boot text and the STOP screen. | design; the data sources are in section 5.2 |
| What does the desktop run? | Stage D1: the console microcode set (fills, glyph runs, rectangle copy, points, lines) at 8 bits with a palette, no GL. Stage D2: the full `hq2.bin` and `ge7.bin` pair, which adds image write and the X server's token set. | D1: established tokens; D2: operand layouts unread (request GR2-3) |
| How do pixels get to the screen? | Not by CPU stores: Express has no host-addressable pixels. Until the image-write token is decoded the mirror is pushed as runs of one colour, which is correct and slow, and its cost is counted. | inferred (no read path in any shipped program); cost counted by the recording backend |
| How does GL reach the board? | The ICD builds the shipped GL token stream (stores to FIFO addresses) in user memory and hands it to the display DLL by `ExtEscape`; the kernel half replays it into the HQ2 window with flow control. The board does transform, lighting, clip, set-up and raster. | stream and tokens established [binary]; operand layouts partly unread (request GR2-6) |
| What does the CPU keep? | GL state, display lists (as recorded token streams), evaluators, texture preparation and everything the board lacks. | inferred; the board's gaps are unknown until GR2-6 |
| Context switching? | First version: one hardware context at a time, others take the CPU rasteriser. Then re-emit the full state from `gl-core` at a switch; the microcode's save and restore (tokens 481 to 484, 496 plus MC DMA) only if re-emission proves incomplete. | inferred |
| Modes? | One: the monitor code's 1280x1024. Depth is a per-window mapper setting; 8 bits first. Code 6 (1024x768) is refused, as IRIX's kernel does. | established that the kernel refuses code 6; modes beyond the monitor code's: none, per [D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md) |
| Bench | iris's Indigo2 (windy's IP22 path, which has no desktop run yet). No Indigo model exists. Nothing can be tested on real hardware: our only SGI machines are an Origin 350, an Octane2 and an O2. | iris models XZ and Extreme per [windigo](windigo-nt-platform.md) section 5.4, not re-checked here |

What blocks what: the text head is written and hands over through the stub (section 5.2); it waits for a run and for the revision-4 start-up facts of the Indy and Indigo2 kernels (GR2-2). D1 waits for nothing else. D2 and the ICD wait for GR2-3 to GR2-6.

## 2. Rules, sources, and what was not opened

Ratings are the six of QEMU's SGI manual pages: **established**, **observed**, **software expectation**, **inferred**, **approximation**, **unknown**. The gr2 repository grades what a shipped binary does as established; here that is a software expectation unless a published document says it. Nothing below is a hardware measurement, so every claim rests on a document, a shipped binary read by the graphics reverse-engineering notes, or an emulator run (a model result).

| Tag | Source | Read |
|---|---|---|
| gr2 | `gr2` branch `origami-re` at `5ebbaa1` | `platforms/express/` (README, host-contract, pipeline, microcode head and console tokens, display, ip22-slot-comparison, hq2-slot-table head), `devices/{hq2,ge7,re3,xmap5,vc1-express,clock}/README.md`, `questions/`, `generated/rust` file list |
| cobalt | `cobalt` at `ee393a3` (contains `630b409`) | `software/windows/nt-opengl-icd.md`, `opengl-escapes.md`, `devices/cobalt-graphics/family-comparison.md` section 5. SGI's x86 NT 4.0 OpenGL driver: architecture only, nothing of its engine |
| ICD kit | Microsoft, *OpenGL Installable Client Driver Reference Guide* 1.101 | through [nt-opengl-icd-era](../research/nt-opengl-icd-era.md) |
| Existing code | shoji `3f90790d` | `crates/gdi-core`, `crates/gl-core`, `crates/newport` (`gdi`), `crates/hal-display`, `drivers/newport*`, `docs/designs/{windy,windigo}-nt-platform.md`, `hal-boot-display.md` |

The Elan Graphics Technical Report, NetBSD `grtwo.c` and the IRIX 5.3, 6.2 and 6.5 objects are reached only through the gr2 pages' citations. A Library search for the report returned nothing usable. Not opened: IRIX source, the gr2 repository's decompiled-kernel and source submodule trees, SGI binaries, iris's GR2 notes, leaked Windows source, the WRK.

Exposure, by device: the gr2 pages tag some facts `[source]`, taken from an IRIX PROM-library and diagnostic source tree by the repository's authors (the FIFO threshold names, the `diag_finish` sequence, the monitor-code comments). Those pages were read, as the driver-sources rule allows ([D-0016](../decisions/D-0016-driver-sources-ruling-24.md)), and only the facts they state in their own words were used. The tree itself was not opened.

## 3. The board, as far as it is known

### 3.1 Products and revisions

| Machine | Board | Revision class | What is known | Rating |
|---|---|---|---|---|
| Indigo (IP20) | XS (1 engine, 8 bit), XS24 (1, 24 bit), XZ (2), Elan (4) | board revision 2, "below 4" | probe values, engine counts, bring-up sequence, all in the host contract | established as software expectation; per-variant port values inferred |
| Indigo2 (IP22) | XZ, Elan, Extreme (the eight-engine board, named so by the GL core and the 4.0.5G PROM) | revision 4 and up | the kernel's generic revision-4 branches (probe decode, 56-bit serial clock, `INIT` class 1 or 2); topology unknown | probe and clock code read in the Indigo kernel's objects (software expectation); board topology unknown |
| Indy (IP24) | XZ, Elan: the Indy's GR4 plus VB3 board set | revision 4 and up | the same GL token stream as the Indigo's (the n32 and o32 GL cores store the same offsets in the same order); a flat-panel marker exists for the Indy Elan | observed (ip22-slot-comparison); the rest unknown |

"GR4" on the Indy XZ and Elan schematics is the board's name and has nothing to do with the `gr4` repository (IMPACT).

The Indy and Indigo2 kernels carry their own `gr2.a` members (`gr2.o`, `gr2_init.o`, `gr2_retrace.o`, `gr2_tport.o`, plus `gr2_corona_i2c.o`) that differ from the Indigo's by hash and have not been read. Their start-up code, a second I2C window at `+0x6c1c0` and any HQ2.1 differences are open ([GR2-2](#11-required-facts-and-requests)). Public captures print "HQ2.1 rev A" for revision 4 and 6 boards and "HQ2 rev A" for the Indigo (observed).

The microcode is one pair for all of them: IRIX 6.5's `usr/gfx/ucode` holds one `hq2.bin` and one `ge7.bin`, and the same GL token stream drives both (software expectation). The two releases we hold differ above GE7 address 1363, and the operand count of slot 261 differs between releases (none in 5.3, one word in 6.2, four in 6.5). So the driver supports one pair: **the IRIX 6.5 pair, identified by SHA-256** (`0c1fbe18...fc94` and `085d9e92...4729`, sizes 58,682 and 611,432 bytes) and refuses any other. Without a recognised pair the driver stays in the text-only state of section 5.

### 3.2 Facts the design stands on

| Area | Fact | Rating | Source |
|---|---|---|---|
| Window | 4 MiB graphics slot; probe word `+0x6a07c` reads `0xdeadbeef` | established | host contract 4, chips `gio` page |
| Window layout | shared RAM `+0x0` (128 KiB), FIFO `+0x40000` (128 KiB), HQ2 microstore `+0x60000`, eight GE7 slots `+0x68000` (stride `0x400`), HQ2 registers `+0x6a000`, finish-3 port `+0x6b000`, board ports and chips `+0x6c000` | established (shipped developer header, kernel and PROM accesses) | host contract 4, 13; hq2 page |
| Reset | MC `cpuctrl0` bit 10 low, 10 us, high; everything after it is rewritten | established for the sequence; what survives: unknown | host contract 6, 11 |
| FIFO flow | depth 63; the count is status bits 12:6; the kernel waits for count below 35 and raises `fifo_full` to `min(count+1, 63)`; overflow (status bit 5) is fatal | depth: software expectation; fields: established; the `>=` rule: inferred | host contract 1 |
| Finish flags | three, set by microcode, cleared by storing 0 to `fin1` (`+0x6a048`), `fin2` (`+0x6a04c`), `finish3` (`+0x6b000`); host stores 0, queues a command, polls the status bit | established (kernel, X server, diagnostic) | host contract 1 |
| Tokens | a store's address is the command: slot = offset bits 10:2, attribute shape = bits 15:12 and 16; operand words follow to the same or the data port (`+0x4077c`) | established [binary]; roles inferred | pipeline |
| Console set | `INIT` (slot 401), `COLOR` (402), `PNT2I` (404), `RECTI2D` (405), `CMOV2I` (406), `LINE2I` (407), `DRAWCHAR` (408), `RECTCOPY` (409); operand layouts read from the PROM routines | established [binary]; `RECTCOPY` y is the top row counted down (gr2 4ce69fde3e67), fills count from the bottom | pipeline |
| Full image | `hq2.bin` has words for slots 401 to 408 but none for 403 (`FINISH`) or 409 (`RECTCOPY`); the full GE7 routines behind 401 to 408 were read structurally only | HQ2 side established; GE7 side inferred | pipeline, microcode, hq2-slot-table |
| X and GL tokens | 131 GL token addresses with operand counts (lower bounds), about 30 X server tokens unnamed, operand layouts mostly undecoded | established for offsets; operand meaning inferred or unknown | pipeline |
| Probe | revision below 4: board revision `~port0 & 0xf`; monitor code from `port1` bit 0 and `port2` bits 1:0; revision 4 and up: monitor code `port0 >> 4`, depth `port1` bit 4, Z `port1` bit 5 | established (kernel decode) | clock page |
| Microcode loaders | HQ2: 16 words from image offset `0xfc` to `+0x6a000`, then records of one address half-word and one word to `+0x60000 + 4 * address`, read back. GE7: 512 constants words to shared RAM, clear of 65,536 microstore words, then records of an address half-word and five words (to `+0x6a064`, `+0x683ec`, `+0x683e8`, `+0x683e4`, `+0x683e0`), read back with masks. Image words are big-endian half-words composed high first. | established [binary] | ge7, hq2 pages |
| Image check | every record ends in a half-word equal to the sum, modulo 65,536, of its address, its second half-word and every data byte | established for all 5,642 and 23,429 records of the 6.5 pair | microcode |
| Start | `gepc` = 0, `unstall` = 0, `fin2` = 0, class word to `+0x4077c`, wait for finish flag 2; the first microcode routine writes the RE3 revision to `+0x1ffe0`; shared word `+0x1fffc` is 0 (none), 1 (console), 2 (full) | established for the stores; the routine's role inferred | host contract 10 D |
| Pixel DMA | the host queues a board command, then programs the MC graphics DMA engine with GIO address `+0x6a068`; the HQ2 never masters the bus in any shipped program | established [binary] for software; whether silicon could: unknown | host contract 3 |
| Interrupts | GIO line 0 (FIFO, INT2 local 0 bit 0) and GIO line 2 (retrace, local 1 bit 7, latch cleared by pulsing INT2 port bit 3) | established [binary] | host contract 5 |
| Cursor | 32 by 32, two bit planes, 128 half-words at VC1 SRAM `0xa00`; position registers `0x22` and `0x24` plus timing-file adjustments; hot spot is software's; enabled by `sysctl` bit 5 | established [binary]; plane layout inferred; colours' place unknown | vc1-express |
| Modes | monitor code picks one of two built-in timings (60 Hz; 72 Hz for codes 1 and 9); the kernel refuses code 6 | established [binary] | display, host contract 4 |
| Little-endian CPU | word accesses carry the same value in both orders; byte and half-word ports (board ports, clock, XMAP5, Bt457, VC1) are unknown | word neutrality inferred; narrow ports unknown | host contract 12 |
| Double buffer | one XMAP5 mode-word write per display ID, applied by the retrace handler from 32 pending-swap slots | established [binary]; mode-word fields inferred | xmap5 |

### 3.3 What is not known and decides the design

- XMAP5 mode-word fields beyond the boot word `0x82000000`, and where the cursor colours live. They decide 24-bit modes, double-buffered windows and the cursor colours.
- How windows get display IDs at run time (VC1 display-ID line tables) and clip IDs in the frame buffer. Without them a double-buffered GL window cannot have its own buffer.
- The operand layouts of the X server's tokens: solid and stippled rectangles, rectangle copy, image draw (slot 342), image read (344), window validation.
- Whether and how the board textures. The GL core stores `TextureSpan` tokens; whether the hardware textures is not stated in anything read.
- The Indy and Indigo2 start-up differences (section 3.1).
- Which narrow-port byte lane answers from a little-endian CPU.

## 4. Layers, names and what exists

| Layer | Image or crate | State today |
|---|---|---|
| Register definitions | `crates/gr2-defs`: the gr2 repository's `generated/rust` (`hq2`, `ge7`, `re3`, `xmap5`, `vc1_express`, `clock`, `bt457`, `bt475`), pinned by `PIN` like `crates/crime-defs`, checked by `tools/defs-pin check` | new. The generated crate has no FIFO slot table, so the token catalogue is a gap in G6 |
| Chip crate | `crates/gr2`: probe decode, bring-up sequence, microcode loaders and image checker, FIFO flow control, token encoders, the text head (`hal_display::Head`) and the 2D head (`gdi_core::Chip`) | built and host-tested, text head included (`text`, `handover`: files checked, reset, lane probe, probe, timing set by monitor; `display`: the stage's description of the files). The HAL builds the head (`ip22/hal` `express.rs`), and iris's Express board has run it under `indigo2-express-gl-scene`. The 2D head fills solid 8-bit colours, draws text with `CMOV2I` and `DRAWCHAR`, pushes runs and drives VC1's cursor for black and white pointers, and declines copies |
| Miniport | `drivers/gr2` builds `gr2.sys`, a VideoPort miniport | built; it ran in `indigo2-express-gl-scene`. It answers `IOCTL_REGS` and `IOCTL_CHECK_UCODE`, and takes the board as the HAL's text head left it |
| Display DLL | `drivers/gr2-dll` builds `gr2.dll` on `gdi-core` plus `crates/gr2` | built; ran in `indigo2-express-gl-scene`; `glesc::CPU_ONLY` is its one pixel format |
| OpenGL ICD | `drivers/gr2-gl` builds `gr2gl.dll` on `gl-core` plus a Gr2 back end | built; ran in `indigo2-express-gl-scene`; it is `gl-core`'s CPU rasteriser as `newport-gl` is, with no Gr2 back end yet |
| ICD kernel half | the `OPENGL_CMD` handler and the replay, both in `gr2.dll` | the `TOKENS` sub-escape replays the stream of section 8.3 (`crates/gr2`, `stream`), host-tested; it refuses unless the full microcode runs, which nothing starts yet. The CPU path's frames cross through `gdi-core`'s escapes |
| Test programs | `gdiscene.exe` and `glscene.exe` as they are | exist |

## 5. Bring-up, microcode and the data we must carry

### 5.1 Two states and a reset between them

The board is in one of four states, recorded in the shared word `+0x1fffc` and a flag in the shared block of section 9.

| State | Meaning | Entered by |
|---|---|---|
| Off | reset, or never started | power-on, the byte-order restart, the graphics reset |
| Text | console microcode running, 8-bit palette mode at the boot word, screen unblanked; `+0x1fffc` = 1 | the text head's reset (section 9) |
| Full | full microcode running, `+0x1fffc` = 2 | `gr2.sys` after a Text start, in the IRIX order |
| Dead | the DLL was cut mid-command by a bug check | the miniport's reset hook |

Text start, from gr2 host contract section 13: release the graphics reset (MC `cpuctrl0` bit 10 low, 10 us, high), start the pixel clock, back-end register init (INT2 retrace latch pulse, the three Bt457 windows, VC1 images, display-ID tables, VC1 registers, cursor image, `sysctl`, XMAP5 three passes, the six HQ2 register writes below), console HQ2 image, console GE7 image, `gepc` = 0, `unstall` = 0, `INIT` with the board class, a full-screen box in colour 0, unblank the three Bt457, `+0x1fffc` = 1. All established [binary] for the Indigo; the revision-4 branches of the probe, the clock and the class are established in the Indigo kernel's objects and unread in the Indy and Indigo2's own (GR2-2).

| HQ2 register | Offset | Value | Rating |
|---|---|---|---|
| `numge` | `+0x6a044` | engine count, bit 4 also set at 8 | established value; role inferred |
| `refresh` | `+0x6a080` | 16 | established value; role (GE7 microcode DRAM refresh) inferred |
| `fifo_full_timeout` | `+0x6a054` | 100 | established value |
| `fifo_empty_timeout` | `+0x6a058` | 255 | established value |
| `fifo_full` | `+0x6a05c` | 40 | established value |
| `fifo_empty` | `+0x6a060` | 1 | established value; role unknown |

Full start, IRIX's order (gr2 host contract section 13, steps 5 to 8): reset, clock, back-end init, `hq2.bin`, `ge7.bin`, then the start sequence of section 3.2. A reset between Text and Full is established for the IRIX 6.5 `gfxinit`; that loading over running console images without one works is unknown, so we do not try it.

A load costs, by count not time, about 281,000 accesses for the GE7 image (23,429 records, six stores to load and six accesses to verify), 393,000 stores for the microstore clear, and 11,000 for the HQ2 image. The recording backend reports exact numbers and the check pins them, so a regression in the loader shows as a count.

### 5.2 The data the board needs, and where it comes from

SGI's data is never committed or shipped ([D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md)); disk preparation copies it from the user's own IRIX media or PROM. Express needs more than the other families because the restart empties it.

| Blob | Size | Source candidates | Rating of the source |
|---|---|---|---|
| Console HQ2 and GE7 images | 3,752 and 10,104 bytes (PROM 4.0.5D, Indigo), or the kernel's pair, 129 and 264 records | the kernel's `gr2_tpucode.o` in `IP20boot/gr2.a` and `IP22boot/gr2.a` (byte-identical in both, SHA-256 `04930f71...`), or the machine's PROM in place (4.0.5G: HQ2 cut at `0x4d294`, GE7 at `0x4e148`) | kernel pair: established for the Indigo and the IP22 archive; which tokens it carries, including `RECTCOPY`, not checked. Indy and Indigo2 PROM images: unread |
| VC1 timing image, 2,176 bytes, 60 Hz and 72 Hz | 4,352 bytes | `usr/gfx/ucode/GR2/vof/60hz.u`, `72hz.u`; byte-identical to the kernel's built-in tables | established (compared by script) |
| Clock bytes: 17-byte table (revision below 4) or two seven-byte sets (4 and up) | tens of bytes | values are printed in the clock page | established; their meaning unknown. Small numeric facts, taken from the page in our own words |
| Full `hq2.bin` and `ge7.bin` | 58,682 and 611,432 bytes | `usr/gfx/ucode` on the IRIX 6.5 media | established; hashes recorded |

Every blob is identified by SHA-256 and checked before use: the loader refuses an image whose magic, record checksums, terminator or hash is wrong. Nothing from an image that fails a check reaches the board.

How the bytes reach the HAL, the miniport and the DLL is a design choice. Three routes:

- **A.** The ARC stage reads the files from the NT disk into firmware-permanent memory and describes them in the display node's configuration data (base, size, hash), as the Newport shadow's base is passed today. One mechanism for the HAL (before any driver), the miniport and the DLL, and no file API in any of them. It holds about 0.7 MiB for the system's life, and the ARC stage must read the partition (it already does for the loader).
- **B.** The display DLL loads a resource-only image with `EngLoadModule` and `EngFindResource` and passes it to the miniport by IOCTL. No permanent memory. Whether NT 4.0's `winddi.h` has those calls is **unverified** here, and the HAL still needs the console pair by route A.
- **C.** The miniport reads the registry. Values of 600 KiB, and VideoPort offers no file API.

**Built for the Indy and Indigo2: the PROM, not the ARC stage, stages the files.** `tools/pack/ip22dual.py --express DIR` packs four files (`gr2hq2`, `gr2ge7`, `gr2t60`, `gr2t72`) into the flash behind the layer, and the little-endian PROM copies them to memory before it enters the layer, so the HAL has them before any file system; the stage describes them in a version 2 display block. `tools/ntsetup/irixfw MEDIA OUT VH` cuts them from the user's IRIX media (a console pair out of `gr2.a`, and `60hz.u` and `72hz.u`) into `VH`.

**Choice: route A for the console pair, the timing image and the clock bytes, and for the full pair unless the kit shows B works.** The HAL needs the first three before any driver can load, so the mechanism must exist for them anyway. It is the same one IMPACT (host-interface microcode if needed), VPro and InfiniteReality (four firmware files) need, so it is a shared piece (section 10).

Which object supplies the console pair (the kernel's, or the machine's own PROM read in place) is open ([GR2-1](#11-required-facts-and-requests), section 12). The PROM route makes disk preparation simpler and needs the Indy and Indigo2 PROMs identified by hash.

### 5.3 The little-endian restart and narrow ports

Word accesses to shared RAM, the FIFO, the microstores, the GE7 slots, the HQ2 registers and the finish-3 port carry the same value in both byte orders (inferred, gr2 host contract section 12). Compose every word by value: `u32::from_be_bytes` over image half-words, shifts for packed colour, never a cast of memory.

The board ports (`+0x6c000` to `+0x6c00c`), the clock port, the XMAP5 and Bt457 windows and VC1's `addrlo`, `addrhi` and `sysctl` are byte ports and VC1's `command` and `sram` are half-word ports; shipped code reaches them at the first byte of the word, the most significant lane on a big-endian CPU. From a little-endian CPU the lane is unknown. As Newport's mode set does, the start-up finds the rule instead of assuming it: write a distinctive byte to XMAP5 chip 0 `addrlo` (`+0x6c110`) by each candidate form (byte at the lane-equivalent address `+3`, byte at `+0`, word `value << 24`) and read it back by each form; take the form that round-trips; **refuse the start when none settles**. The result goes into the board record every other module reads. Rated inferred as a probe design; what the hardware does stays unknown, and an iris answer says only what iris models.

## 6. The miniport (`gr2.sys`)

A VideoPort miniport under stock `videoprt.sys`, like `newport.sys`: imports from `videoprt.sys` and `hal.dll` only, from a fixed list, and the image check of `check-videoport.py` stays.

- **Finding the board.** The base address and the screen size come from the display controller node's configuration data, as Newport's do. Which of the GIO slot bases the Indy and Indigo2 use (NetBSD probes `0x1f000000`, `0x1f400000` and `0x1f600000`; software expectation) is the ARC stage's finding, not ours. The miniport checks the probe word and refuses to start without it.
- **Init.** `HwInitialize` reads the shared word `+0x1fffc`. State Text: keep it, and go to Full only when the display DLL asks. State Off or anything else: ask the text head's bring-up (shared code in `crates/gr2`) to start from the data the node describes. This avoids a second reset and a second blank when the HAL has already started the board.
- **Modes.** `QUERY_AVAIL_MODES` returns one 1280 by 1024 mode at 8 bits, palette-driven, 60 Hz (72 Hz for monitor codes 1 and 9). Codes 6 (which reads 1024 by 768) and 14 (no built-in timing) are refused, as the IRIX kernel refuses 6 (established); the other codes use the built-in 60 Hz timing. A second depth (24) comes with the mode-word facts (GR2-5). `SET_CURRENT_MODE` re-sends the mode word and loads the palette.
- **Palette.** `SET_COLOR_REGISTERS` writes CLUT entries through the XMAP5 broadcast window: address pair, then three bytes per entry, polling chip 0's status bit 1 every 256 entries as `_Gr2XMAPInit3` does. The 16 console colours live at CLUT index 4096 + n in the kernel's text port, and the PROM wrote 3073 and 3074; which page the boot window reads is inferred and decided by the mode word's page field, so the first palette write is read back through iris and the choice recorded (GR2-5).
- **Private requests.** `IOCTL_GR2_WINDOW`: the register window's kernel address, the byte-lane rule, the board record (revision, monitor code, depth, Z, engine count) and the state. `IOCTL_GR2_FULL`: run the full start; returns the state. `IOCTL_GR2_FINISH`: wait for a finish flag. `IOCTL_SAY`, as every head. No interrupt is enabled in the first versions.
- **Flow control by count, not by INT2.** Before each run of stores, wait until the HQ2 status word's FIFO count (bits 12:6) leaves room for the run (at most 63 words, and 25 where the PROM's rule is the model). The count field is established; reading it at any time is inferred from the kernel's handler. This works the same on every host, where the INT2 bit the PROM polls has a different address on the Indigo, the Indy and the Indigo2 (windy section 4.2). A bounded wait that gives up, with `fifo_full` raised to `min(count + 1, 63)` as the kernel does, comes first; interrupts replace it only if a measurement asks.
- **Interrupts (later).** FIFO full on INT2 local 0 bit 0 and retrace on local 1 bit 7. The windy HAL keeps both masked today ("GIO FIFO full ... Newport retrace stay masked"), so enabling them is a HAL change with its own check. Linux notes an INT2 defect where the FIFO-full interrupt fires without latching its status bit (software expectation); a handler must treat an empty local-0 dispatch as bit 0. Retrace work: apply pending XMAP5 mode-word swaps and cursor moves, clear the latch by pulsing INT2 port bit 3.
- **Power.** None: NT 4.0 video miniports have no power management and the board has none.
- **`HwResetHw`.** Marks the shared block dead and returns. The reset and redraw are the text head's (section 9).

## 7. The display DLL (`gr2.dll`)

`gr2.dll` is `gdi-core`'s `Platform` over a `gr2` head, built through `gdi_driver!` like `newport.dll`. The mirror is the 1280 by 1024 8-bit engine bitmap, 1.3 MB, cached. Every hooked call draws on the mirror and then puts the result on the screen by the board or, when the head declines, by the push.

### 7.1 Which call goes to which token

| Call | D1 (console set) | D2 (full pair, after GR2-3) | Punt |
|---|---|---|---|
| `DrvBitBlt` solid fill, pattern fill of one colour | `COLOR` then `RECTI2D x1, y1, x2, y2` (4 words after the token) | the X server's solid-rectangle token | `EngBitBlt` on the mirror, then the push |
| `DrvBitBlt`, `DrvCopyBits` screen to screen | `RECTCOPY` (eight words, y the top row counted down), when the loaded pair has it: the PROM's does, the kernel's and the full image do not | the X server's rectangle copy (slots 331, 332, 337, 340) | the push |
| `DrvBitBlt`, `DrvCopyBits` host to screen | none | image draw, slot 342 (6 or 22 operands) or pixel DMA | the push as runs of one colour |
| `DrvTextOut` | `COLOR`, `CMOV2I`, `DRAWCHAR` in strips of 18 rows and at most 32 pixels wide; 25 words a strip | the same, or the X server's glyph tokens | the push of the text rectangle |
| `DrvStrokePath`, `DrvPaint` | `LINE2I` for one-pixel lines (the PROM never sends it, so its effect is inferred from its routine); `RECTI2D` for rectangles | the X server's line tokens | `EngStrokePath` on the mirror, then the push |
| `DrvSetPointerShape`, `DrvMovePointer` | hardware cursor on VC1, see below; decline when the colours' place is unknown | same | engine draws the pointer into the mirror |
| `DrvSetPalette` | CLUT writes | same | none |
| `DrvRealizeBrush` | engine brush | engine brush | engine brush |

`DrvStretchBlt` and `DrvPlgBlt` are not hooked. The console fill and glyph tokens count y from the bottom, `RECTCOPY` from the top of the 1024-line space: NetBSD's grtwo flips `RECTI2D` and `CMOV2I` ("gr2 sees coordinate 0,0 as the lower left corner"), `DRAWCHAR` sends its rows bottom first, and the IRIX text port and the PROM add 256 to y only for the flat panel, which is the top 768 rows of a 1024-row space. A picture of `height` lines is therefore the bottom `height` rows and line `y` from the top is row `height - 1 - y` (inferred; `gr2::token::recti2d_top` is the one place that flips). `DRAWCHAR` is built: the width on the token, then count, halfwords a row, two offsets, advance and 0, and 18 row words, bottom row first, leftmost pixel in bit 15 (operands established from the PROM routine and the kernel's text port, bit order inferred from the PROM banner; gr2 `60e7086`, `54ad800`). The host test per token compares the board model's picture and the token stream for a rectangle at each corner and for glyphs of several sizes.

The PROM's console pair carries `RECTCOPY` and the kernel's and the full image do not, so D1 can scroll and copy, and D2 can copy only through the X tokens. That is why D1 is its own stage.

### 7.2 The push

With no read path and no image-write token decoded, the only exact push is runs: for each row of a dirty rectangle, runs of one colour, each `COLOR` (1 word) plus `RECTI2D` (token and three more, 5 words), merged vertically when the next row repeats a run. This is correct by construction. Its cost is the number of runs, up to one per pixel on a photograph, so the push is **counted**: the recording backend reports stores per scene. This stage's count is the baseline every later step is measured against, the way the Newport punt build was.

The final push is the image token or pixel DMA (D2). DMA moves the mirror, in host memory, to `gedma` through the MC's graphics DMA engine: modes `0x54` and `0x56`, the board command first, then the engine, then the finish flag. It needs a physical address for the mirror (how a NT 4.0 video miniport gets one is unverified here), the MC engine's registers (chips `devices/mc`, not read) and the pixel packing for 8 and 24 bits (GR2-4). The MC's descriptor has a "little" bit whose effect on a little-endian host is unknown; until GR2-4 answers it the DMA path is not built.

### 7.3 Cursor

D1 is software: the engine draws the pointer into the mirror. The hardware cursor is the VC1 path: 128 half-words at SRAM `0xa00`, register `0x20` = `0xa00`, positions in `0x22` and `0x24` after the hot spot and the timing file's adjustments (60 Hz: 250 and 35, 72 Hz: 240 and 34), the wide-screen frame-table switch handled at retrace, `sysctl` bit 5 on. The X server writes the cursor colours to colour-table entries `0x1c01` to `0x1c03`; the glyph's plane-to-colour order and the y rule are inferred. The head takes a black, white and transparent image up to 32 by 32 as Newport's does: black is plane A (`0x1c01`), white plane B (`0x1c02`), and an image that inverts the screen is declined. The position is the pointer less the hot spot plus the timing file's adjustments (x only under 32, with the standard frame table; otherwise the cursor frame table). The y register is the kernel's rule: the adjustment, less the hot spot, plus the picture's own line for the pointer, `max(0, y + height - 1024)`, or `max(0, y)` for the flat panel (monitor code `0x82`). The pointer's y counts lines of the 1024-line space from the top, a short CRT picture is its bottom `height` rows (and its display-ID table starts at `0x1300 - 2 * height`), and the term turns one into the other; on a 1024-line screen it is the pointer's own y (gr2 `10ff2ae`, `5c80099`; a reading of established constants, so inferred). The frame-table switch is written at once, where the retrace handler defers it. A screen under 1026 wide has no cursor.

### 7.4 Window state, the mirror and GL windows

Same as [graphics 5.4](graphics.md#54-gl-windows-and-the-mirror): a window with a device pixel format is drawn by the board, so the push excludes its visible region. `gdi-core`'s `wnd_changed` callback is empty today; the clip list it would keep is also what the ICD replay needs (section 8.3), so it is built once and shared.

## 8. The OpenGL ICD (`gr2gl.dll` and the kernel half)

### 8.1 Pixel formats

Offered, by what the board has (probe and Elan report): single-buffered 24-bit RGB with 24-bit depth on 24-plane boards with Z; double-buffered RGB at 12 bits per buffer (4-4-4, dithered) and double-buffered colour index at 12 bits, on the same planes. The 8-bit XS and boards without Z offer fewer; which ones is unknown (Elan report: the XS is the "Virtual24" board). All are device formats. Double-buffered formats need a display ID per GL window (section 3.3), so **the first hardware formats are single-buffered**, and the first ICD to ship on this board offers the CPU rasteriser's double-buffered format beside them, as today's Newport ICD does; applications asking for double buffering get the CPU path until display IDs are decoded. `OPENGL_GETINFO` answers version 2, driver version 1, name `gr2`; the registry value is `OpenGLDrivers\gr2 = gr2gl` (established).

### 8.2 What the board does and what the CPU keeps

| Area | Board | CPU | Rating |
|---|---|---|---|
| Transform, normals, lighting (8 lights), clip (6 planes plus user), perspective divide, set-up | GE7 microcode, driven by the matrix, light and material tokens (slots 55 to 58 with 9 or 16 words, 116 to 133) | state tracking and validation in `gl-core` | established [binary] for the tokens; routine behaviour by name and Elan report only |
| Raster, Z, stencil, blend, logic ops, scissor, fog, line stipple and width, polygon offset, smooth points and lines, dither | RE3 through state tokens (the shipped GL core's `Pass*` and `Enable*` functions) | none | state tokens established; effects inferred |
| Primitives | begin and end tokens per mode, vertices by the attribute-shaped addresses (slot 99 and its modifier bits; 386 for colour; 254 for index) | immediate-mode calls become records; arrays are walked on the CPU | established [binary] |
| Clear, swap, finish | clear tokens 160, 161, 260; swap and finish share slot 163, swap also 487 | none | established for offsets; semantics inferred |
| Display lists | recorded token streams, replayed | compile and replay in the ICD | design |
| Pixel transfer | token and pixel DMA (slots 181 to 189), mailbox read-back at `+0x12088` | conversion and packing | established sequence; operand meaning unknown (GR2-4) |
| Textures | unknown. The GL core stores `TextureSpan` tokens (slots 41 to 45, GE routines near 31,242) and the board's texture facilities are not described in anything read | prepare, and fall back to the CPU rasteriser for a textured primitive | unknown |
| Evaluators, feedback, selection, accumulation | none known | CPU in `gl-core` | inferred |
| Anything the board lacks or an unknown state | | the CPU rasteriser, drawing into the window by the image path | the ICD kit's fallback (established) |

The ICD kit's rule applies: per context, validation picks the hardware path or the fallback by the state in force, and a state the board lacks sends the primitive to the CPU rather than failing.

### 8.3 The command stream and the kernel half

The shipped GL core writes stores straight into a user mapping of the FIFO window. NT 4.0 lets no user process map hardware registers (established), and [D-0007](../decisions/D-0007-ip27-hal-patches-nothing.md) gave up user mappings of device memory. So the ICD records and the kernel replays.

Built: the store-run records, their validation and the replay, as the `TOKENS` sub-escape of `gr2.dll`. A stream is at most 1,024 words (`gdi-core`'s bound, 4 KiB) and holds whole records; the replay refuses unless shared word `+0x1fffc` says the full microcode runs. Not built: the finish-flag and end records, the per-rectangle scissor, the `INIT` after a GL stream, and everything in the ICD.

**Open before anything starts the full microcode.** Nothing counts a token's operands, so a stream can leave a command half sent and the next 2D words are taken as its operands. The slot table also lets through the DMA and save/restore slots, which could stall the FIFO and leave the screen frozen until a reboot (inferred: what the microcode does with them is unknown). With no clipping, a process can draw over other windows.

**Format (ours).** A stream is a run of records. A record is a header word and then `n` operand words, all of which the kernel stores, one after another, to one FIFO address. Header: bits 14:0 the word offset from `+0x40000` (that is, address bits 16:2), bits 20:15 `n` (1 to 63), bits 31:21 a kind: 0 store run, 1 clear a finish flag, 2 wait for a finish flag, 3 end. Operand words are 32-bit values (floats as bit patterns), so the stream has no byte order of its own and records the same on the host test and in the guest. This is one scheme for any head whose commands are FIFO stores; the packet-fetching heads (the O2's rendering engine) do not use it.

**Validation, in the display DLL, before anything reaches the board.** Every address inside `+0x40000` to `+0x5ffff`, every slot on a table of slots that have an HQ2 word in the supported `hq2.bin` (a store to a slot without one has an unknown effect on the board; the vertex slot 99 has none and is let through in the GL core's six attribute forms, gr2 `pipeline.md`), `n` within 63, total length within the escape's bound, no store sequence that could overrun the FIFO (the replay checks room, so a record is never partial). A bad stream fails the escape; marking its context lost is not built. The stream cannot start a DMA: only the MC does, and the kernel half programs it itself. Rated inferred, because whether the HQ2 could master the bus is unknown.

**Transport.** The ICD sends the stream in `ExtEscape(OPENGL_CMD)` calls; `win32k` copies the input (inferred from how the Newport ICD's rows travel). A shared non-paged buffer mapped to the process is the later change, made only if a measured submit cost asks for it (the ICD kit's own best case, established).

**Replay.** In the display DLL, which already maps the window for the 2D head, as `mgras.dll` sends its tokens: each record is stored to the FIFO window after the count check of section 6. The waits are bounded polls, so no miniport request is needed until an interrupt is. A finish-flag record, when one is built, follows the kit's rule: store 0, queue, poll. A graphics escape runs alone (the ICD kit's serialisation, established), so no scheduler is needed.

**Clipping.** Express clips per pixel by the 4-bit CID planes and display IDs, which are the unknown of section 3.3. The ICD kit says a head that cannot clip to a complex region gets each packet once per clip rectangle (established). So the replay sets the scissor token (slot 60) and sends the stream once per rectangle of the window's visible region from `gdi-core`'s window tracking. Cost is stream length times rectangles, measured on the check.

**Windows and swap.** A single-buffered window needs no swap. A double-buffered one needs a display ID and the retrace swap of section 3.2, so it waits (8.1).

**Context.** One hardware context at a time. A second context's `DrvSetContext` succeeds and its draws take the CPU path; `DrvReleaseContext` frees the board. Next step: regenerate the board's whole state from `gl-core`'s state at a switch, as the shipped core's `MakeCurrent` does for the same tokens. That the tokens carry everything the microcode holds is inferred. The shipped save and restore (tokens 481 to 484 and 496, four state buffers sized at shared words `+0xc0c` and `+0xc10`, DMA through `gedma`, finish flag 2) is the fallback and needs GR2-7. The 2D path and GL share the board: after a GL submit the display DLL sends `INIT` (the RE3 state initialiser, inferred) before a console-set draw, and the ICD resends state after 2D work (a board-owner tag decides).

**Process death.** `EngCreateDriverObj` per context frees it; the board returns to the 2D owner, as in the ICD kit.

**Escape set.** `OPENGL_GETINFO`; `OPENGL_CMD` sub-escapes (ours): create, set, release and delete a context, set the surface geometry, submit stream, finish, upload pixels (the existing CPU fallback), read pixels. Existing `gdi-core::glesc` has the surface and pixel upload; the rest are new.

### 8.4 Software fallback

Both forms of [graphics 5.5](graphics.md#55-software-fallback) stay: Microsoft's software GL for generic formats, and `gl-core`'s CPU rasteriser behind device formats for a state the board lacks. The fallback's pixels reach the board by the image path of 7.2.

## 9. The STOP-screen hand-back

The HAL owns the screen before the driver loads and after a bug check. Two facts make Express different: the board can be mid-command with operands owed, and a reset empties it, so the kona-style pad-to-wire-length rule would need a count nobody has for HQ2. The design avoids needing it.

- **The text head's `reset` is the full text start of section 5.1.** `hal_display::Head::reset` for Express releases the graphics reset, restarts the clock, re-runs the back-end init, reloads the console microcode from the kept copy, sends `INIT`, sets the two text colours in the palette and clears to blue. The same code serves the first boot text and a STOP over a running desktop, so the check for one covers the other. The HAL reaches the MC (`crates/mc`) for the reset and holds the data the node describes (route A).
- **`HwResetHw` only marks the shared block dead and returns.** The DLL and the miniport share one non-paged block, made by the miniport and passed to the DLL by a private IOCTL at `DrvEnablePDEV` (the same block `gdi-core` lists as not done). It holds the state word, the command in flight and the words owed. The HAL needs none of it, because the reset empties the FIFO.
- **`copy_up` returns `Ok(false)`.** The head does not use `RECTCOPY`; the console repaints rows from its cell store.
- **Cost.** A graphics reset blanks the screen for the clock restart and the CLUT clear (7,936 entries, about 24,000 byte writes), once per bug check; the kernel pays the same at start. Measured by the recording backend, not by time.
- **Risks.** The MC register write at bug-check time (the HAL owns the MC and does it without a lock, as it does other register stores); whether the clock restart on revision 4 and up behaves as on the Indigo (GR2-2); that all text state is rewritten (host contract 6, established as what shipped software rewrites).

The acceptance is the STOP-over-desktop check, run twice, idle and mid-repaint, with the second run making the DLL cut a command mid-stream.

## 10. Shared pieces

### 10.1 Reused today

| Piece | Used as it is |
|---|---|
| `gdi-core` `Platform`, `Chip`, `Mirror`, `Dirty`, `Counted` and `nt` (`gdi_driver!`, `Driver`) | the 2D structure, counts and win32k glue |
| `gdi-core::glesc` `Surface`, `wire::PIXELS`, `describe` and `describe_index` (a format list), `convert_row` | the CPU fallback's frame upload and the swap conversion |
| `gl-core` `Gl`, `slots`, `icd` (the fourteen exports and the 336-entry table), `scene`, `tests` | the state machine, the dispatch table, the scene and its hash |
| `hal-display` `Console`, `Head`, `loader` | the text head's host |
| `crates/mc`, `ip22hw`, `mmio` | the reset bit, the register window |
| `tools/defs-pin`, `crates/crime-defs` pattern | the pinned register definitions |
| `gdiscene.exe`, `glscene.exe`, `IOCTL_SAY` | the scenes and the way counts leave the guest |

### 10.2 What this family would want shared

Names are the owner's. None is built except the format list in 7.

1. **A vertex-level back-end boundary in `gl-core`.** Today `Gl` turns `begin`, `vertex` and `end` into window-space primitives and calls `draw_tri`, `draw_line`, `draw_point`, which suits a head with its own rasteriser (Newport, the O2). Express, IMPACT, VPro and InfiniteReality take object-space vertices and do transform and lighting themselves. One trait with state-change and vertex calls, implemented by the CPU pipeline (the fallback) and by each board's recorder, serves all four.
2. **A recorded-store stream: format, validator, replay.** Records of stores to board addresses with fences, a validator driven by a per-head address table, and a replay that takes a flow-control trait. Express uses it for the FIFO; IMPACT and VPro have FIFO windows too.
3. **The OpenGL escape set.** Create, set, release and delete a context; surface geometry; submit; finish; read and write pixels. The names and layouts are ours and the same per head; `gdi-core::glesc` takes the generic part and each head adds its sub-escapes.
4. **Window and clip tracking.** A real `WNDOBJ` callback keeping each GL window's visible rectangle list, used to exclude GL windows from the push and to replay once per clip rectangle. Needed by every ICD that cannot clip by itself.
5. **The firmware hand-over.** A blob list in the display node's data (name, base, size, SHA-256) and one checker that verifies hash, magic and record sums. Express needs it for the console pair; InfiniteReality for its four files; IMPACT and VPro if microcode turns out necessary.
6. **The shared block between the DLL and the miniport.** State word, command in flight, words owed; one definition for every head ([graphics 6](graphics.md#6-hand-off-and-stop-screens) asks for it).
7. **A pixel-format list per head.** `describe_index` already takes a list; the board's real list from probe results and the swap's conversion keyed by the chosen format are not built.
8. **A token-sequence recorder test.** The recording backend that already counts stores keeps each access in order, so a bring-up or a stream can be compared with a known sequence from a repository page. One tool serves every head's bring-up check.

## 11. Required facts and requests

G3 of [graphics section 10](graphics.md#10-unknowns-and-requests) (console microcode across a restart) stays open as written; GR2-6 extends G7 for this board.

| # | Fact needed | Status | Request to the graphics reverse-engineering notes |
|---|---|---|---|
| GR2-1 | Where the console microcode pair comes from for an Indy or Indigo2: offsets and SHA-256 in the IP22 PROMs, and the extraction recipe for the kernel's `gr2_tpucode.o` pair (member name, section, offsets, header magic), plus whether that pair carries `RECTCOPY` | unknown for IP22 PROMs; kernel pair identical across archives | the recipe and hashes, for IRIX 6.5 `IP20boot` and `IP22boot` |
| GR2-2 | The Indy and Indigo2 start-up: read `IP22boot/gr2.a` (`gr2_init.o`, `gr2.o`, `gr2_retrace.o`, `gr2_tport.o`, `gr2_corona_i2c.o`) for the probe record, the clock tables per monitor code, the `INIT` class, the `+0x6c1c0` I2C window, HQ2.1 differences, GIO64 effects on DMA, which slot base, and INT2's address on each host | unread | the same page set the Indigo has, for IP22 |
| GR2-3 | Operand layouts of the X server's tokens for 2D: solid and stippled rectangles, rectangle copy, image draw and read (342, 344), line and point, window validation and clip-ID draw, and the state tokens each needs first (slots 304, 305, 309, 331, 332, 336, 337, 340), with the y origin of each | counts known, meaning unknown | decode and grade, from `gr2.so` and the microcode |
| GR2-4 | Pixel transfer: slots 181 to 189 and 342, pixel packing at 8 and 24 bits, the MC graphics DMA engine registers a driver sets (chips `devices/mc`), what the DMA descriptor's "little" bit does, and the mailbox read-back at `+0x12088` | sequence established; semantics unknown | operand layouts and the MC registers in our words |
| GR2-5 | XMAP5 mode-word fields for 8-bit colour index, 24-bit RGB, 12-bit double-buffered RGB and colour index; which CLUT page the default window reads (the kernel writes 4096 + n, the PROM 3073 and 3074); cursor colours' place; VC1 display-ID table updates for a window at run time; how clip IDs are written | boot word `0x82000000` only | grade each field, with the retrace handler's swap writes |
| GR2-6 | The GL stream per context: the `MakeCurrent` token set, state tokens by GL state, begin, vertex and end shapes, display-list forms, clear, swap, finish, read-back, the texture path (slots 41 to 45), and which GL features the board lacks, graded; for the IP22 core too | token offsets known, layouts partly | per-GL-state sequences, so an ICD can emit and a test can check them (extends G7) |
| GR2-7 | The context switch contract: tokens 481 to 484 and 496, the render-node index and the context type and size classes, the state-buffer sizes at `+0xc0c` and `+0xc10`, and the per-window setup tokens 480, 485 and 486 | sequence established; semantics inferred | decode, or say it cannot be |
| GR2-8 | FIFO rules a driver must obey: what a store to a full FIFO does (stall or overflow), the `fifo_full` compare, and whether a store to a slot without an HQ2 word is harmless | depth and count established; the rest inferred or unknown | whatever the schematics or microcode settle |
| GR2-9 | Byte lanes of the narrow ports from a little-endian CPU, from the VB-3 and GR-4 schematic port sheets | unknown (host contract 12); the code tries byte and half-word accesses at +3 and +2 first, as the contract advises, then three word-store rules, and settles on what round-trips at run time | read the schematics for the lane decode |
| GR2-10 | The token catalogue as generated data: slot, operand count per release, whether an HQ2 word exists, in `generated/rust` | a page, not generated | extend G6 with a slot table |

## 12. Open decisions for the owner

- Whether reading the machine's own PROM at run time, rather than the user's media at disk preparation, is inside the never-ship-SGI-data rule (D-0034) for the console pair. Route A works either way; the PROM route removes one disk-preparation step.
- Whether Express ships with single-buffered hardware formats and the CPU path for double buffering until display IDs are decoded (8.1), or waits for them.
- Names of the shared pieces in section 10.2.

## 13. Test plan

Check names follow [D-0037](../decisions/D-0037-graphics-driver-names.md): `<machine>-gdi-scene`, `<machine>-gl-scene`, with the machine as the bench's name. `indigo2-desktop` and `indigo2-prom-desktop` already exist in `tools/bootcheck/checks` and run the Newport board, so the Express checks below need names that do not collide with them. None exists.

**Host tests, no kits** (`tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p gr2 -p gr2-defs`):

- Probe decode: the per-variant table of gr2 host contract section 4 in, board record out, for revision 2 and for 4 and up, with monitor code 6 refused.
- Image checker: the magic, every record checksum, the terminator, a hash; rejects a flipped bit in each part. Run against a synthetic image built by the test, never SGI's.
- Loader: the recording backend sees exactly the stores and reads of section 3.2, in order, with the count of section 5.1 pinned, and a deliberate read-back mismatch fails the load.
- Bring-up: the sequence of section 5.1 against a recorded known sequence, for both revision classes.
- Lane probe: each lane rule and a stuck register, as Newport's mode set is tested.
- Token encoders: one test per token against the operand lists of the pipeline page, and the y of `RECTCOPY`.
- Flow control: a model FIFO that drains at a set rate; the replay never exceeds 63, never splits a record, and gives up in bounded time.
- Stream: round trip, validator rejects each class of bad record, per-clip-rectangle replay stores the scissor first.
- Push: for random mirrors, the runs the push emits rebuild the mirror exactly.

**Boot checks** on iris's Indigo2 (`tools/bootcheck/checks`, added with the work they check):

| Check | Asserts |
|---|---|
| `indigo2-desktop` | NT reaches the logon dialog and the desktop with `gr2.sys` and `gr2.dll`; crops hash to recorded values |
| `indigo2-gdi-scene` | `gdiscene.exe`'s scene area hashes as the all-punting build's does; store counts per part reported, the punt baseline and each accelerated step lower |
| `indigo2-gl-scene` | `glscene.exe` reports our `GL_RENDERER`; the read-back hash equals the host test's for the CPU path; the hardware path's counters show stream records per frame |
| `indigo2-stop` | the HAL's banner and a STOP 0x7B screen hash equal the boot-time one, idle and mid-repaint |

An Indy XZ twin is added only if iris takes the option board in an Indy (unknown). No `indigo-*` checks exist until a HAL and a model for the Indigo do.

What a pass means: the driver and iris's model agree. It does not show the board accepts the stream, and a disagreement is filed against the model with the driver's stream ([graphics 7](graphics.md#7-shared-knowledge-with-the-iris-and-qemu-engines)). Whether iris executes the loaded microcode or implements the tokens directly, and which tokens it implements, is not known here; each step first records the token set it needs and checks iris accepts it.

## 14. Order of work

Steps carry the graphics page's step 10. Each ends with a measurable proof.

| # | Step | Needs | Proof |
|---|---|---|---|
| 0 | Bench: windy's IP22 path to a desktop on iris with a GR2 option | outside this page | `indigo2-desktop` on the all-punting `framebuf.dll` over a shadow miniport, if iris takes it |
| 1 | `crates/gr2-defs` and `crates/gr2` skeleton: probe, image checker, loaders, bring-up, recording tests. Built | G6; GR2-2 for revision 4 | the host tests above |
| 2 | Blob hand-over (route A) in the ARC stage and disk preparation; the text head and `Head::reset` | GR2-1, GR2-2, owner question 1 | `indigo2-stop`-style banner hash at boot |
| 3 | `gr2.sys` and the all-punting `gr2.dll`: mirror push as runs, palette. Both are built; `indigo2-express-gl-scene` ran them, and the desktop and drawing checks have no recorded pass | step 2 | `indigo2-desktop`, `indigo2-gdi-scene`; store count of the baseline |
| 4 | D1 hardware: fills, glyph runs, rectangle copy, points, lines on the console set | step 3 | same hash; at most 6 stores per 64x64 fill, against the step 3 baseline's count for the same fills; per-part counts |
| 5 | STOP over the desktop | step 4 | `indigo2-stop` idle and mid-repaint |
| 6 | The CPU-rasteriser ICD through `gr2.dll`: `gr2gl.dll`, escapes, the format list. `gr2gl.dll` passed `indigo2-express-gl-scene` on 2026-12-18 | steps 3 and shared piece 7 | `indigo2-gl-scene`, hash equal to the host's |
| 7 | D2: full pair, Full state, X-token 2D, image draw or pixel DMA, hardware cursor | GR2-3, GR2-4, GR2-5 | same hash; the push's stores fall from runs to the image token's count; the pointer is in the board |
| 8 | Stream, validator and replay with state, clear and finish tokens only | GR2-6, GR2-8, shared pieces 2 and 3 | the stream round trip; a cleared window reads back |
| 9 | Hardware primitives: lines and triangles with Z, flat and shaded, one context, one clip rectangle | GR2-6, shared piece 1 | exact-coverage primitives hash equal to Microsoft's software GL if iris's model follows GL's coverage rules, else recorded as a model result; stream records per frame |
| 10 | Several clip rectangles, lighting, display lists, the context switch by re-emission | GR2-6, shared piece 4 | scene hash with a second window overlapping; switch count |
| 11 | Double-buffered windows by display ID, 24-bit desktop | GR2-5 | swap check; depth switch check |
| 12 | Optimisation of the CPU rasteriser and the replay's cost | measurement | store and time per frame; `gl-core` benchmarks |

Steps 1 and 2 can run beside the other families. Step 6 is the same work as Newport's step 7 and shares its code. Steps 8 to 11 are the ones that make the board do the work; they follow GR2-6 and none of them may be replaced by CPU drawing and called done.
