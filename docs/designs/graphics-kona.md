# InfiniteReality (KONA) under NT 4.0: miniport, display DLL, OpenGL ICD and the hand-back to the HAL

Status: design, with the first part of the chip crate built. It fills in [graphics section 4.6](graphics.md#46-infinitereality-kona-sixth) and steps 11 to 13 of its order of work for the one board family whose host side is a token stream into a firmware-run pipe, not a frame buffer, a PIO engine or a FIFO of fixed-size commands. `crates/kona` has the lane probe, XG attach, map RAM test, the command writer with the cut-command pad, the image-write push and solid fills (steps B, D by FIFO and the fill half of E). Its tests run on the host against a scripted pipe only ([crate README](../../crates/kona/README.md)). `crates/kona-defs` pins kona's generated `hip`, `fm`, `xmap`, `voc`, `dac`, `dacidx`, `dispreq`, `query`, `token`, `words`, `xg` and `ucode` ([notebook](../notebooks/graphics.md#2026-11-29-pinned-register-definitions-for-impact-odyssey-and-infinitereality)). Since 2026-12-04 NT boots on QEMU's Onyx2 rack, on a VGA stand-in (`onyx2-desktop`) and on the pipe itself (`onyx2-kona-desktop`: `kona.sys` and `kona.dll` draw a logon screen and desktop at 1280 x 1024 x 32 through the command FIFO), against the QEMU model only and with no firmware loaded and no start-up sequence sent ([notebook](../notebooks/graphics.md#2026-12-04-nt-reaches-its-desktop-on-an-infinitereality-pipe-in-qemus-onyx2)). The firmware load and the HAL's textport head are not built, and `hal-display` has no InfiniteReality head. Built since 2026-12-10, host-tested and not run on a guest: `konagl.dll`, whose `CREATE`, `SUBMIT` and `DELETE` escapes `kona.dll` now answers; the install step that copies the four firmware files from the user's IRIX media; the stage's board-kind line in the display node; and the Hub request-buffer entry's formula. The pinned memory, the swap path and the buffer-configuration words stay refused as unknown. The shared crates it builds on exist ([`gdi-core`](../../crates/gdi-core/README.md) and [`gl-core`](../../crates/gl-core/README.md), proven on Newport). The facts about the board are [big-iron-graphics section 6](big-iron-graphics.md#6-infinitereality-kona), now much extended by the `kona` repository, and this page uses the newer pages where they differ. Ratings are the six of [graphics section 2](graphics.md#2-rules-and-sources): **established**, **observed**, **software expectation**, **inferred**, **approximation**, **unknown**. The kona repository calls a fact it read in a shipped binary "established". Here that is **observed**, as graphics section 2 says, and **established** is kept for published documents.

## 1. Answer first

| Question | Answer |
|---|---|
| Products | Onyx2 InfiniteReality (IR2, IR2E) on the IP27 HAL first. Onyx 350 (IR4) and Onyx 3000 (IR3, IR4) run the same host contract behind the IP35 HAL, which does not yet run an Onyx 350 ([ip35-family](ip35-family.md)); they wait for it and for IR3 and IR4 facts (section 3.2) |
| Images | `kona.sys` (miniport), `kona.dll` (display DLL), `konagl.dll` (ICD), from [D-0037](../decisions/D-0037-graphics-driver-names.md); chip code in a new `crates/kona`, register definitions in a pinned `crates/kona-defs` ([D-0035](../decisions/D-0035-register-definitions-are-generated.md)) |
| Who draws | The pipe, for everything. The mirror model of [graphics section 3.2](graphics.md#32-the-mirror-model-and-the-calls-hooked) is kept, but a push is a hardware image write (`X_PIX_WRITE`, by DMA above 36 KB), a fill is `X_BOX`, a screen copy is `X_PIX_COPY`. The CPU does no pixel work on the board's behalf |
| OpenGL | The pipe does transform, lighting, clipping, rasterisation, texturing, depth, stencil, blending and pixel transfer: `libGLcore` is a call-to-token translator (505 entry points mapped to senders). So the ICD's back end replaces `gl-core`'s vertex pipeline and rasteriser wholesale, and the triangle routine is the wrong place to cut (section 7). The CPU rasteriser stays as a reference and a debug fallback |
| What SGI must supply | All four firmware files, from the user's own IRIX media; none is committed or shipped ([D-0015](../decisions/D-0015-graphics-scope.md)). Without them the board has only its text console. Video format files the same way |
| First proof | Text: the HAL's textport head (graphics step 13, already designed). Desktop: `onyx2-gdi-scene`, the scene's screen hash equal to the one the same DLL gives with every call punting to the image push, then fewer FIFO words |
| Biggest unknowns | The little-endian host lane rule into a widget with no bridge; the exact start-up packet sequence that puts the framebuffer in a desktop mode after our firmware load; how a window's hardware display id is painted; the interrupt route for video and swap completion; IR3 and IR4 differences |
| Shared pieces | Settled by [graphics-shared](graphics-shared.md); section 11.3 |

## 2. Rules and sources

Sources follow the driver-sources rule ([D-0016](../decisions/D-0016-driver-sources-ruling-24.md)): our reverse-engineering repositories first, then published documents. QEMU and iris are test benches, never a source of a hardware fact. Read for this page:

| Tag | Repository and commit | Read |
|---|---|---|
| kona | `kona` `c52b63b0` (main; the K1 to K4 and K11 to K16 rows were re-read there on 2026-12-05, and the other reads are at `8dd126a2`, an ancestor; the 2026-11-25 answers it supplied to big-iron were at `4e14bb94` and `0ed78ed`) | `platforms/ir/`: `architecture.md`, `non-irix-driver.md`, `command-cut-short.md`, `x-state-words.md`, `textport.md`, `swap-and-retrace-completion.md`, head of `ir2e-ir3-products.md`. `devices/xg/README.md` and `XG.h`; `devices/hip/README.md` (DMA, flow control); `devices/dg/README.md` (cursor, swap, the load-format request, combinations); `software/kernel/kernel.md` and `include/kona_kern.h` (private ioctls, commands the driver sends, context switch); `software/opengl/opengl.md` (X module grammar, display emission, buffer configuration); `software/opengl/gl-command-map.md`; head of `software/video/display-file-format.md`; `COVERAGE.md`; the module list of `generated/rust` |
| cobalt | `cobalt` `ee393a3` (contains the `630b409` the request named) | SGI's x86 Visual Workstation NT drivers: `software/windows/nt-opengl-icd.md` to the entry-point section, `opengl-escapes.md` (the escape table), head of `nt-display-driver-video.md`. Not read here: `nt-swap-tile-flip.md` and the Windows 2000 pages (the [era research](../research/nt-opengl-icd-era.md) summarises them) |
| era | [nt-opengl-icd-era](../research/nt-opengl-icd-era.md) and Microsoft's *OpenGL Installable Client Driver Reference Guide* 1.101 (published) | the ICD model; escapes; what the kernel half may do |
| shoji | `main` at `b3528c8d` | [graphics](graphics.md), [big-iron-graphics](big-iron-graphics.md), D-0033 to D-0037, [the graphics notebook](../notebooks/graphics.md), [origint](origint-nt-platform.md), [hal-boot-display](hal-boot-display.md), `crates/gdi-core`, `crates/gl-core`, `crates/newport`, `crates/crime`, `crates/hal-display`, `drivers/newport*`, `drivers/crime*` |
| Launcher | `docs/NOW.md` and the Onyx2 machine pages, for what QEMU's `sgi-kona` model offers | bench facts only |

The cobalt pages describe an x86 board with a different engine. They are used for architecture (the three-image split, the escape set, who validates what), as [graphics section 2](graphics.md#2-rules-and-sources) does; none of its packet formats or registers carry over. Nothing a kona page grades was re-derived here: no binary was opened.

Not opened: IRIX source, the repositories' source and decompiler submodules, SGI binaries, leaked Windows source, the WRK. Exposure to disclose: several kona pages say they used the IRIX source tree for the Hub's Crosstalk address form and the interrupt-target rules (`devices/xg/README.md`, `platforms/ir/non-irix-driver.md` section 5). I read only the pages and restate them in my own words. One Library query (`InfiniteReality graphics system`) returned a restricted IRIX row among its twenty hits, which I did not open; no other query ran.

## 3. The hardware as a driver sees it

### 3.1 One pipe, three boards

Names GE, RM and DG are the software's; what each block does is mostly inferred from register prefixes, bus widths and the firmware's start-up writes (kona `platforms/ir/architecture.md` section 1 is the map and its table carries the grades). In outline:

```
host XIO port
   | Crosstown (Ktown) cable, 800 MB/s each way                 established, published
   v
GE board   XG (the XIO widget: window, map RAM)  <-> HIP (host interface: FIFO, token router, DMA, mailbox)
           ARM CPU (runs arm1.u)  ->  distributor (ged1b.u)  ->  geometry engines (ge11.u)  ->  BEF (raster-bus output)
RM boards  1, 2 or 4 per pipe: pixel generator, texture generator and memory, filters, image processors that own the framebuffer
DG board   video output controllers, XMAP chips (colour maps, cursor, display ids), DACs, option boards
```

What matters to the driver:

- **The host sees one device.** One XIO widget (part `0xc102`, manufacturer `0x2aa`) with a 16 MiB window: widget registers, a map RAM at `+0x100000`, the host-interface registers at `+0x800000`, the same registers behind flow control at `+0xc00000`, the command FIFO page at `+0xc10000` (observed, kona `devices/xg/README.md`). Everything below the widget is reached by tokens. No CPU-addressable pixels (inferred negative).
- **Multiple raster managers are invisible to the command stream.** A second, third or fourth RM adds fill rate, framebuffer and (with the texture boards) texture memory; the pixel-to-chip split is hardware (inferred, kona `devices/rm`). The driver sees them only in the 1912-byte configuration record: RM count, texture RAM code per slot, engine count, channel count, colour-map size (kona `software/kernel/kernel.md`; observed as a layout, with the words' meanings partly open). They bound the largest managed area and pixel depth (the firmware refuses a pixel size the RM count cannot hold: display request 8, `DoDGRqstSetupFrameBuffer`, observed as a check, unknown in detail) and the texture memory pools. So RM count is data the miniport reads and passes on, not a code path.
- **Several pipes are several widgets.** NT 4.0's shell has one display; extra pipes stay unattached by the display driver. A second pipe is a second `kona.sys` instance only if someone later wants hardware OpenGL on a window of it. Multi-pipe swap networks and DPLEX (display-port writes `0xe200` to `0xe500`) are out of scope (inferred scope; observed that the kernel runs them through ioctls 10019 to 10024 only).
- **Display channels.** A DG5-2 has two analog channels (8 with a VIO5H daughterboard). One stored combination decides which show what (dg.md); the NT desktop is the whole managed area, channel 0 a window onto it, and extra channels keep what the stored combination gave them. The module's own "formats change per channel" bit is 0 on every pipe (observed), so the only supported load is a whole combination.

### 3.2 Products, hosts and the Crosstown link

| Product | Host and window | Grade |
|---|---|---|
| Onyx2 deskside (IR2) | IP27, two nodes on the `4P1G5` midplane; the pipe at widget 8 (IO4), the BaseIO at widget F; no Ktown (its record reads "no NIC serial") | model page, `docs/machines/onyx2-deskside.md` (a model fact); Ktown absence established (published guides, kona `devices/xg`) |
| Onyx2 rack (IR2 or IR3 boards) | IP27 four-node module; BaseIO-G at widget 8 (IO1), the pipe's Xtown at IO3, widget F, behind a Ktown | the real rack capture in the model page; observed |
| Onyx 350 (IR4) | IP35; the pipe at widget 10, or a V12 at 12 | ip35-family, one capture each; observed |
| Onyx 3000 (IR3, IR4) | a G-brick's Ktown2 is cabled to an I-, X- or N-brick; the pipe is a widget (11 in the one `hinv` found) of that brick's XBridge, not the C-brick's | established (published guides); the widget number observed once |

The Crosstown board (Ktown, Ktown2 on the G-brick) converts XIO to a cable carrying 800 MB/s each way, 1.6 GB/s per pipe (established, published: the Origin and Onyx2 theory of operations, the Onyx 350 and 3000 guides). The driver sees it in two places only: its one-wire record in the pipe's serial chain (identity, no behaviour), and the XG's link counters (`XG_XT_STAT`, `XG_XT_LLP_LOG`, diagnostic only). Link training belongs to the PROM and the Crossbow. IRIX also resets the link at attach (`xwidget_gfx_reset`: the crossbar port's link reset and a Hub response-buffer clear; observed as the kernel's own routine). Whether a driver can use the window with no link reset after the PROM has started the console is **unknown**; the first version assumes it can and fails soft (section 5.1).

**First bench.** QEMU's `onyx2-rack` with an IR2E pipe at `io3` (`-device sgi-kona,slot=io3,product=ir2e`; QEMU's rack refuses `ir2` and defaults to IR3, whose register differences are unknown). Reason: origint reaches the BaseIO as widget 8, which is the rack's BaseIO and the deskside's pipe. The deskside needs the HAL to take the BaseIO widget from the platform words instead of assuming 8, which is a smaller change than it sounds but a change ([origint section 4.3](origint-nt-platform.md#4-3-reaching-devices)).

### 3.3 What the HAL has to give a graphics widget

[origint](origint-nt-platform.md) puts Onyx2 graphics out of scope; the bench makes it in scope. The asks are small and mostly exist for the Bridge:

1. **Identify the pipe without probing blindly.** The widget number and node from the platform words or the ARC node, as the boot-display head already needs ([hal-boot-display](hal-boot-display.md#what-later-heads-need)). The miniport must learn it too: a HAL-defined bus-data type, or a registry value the disk preparation writes, are the two candidates. Open question 1.
2. **A wired window for the pipe.** One more 16 MiB page of the wired budget ([origint 4.3](origint-nt-platform.md#4-3-reaching-devices)): the whole XG window, which covers every offset the driver uses, fits one page. `HalTranslateBusAddress` returns a kernel pointer with address space 1, as for the Bridge (observed to work with the stock port libraries). A 32-bit kernel cannot map it otherwise.
3. **Interrupts, later.** The XG sends its three vectors as stores to the Hub's interrupt-modify register (xg.md: an address of node `<< 38` plus a fixed Hub offset, a vector per source; observed for the kernel's writes, a software expectation for the Hub's response). The HAL must allocate three levels and hand the miniport the address and vectors. Polled first (section 5.4).
4. **Coherence and DMA addresses.** The pipe takes the host physical address unchanged, node number inside it (inferred; observed in the driver's arithmetic), and marks transfers coherent. OrigiNT already treats the Origin as coherent and `HalFlushIoBuffers` returns at once. Memory for the pipe is node 0 low memory, so the node field is zero on a one-node machine. No HAL call is needed beyond this.
5. **A way to reset the pipe's crossbar link** (recovery only; the `xwidget_gfx_reset` equivalent). Not in the first version.

## 4. The host interface

### 4.1 The window and its accesses

Offsets in section 3.1. All accesses are 32-bit uncached loads and stores (`check-videoport` refuses doubleword stores in a driver image, and every kernel access IRIX makes is 32-bit, observed). A command is a token word (0 to `0x1ff`) followed by payload words with no length field; a 64-bit store would deliver two words, lower address first (the software's contract, observed). IRIX's X modules pair stores with floating-point doubles to halve the bus transactions; ours writes words and counts stores. Pairing is a later, measured option and depends on the lane question below.

**Framing.** The NT target is the plain stream: the token word at the FIFO page's first address, then the payload words at the same address (command-cut-short section 1; the IP27 and IP35 X modules and the kernel use it, observed; the IP19 module's token-in-the-address form is not used). The PROM's textport uses it too.

**Privileged packets.** Tokens that touch memory, context and DMA are accepted only inside a kick: write `0x30000` to `+0xc00108`, then the token, then `0x10000`, the payload, then `0` (kona_kern.h; observed). A kernel-mode DLL may send them, which is what makes the ICD's context switch and the DMA image write possible.

### 4.2 Byte order: the question every other fact waits behind

No source says what a 32-bit store from a little-endian R10000 does on its way to a widget that has no byte-swap logic of a known kind. Three things are relevant, all **unknown** as hardware facts:

- The widget control register has a `SYS_END` bit that IRIX sets (the constant `0x00240200` in `kona_reset_adaptor`; kpm names bit 9). Its effect is not described by any shipped software.
- The Hub and crossbar do no known reordering ([ip35-family risk 2](ip35-family.md#6-graphics-heads-and-the-boot-display); [architecture section 4](../architecture.md#4-byte-order-per-machine) rates the 64-bit register view an approximation).
- The firmware files are big-endian ARM images; a little-endian host byte-swaps each word it stores through `HH_ARM_DATA_INCR` (observed for the loader; what `SYS_END` does to that path is unknown).

The design isolates it in one type, `Lanes`, chosen at attach and never consulted elsewhere: how a command word is written, how a reply word is read, how a firmware word is swapped. Probe: before the firmware load the ARM still runs the textport image, whose sub-command 9 answers `1, 9, 0` with the word `0x1234abcd` (`0xdeadbabe` on failure; observed, kona `platforms/ir/textport.md`). The PROM sends the same three words itself at install. Sending it under each candidate (`SYS_END` as IRIX sets it, cleared; store lanes straight or swapped) and reading the reply settles both directions with a distinguishing answer, as Newport's XMAP9 read-back does for REX3. The miniport refuses the mode, and so the desktop, if no candidate answers, rather than guess. On QEMU the model fixes the rule, so the probe passes trivially; it proves nothing about silicon and the page says so.

### 4.3 Writing the FIFO

One writer, polled, bounded. The PROM's discipline is the floor: wait until `HH_GFIFO_LEVEL & 0x7fe` reads zero (at most about 5000 reads), send one command, never wait afterwards (observed for the PROM; software expectation as a guarantee). The driver's own wait is longer, as the kernel's is: 1000 polls 1 us apart, then up to the kernel's 60 s FIFO expiry on a clock (the display driver reads the engine's performance counter; the miniport counts its stalls), after which the pipe is given up with one `error:` line on the serial console and nothing more is drawn. For a stream, poll-then-burst: send at most `1024 - level` words, with 1024 as the working FIFO size (inferred from the mask, not demonstrated; kona `non-irix-driver.md` section 4). The Hub's credit layer (`IIO_IGFX` and the per-CPU page, counter and bias registers) is not used: the PROM does without, and programming it is the HAL's business (inferred safe for a single writer). A PIO overflow raises bit 10 of `HH_INTR_STATUS` and IRIX kills the pipe (observed), so the writer treats an overflow as fatal and says so on the HAL's console.

**Who writes.** Everything outside start-up and a bug check is written by `kona.dll`, under its own lock (an engine semaphore: win32k holds a device lock across drawing calls, a software expectation, but an escape and a GDI call must not interleave on the strength of that). A request that needs the miniport (map RAM, memory pools, firmware) goes through an IOCTL the DLL issues while holding that lock, so the miniport never writes concurrently. The miniport writes alone at start-up and in `HwResetHw`. Both read and write a **shared block** in non-paged memory, made by the miniport and handed to the DLL by the private `IOCTL_REGS` as Newport's is: the window and FIFO pointers, `Lanes`, the open command's token and words owed, the mode's 13-word graphics-context template, a dead flag.

**Wire length.** Tokens carry no length, so a writer that is cut off mid-command swallows the next command's first words. The shared writer therefore keeps, for each command, the words owed, taken from a table of wire lengths (the module's lengths, not the token map's counts: `X_LINE` is 1 word on the wire and 2 in the map). The table, from kona `command-cut-short.md` section 4: `X_LOADGC` 13, `X_LOADPOS` 4, `X_LOADCLIP` 5 (more rectangles as `X_BDATA4`, 4 each), `X_LOADSCISSOR` 4, `X_BOX` 2 and `X_BOX6` 12, `X_RECT` 2, `X_PIX_SETUP` 7, `X_PIX_COPY` 4, `X_PIX_READ` 2, `X_PIX_FINISH` 1, `X_PIX_WRITE` 2 plus the pixel words of the formula there. One word too many is token 0, which sends the ARM into a loop that discards input until it is restarted (observed for the handler; "the ARM is lost" is inferred). Section 8 uses this.

### 4.4 DMA and the map RAM

The kernel never programs a DMA engine by register. It maps host pages into the map RAM, sends a token with the address as two words, and waits for an event (hip.md; observed).

- **Pages.** 16 KiB, code 1: `0x20000000 | ((physical >> 14) << 2)` for each 16 KiB piece. The 6.5.30m driver uses no other code; a driver written against it should not either (observed for the driver; what the chip does with the field is a software expectation). Every entry is written invalid first (`0x10000000 | index`) and read back: a mismatch means the map RAM is not what we think, and the miniport fails the attach (the driver kills the pipe with reason 21). Parity is left as IRIX leaves it: enabled in `XG_XT_CTRL`, never set per entry (what the chip checks is unknown).
- **Address pair.** For a mapped address `A`: `A >> 12` and `(A & 0xfff) | 0x9000`; `0x9000` is the coherent bit plus page-size code 1 (observed names, inferred effect). A physical-page form with bit 28 of the first word set exists for one page (inferred).
- **Host to pipe.** `DO_IDMA` (`0x1eb`), six words: the pair, length, line length, stride, flags (`256` asks for the completion event). Completion: ARM event `0x100` in `HH_ARM_MBOX`, or by polling it with interrupts masked (inferred; no shipped software runs polled).
- **Pipe to host.** `START_SELECTFEED` and `FINISH_SELECTFEED` around the commands that produce data; completion is the geometry-engine event `0x100`, carrying remaining bytes and an overflow flag, in a host page the `PIPE_SETUP` token named (a `0x4000`-byte event area; observed).
- **The mirror and the saved contexts need pinned memory with known physical addresses, in 16 KiB aligned pieces.** Which videoprt services give that is open question 2.

## 5. The miniport, `kona.sys`

A legacy VideoPort miniport like `newport.sys` and `crime.sys`: it answers the standard requests `win32k` sends, plus private ones, and the image check allows only a fixed import list ([drivers/newport/README.md](../../drivers/newport/README.md)). New imports (pinned allocation, physical addresses) are added to that list with a stated use.

### 5.1 Initialisation

In order, each step bounded and failing soft to "no desktop, HAL text only" (section 8 explains why that state is worth reaching):

1. **Find the pipe** (section 3.3 item 1), read widget identity at `+0x04`, require part `0xc102` and manufacturer `0x2aa` (observed identity, kona `xg.md`). Read `XG_CONFIG` at `+0x64` for the map RAM size (3-bit field, 8 when zero, shifted left by 15 entries; observed).
2. **Probe the lanes** (section 4.2). It needs the textport running, so it is the first step after identity. If the pipe does not answer (a serial console leaves it unstarted, inferred), start the ARM from the EEPROM the way IRIX's textport does, `HH_INTR_INFO` 0 then `HH_RESET` 3 then 2 (observed, kona `software/kernel/kernel.md`), and retry once. If it still does not answer the miniport gives up and the HAL's text stays on the serial line.
3. **Program the XG** as IRIX does at attach: `XG_XT_CTRL` (`+0x24`) with the Hub's widget as the target and the credit count (3 or 4 by crossbar revision), `SYS_END` per the probe, map-RAM and bus parity on, interrupts off; interrupt destination words (`+0x3c`, `+0x34`) and the vector word (`+0x5c`) only when interrupts are on; request timeout (`+0x2c`) zero; the low and high water marks (`+0x74`; keep the command marks, set the output-DMA marks to `0x40` and `0x3f`); write `0xfff` to `HH_INTR_STATUS` and clear the error words. Observed as IRIX's sequence (kona `xg.md`, "Reset"); the register roles are kpm's names, and what the generic-header fields do is inferred.
4. **Initialise the map RAM** (section 4.4).
5. **Wait for the firmware.** The pipe keeps its textport until the four files are handed over (section 5.5). Steps 1 to 4 run when the miniport is found and initialised. Steps 6 to 8 run on the first private request after the load, which the DLL sends as its first act in `DrvEnablePDEV`, before the standard mode queries ([graphics-shared section 5.1](graphics-shared.md#51-chip-and-driver-additions), `prepare`).
6. **Load, then start the ARM and the pipe**: the order of section 5.5, then `PIPE_SETUP` (`0x1f1`), three words naming the event page and its `0x4000` length; the running interrupt mask stays at the parity bit only.
7. **Read the configuration record** from the ARM (request K2, section 9), take the managed area, pixel depth class, RM count and channel count, and build the mode list from them.
8. **Set the desktop's pixel mode** and record the 13-word graphics-context template (section 6.2).

### 5.2 Modes

The miniport owns modes ([D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md)). Two stages:

- **The stored combination.** After the ARM starts it runs `dgAutoInit`: it loads a combination stored in the pipe's EEPROM, and falls back to a built-in 1280x1024 at 60 Hz format when the cookie or image is bad (observed, kona `devices/dg`, "Start-up and reset"). So the first desktop needs no mode setting from us: the boot mode is whatever the machine already shows. Its resolution and depth are read back from the configuration record. On the model the ARM is not run, so the mode it shows is the model's choice.
- **Other modes from the user's `.vfo` and `.cmb` files.** The pipe's video formats are SDB containers (an XDR header, a sorted symbol table, field values); a format becomes the 383-word `LoadFormat` request, a combination becomes a sequence of display requests per channel (commands 30, 22, 88, 86, 79, 20, 67, 35 and the controls; all observed in kona `devices/dg`, "Loading a combination channel"). The miniport reads the file from the user's media, copied to the NT disk by disk preparation, builds the requests, and sends them through the privileged packet `HP_VIDEO_CMD` (`0x1a6`: command number, words, checksum; observed). Only whole-combination loads have a shipped precedent: IRIX's per-channel path is gated off on every pipe, so nothing shows the pipe accepts a format on its own. A combination larger than the running session is refused by IRIX unless the EEPROM destination is rewritten; ours refuses it too and offers only combinations whose managed area fits the stored one. That limit is stated, not hidden, in the mode list.

Modes the list offers: the stored one, then every combination file on the disk whose managed area is at most the stored one's, whose pixel format the RM count holds, and whose channel 0 shows a rectangle that contains the HAL's text area at the managed area's origin (so the STOP text fits any mode without a mode reset). Depth is a property of the combination's pixel format plus the buffer configuration of section 6.2. First target: 32 bits per pixel (the 24-plane visual), because GL needs RGBA and the 8-bit path needs the colour-map word format (request K9). 8 bits follows.

### 5.3 Reset for the bug check

`HwResetHw` is the hand-back (section 8). It does nothing else: no mode set, no firmware work.

### 5.4 Interrupts

Polled, as every first version is ([big-iron section 7](big-iron-graphics.md#7-cross-family-decisions)). The three sources (XG error, host interface, geometry-engine events) stay masked except parity. What polling gives up:

- **Swap completion.** IRIX learns a swap finished only by reading `HH_SEQID` (`+0x800248`) inside the per-frame video interrupt (bit 3 of `HH_INTR_STATUS`); no other interrupt reports a swap (observed, kona `swap-and-retrace-completion.md`). A polled driver reads `HH_SEQID` directly after `RETRACE_SEQID n`. Whether the register changes when the write lands or at the next retrace is unknown, so the wait is bounded at a few frames, then proceeds and logs, as IRIX's 60-second timer does.
- **The hardware cursor.** IRIX does not write cursor registers from the ioctl: it records the position and the video interrupt writes it, once a frame (observed, kona `dg.md`, "Cursor"). With no interrupt, `DrvMovePointer` has nothing to call. So the first version declines hardware pointers and the engine draws the cursor into the mirror; a hardware cursor comes with the video interrupt (step J).
- **Completion events** for DMA and context deactivation: bounded polls of `HH_ARM_MBOX` and the event page, in the miniport's IOCTL.
- **The ARM's text channel.** The firmware sends its own messages a character at a time through the mailbox (value 0), and the host writes `0x10` to `HH_INTR_STATUS` to let the next one out (observed, kona `devices/hip`). A polled driver must drain it on every poll of the status register, or a message such as a privilege violation may block the ARM (inferred). Request K16.

The video interrupt is therefore the one reason to build the interrupt route early, ahead of OpenGL's needs.

### 5.5 Power-on and microcode

The pipe powers up with the EEPROM's textport image and no engine program. Text works from there (graphics step 13's first half); drawing a desktop needs the four SGI files:

| File | Role | Where it goes | Grade |
|---|---|---|---|
| `arm1.u` | ARM firmware (AIF image, header not loaded) | ARM RAM | observed (kona `non-irix-driver.md` section 1) |
| `geif.u` | slot table, 2048 bytes | ARM RAM; indexes record -1 if missing | observed |
| `ged1b.u` | distributor program, two chunks | distributor store | observed |
| `ge11.u` | engine microcode, two chunks | engine store | observed |

The order, copied from IRIX's loader, not improved: pulse `HH_RESET` (1 then 0) and rewrite the registers it clears; `HH_ARM_CTRL = 1`; `HH_ARM_ADDRESS = 0x200050`, `HH_ARM_DATA = 1`; each file's sections by address store then auto-increment data stores; the 56-word section directory last (a 16-word header, then five 4-word records: tag `0x4591` distributor, `0x4592` slot table, `0x4593` engine); `HH_TFIFO_HI = 5`; `HH_ARM_ADDRESS = 0x200050`, `HH_ARM_DATA = 0`, `HH_ARM_CTRL = 0`; `HH_ARM_UNSTALL = 1`. All observed from the loader's disassembly, except what holds the ARM between the pulse and the unstall (unknown: a driver that follows the order is safe by construction). A missing `ge11.u` or `ged1b.u` lets the ARM run but nothing draws; a missing `geif.u` is worse. The EEPROM is never touched. The textport is gone after the load (observed: the ARM's token `0x001` becomes the buffer-configuration handler).

**Where the files live, and who reads them.** Disk preparation copies them from the user's IRIX 6.5.30 media (`usr/gfx/ucode/KONA/`; the names are the loader's, observed) into a directory named by a registry value under the miniport's service key, as it will for the video format files. They are never committed or shipped (ruling 21). A video miniport has no file service of its own. Either the miniport imports file calls from the kernel, or the DLL reads the files and hands each section to the miniport by the private request, or the stage supplies them in memory. Spike S3 showed a miniport can read files at start-up (section 13, item 3). Whoever reads them, the code that writes the registers is the miniport's and the order above is unchanged. If any file is missing or short the load does not start (a half load is the worst state: the ARM would run without its engine program), the miniport reports it on the HAL's console, and the text stays on the textport. On a board with no linear frame buffer that is the whole display, so `onyx2-desktop` has a variant with one file withheld.

**What is built (not run in a guest).** The miniport reads the files itself: `drivers/kona/src/fwfile.rs` opens them with `ZwCreateFile` in `HwFindAdapter`, from the registry value `FirmwareDirectory` under its service key (which key the video port reads it from is unverified) or else `\SystemRoot\System32`, and `kona::fw` checks all four files before it writes a register and then follows the order above. `tools/ntsetup/irixfw MEDIA OUT` copies the four files from the user's unpacked IRIX media into the OEM tree's `$$/System32` at install time, each found by SHA-256 and never bundled or committed. A missing or refused file leaves the pipe on its textport with one console line and the adapter still starts; a read that fails mid-load leaves the ARM stalled and fails the adapter. The `onyx2-desktop` variant with one file withheld is not written.

**Which firmware release.** 6.5.30 is the release the repository read, and the one the model's firmware-load trace was written against. Whether earlier releases' files load the same way is unknown.

## 6. The display DLL, `kona.dll`

### 6.1 Which entries reach the hardware

`gdi-core` supplies every `Drv*` entry, the mirror and the dirty-rectangle push; `crates/kona` supplies the `Chip` implementation. The mirror's pixels are the truth; a hardware path is an optimisation checked against the push by screen hash, per [graphics section 3.2](graphics.md#32-the-mirror-model-and-the-calls-hooked).

| Entry | Hardware path | Punt | Words and grade |
|---|---|---|---|
| `DrvCopyBits`, `DrvBitBlt` host to screen; the push of a dirty rectangle | `X_LOADGC`, `X_PIX_SETUP`, `X_LOADPOS`, `X_LOADCLIP`, `X_PIX_WRITE`, `X_PIX_FINISH`. Above 36 KB (`0x9000` in the three X modules other than `kona.so`, whose threshold is `0x8000`; an IP27 server runs one of the three, inferred) by DMA: the same sequence with bit 4 of the set-up's first word set, `X_PIX_WRITE` as its two header words, then `DO_IDMA` | none: this is the base case | sequence observed (kona `non-irix-driver.md` section 3); the 24-bit words `0, 2, 2, 8, w, h, 0` and the 8-bit words `0, 0, 1, 8, w, h, 0` observed; meaning of bit 4 inferred; the header's two words are the destination x and y halfwords (inferred) |
| `DrvBitBlt` solid fill (`PATCOPY`, solid brush) | `X_LOADGC` with the colour words, `X_LOADCLIP` of the call's clip, then `X_BOX` (2 words) or `X_BOX6` (12). Edges as the X module sends them: inclusive, high edges minus 1, with a y offset the module adds (request K15) | `EngBitBlt` on the mirror, then push | colour packing observed for the 8-bit and 24-bit visuals (kona `x-state-words.md`); the edge form observed in the module's clip repaint, its y origin unknown |
| `DrvBitBlt` pattern and stipple fills | `X_LOADSTIPPLE`, `X_STORESTIPPLE`, `X_ROTATESTIPPLE` and the fill-style bits of GC word 4 | punt, until word 4 is decoded (open: request K10) | tokens observed, word 4 `unknown` |
| `DrvBitBlt` `SRCCOPY` screen to screen, non-overlapping | `X_PIX_SETUP` (kind 1) then `X_PIX_COPY` (4 words: source x, y, destination x, y; size from `X_LOADPOS` and `X_LOADCLIP`) | the platform already refuses an overlapping copy | observed for the tokens; overlap behaviour unknown |
| `DrvTextOut` | opaque rectangle as a fill, then glyph runs as bitmap image writes (`X_PIX_SETUP` word 1 = 4, `X_PIX_WRITE` of bitmap words, with `X_LOADSCISSOR` for the box) | whole call pushed | the bitmap set-up words (`0, 4, ...`) are only partly decoded; a later step, once decoded |
| `DrvStrokePath`, `DrvFillPath`, `DrvPaint` | one-pixel horizontal and vertical lines and rectangular regions as fills; other lines `X_LINE`/`X_SEGMENT` later | punt | tokens observed; rounding rules for diagonals unknown |
| `DrvSetPointerShape`, `DrvMovePointer` | none until the video interrupt exists (section 5.4); then `X_LOADCURSOR` (260 words: 64 rows, source and mask planes, three colours) and the cursor registers | engine draws the pointer into the mirror; push | layout observed; the write path needs the interrupt |
| `DrvSetPalette` | 8-bit modes: `X_LOADCMAP` (address, count, colour words) | none at 32 bits | word format of the colour entries unknown |
| `DrvSynchronize`, `DrvAssertMode` | `DrvAssertMode(FALSE)` drains the writer (the FIFO level reads zero); `(TRUE)` pushes the whole mirror, by DMA | | |

A hook ships punting and gains a hardware path one at a time, each with its own scene hash and FIFO-word count, as for Newport. The GC words (`X_LOADGC`, 13 words) are per pixel mode: the miniport records them at mode set from the table in kona `x-state-words.md` (24-bit: words 6 to 12 are `0x2804`, `0x60001`, 1, 6, 8, 0, 0 with write masks `0xffffff`, `0xffffff`; 8-bit: `0x180c`, `0x40001`, 1, 6, 5, 1, 1 with `0xf00fff`, 0) and the colour words come from the formulas there (checked on random inputs by the repository; observed). Words other than 0 to 3 are not derived, so another mode needs another recorded template.

**The mirror needs pinned memory.** A DMA push reads the mirror, so it must be pinned, with a known list of 16 KiB-aligned pieces. Today the mirror is an engine bitmap in ordinary memory. The O2's memory-transfer-engine push has the same need ([graphics section 4.2](graphics.md#42-crm-gbe-and-crime-o2-second)). So the mirror's backing comes from the driver, as [graphics-shared section 5.2](graphics-shared.md#52-the-mirrors-memory) settles.

**Cache coherence for the DMA push.** None: the transfer is marked coherent (the `0x9000` word) and the Origin is coherent (software expectation); a measurement on the model proves nothing here.

**The cost of a push, estimated.** A 1280x1024 mirror is 5.2 MB, 1.3 million words. By PIO with the 1024-word poll-and-burst rule, `DrvAssertMode(TRUE)` is 1.3 million uncached stores. That is why the DMA threshold matters: a full-screen repaint goes by DMA.

### 6.2 The desktop's pixel mode and per-window state

Two things are set once per mode and one per window.

- **The pixel mode.** The framebuffer's format is set by the buffer configuration (`HP_BUFFER_CONFIG`, ten words: level, RGB or index size, double-buffer, stereo, multisample, depth, stencil, accumulation, auxiliary; the order is observed from `kona_writeconfig`, the field meanings inferred from the debug names), a `HP_PACK` token, the display request that sets up the framebuffer, and the stored combination's depth class. How IRIX's X server gets the pipe into 24-plane or 8-plane mode, and which words a non-IRIX driver must send after loading our own firmware, is the largest single open fact in the design: kona states the template to record but the sequence that leads to it was not assembled. Request K1.
- **The colour map and gamma.** The XMAP has a colour map (32K or 128K entries) and gamma tables. At 32 bits the desktop needs the maps in a state that shows pixel values unchanged; the load tokens are observed (`X_LOADCMAP`, `X_LOADGAMMA` in two forms) and the identity contents are not stated by any page. Request K1.
- **Per-window hardware state.** Each X window owns a display id (DID): an entry in the XMAP's per-id table (colour-map index, plane count, luminance and grey flags, `X_LOADXMAP_DID`) and a mode byte (`hwd_mode`: RGB or index, stereo, which buffer is shown) sent by `DISPMODE`; the id's planes in the framebuffer are painted by the server with the window's clip (`konValidateClip`: a full-screen clip, a GC load, then the window's boxes) and the kernel receives the clip and id in `VALIDATE_CLIP` (observed, kona `opengl.md`). This is what lets a GL context draw only into pixels it owns. A pure-GDI desktop needs none of it beyond DID 0's state. A GL window needs all of it. The paint step's GC words are not decoded (request K6).

### 6.3 GL windows and the mirror

[Graphics section 5.4](graphics.md#54-gl-windows-and-the-mirror) says that where a head cannot read back, a GDI read of a GL window returns the mirror, stale. KONA can read back: `X_PIX_READ` (2 words, with width and height from the set-up) returns small blocks in the return-data page and large ones by the output DMA (`konReadImage`; observed). So a GDI read of a GL window's rectangle may be satisfied by a read-back into the mirror, on demand, at the cost of a pipe round trip; the push of dirty rectangles is clipped by the GL windows' regions as for every head. That amends the section 5.4 wording for this head only. Which applications read their own GL windows through GDI is still unknown, so the read-back path is built after the first ICD frame, not before.

## 7. The OpenGL ICD, `konagl.dll`

### 7.1 What the pipe does and what the host does

| Layer | Where | Grade |
|---|---|---|
| Matrix stacks, transform, lighting, clipping, texture-coordinate generation, primitive set-up, texturing, depth, stencil, accumulation, blending, fog, multisample, pixel-path stages | the pipe: GL state tokens and vertex tokens go in, the engines and raster boards do the rest (the vertex attributes are hardware-routed tokens; the matrix, X and map commands run engine handlers) | observed for the routing (kona `architecture.md` section 2); what the engines compute is observed as routines, inferred as the OpenGL meaning |
| GL error state, parameter validation, `glGet` of host state, pixel-store state, texture objects, display-list recording, vertex arrays, feedback and selection modes | the host library; some results come back through the return-data page (`RDATA_SETUP`) and queries | observed (`libGLcore` structure, kona `opengl.md`); the list of host-side versus pipe-side per call is only partly mapped (204 of 505 entry points are "located" only) |
| Context save and restore | the pipe, ordered by the kernel (section 7.4) | observed |
| Window clip, display id, buffer swap | the kernel's tokens (section 7.5) | observed |
| Fallback | none is needed for missing features: no OpenGL 1.1 feature is known to be missing on the pipe, which also has 1.2-era tokens (3D textures, convolution). The CPU path is kept as a reference for tests and as a switch for debugging | inferred |

D-0036 asks that a real ICD fall back to software for states the board lacks. On this board no such state is known, so the fallback becomes a per-context switch (an environment variable read by the ICD), and the exact-coverage tests below compare the pipe against `gl-core`'s rasteriser.

### 7.2 The command stream

Immediate mode is one token per GL call with the call's arguments as payload: `Color3f` is token `0x63` and three float words, `Vertex3f` `0x90` and three, `LoadMatrixf` `0xd3` and sixteen, `End` `0x71` and one zero word, `Begin` `0x57` plus the mode and a zero word, `Clear` `0x1a` and the mask (kona `gl-command-map.tsv`, rows kona grades established). 199 entry points are observed this way, 102 inferred (a branch before a store: an error path sends `HP_SETERROR`, `0xe4`, with a code, and the state sync words), and 204 are only located (they send through helpers: textures, pixel transfers, evaluators, lists). The rectangle senders send a count word with the same number as unrelated tokens, so words are read by position, never by value. Display lists compile to host memory and play back by the DMA pool (`DMAPOOL_SETUP`, then `EXECLIST_IDMA`: the pipe fetches command lists from a pinned pool at an offset the command names; observed for the mechanism, inferred that the pool holds compiled lists). Images are `DRAWPIXELS` (8 header words) and `DRAWTEXELS` (20), their inline length computed from the unpack state.

**The gap in our evidence is the 204.** Texture upload, `DrawPixels`, `ReadPixels`, evaluators and some state calls cover most of a real application. The first ICD (step H) deliberately reaches only the 199 observed rows, plus the state rows whose error paths are understood, and answers the rest with `GL_INVALID_OPERATION`, as `gl-core` does today. Request K7 asks for the located rows by family, in the order this design needs them.

### 7.3 Submitting: escapes first, a mapped buffer second

NT 4.0 maps no device memory into a process and our HAL gave up user mappings of device memory ([D-0007](../decisions/D-0007-ip27-hal-patches-nothing.md)); IRIX's libGLcore stores straight into the mapped FIFO page, so a NT ICD cannot do that. Two stages:

1. **Escapes.** The ICD fills its own heap buffer and sends closed runs with `ExtEscape(OPENGL_CMD, SUBMIT)`, in chunks cut only at command boundaries. This is the path `newptgl.dll` already uses for frames (8 KiB chunks), so it is proven to load and run on NT 4.0 MIPS (observed on iris). The cost is a copy into the kernel and a copy into the FIFO.
2. **A mapped command buffer.** A non-paged buffer allocated by the kernel half and mapped into the ICD, with `SUBMIT` naming a position in it, as SGI's own NT driver does (cobalt: the display driver checks the position lies inside the context's buffer, `IsUserPktOffset`). Shared spike S1 found that `VideoPortMapMemory` from the miniport does it on NT 4.0 MIPS ([graphics-shared, section 18](graphics-shared.md#18-open-questions-and-spikes)).

The kernel half checks, for each submit, that the context exists, that the run lies inside the buffer or the escape's input, and that it is a whole number of commands under the wire-length table. The protection against a bad stream is the pipe's own: privileged tokens (memory, context, DMA, select-feedback) take effect only inside a kernel kick, a store to a different address that a user word cannot imitate, and the handlers refuse them otherwise (observed for the handlers; inferred sufficient). IRIX relies on the same check when it lets user processes write the FIFO. A stream can still hang the pipe (token 0 sends the ARM into a loop), so the ICD is trusted not to, as the era's kit trusts its ICDs, and the kernel half's length check is what keeps the damage to its own context.

### 7.4 Contexts and the context switch

Each GL context is a rendering node on the pipe, with two host buffers the pipe uses: a 64 KiB save area for its saved state and a 16 KiB return-data page, both pinned and named to the pipe by address pair (observed, kona `kona_kern.h`). The kernel sends `CONTEXT_DEACTIVATE` (slot index), waits for the event `0x101`, then for a context seen before `CONTEXT_LOAD` (length word, address pair, end marker) or, for a new one, `CONTEXT_INIT` and `RDATA_SETUP`; then the clip tokens (`VALIDATE_CLIP`, 11 words, `VALIDATE_READCLIP`, 3, `VALIDATE_BANK`, 2) and the *activate token the pipe itself left in word 2 of the save area* (the last token the context ran), then one zero word. Each is a privileged packet. The sequence and the words are observed. That the pipe itself saves and restores the state, by DMA to the save area under the engine microcode, is inferred: the host never writes the area.

How this maps to NT:

- **One submit at a time.** The escape serialisation of the kit and the lock of section 4.3 mean every run is whole when a switch happens, so the mid-command machinery (`FORCE`, `CONTEXT_MOPUP`) is not needed in normal running. It is what a process kill would need: `EngCreateDriverObj` frees a context's resources when its process dies, and a run is never half-sent, so cleanup is `CONTEXT_MOPUP` for a context the pipe holds, sent as IRIX sends it (observed as the IRIX sequence; used from a destroying context's own run, inferred to work).
- **The desktop's context.** `kona.dll`'s own GDI drawing is the X server's role: a managing context. The kernel's rule that the managing connection's node skips `VALIDATE_BANK` is IRIX's; ours sends it for every GL context and not for the desktop (inferred equivalent). A switch back to the desktop context re-sends the GC, position and clip, as every X draw does anyway.
- **When to switch.** Lazily, at the first run submitted by a context that is not current, as IRIX does on the next client's first access (observed). A GL context that submits nothing costs nothing.
- **Failure.** The context-deactivate wait has an IRIX timeout of a few seconds that kills the pipe (reason 2). Ours polls with a bound, then marks the pipe dead, tells the HAL's console and leaves the desktop on the mirror.
- **Per-process state.** Texture memory is allocated from four pipe pools (`MEM_RESERVE`, `MEM_SWAPIN`, `MEM_SWAPOUT`, `MEM_COPYDOWN`, `MEM_SUSPEND`, `MEM_RESUME`, with host buffers for the swapped data); the kernel keeps a context's blocks and re-reserves them at activation. This is the part of the kernel half that grows with textures and is a step of its own (I).

### 7.5 Pixel formats, windows and swap

- **Pixel formats.** `DrvDescribePixelFormat` in `kona.dll` lists formats whose double-buffer, depth, stencil, accumulation and multisample fields match configurations the pipe's buffer configuration accepts for the RM count read at attach. Which combinations the hardware accepts is the firmware's, not ours: the first ICD offers one (double-buffered RGBA, 24-bit depth, as `gl-core`'s only format today) and grows the list from request K1's answer.
- **A window.** `DrvSetPixelFormat` makes the `WNDOBJ` and a DID, loads the DID's entry, paints its planes with the window's clip, and sends `VALIDATE_CLIP` and the initial `DISPMODE`. A clip change arrives through the `WNDOBJ` callback and repeats the paint and the clip packet. The existing `gdi-core` callback does nothing; the real one is a shared piece (section 11).
- **Swap.** `DrvSwapBuffers` does not copy pixels. It sends `VALIDATE_BANK`, `DISPMODE` (drawable word, index, mode byte with the shown-buffer bit flipped) and `RETRACE_SEQID n`, then waits for `HH_SEQID` to reach `n` before the *next* run of that window is written (IRIX's page-fault wait, ours a check on the next submit), with the bounded wait of section 5.4 (observed sequence; the effect of the mode byte's bits is inferred). Swap groups and `HP_TBUS_1` are not used.
- **`glReadPixels`, queries.** `START_SELECTFEED` around the commands that produce data, completion by the geometry-engine event; small replies by the return-data page.

### 7.6 What this does to `gl-core`

Today `Gl` owns the vertex pipeline, lighting, matrices, the rasteriser and a colour and depth buffer; a head replaces `draw_tri`, `draw_line` and `draw_point` ([gl-core README](../../crates/gl-core/README.md)). On this board the pipe replaces all of that, so the replacement point is the call, not the triangle. The shared change is a back-end trait at the API layer: `Gl`'s entry points validate, record the state that `glGet` and errors need, and then either run the existing CPU pipeline or forward the call to a back end that emits tokens. [Graphics-shared section 6.2](graphics-shared.md#62-the-two-back-end-traits) settles it as the geometry back end, shared with Express, IMPACT and VPro.

## 8. The STOP screen and the hand-back

[Graphics section 6](graphics.md#6-hand-off-and-stop-screens) fixes the mechanism: `HalAcquireDisplayOwnership` stores the miniport's `HwResetHw`; a bug check calls it, then the HAL reclaims and draws. What this board adds.

**Before the miniport loads.** The HAL draws through the textport, the board as the PROM left it (when the console is graphics; otherwise the board is in an unstarted state and the head returns a fault, serial only). Sequence per cell, which the PROM and kernel both use: set the background colour, box over the cell, set the foreground colour and text position, then the 1-bit glyph, whose command is transparent; colour index `0` to `4095`, palette components 12 bits (the kernel sends 8-bit values shifted left by 2); each command polled and bounded as in section 4.3, and the low box edges sent one pixel lower than asked. All observed except that the glyph is transparent (inferred) and the pixel depth behind the palette (unknown). Colours: NT's 16 text colours loaded as palette entries.

**After the firmware load, the textport is gone.** Restoring it needs the ARM restarted from the EEPROM (writing 3 then 2 to `HH_RESET`, inferred to boot from the EEPROM), which our emulators cannot do and which would also discard the loaded firmware and the pipe's GL state. On real hardware it might work; it is a candidate for a later experiment, not a design dependency. So the STOP screen after the load is drawn through X tokens ([big-iron section 3.4](big-iron-graphics.md#34-stop-screens-after-logon)).

**What `HwResetHw` does.**

1. **Finish or abandon the command in flight.** The shared block holds the token being written and the words owed. Write exactly that many zero words, no more. One word too many is token 0, which loses the ARM; one too few leaves the pipe inside the command. A pixel write padded with zeros paints black into its own destination box, which the STOP text then covers (observed as the behaviour of the handlers; the cover is a design rule). The writer flushes the CPU's write buffer after each command so that "written" and "owed" agree at the moment the other CPUs freeze (inferred need, from IRIX's own flush in `KONAsuspend`).
2. **If the accounting was lost** (the dead flag is set, or the shared block is inconsistent), send the privileged mop-up packet (`0x30000`, token `0x1f8`, `0x10000`, `0x103`, `0`). It is IRIX's only way to abandon a half-parsed command and is inferred to work from inside one; it requires that `PIPE_SETUP` was sent. If the force bit does not do what is inferred the packet is read as payload and the pipe is no worse off. Never rely on `HH_RESET` as a resync (kona's page: nothing shows it clears a half command).
3. **Re-establish the drawing state the HAL's backend needs**: the recorded 13-word template (`X_LOADGC` with the text colours packed by the formulas, a full-screen `X_LOADCLIP`, `X_LOADPOS`), then fills (`X_BOX`, which needs no pixel set-up) for backgrounds. Glyphs go as image writes of the cell (`X_PIX_SETUP`, `X_PIX_WRITE`, `X_PIX_FINISH`) with the glyph's pixels expanded in software to the cell's pixel format, one write per cell: slow, bounded, and independent of the bitmap set-up words that are not decoded. A cell is on the order of a hundred pixels and a screen a few thousand cells.
4. **No mode reset.** The mode list admits only modes whose channel 0 shows the HAL's text area (section 5.2), so the text fits whatever mode is up, and a bug check does not touch the display requests.
5. **A GL context in the middle of a run.** Only the open command's words are owed. The run's earlier commands were whole and the rest of the run is dropped. Whether X tokens draw correctly while a GL context is current is unknown (request K8): the context's depth test or blending may apply to the HAL's fills. If it does, `HwResetHw` first makes the desktop context current with a bounded deactivate and load, and gives up to serial if that times out. The first test forces a bug check in the middle of a GL run (step H) to find out.

The HAL's backend learns a driver ran by the one new default method of [hal-boot-display](hal-boot-display.md#what-later-heads-need) and switches to this path. It reads the template and `Lanes` from the shared block, so the HAL crate needs no register definitions beyond the token numbers.

## 9. Required facts and requests

Statuses for K1 to K4 and K11 to K16 are at kona `c52b63b0`, re-read on 2026-12-05. K5 to K10 are as read at `8dd126a2` and have not been rechecked: kona added pages after that revision that bear on them (`ir4-against-ir3.md`, `display-id-painting.md`, `x-tokens-and-gl-contexts.md`, `framebuffer-depth-and-visuals.md`, `gl-token-catalogue.md`), so read those before relying on the K5 to K10 rows. The cut-command page `command-cut-short.md` has not changed since `4e621590`, which is before `8dd126a2`, so the wire lengths and the pad rule this page uses are still the ones it states. "Partial" means the repository has pieces of the answer and not the sequence a driver needs, and "open" means it has no page. Requests are for the graphics-arch session and continue [graphics section 10](graphics.md#10-unknowns-and-requests) with a `K` prefix. K7 is the KONA part of G7, and K14 the KONA part of G6.

| # | Fact | Needed by | Status | Source and request |
|---|---|---|---|---|
| K1 | The start-up packet sequence after our firmware load that gives a drawable 32-bit (24-plane) and an 8-bit desktop: buffer configuration words for the managing context, the framebuffer set-up request, the identity contents of the colour map and gamma, DID 0's entry | K3, K4 | partial | kona main (`c52b63b0`, `platforms/ir/desktop-startup-packets.md`) gives the packets in order from a started ARM to the first fill, with words and senders: the four-file firmware load (step 2, detail in `non-irix-driver.md` section 1), `PIPE_SETUP`, `RDATA_SETUP`, `GETCONFIG`, `X_INIT`, the 96 display-id replay (`X_LOADXMAP_DID`), `X_LOADCMAP` for entry 0 and the first fill. It answers the questions above: no host packet sets the desktop's buffer configuration (established for the OpenGL library's sender, inferred for the X server), the firmware sends the framebuffer set-up itself, no identity colour map is loaded at start-up, and DID 0's entry is `0x16003c`. Still open there: the gamma page the desktop reads (the start-up ramp is inferred), the visual flag words of the `imp9` table that IR and IR2 use, and whether request 1017 reaches the display-mode packet. **Request** those three, and a run that shows the pipe's answers to the packets |
| K2 | How a driver reads the board configuration (`BOARD_CONFIGURATION_BLOCK`, `0x1e9`; reply of `0x1de` then 478 words) and which words give managed area, depth class, RM count, texture RAM, channel count | miniport | partial | kona `kernel.md` has the record's layout. `non-irix-driver.md` section 7 (`c52b63b0`) gives the request (`GETCONFIG`, one payload word, after the page is mapped and `RDATA_SETUP` sent), the reply (count 0x1de, then 478 words at page +8) and the word table for managed area, depth class, RM count, texture memory and channels. The count word's place (+4) and the valid flag (word 0) are inferred. **Request** both, read from the firmware's last transfer |
| K3 | Byte order: the effect of `SYS_END`, the store lanes for 32-bit stores from a little-endian CPU, and the lanes of the mailbox and event-page reads | everything | open | published material only (the Crossbow specification's widget-control field, the Bridge's system-endian bit as a reference point). kona `devices/xg/README.md` section "Byte order and `SYS_END`" (`c52b63b0`) lists the routes tried and finds no shipped answer. If nothing settles it, say so |
| K4 | Map RAM: the parity rule, what code 0 and 1 do, reset contents | DMA | partial | answered as far as software goes (kona `non-irix-driver.md` section 5, `c52b63b0`: the write rule, and code 1 for every valid entry); the parity rule and the reset contents are unknown, as that section says. Use code 1 only |
| K5 | IP35: the node field width in the DMA address, and the widget-side differences for IR3 and IR4 | Onyx 350, 3000 | open | kona's architecture page says it holds no IR3 or IR4 binaries, and `ir2e-ir3-products.md` records what the 6.5.30 software shows of them; chips `platforms/ip35/xio-graphics-dma.md` has the form. **Request** what a published source gives for the IR3 and IR4 host interface |
| K6 | Painting a window's display-id planes: the GC words, the plane write mask, DID width, and what the pipe tests per pixel | GL windows | partial | `konValidateClip` sequence observed; its GC words not decoded. **Request** them as `x-state-words.md` does for the fill |
| K7 | GL tokens for the 204 located entry points, by family in this order: texture images and parameters, `DrawPixels` and `ReadPixels`, display lists and the DMA pool, evaluators, queries | ICD | partial | `gl-command-map.md` marks them located. **Request** per-family pages with word layouts and grades, including the display-list DMA pool (what a list may hold and what ends it), the return-data handshake behind `glFinish` and the queries, and the tokens a fresh context sends to reach the GL defaults |
| K8 | What the pipe does with X tokens while a GL context is the current one, and with a context switch between two GL contexts submitted back to back | STOP, ICD | open | kona pages establish the IRIX sequence only; no source states the interaction |
| K9 | The colour-map entry word format for `X_LOADCMAP`, and the colour-map load for 8-bit indexed windows | 8-bit mode, palette | open | the token's frame is observed (address, count, colours); the colour word is not |
| K10 | GC word 4 (fill style, stipple, line style bits) and the bitmap set-up words (`X_PIX_SETUP` word 1 = 4 and 5) | patterns, text | partial | `command-table.md` section 7.8 has registers; roles of some bits inferred |
| K11 | The minimum combination for one channel at a new size: which requests are required and which are optional | modes | partial | `devices/dg` "Loading a combination channel" lists the sequence for IRIX's loader; a minimal one is not said. `c52b63b0` adds "The firmware's own stream for one pipe" to `devices/dg`: the 50 commands the firmware sends for its two built-in channels, not a minimal set |
| K12 | Whether the XG window works after a PROM start with no link reset, and the link-reset sequence for the HAL | attach, recovery | partial | `xwidget_gfx_reset` is read in kona `xg.md`. At `c52b63b0` (`devices/xg/README.md`, "The link reset and a pipe the PROM already started") no shipped path resets the link on a PROM-started pipe, and IRIX's attach reads the window before any reset, so a window that works without one is a software expectation, not a measurement. The crossbar side of the reset is published (Crossbow rev 12.0, section 3.3). **Request** a run of the window on a PROM-started pipe, and whether the PROM resets the link on any other path |
| K13 | The EEPROM image's engine start-up program (why a display-only ARM can draw) and whether an ARM restart from it is safe | STOP after load | open | kona `non-irix-driver.md` section 2 (`c52b63b0`) reads the flash trailer table at 0x7ff00, which relocates ARM address 0 upward and names no engine program; that the copy at ARM 0x7ff00 is the boot copy is inferred. A saved EEPROM image would settle it |
| K14 | Generated definitions for the XG, DG and GE headers | miniport, DLL | partial | kona main (`c52b63b0`) generates `generated/rust/src/xg.rs`, `dg.rs` and `ge.rs` (defs-gen 5). `dg.rs` is short (the display-mode table and the XMAP clock). The token map is answered: `formats/token/format.toml` gives each of the 486 token values its header name (`KONA_HP_…`, matched by value to the geometry-engine header, as `format.md` states). `crates/kona-defs` now copies `xg` and `ucode` as well (not `dg` or `ge`; [README](../../crates/kona-defs/README.md)) and `crates/kona`'s `xg.rs` and firmware constants are built on them. Still open here: `XG.h`, `DG.h`, `GE.h` and `kona_kern.h` are still hand-written C in kona |
| K15 | The X tokens' coordinate conventions: origin, the y offset the module adds, inclusive or exclusive high edges for `X_RECT`, `X_BOX`, the pixel write's destination and the copy's source | fills, copies, push | partial | the `X_PIX_READ` handler flips y against the screen height (observed). At `c52b63b0`, `non-irix-driver.md` section 3 ("Coordinates") gives the origin (top left, y down), the drawable origin the engine adds from `X_LOADPOS`, and the stereo eye offset in y; the high edges are still open (its "What stays unknown" table). **Request** the high edges and any other operand that section leaves out, as one page, with the textport's box edge (low edges one pixel lower) beside it |
| K16 | Start-up readiness and the ARM's text channel: how the host learns the ARM has finished its start-up before the first token, and the mailbox character protocol's framing and drain rule | miniport | partial | `hip.md` has the status write. At `c52b63b0`, `devices/hip/README.md` ("The ARM's text channel and start-up readiness") answers the first part: IRIX has no readiness wait, the first reply page going valid is the only completion signal, and the mailbox framing is established from the firmware. An undrained channel stops the ARM inside `printf` (inferred). **Request** how long `check_pipe_sync` runs when the engines never answer; the page gives its counter bound and leaves the time unknown |

## 10. Test plan

Per [graphics section 8](graphics.md#8-order-of-work-and-proofs): every proof is a boot check plus a host test and states its number; speed is FIFO words, not time. Check names follow [D-0037](../decisions/D-0037-graphics-driver-names.md) (`<machine>-gdi-scene`, `<machine>-gl-scene`); the others are proposed and go to the owner with the rest of the names.

| Check | What it proves | Number it bounds |
|---|---|---|
| host tests in `crates/kona` | writer: every command's wire length, the pad on a cut at each word, the poll-then-burst rule against a fake FIFO that overflows at 1024; `Lanes` round trips under each candidate; firmware section writer: directory words and order against the observed loader sequence; templates and colour packing against kona's tabulated values; combination and format request builders against a `.vfo` parsed from a test container written in the tests (no SGI file is committed) | words per command |
| `onyx2-stop7b` | the HAL's textport head: the kernel banner and STOP 0x7B on QEMU's `onyx2-rack` with the miniport absent, crop hash of the STOP text; with the pipe absent the same image reaches the same serial markers | |
| `onyx2-desktop` | `kona.sys` loads the four files in the observed order (the trace shows the directory last and the unstall after it), starts the pipe, the desktop appears at the stored mode, logon dialog and Start-button crop hashes as the other desktops. A variant withholds one firmware file: the boot reaches the HAL's text and STOP 0x7B on the textport and the miniport says why on the console | |
| `onyx2-gdi-scene` | `gdiscene.exe`'s screen hash equals the hash of the same DLL with every call punting to the image push, then equals it again with fills, copies and DMA pushes hardware; FIFO words per scene reported and falling; DMA used above the threshold | stores per scene |
| `onyx2-stop-desktop` | a bug check after the desktop: STOP text crop equals the boot-time STOP's, idle and during a repaint | |
| `onyx2-stop-cut` | a bug check forced inside an `X_PIX_WRITE` (and, later, a GL run) still shows the STOP, and the trace shows exactly the owed words padded, none more | words padded |
| `onyx2-gl-scene` | `glscene.exe` reports our `GL_RENDERER`; exact-coverage primitives hash equal to `gl-core`'s rasteriser; the rest compared with a recorded bound on channel difference printed as a counter; double-buffered swap through `RETRACE_SEQID`; two processes drawing at once and the context switches counted | tokens per frame, switches |
| `ss3dfo` 60 s | no STOP with two GL windows over the desktop | |

On the model. QEMU's `sgi-kona` accepts the firmware load and does not run it, and renders what the stock IRIX server and `libGLcore` push, to a documented limited subset (the limited desktop contract in Launcher's `docs/designs/infinitereality-desktop-subset.md`); which X tokens and GL tokens the model implements, and whether it drops its textport grammar after a load, are not checked. Both change what a pass means. A hook the model does not draw must still punt correctly (so the scene hash is the evidence), and every hardware-path claim needs the model's trace of token classes to show the DLL used the path, not only the pixels. The model's GL renderer is its own and agrees with `gl-core` only where OpenGL fixes the pixels, which is why the GL scene's hash is limited to exact-coverage primitives. A pass on the model says the driver and the model agree, never that a pipe accepts the stream ([graphics section 7](graphics.md#7-shared-knowledge-with-the-iris-and-qemu-engines)).

## 11. What is reused and what is new

### 11.1 Reused as they stand

| Piece | Use |
|---|---|
| `gdi-core`: `Platform`, `Chip`, `Dirty`, `Counted`, the `Drv*` entry points, `ESC_STATS`, `ESC_RESET`, `ESC_SAY`, `IOCTL_SAY`, mode enumeration through the miniport, `describe` and the GL escapes' plumbing | the whole DLL shell; `Chip::push`, `fill`, `copy`, `glyphs`, `set_pointer` are the hardware hooks of section 6.1 |
| `gl-core`: the state machine, `slots` (336 entries), `scene`, the CPU rasteriser | the ICD's API layer and its reference renderer |
| `crates/hal-display`'s `Head` trait and the HAL pattern of [hal-boot-display](hal-boot-display.md) | the textport head and the post-driver path |
| `mmio`, `nt-mem`, `nt-bindings`, `tools/toolchain` (display DLL, user DLL, `check-videoport`), `tools/defs-pin`, `tools/bootcheck` | build, pin and check |
| The Newport pattern: private `IOCTL_REGS` returning pointers and the lane rule, `IOCTL_SAY` | the miniport/DLL channel |

### 11.2 New, specific to this head

`crates/kona`. Built: the writer over `cmd-core` with the wire-length table and the pad, the lane probe, XG attach, map RAM test, and the `push` and `fill` hooks (copies, text, patterns, the pointer and the 8-bit palette are declined, so the platform pushes them). Not built: the textport head and sender, the firmware loader, the config reader, the copy and text emitters, the pixel-mode set-up (the recorded words are taken on trust), the display-request and combination builders, the context and swap sequences, the GL call senders. `crates/kona-defs`: built, kona's generated Rust at a pin, with the XG and microcode-file headers and without the DG and GE ones (K14). Not built: `drivers/kona` (`kona.sys`), `drivers/kona-dll`, `drivers/kona-gl`.

### 11.3 New shared pieces this head wants

Replaced by [graphics-shared](graphics-shared.md), which settles each piece: the command writer with word accounting in `cmd-core` ([section 7](graphics-shared.md#7-the-command-layer-cmd-core)), the mirror's memory (5.2), the pre-mode `prepare` hook (5.1), the window and clip tracker (5.5), the back-end traits (6.2), the escape set (8), the firmware and video-format readers in `file-core` (9 and 10). The old list is in `git show 9299e33b:docs/designs/graphics-kona.md`.

## 12. Order of work

These are the steps of graphics step 13 for this family. Letters are steps and `K` numbers are the requests of section 9. Each step has a proof and lands only with its check green. The order across families is [graphics-shared section 16](graphics-shared.md#16-implementation-order-every-family-at-once).

| Step | Work | Proof | Needs |
|---|---|---|---|
| A | The HAL asks of section 3.3 items 1 and 2 (identify the pipe, one more wired page); the textport head in `hal-display` | `onyx2-stop7b` | origint's `onyx2-rack` boot; nothing from graphics-arch |
| B | `crates/kona`, the `kona-defs` pin, the writer, the lane probe, the XG attach, the map RAM test; no firmware | host tests; the model's trace of the attach writes in order; the probe passes on the model | A; K14 for the XG definitions (hand-written until then, flagged) |
| C | Firmware load from the user's media, configuration read, `PIPE_SETUP` | `onyx2-desktop` stage 1: the trace shows the load order and the pipe answers a probe command | B; K2; open question 3 |
| D | The desktop: pixel mode, templates, image-write push by FIFO, then by DMA, at the stored mode | `onyx2-desktop`, then `onyx2-gdi-scene` with every call punting | C; K1; open question 2 |
| E | Fills and copies, then text and patterns | `onyx2-gdi-scene` hash equal to the punting build, FIFO words falling | D; K10 for text and patterns |
| F | STOP over the desktop, idle and mid-repaint; the cut-command pad | `onyx2-stop-desktop`, `onyx2-stop-cut` | D |
| G | The shared back-end trait and escape set in `gl-core` and `gdi-core` (shared with every board head: [graphics-shared](graphics-shared.md) sections 5.5, 6.2 and 8); the window and DID handling in `kona.dll` | host tests; Newport's `indy-gl-scene` unchanged | E; K6 |
| H | The ICD on the pipe: one context, the observed GL rows, swap by sequence number; the forced bug check mid-run | `onyx2-gl-scene` with one process; `onyx2-stop-cut` over a GL run | G; K7 (first families); K8 |
| I | Contexts, memory pools, textures, read-back, display lists | `onyx2-gl-scene` with two processes; `ss3dfo` | H; K7 (the rest) |
| J | The video interrupt (HAL levels), the hardware cursor, interrupt-driven swap and DMA waits | cursor crop hash; polls fall to zero | HAL item 3 of section 3.3 |
| K | Modes from `.vfo` and `.cmb` files, and the 8-bit palette path | `onyx2-gdi-scene` at a second size and at 8 bits | J; K9; K11; the format reader |
| L | Onyx 350 and Onyx 3000 on the IP35 HAL | their own checks | the IP35 HAL; K5 |

Built so far: step B's chip-crate parts (the model trace and the `onyx2-*` checks have not run) and the FIFO push and fills of D and E, host tests only. Still open in that code: K1 (the pixel mode is unassembled), K3 (byte order) and K15 (box edges) ([crate README](../../crates/kona/README.md)).

Steps A to C need no hardware answer beyond K2 and the byte-order probe. Steps D and onward need K1.

## 13. Open questions for the owner and the HAL

1. **How the miniport learns the pipe's widget and node.** A HAL-defined bus-data type the miniport reads through the port library, or a registry value the disk preparation writes from the same platform words. The first keeps one source of truth; the second needs nothing from the HAL.
2. **Pinned, physically known memory from a display DLL or miniport on NT 4.0 MIPS**, in 16 KiB aligned pieces. Which videoprt or win32k services give it, and whether the import check's allow-list can take them. Shared spike S2 answered it: `MmAllocateContiguousMemory` and `MmGetPhysicalAddress`, aligned by over-allocating ([graphics-shared, section 18](graphics-shared.md#18-open-questions-and-spikes)).
3. **Reading the user's firmware and format files at boot.** A video miniport has no file service. Shared spike S3 answered it on the O2: the miniport's `ZwCreateFile` by ARC path at start-up, the display DLL's `EngLoadModule` for files under `\WINNT\system32` ([graphics-shared, section 18](graphics-shared.md#18-open-questions-and-spikes)); the Origin 200 itself was not run. [Graphics-shared section 17](graphics-shared.md#17-owner-decisions) item 6 has disk preparation copy the files and the driver read them.
4. **A mapped command buffer for the ICD**: answered by spike S1 (section 7.3). Not needed for the first ICD.
5. **Names.** `onyx2-stop7b`, `onyx2-desktop`, `onyx2-stop-desktop`, `onyx2-stop-cut` and the crate `crates/kona-defs` go to the owner ([D-0037](../decisions/D-0037-graphics-driver-names.md): naming goes to the owner).
6. **Scope of the model proofs.** Whether to ask for the model's token-class trace as a launcher output so tests need not parse the serial log; a request to the QEMU owner, since the model is theirs.

## Links

- [graphics](graphics.md), [big-iron-graphics](big-iron-graphics.md), [hal-boot-display](hal-boot-display.md), [origint](origint-nt-platform.md), [ip35-family](ip35-family.md)
- [nt-opengl-icd-era](../research/nt-opengl-icd-era.md)
- [D-0033](../decisions/D-0033-own-display-dll-per-head.md), [D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md), [D-0035](../decisions/D-0035-register-definitions-are-generated.md), [D-0036](../decisions/D-0036-full-opengl-icd-on-every-head.md), [D-0037](../decisions/D-0037-graphics-driver-names.md)
- [`gdi-core`](../../crates/gdi-core/README.md), [`gl-core`](../../crates/gl-core/README.md)
