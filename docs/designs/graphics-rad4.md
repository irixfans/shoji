# Graphics under NT 4.0: the PsiTech RAD4 driver design

Status: design, with the head's chip code written. `rad4.sys` under stock `framebuf.dll` is built and reaches the desktop on QEMU's Origin 200 and Origin 2000 ([origint notebook](../notebooks/origint.md)). `crates/rad4`'s `gdi` module (the CPU push, a punt-everything reference mode, BAR2 load and store counters and the STOP rule) is host-tested. The display DLL is `rad4disp.dll` (`drivers/rad4disp-dll`). There is no OpenGL driver of ours and none is planned: OpenGL on the RAD4 is NT's own software OpenGL (section 6.2).

The [amendment to D-0033](../decisions/D-0033-own-display-dll-per-head.md#amendment-2026-11-29-the-rad4-is-in-the-runs-definition-of-done) moves the RAD4 off `framebuf.dll` onto our own display DLL, and keeps stock `framebuf.dll` as the reference build. This page records what the board is, what a 2D DLL or an OpenGL driver could use on it, what each would cost, and the order to try things in. It is the detail behind the [RAD4 row](graphics.md#47-rad4-pci-stand-in-seventh) of the shared design.

## 1. Answer first

| Question | Answer | Rating |
|---|---|---|
| What is the board's drawing engine? | None identified. The board is a frame buffer, an IBM RGB561-compatible RAMDAC, timing memories, a plane mask and a PLX 9060-compatible bus interface. PsiTech's X server draws with CPU stores. | observed (software read). Whether another chip draws is unknown: no photograph, schematic or parts list exists |
| What can the hardware do beyond stores? | Two things. The RAMDAC has a 64 by 64 hardware cursor. The PLX part has a DMA channel that moves host memory to board memory and back. PsiTech's driver uses it for rectangle writes, fills and copies. | established (PLX and IBM data sheets), observed (the driver's use) |
| Does it need microcode or a firmware load? | No. The driver loads nothing into the board. The expansion ROM holds console code for PsiTech's own PROM, which our firmware stage replaces by programming the board itself. | observed |
| Is a 2D DLL worth building? | Not an accelerated one: there is no engine to hook. A mirror DLL on `gdi-core` deserves one measured experiment. It removes every read of the card, and `framebuf.dll` reads the card for copies and raster operations. The gain is an inference and cannot be timed here. It is counted as bus accesses per scene on QEMU. | inferred |
| Is hardware OpenGL possible? | No. The board has no geometry, raster or command-stream hardware. | observed, with the unknown above |
| Is software OpenGL through our ICD worth it? | No ICD of ours. OpenGL on the RAD4 is NT's own software OpenGL (`opengl32.dll` with the stock generic implementation), which draws through the display DLL's bitmap path with no ICD. A `rad4gl.dll` would be `gl-core` with a name and a swap, and the board has no engine for it to drive. [D-0036](../decisions/D-0036-full-opengl-icd-on-every-head.md)'s exclusion of the RAD4 stands. | approximation (software rendering, not hardware GL) |
| What is cheap and certain? | A hardware pointer in `rad4.sys` with no DLL, if `framebuf.dll` uses the miniport's pointer requests. That check comes first and has not been run. | established for the cursor registers, unknown for `framebuf.dll`'s use |

DMA is not a drop-in. Its registers sit behind the board's 8 MiB expansion ROM window, which nothing on the NT side places or maps. The miniport needs host memory whose physical address it knows. The HAL sets up no DMA for the Origin 2000's carrier. Section 4.3 lists each. None is research, and all three are work on our side.

## 2. Rules and sources

Ratings are the six of [graphics section 2](graphics.md#2-rules-and-sources). The psitech repository grades a reading of a shipped binary "established". Here that is observed. Nothing below is a hardware measurement, and every run named is on QEMU.

| Tag | Source and revision | Read |
|---|---|---|
| psitech | `psitech` `08a2a1e` | `devices/rad4/` (`README`, `registers`, `modes`, `xserver-decode`, `km-controller`), `software/rad4/kernel-driver.md`, `software/rad4/xserver-paths.md` (overlay and mask parts), `software/firmware/rad4-option-rom.md`, `model-needs.md`, `questions/open-questions.md` |
| cobalt | `cobalt` `ee393a3` (carries `630b409`, `4981b41`, `add9b42`) | `software/windows/nt-opengl-icd.md`, `opengl-escapes.md`, `nt-swap-tile-flip.md`: how SGI split its NT 4.0 OpenGL driver. Architecture only, as in [nt-opengl-icd-era](../research/nt-opengl-icd-era.md). Cobalt is an x86 board and shares nothing with this one |
| PLX, IBM | PLX *PCI 9060 Data Sheet* 1.2 and IBM *RGB561 Architecture* preliminary 1.1, held in the Library | through the psitech pages' citations. The PDFs were not reopened |
| ICD era | [nt-opengl-icd-era](../research/nt-opengl-icd-era.md), Microsoft's *OpenGL Installable Client Driver Reference Guide* 1.101 | the escapes, command buffers and the kernel half |
| unpublished notes | `docs/datasheets/psitech-rad4.md` and `docs/research/graphics/rad4-chipset-20260915.md` | the DMA, byte-lane and bus-interface statements. Binary-derived, not primary: where a claim here rests only on them it is marked |
| QEMU | `sgi-origami` `3681df864e5`: `psitech-rad4.rst`, `hw/display/psitech-rad4.c` | scope and trace events only. A test bench, never a source |
| shoji | `origin/main` `3f90790d` | [graphics](graphics.md), [big-iron-graphics](big-iron-graphics.md), D-0033 to D-0037, the [graphics notebook](../notebooks/graphics.md), [origint](origint-nt-platform.md) 4.7, 4.8 and 5.5, `crates/gdi-core`, `crates/gl-core`, `crates/rad4`, `crates/bridge`, `ip27/hal/src/dma.rs`, `drivers/rad4`, `drivers/crime`, `drivers/crime-dll`, `drivers/newport-dll` |

The newport, crime, gr2, gr4, odsy and kona repositories hold nothing about this board. The chipset note records that its author saw one line of restricted IRIX driver source in a search result, and nothing here comes from it. No IRIX source, leaked Windows source, WRK, decompiler tree or SGI binary was opened for this page.

## 3. The board

| Fact | Rating and source |
|---|---|
| PCI `12d1:0104` (RAD4, Origin 200) and `12d1:0105` (RAD4-KM, Origin 2000 carrier). One driver binds both. The KM adds a keyboard and mouse controller at BAR2 `+0xe00000`, which `rad4.sys` does not drive | established (owner's guide, psitech `devices/rad4/README.md`) |
| BAR0 is 128 bytes of PLX registers. BAR2 is 16 MiB, with the frame buffer in the bottom 8 MiB and board registers from `+0x800000`. The 8 MiB expansion ROM resource aliases the DMA registers: mode at `+0x100`, descriptor pointer at `+0x110`, command and status at `+0x128` | offsets established (PLX). Sizes inferred: the shipped serial EEPROM image declares them and no card has been dumped |
| A pixel is 32 bits: colour in 23:0, overlay in 27:24, window type in 31:28. The row stride is four times the width in every mode | colour observed (the server's visual masks), the top byte's wiring inferred (psitech open questions 5 and 6) |
| 13 modes, all 32 bits, from 640x480 to 2048x1000 and 1920x1080. Mode 0 is 1280x1024 at 60 Hz, which our stage programs. The PLL bytes give each mode's clock from a 33 MHz reference; mode 9's 64.23 MHz is between two PLL ranges and the miniport does not list it (the data sheet gives no VCO window or lock behaviour, the driver waits for no lock and no start-up path selects the mode: psitech 22e2de0) | observed (psitech `modes.md`, [`crates/rad4`](../../crates/rad4)); reference inferred; lock unknown |
| Timing is three horizontal banks and one vertical bank, written in a fixed order bracketed by board control bit 5 | order observed. Bank depths and the bits' electrical meaning unknown |
| RAMDAC: a 64 by 64 two-bit cursor (enable, hot spot, signed 16-bit position, pixel map at index `0x2000`, colours at `0x0a11`), three 256-entry 10-bit gamma tables, window attribute tables that name 8, 12, 16 or 24 bits a pixel, and a 4-bit overlay | established for the part, observed for the driver's writes, inferred for the board's wiring |
| Plane mask at BAR2 `+0xd00000`. A store merges as `(old & ~mask) \| (value & mask)`. Which mask bit reaches which plane | arithmetic inferred (the generic convention), mapping unknown |
| DMA channel 0: chaining mode, 16-byte descriptors (PCI address, local address, 23-bit byte count, next pointer with end, interrupt and direction bits). PsiTech's driver builds them in board memory from `0x7ffff0` downward, one per scanline, and starts the channel with `3` | established (PLX Tables 47, 50, 51 and 57), observed (the driver) |
| PsiTech's fill uses DMA only for a rectangle at least 7 pixels wide and over 32 pixels, replicating one row in a host buffer. Its copy request is DMA only and does nothing when DMA is off | observed. Whether a copy goes board to host to board is inferred, because that routine was not read in full (psitech `kernel-driver.md`, Limits) |
| Frame event: board control bit 1 asks for an interrupt at the next frame, bit 5 reports it | inferred. Physical effect unknown |
| No double buffering, stereo or genlock | established (owner's guide, known problems of release 1.3) |
| A drawing accelerator. The chips behind the frame buffer and timing. Reset values | unknown. No photograph, schematic, parts list or configuration dump exists |

## 4. The miniport, `rad4.sys`

### 4.1 What it does today

Under stock `videoprt.sys`. Source: [`drivers/rad4`](../../drivers/rad4), with the register sequences in [`crates/rad4`](../../crates/rad4) tested on the host.

| Job | Today |
|---|---|
| Find the board | Scan the bus for either device id, request BAR0 and BAR2 through `VideoPortGetAccessRanges` with the id found, map both. The HAL reaches BAR2 through a Hub big window and the odd page of its wired pair ([origint 4.8](origint-nt-platform.md)) |
| Power-on and microcode | Nothing to load. Our firmware stage runs `rad4::start` and leaves mode 0 on screen. The PsiTech PROM's route (expansion ROM console code, mailbox, 93C46 record) is not used, so the miniport reads no mailbox or EEPROM |
| Initialise | `HwInitialize` writes the bus region descriptor and the EEPROM control register's DMA read command, then the RAMDAC's general set-up |
| Modes | All 13, 32 bits, from one table. A mode set programs the PLL and the four timing banks, clears the visible buffer unless asked not to, and leaves the plane mask at `0x00ffffff` so stores spare the overlay and window byte |
| Memory | `MAP_VIDEO_MEMORY` maps the 8 MiB. `framebuf.dll` draws straight into the card, with no shadow and no refresher |
| Pointer | None. It answers the capability query with zeroes, so the pointer is software |
| Interrupts and DMA | None |
| Bug check | `HwResetHw` programs mode 0 again if another mode was set, and opens the mask |

### 4.2 Planned changes, in order

1. Hardware pointer. Handle the video port's pointer requests by writing the RGB561 cursor registers as PsiTech's driver does (psitech `kernel-driver.md`, requests 115 to 117, 122 and 123). Encode GDI's AND and XOR masks as the two-bit map: transparent, black, white. Decline a colour image, one over 64 by 64, and one that inverts the screen.

   Unverified: whether `framebuf.dll` asks the miniport for a pointer at all. Settle it from the shipped DLL's imports and strings and a run on the model. If it does not ask, the pointer belongs to the DLL of section 5.
2. DMA services, once section 4.3 is met: a private request that gives the DLL the mirror's address, starts a chain, and reports done.
3. The hand-back additions of section 7.

The miniport takes no interrupt. The HAL gives a card in the Origin 2000 carrier no interrupt resource (origint 4.8). Polling DMA done is also what PsiTech's driver does after an abort. Nothing needs the frame event, whose meaning is unknown.

### 4.3 What DMA needs from the platform

| Need | State | Work |
|---|---|---|
| The DMA registers reachable. PsiTech's driver sets bit 0 of the ROM base register and maps the 8 MiB resource. Only offsets `0x100` to `0x128` matter | The HAL's slot assignment (`assign_slot` in `crates/bridge`) sizes and places BAR0 to BAR5 only and never writes the ROM base at configuration offset `0x30` (read from the code, not run). A 1 MiB device window should reach the three registers without a second wired page (inferred) | place the ROM base. The miniport asks for a short range. Try it on QEMU |
| Host memory with a known physical address below the direct map's 2 GiB, so the card sees PCI `0x8000_0000` plus the offset | `videoprt` has no allocator ([windo2 review](../research/review-windo2-nt-platform.md)). `crime.sys` already imports `MmAllocateContiguousMemory`, `MmGetPhysicalAddress` and `KeFlushIoBuffers` under its image check ([`drivers/crime/build.sh`](../../drivers/crime/build.sh)). `ip27/hal/src/dma.rs` has the logical-address arithmetic | extend `rad4.sys`'s image check the same way. Take the bus address from `HalGetAdapter` and `IoMapTransfer` where possible |
| The slot's Bridge Device register armed for DMA, and the direct map | The HAL serves drivers that ask for a DMA adapter, as the ISP and IOC3 drivers do. `rad4.sys` asks for none, and what that leaves in the slot's register is unknown. On the carrier the HAL sets up neither direct map nor DMA (origint 4.8) | HAL work for the carrier. On the Origin 200, read the HAL and test |
| Coherence | The Origin is cache coherent (software expectation, origint 4.7). Stale lines after DMA are unknown on hardware and cannot show on QEMU | state the unknown in the check's notes |
| Byte order from a little-endian host | On a big-endian host, a DMA of a word holding V and a CPU store of V both arrive as dword V (unpublished datasheet notes, from a run on QEMU's Bridge with the slot swap bits clear: the model, not a card). Our HAL clears the swap bits, so DMA is a byte stream and a little-endian V should read as V on the card (approximation, [origint 4.7](origint-nt-platform.md)) | the first DMA test pushes a non-palindromic pixel and reads it back through BAR2 |

PsiTech's driver also changes two bits of the bus region descriptor (BAR0 `+0x18`) around a transfer: bit 22 cleared and bit 19 set at the start, both restored at the end (observed). That the board takes a second timing variant during a transfer is inferred from the data sheet. Copy the order, and restore the bits in `HwResetHw`.

## 5. The display DLL

In the run's definition of done since the D-0033 amendment. The chip code exists and the DLL crate does not. The names are the owner's to confirm: `rad4.dll`, and `rad4-punt.dll` as the reference build whose `gdi` head never stores to the board (`Path::Punt`), so the scene's hash comes from the mirror alone.

### 5.1 What reuses what exists

| Piece | Reuse |
|---|---|
| Mirror, dirty rectangles, punt paths, `Counted`, the `Drv*` glue | [`gdi-core`](../../crates/gdi-core) unchanged. A head implements `Chip`: `push`, and optionally `fill`, `copy`, `glyphs`, `set_pointer` |
| Head code | `crates/rad4`'s `gdi` module, as `newport::gdi` and `crime::gdi` are, over the mode table, RAMDAC and timing sequences already there. It counts BAR2 loads and stores separately and does the STOP rule of section 7: the boot mode's registers written again if another mode was set, the plane mask opened, no board reset |
| Frame buffer pointer | `MAP_VIDEO_MEMORY` gives the DLL a pointer to BAR2, as `framebuf.dll` has |
| Test scene | [`gdiscene.exe`](../../drivers/gdiscene) unchanged, at 32 bits |
| Pointer conversion | `gdi-core`'s `Pointer` (AND and XOR rows). The two-bit encoder is written once in `crates/rad4` and used by both pointer routes |

### 5.2 Which calls reach hardware

Only the pointer, and DMA for the push. The board has no fill, copy or glyph path of its own, so every drawing call is drawn on the mirror and the touched rectangle is pushed. This is the all-punting head of [graphics section 3.2](graphics.md#32-the-mirror-model-and-the-calls-hooked) with one cheaper push.

| Call | Path |
|---|---|
| `DrvBitBlt`, `DrvCopyBits`, `DrvPaint`, `DrvStrokePath`, `DrvFillPath`, `DrvTextOut` | draw on the mirror, push the rectangle. `fill`, `copy` and `glyphs` return false |
| Solid fill | the same push. The mirror holds the filled pixels, and a DMA push sends them one descriptor a row, as PsiTech's DMA fill does, so no separate fill path is needed |
| Screen copy | copy on the mirror, push the destination. PsiTech's copy bounces through host memory (inferred), so this is no worse |
| `DrvSetPointerShape`, `DrvMovePointer` | RGB561 cursor (section 4.2) |
| `DrvSynchronize`, `DrvAssertMode` | wait for DMA idle first |

### 5.3 The push, in two forms

The CPU push writes the mirror rectangle to BAR2 with 32-bit stores, and the plane mask protects the top byte. It is `framebuf.dll`'s stores with none of its reads, and it needs no new hardware fact. It comes first.

The DMA push needs the mirror in contiguous, non-paged host memory. The miniport allocates it and the DLL builds its bitmap over it (`enable_surface` passes a null `pvBits` to `EngCreateBitmap` today). GDI can leave the unused top byte of a 32-bit pixel non-zero, and whether the plane mask gates DMA data is inferred only. So before a push the DLL clears the top byte of the dirty rows in place. That should be harmless to GDI, and the scene's hash check would show it if not. A rectangle is one descriptor per row, or one in all when it spans the full width, because the mirror's pitch equals the board's. Stores to BAR2, by arithmetic from the descriptor format and inferred until counted:

| Rectangle | CPU push | DMA push |
|---|---|---|
| 64 by 64 | 4,096 | 64 descriptors of 4 stores, plus under ten register accesses: about 270 |
| Full-width band of any height | width times height | one descriptor: about 14 |

A descriptor costs four stores, so a row must be wider than four pixels to win, and a chain pays a fixed cost to start, poll and restore. PsiTech uses DMA from 7 pixels.

The descriptor area shares board memory with the top of the frame buffer. Mode 0 leaves about 3 MiB. 1920 by 1080 leaves about 94 KB, room for roughly 5,900 descriptors (arithmetic from PsiTech's layout), so a chain that would overflow is pushed in parts.

The costs are the contiguous allocation (about 8 MB at the largest mode, which can fail late in a boot) and the clearing pass. If the allocation fails the DLL falls back to the CPU push over the engine's own bitmap. Elapsed time cannot be judged here. The check counts bus accesses and records time without passing on it, as [graphics section 8](graphics.md#8-order-of-work-and-proofs) does.

### 5.4 New shared pieces this needs

- A mirror supplied by the miniport: virtual address, physical addresses and a flush hook. The O2's engine push is blocked on the same thing ([notebook, O2 "Not done"](../notebooks/graphics.md#2026-11-27-the-o2)), and the big-iron boards' DMA pushes will want it. One provider in `gdi-core` and a private request every miniport answers would serve them all. Its name is the owner's.
- A way for a head to see all of a call's rectangles before writing any, so a DMA head builds one chain. `Platform::flush` hands over one rectangle at a time.
- A completion fence on `Chip`, called by `DrvSynchronize`, `DrvAssertMode` and the escape handlers.

## 6. OpenGL

### 6.1 What the hardware does against the CPU

Everything is the CPU. PsiTech's driver has no request that draws anything but rectangles, so a hardware ICD has nothing to drive (observed). What GL the board ran under IRIX was software (inferred).

| Aspect | RAD4 |
|---|---|
| Command stream | none for drawing. The DMA chain only moves pixels |
| Context switch | no per-context hardware state. Contexts share the plane mask, the window attribute entries and the gamma tables, and none changes per context. SGI's NT driver needed a scheduler and an engine-saved context because its engine fetches packets from memory (cobalt `nt-opengl-icd.md`, software expectation). This board has no such engine |
| Swap | the board is single buffered, so a swap copies the rendered window into the screen. That is the Newport ICD's frame upload exactly: `DrvSwapBuffers` converts into the mirror and pushes the window's rectangle. `glesc` already converts by bit masks, which a 32-bit XRGB screen needs |
| Kernel half | the DLL's `OPENGL_CMD` handler and swap hook, as on Newport, with no new escape. The frame crosses in 8 KiB escapes today. A mirror shared with user mode (host memory, so allowed by [D-0007](../decisions/D-0007-ip27-hal-patches-nothing.md)) would remove the copy and is a later improvement |
| Pixel format | one: RGBA 8888 with 24 depth bits, double buffered in the ICD's own memory and shown by the swap, as on Newport |

### 6.2 No ICD of ours

The RAD4's OpenGL is NT's own software OpenGL: `opengl32.dll` falls back to Microsoft's generic implementation, which renders into a bitmap and reaches the screen through the display DLL's `DrvCopyBits`. There is no board engine to drive, so an ICD of ours would only be `gl-core` with a name and a swap, as `newptgl.dll` is on Newport. That earns nothing the generic implementation does not already give, and the optimised rasteriser that could change this is not built. No `rad4gl.dll` is built or installed, and the status page's OpenGL text says "NT's software OpenGL".

The measurement the earlier plan wanted (our rasteriser against Microsoft's) can still be made on this board, where the CPU rasteriser would be the whole driver, if `gl-core`'s rasteriser is ever optimised enough to judge. It would reopen the question and would be a new decision.

The RGB561's overlay could back GL layer planes through `DrvDescribeLayerPlane`. The overlay bits' wiring is unknown, so that stays out.

## 7. STOP screens and hand-back

The mechanism is [graphics section 6](graphics.md#6-hand-off-and-stop-screens): the HAL calls `HwResetHw`, then draws with its own RAD4 head by CPU stores. Today's `HwResetHw` is enough for `framebuf.dll`. Each step adds what it introduces.

| Step | What `HwResetHw` must also do | Why |
|---|---|---|
| Hardware pointer | write the cursor control register to its disabled value (PsiTech's driver writes 0) | the cursor would sit over the STOP text |
| DMA push | clear enable, write abort, poll done up to about 200 times at 2 µs, clear the command register, restore BAR0 `+0x18` to `0xf84303c3`, and open the plane mask. This is PsiTech's order (observed) | a chain still running writes board memory under the HAL's text |

A CPU store is one command, and a DMA chain is the only command that can be in flight, so this board needs only a "chain running" flag, not the open-command tracking of the big-iron boards. If the shared STOP block proposed in [graphics-mgras](graphics-mgras.md) section 10 is built, the flag is its head-specific tail and the RAD4 needs no block of its own. `DrvAssertMode(FALSE)` waits for DMA idle and keeps the mirror. `DrvAssertMode(TRUE)` pushes the whole mirror. The check runs twice: idle, and for the DMA push with a bug check forced mid-chain.

## 8. Facts needed and their status

| # | Fact | Status | Needed for | Route |
|---|---|---|---|---|
| F1 | Whether `framebuf.dll` uses the miniport's pointer requests | unverified | pointer | shoji: the shipped DLL's imports and strings, then a run on the model |
| F2 | `framebuf.dll`'s loads and stores to BAR2 per scene | not measured: nothing in the guest counts them | every decision | **Q1, QEMU stream:** a per-run counter of BAR2 loads and stores on the `psitech-rad4` model. Its trace events cover frame updates, cursor position and DMA only |
| F3 | Whether the plane mask gates DMA data | inferred | skipping the top-byte clearing pass | hardware only. The design avoids it |
| F4 | DMA byte order from a little-endian host | approximation | DMA push | the first DMA test, on the model |
| F5 | The ROM base reachable through a device window and placed by our stage | inferred | DMA registers | stage change, try on QEMU |
| F6 | The slot's Bridge set-up for a device that asks for no DMA adapter | unknown | DMA on the Origin 200 | read the HAL, then a check on QEMU's Bridge |
| F7 | Direct map and DMA for bus 1 | not set up (origint 4.8) | DMA on the Origin 2000 | HAL work |
| F8 | Timing bank depths, option-field effects, the board's real frame rate | unknown, hardware only | nothing planned | psitech open questions 3, 4, 9 |
| F9 | Pixel and window-ID wiring | unknown, hardware only | any depth but 32, GL layer planes | psitech open questions 5, 6 |
| F10 | Whether the board carries any drawing chip | unknown | reopening the engine question | the graphics reverse-engineering notes, G-R2 below |

Requests to the graphics reverse-engineering notes (numbered apart from the shared G1 to G7 of [graphics section 10](graphics.md#10-unknowns-and-requests)):

- **G-R1, psitech: read the rectangle DMA fill and copy routines in full.** `kernel-driver.md` says they were read only as far as they share code with the move routine. Settle whether a copy is board to host to board or another sequence, how a fill's source row is addressed, and what the copy does with the plane mask. Answers section 3's inferred copy path.
- **G-R2, psitech: search again for any chip name.** Owner's guide scans, PsiTech's retained product pages and period reviews, for a controller or accelerator part. Record the bounded negative if none turns up.
- **G-R3, psitech: the cursor's position origin.** Whether the RGB561 position registers take the hot-spot-corrected screen position as PsiTech's driver passes it, and what a negative position does, from the data sheet's cursor pages. The pointer step writes these registers.

None blocks steps 0 to 3 of section 10. F6 and F7 belong to the HAL, not to the RE repositories.

## 9. Tests

The existing checks stay green after every step: `origin200-desktop`, `origin2000-desktop` and `origin2000-mp2-desktop`. They use `framebuf.dll` or the DLL, whichever is installed.

Proposed checks, named by [D-0037](../decisions/D-0037-graphics-driver-names.md)'s pattern (the owner confirms names):

| Check | Machine | Passes when |
|---|---|---|
| `origin200-gdi-scene` | QEMU Origin 200, RAD4 in slot 5 | `gdiscene.exe`'s screen hash at 32 bits equals `framebuf.dll`'s on the same machine. BAR2 loads from the DLL's counter are 0. Stores are no more than `framebuf.dll`'s (the number needs F2) |
| `origin2000-gdi-scene` | QEMU Origin 2000, RAD4-KM in the carrier | the same, on bus 1 |
| `origin200-gl-scene` | QEMU Origin 200 | `glscene.exe` reports our `GL_RENDERER` and the read-back frame's hash equals `gl-core`'s host test, as `indy-gl-scene` does |
| `origin200-gdi-stop` | QEMU Origin 200 | the STOP text crop equals the boot-time STOP's, idle, and for the DMA push mid-chain |

Name clash: [graphics section 8](graphics.md#8-order-of-work-and-proofs) step 11 already uses `origin2000-gdi-scene` for IMPACT's board on that machine. `origin2000-gdi-scene` here would be the RAD4-KM, the Origin 2000's own display. Two heads cannot share a check name, so one needs a head in its name. Naming goes to the owner.

Host tests, no kits: `crates/rad4` builds a descriptor chain and checks its words against section 3 (first descriptor at `0x7ffff0`, next-pointer words `0x6` and `0xe`, 23-bit counts, a chain that would overflow the descriptor area split in two). The cursor encoder maps GDI's masks to the two-bit map. `gdi-core`'s recording backend checks one chain per call. A test checks the top-byte clearing pass, the bounded abort poll and the restore of the region descriptor.

The metric is bus accesses per scene part, from the DLL's own counter. QEMU completes DMA at host speed (unpublished datasheet notes), so a DMA check shows access counts and correctness and says nothing about speed.

## 10. Order of work

| # | Step | Proof |
|---|---|---|
| 0 | No driver code. Q1 (the model's counter) and F1. Run `gdiscene.exe` under `framebuf.dll` on the Origin 200 and record loads and stores per part | the baseline in the notebook. The owner decides whether to go on |
| 1 | Hardware pointer in `rad4.sys`, if F1 says `framebuf.dll` uses it | `origin200-desktop` green. The pointer crop at two places, as the Indy check does. The model's `rad4_cursor_position` event shows the registers written |
| 2 | `rad4.dll` on `gdi-core` with the CPU push, and `rad4-punt.dll`. `rad4disp.dll` (`drivers/rad4disp-dll`) is built over the chip code (`crates/rad4`'s `gdi`). `origin200-gdi-scene` passed on 2026-12-18 (scene hash `8e53945b`) and `origin2000-rad4-gdi-scene` the same day | `origin200-gdi-scene`: hash equal to `framebuf.dll`'s, BAR2 loads 0, stores against step 0. `origin2000-gdi-scene` on the carrier |
| 3 | STOP over the desktop. `origin200-stop` passed on 2026-12-18; `origin2000-rad4-stop` is written and not run | `origin200-gdi-stop`, idle |
| 4 | Platform for DMA (F5 to F7), then the DMA push | same hash, stores against step 2, the first-pixel byte test, `origin200-gdi-stop` mid-chain |
| 5 | Dropped: no `rad4gl.dll`. OpenGL is NT's software OpenGL ([section 6.2](#62-no-icd-of-ours)). `origin200-gl-scene` can still run against it as a baseline | none |

Step 0 lands before any code, because every later step rests on an inference no one has measured. If the baseline shows `framebuf.dll` makes no loads in the scene, step 2 loses its case for that scene and the decision drops to the pointer. The scene may under-represent a real desktop, which limits the check and is no reason to skip it.

Out of scope: modes other than the 13 ([D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md) allows only modes with a cited source, and the model recognises only the driver's own timing sequences), depths other than 32 bits, the RAD4-KM's keyboard and mouse controller, double buffering and the overlay.

## 11. Shared pieces

Reused today: `gdi-core`, `Counted`, `gdiscene.exe`, `glscene.exe`, and the head and miniport layout of Newport and the O2.

Added here for others to use:

| Piece | Used by |
|---|---|
| A miniport-supplied mirror: contiguous host memory, physical addresses, flush | the O2's engine push, IMPACT's page-list DMA ([graphics-mgras](graphics-mgras.md)), VPro's descriptor DMA, InfiniteReality's DMA above its threshold |
| A batched dirty list and a completion fence on `Chip` | every head whose push is a queued transfer |

Used from the IMPACT design rather than added: the shared STOP block, and the bounded polled writer for the DMA done wait. Not needed: the hardware-ICD kernel half and the fine-grained `gl-core` back end, since the RAD4 has no hardware ICD. The DMA address comes from the HAL's existing adapter calls (a PCI device), not from the widget service IMPACT proposes.

Not shared: the PLX 9060 chain builder and the RGB561 cursor encoder stay in `crates/rad4` until a second board uses the same part. The RAD4 is also the one head with no board drawing path, which is why it has no OpenGL driver of ours.
