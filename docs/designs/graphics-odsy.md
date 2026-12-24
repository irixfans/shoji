# VPro (Odyssey) graphics under NT 4.0: miniport, display driver and OpenGL driver

Status: design, with steps 1 and 2 of section 10 built and run on the bench. The `odsy` chip crate over `odsy-defs` has the widget probe, the FIFO
writer, the quad fill and PIO cell words, the console driver's set-up words and a `gdi-core` head, tested on the host ([crates/odsy](../../crates/odsy/README.md));
`odsy.sys` and `odsy.dll` ([drivers/odsy](../../drivers/odsy/README.md), [drivers/odsy-dll](../../drivers/odsy-dll/README.md)) take the board as the firmware left it and
draw NT 4.0 on it at 1280 x 1024 x 32, every call but the fill punting to the PIO cell push: `octane2-vpro-desktop` reaches a logged-in desktop on QEMU's V12
([graphics notebook](../notebooks/graphics.md#2026-12-04-nt-40-reaches-a-desktop-on-a-v12-octane2-vpro-desktop)). The firmware's part is the bench stage's, without
SGI's microcode or timing tables (section 4.2). `odsygl.dll`, the takeback and every IP35 host do not exist. `.vfo` modes are built (the two-wire clock port included) and never set on a board or the model. `fuel-prom-desktop` still runs
on QEMU's VGA card ([notebook](../notebooks/graphics.md#2026-11-29-which-emulator-boots-nt-40-with-each-heads-board-present)).
It details step 12 of [graphics section 8](graphics.md#8-order-of-work-and-proofs) for VPro
(the V6, V8, V10 and V12 boards of the Octane2, Fuel, Tezro and Onyx 350) and answers the part of
[big-iron-graphics section 5](big-iron-graphics.md#5-vpro-odyssey) that was left at "command FIFO and PIO rectangles". The shape follows
[D-0033](../decisions/D-0033-own-display-dll-per-head.md) to [D-0037](../decisions/D-0037-graphics-driver-names.md). The target is real
hardware: the drivers feed the board's command FIFO, load its microcode, switch its contexts and take it back for a STOP screen. A CPU
rasteriser is only the fallback inside the ICD.

## 1. Answer first

| Image | Name | Role | Built on |
|---|---|---|---|
| Miniport | `odsy.sys` | finds the board, brings it up or inherits the PROM's state, sets modes from video format files, owns the command FIFO writer, the context switch, DMA, interrupts and the takeback | the chip crate `odsy` over `odsy-defs` |
| Display DLL | `odsy.dll` | GDI hooks over a cached mirror: board fills and copies, image push by PIO then DMA | `gdi-core` (reused), `odsy::gdi` in the chip crate |
| OpenGL ICD | `odsygl.dll` | the whole OpenGL 1.1 API and state, then the board's own geometry and raster by command words | `gl-core` (reused for state and API), a hardware-geometry back end (new) |

Decisions this page makes, each argued below:

- **The command path is a word stream, not command DMA.** VPro takes commands as 32-bit stores to a FIFO port; DMA exists only for pixel and
  texture transfers by 128-byte descriptors (section 3). So the ICD fills a non-paged ring of command words that the miniport maps into the
  process, and the kernel half copies a closed range into the FIFO, gated by the status poll (sections 4.3, 6.2). The user never maps the board.
- **First version polls.** Status bit 17 gates every burst, as OpenBSD's console does. Interrupts, credits and a mapped user FIFO come
  only on a measurement (sections 4.3, 4.4).
- **Inherit the PROM's state first, bring up from power-on second.** Both PROMs run the full start-up when the console is graphics, so the first
  driver starts from a board that has microcode, FIFO marks and timing. The power-on path is the same code as the takeback and is needed
  anyway for the STOP screen (sections 4.2, 7).
- **The STOP hand-back is a full board reset and re-initialisation, as IRIX's own crash path does.** No padding of a command cut short:
  IRIX never pads, and the board's reaction is unknown. This overrides the pad rule that [graphics section 6](graphics.md#6-hand-off-and-stop-screens)
  gives InfiniteReality (section 7).
- **The ICD back end sits above the rasteriser.** The board does transform, lighting, clip, raster, texture and blend itself, so `gl-core`'s
  per-triangle replacement point is too low. A back-end trait at begin, attribute, end and state-change level is the new shared piece
  (section 9).
- **Modes come from the user's `.vfo` files**, read at disk preparation and at run time, converted to the board's 320-byte timing structure by a
  map that is now established (section 4.6). The first mode is 1280x1024 at 60 Hz, 32 bits.

What blocks real hardware, in order: the byte lanes of 32-bit and 64-bit stores from a little-endian CPU into an XIO widget (V1, unknown, and
no document can settle it); the board's side of DMA (V4); the field layouts of the GL state blocks and the drawable and swap words (V8, V9).
None blocks the first steps, which only need what OpenBSD's text console already proves on real boards.

## 2. Rules and sources

Ratings are the six defined in [big-iron-graphics section 2](big-iron-graphics.md#2-rules-and-sources): established, observed, software
expectation, inferred, approximation, unknown. The odsy repository grades what a shipped binary does as "established"; here that is **observed** unless a published document is cited, and what
the hardware must do for that binary to work is a **software expectation**. Nothing here is a hardware measurement and no run is on silicon.

Sources follow [D-0016](../decisions/D-0016-driver-sources-ruling-24.md). Read for this page:

| Tag | Repository and commit | Read |
|---|---|---|
| odsy | `odsy` `cbc235a0` | `README.md`, `devices/{board,buzz,dma,display}/README.md`, `devices/board/interrupts-fifo-reset.md`, `devices/board/widget-placement.md`, `devices/buzz/rectangle-write.md`, `software/kernel/{bringup-without-prom,kernel,ioctls}.md`, `software/firmware/prom-board-handoff.md`, `software/opengl/opengl.md`, `software/ucode/buzz_ucode.md`, `software/video/{display-files,video-format-sources}.md`; generated definitions `generated/rust` (crate `odsy-defs`) by name only |
| cobalt | `cobalt` `ee393a3` | `software/windows/nt-opengl-icd.md`, `opengl-escapes.md`; `devices/cobalt-graphics/family-comparison.md` section 5 |
| kudzu | `kudzu` `e185912` | `software/video/video-format-files.md` |
| chips | `chips` `92a0517c` | `platforms/ip35/xio-graphics-dma.md` |
| shoji | `3f90790d` | [graphics](graphics.md), [big-iron-graphics](big-iron-graphics.md), [nt-opengl-icd-era](../research/nt-opengl-icd-era.md), D-0033 to D-0037, [the graphics notebook](../notebooks/graphics.md), `crates/{gdi-core,gl-core,crime,newport}`, `drivers/{newport*,crime*,glscene,gdiscene}` |
| OpenBSD | `7011342f6a72` | through odsy's cross-check table only: `sys/arch/sgi/xbow/odyssey.c`, `odysseyreg.h` |
| QEMU | `sgi-origami` `ef0dfe233d2` | `docs/system/mips/sgi/hardware/odyssey.rst` only, as a test bench |

The Visual Workstation notes in cobalt describe an x86 board with a packet-fetching engine. They give the era's three-image split and the
kernel-half duties (section 6), and nothing about VPro's hardware. Where this page borrows from them it says so.

Not opened: `refs/irix-source`, any odsy or cobalt submodule or binary, leaked Windows source, the WRK. Exposure to disclose: several odsy pages
(the FIFO depth and water marks, the abort register fields, the crash path in `interrupts-fifo-reset.md`) rest in part on the odsy authors'
reading of IRIX 6.5.7 library and kernel source, and quote that source's identifiers.
This page restates the facts in its own words and names registers by role (the abort register, the flow-control clear). The only
identifier it keeps is `odsyLowLevelReset`, a symbol of the shipped binaries, to locate the reset. The run tool's decision D-0038 lets implementers read the RE
repositories, so the exposure is the repositories', not new.

## 3. What the board offers a driver

| Fact | Rating and source |
|---|---|
| Widget part `0xc013`, manufacturer `0x23`, revision nibble 1 to 3 or 9 to 15 accepted by the shipped driver. Placement: widget 11 (Octane, Octane2; 9 on two Octane captures), 13 (Fuel), 12 (Tezro, Onyx 350, Origin 350) | observed (driver); established for placement (40, 31, 12, 5 and 1 published `hinv` captures; odsy `widget-placement.md`) |
| Register window `0x401000` bytes from widget offset 0: PIO registers, a command FIFO port at `+0x110000`, a user FIFO window at `+0x100000`, the context-switch port at `+0x118000`, windows at `+0x120000` and `+0x200000`, the display FIFO port at `+0x400000` | observed (`gf_OdsyMapGfx` maps them for a client; the first two for every client, the other six only for a client whose flag word has bit 5 set) |
| Command words: class 1, bits 9:0 block id, 13:10 operand count, bit 14 primitive. Every word is a 32-bit store; the FIFO is sequenced, not addressed. `+0x110000` is the kernel's port, `+0x100000` is inferred to take the same words for a client | observed (kernel and X module constants); inferred for `+0x100000` (odsy `buzz/README.md` section 9) |
| FIFO is 128 KB of board memory, 32,768 words, low water 24,144, high water 32,192, set by six stores. Status0 `+0x1064` bit 17 is "below low water", bit 15 "above high water", bit 16 empty. Level in `+0x106c` bits 15:7 | inferred (the numbers fit the stored values exactly; the roles are strong inference); bit names established from the driver's decode tables |
| The host chip also limits a writer: a credit window of at most 256 doublewords, managed in HEART registers on IP30 and a Bedrock block on IP35. Board side: `+0x1074` (flow configuration), `+0x107c` (flow off), `+0x1084` pulsed 0, 1, 0 (flow-control clear) | observed (IRIX); the host-chip registers are the HAL's and chips' |
| Interrupts: five sources (crossbar error, flags, DMA, retrace, soft sync), routed by 0x34, 0x3c, 0x5c, 0x1034, 0x1044, 0x104c, 0x1054, 0x105c. The host picks vector and target at attach | observed (stores); routing on HEART and Bedrock is unknown |
| Board memory 32 to 128 MB, sized by the strap word `+0x106c` bits 31:30; frame buffers in 16x16 tiles (8 KB for 32-bit pixels); not host-addressable | observed (strap decode, `odsyConfigFb`); no host-addressable pixels: inferred from a negative |
| Host to board pixels by descriptor DMA: a 128-byte entry (32-byte header, up to 12 page entries of at most 16 KB, at most `0x24000` bytes), kicked by two 64-bit stores of the entry's physical address to the FIFO port, completed by a 16-bit tag the board writes into a host page | observed (driver side); the board's side is unknown |
| Display timing and scan-out through the display FIFO port in 64-bit stores: a header word then a data word, type 3 applies at once, type 7 waits for the next frame. Clock parts on two I2C buses | observed |
| Context save: a doubleword to `+0x118000` asks the board to dump its context into a host record whose physical address was stored to `+0x4004`/`+0x400c`; the board is inferred to write a completion word | observed (driver side); inferred (board side) |
| The board holds one microcode program of 2048 instructions loaded by `odsyInitCfifo` (27,196 bytes in the array); a fuller 33,528-byte build ships as `buzz_xform.bin` and IRIX's `gfxinit` loads it after the array | observed (odsy `buzz_ucode.md`) |

The widget's request for host memory carries the host physical address unchanged, with the node number from bit 33 on IP35 (width unknown):
established for the host side, chips `92a0517c`; odsy's `devices/dma` agrees. The VPro-side address form on IP35 is open (V4).

## 4. The miniport, `odsy.sys`

### 4.1 Finding and mapping

The ARC stage describes the board in a display node ([big-iron 3.2](big-iron-graphics.md#32-where-the-board-sits)); the HAL maps the widget through
an address-space-1 pointer backed by a wired entry, as for the other heads. The miniport asks the HAL for that mapping, reads the widget
identity at `+0x04`, accepts part `0xc013` and manufacturer `0x23`, and refuses any other revision nibble than the shipped driver does. It
needs the whole `0x410000` bytes (OpenBSD maps `0x410000`, IRIX `0x401000`). On the IP35 machines the widget's PIO flags need host-chip
calls the shipped driver makes (a widget flag and a strict PIO-ordering mode, odsy `bringup-without-prom.md` step 1). Their effect belongs to
Bedrock and XBridge and is unknown here, so the HAL, not this driver, owns them (request to chips: V3).

A second board (the shipped scan looks for two) is a second instance of the miniport; no state is shared between boards.

### 4.2 Bring-up: inherit, then the whole path

**Inherit (first).** On the bench the Octane2 has no PROM: the stage (`devarc` with feature `vpro`) stands in for its graphics-console install, using
`odsy::startup` (reset, command FIFO set-up and self-test, scan-out surfaces and size) and leaving out the microcode array and the timing tables, which are SGI's data and
which QEMU's model does not need. `odsy.sys` then sends the console driver's set-up words (`odsy::setup`). When the console is graphics, both PROMs leave the board with the built-in microcode loaded, the FIFO marks set, flow
control off, 1280x1024 scan-out at 60 Hz (or 72 Hz with `monitor=72hz` on variant-1 boards) and the cursor tables loaded (odsy
`prom-board-handoff.md`; observed in both PROM images). The miniport checks the identity word, reads the strap word, polls status bit 16 with a
bound and uses the board. A board found down (serial console: reset and quiet) makes `odsy.sys` fail to start and leaves the HAL's serial console, as the
HAL head does ([big-iron 3.3](big-iron-graphics.md#33-what-a-hal-boot-display-backend-needs)). That a serial console leaves the board down is
inferred: odsy did not trace the console variable to the end, and the IP35 case was not examined.

**From power-on (second, and the takeback).** odsy's `bringup-without-prom.md` gives the ordered list with every delay: link and abort reset,
strap and memory sizing, display back-end set-up over I2C with the default timing, interrupt and engine registers zeroed, the memory
configuration word, flow-control clear, FIFO set-up, microcode load, the timing in two passes, the stored 4,165-word command stream, the
textport state. It is observed as a sequence on the IP35 kernel, both PROMs and (in part) the IP30 kernel. Rules we take from it:

- Copy one reset sequence whole, the kernel's or a PROM's, and do not mix them. They differ in three steps (the widget `+0x24` store and its wait,
  the separate `+0x1004` store, the last memory-configuration store) and in the delay after the `0x200` store to `+0x100c` (200 ms in the
  PROMs, 1 s in the kernels). Take the host's own kernel: on IP35 its one form, on IP30 the one that picks the `0x200` form or the older
  six-bit form by a field of the host chip's identity word (a revision above 4 takes `0x200`).
- The microcode check is part of the sequence: after the `0x10046` word and 2 ms, a read of `+0x201594` must give `0x003d0046`, else the load
  is abandoned and the whole reset repeats (the kernel tries up to six times, the PROM once).
- Every IRIX wait is unbounded. Ours are bounded (a timeout per wait, a total budget for the sequence) and report which step failed.

The microcode is SGI's: the array (27,196 bytes) and the file `buzz_xform.bin` come from the user's IRIX media by the disk preparation step,
named by a registry value, never shipped or committed ([D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md)).
The miniport holds the array in non-paged memory for the life of the driver, because the STOP takeback needs it with no file system.

**Which program the ICD needs is open (V7).** On shipped systems the array always loads first and `gfxinit` then downloads the file. The
text console needs only entries below record 1800. A fuller GL pipeline may need routines of the file, and the file's routines above record
1799 are paged into a window by the library and kernel (odsy `buzz_ucode.md`). Until V7 is answered the ICD's first version loads both,
as IRIX does, and the paging protocol is a request. Whether the board accepts the file at start-up in place of the array is unknown, so we never try.

### 4.3 The command FIFO writer

This is the piece Cobalt has no analogue for. Cobalt's engine fetches packets from host memory; VPro's FIFO is written by the CPU.

The writer is one routine in the chip crate, used by the miniport (its own state words, the takeback), by the display DLL (2D batches) and by
the kernel half of the ICD (submitted ranges):

1. Burst in at most `B` words (first value 1,024, from the inferred depth: after status bit 17 reads set the FIFO holds under 24,144 words,
   which leaves over 8,000 words of room, so 1,024 plus the host window's 512 posted words stays well inside; the value is a measurement
   target, not a derived limit).
2. Before each burst, poll status0 bit 17 until set. Bounded (OpenBSD's bound is 1 s of 1 microsecond polls). On timeout the board is treated as
   wedged: take the takeback path, never spin forever.
3. Each store is a 32-bit uncached store followed by a `sync`, as every shipped store is. Whether the `sync` per word can drop to one per burst
   is a measurement (section 10, step 6), not an assumption.
4. A running count of words sent and the framing position (count field of the open command) goes into the shared block of section 7. The count
   is for diagnosis and the STOP path, not for recovery.

Why polling and not credits: OpenBSD's text console runs on real boards without attaching the host's flow control and without interrupts
(software expectation), and a full FIFO's behaviour is unknown (what a store to a full FIFO does is open, V3), so the writer must never find
it full. The shipped path attaches HEART credits on IP30 and a Bedrock block on IP35 so the host holds a writer; those are host-chip
registers outside this miniport's mapping. If measurement shows the status poll costs too much on board geometry streams, the next step is the
host credit mechanism through the HAL, which needs V3.

**Byte lanes (V1).** The FIFO takes 32-bit words and the display FIFO 64-bit stores (a header word upper half first, then data). Which half
of the doubleword a 32-bit store lands on for a little-endian CPU, and whether 64-bit stores arrive in the order the board expects, is
unknown and no document can settle it: no little-endian machine had VPro. The design handles it the way Newport's does: the chip crate takes
a `Lanes` rule chosen at open, with the two candidate rules (store at the address, store at address xor 4). The choice is made by the board's own
ready word: the microcode load must see `0x003d0046` at `+0x201594`, and a wrong lane breaks that sequence (the check was observed in both
kernels and both PROMs; that it discriminates lanes is **inferred**). The miniport tries the rule the HAL reports first and the other on
failure, after a reset. QEMU's model recognises that nine-store sequence by match, an approximation, so the QEMU bench cannot prove the probe
and will accept either rule if both are wired; the probe's test on QEMU is that a wrong rule is refused.

### 4.4 Interrupts and the retrace

**IP35 allocation (written, not run in a guest).** The stage's display node (version 2) carries the Bedrock's allocation: levels 10 to 14 (the kernel keeps 0 to 9, so a node's first five requests get these; **software expectation**), each source's message addressed to `PI_INT_PEND_MOD` of the node (`0x0000_8000_0180_0090 + (nasid << 39)`, **established** from the allocator code), the host widget as target, and the flags source's level (11) and vector (0x2b) as the video port's interrupt. The HAL maps levels 10 to 14 to vectors 0x2a to 0x2e and drops the Hub bit itself before the handler runs, because what clears a routed source at the Bedrock is **unknown**. Which enable bit and header group belong to which of the DMA, retrace and software-sync sources is **inferred** (counts only), so those three stay disabled.

The first version enables none. The five sources are routed by the host at attach (a vector and a target per source, one address pair per group) and need the HAL's XIO interrupt allocation for the Octane (HEART) and IP35
(Bedrock): unknown, request V12. Needed later for: swap at retrace (flag 3), DMA completion (source 2, the tag is polled meanwhile),
the FIFO watchdog (flag 9 and 25). Polling covers each: the DMA tag halfword, `+0x10d4` read-back for swap, status bits for the FIFO.

### 4.5 DMA

Pixel and texture transfers use the descriptor path of odsy `devices/dma/README.md` and `devices/buzz/rectangle-write.md`. The miniport builds
the 128-byte entries itself from a locked, mapped user or kernel buffer: header (drawable code, rectangle, row stride and bytes, format and
type, direction bit 24), then up to twelve page entries (`PAGE_W0`, `PAGE_W1` of `odsy-defs`). User code never supplies a descriptor or a
kick word, so a client cannot aim the board's DMA. The kick is the pair of 64-bit stores of section 3, one per entry, after `0x800` to
`+0x101c`. The address is the CPU physical address, unconverted, on IP30 and IP35 alike (established host side). The tag
(`0x5a00 | counter`) is polled in a host page that the miniport allocated non-paged and gave to the board by `+0x4034`/`+0x403c`.

Open: whether the board accepts a write with no drawable bound (V4); the DMA path stays behind PIO until it is settled, because the PIO rectangle
write is the one grammar that has run on real boards. Cache coherence for a user buffer (flush before a write, invalidate after a read) is an
NT operation the miniport must call; whether the host chip needs it on IP30 and IP35 is unknown (V4).

### 4.6 Modes and the video format files

[D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md) puts SGI's format files on the user's media. For VPro the
chain is fully read in our repositories (answering graphics request G5 for this board):

- The 71 `ODSY/vof/*.vfo` files (the 6.5.30m install) are the XDR container of kudzu `video-format-files.md`: magic `sdb `, big-endian words, a
  symbol directory looked up by name. A reader is about thirty lines and knows no board. Observed (established by kudzu: 486 of 487 files
  parse; the one failure is a diagnostics copy).
- odsy `display/README.md` gives the map from `.vfo` fields to the kernel's 320-byte timing structure, offset by offset: 49 name lookups, the
  frame and line tables (copied at structure offsets 0 to 24), the clock-part register bytes for the two parts (I2C `0x26` and `0x58`), the
  VTG, genlock, DAC and data-path words, the active width and height. Observed for every offset; what each field does in the chip is not
  needed to copy it.
- The loader sends it through the display FIFO as type-3 words: frame table at display address `0x2400`, line table at `0x2000`, then the
  words of that table, with the clock parts written over I2C with the delays of the shipped loader (display README).

So the miniport reads `.vfo` files from a data directory the disk preparation step filled (the kudzu recommendation: extract once in user mode,
read in the driver; the driver parses no EFS or inst archive). It refuses a file whose `DisplayArchitecture` is not `ODY_VTG`. Modes offered:
only those with a file present. Without files it offers the PROM's single mode (1280x1024, 60 Hz), as D-0034 requires, and the HAL's text mode
stays the boot mode that `HwResetHw` returns to ([graphics 6](graphics.md#6-hand-off-and-stop-screens)).

Not needed for the first step and open: dual-channel `2@...` formats and the compositor (`STINGRAY`, not on the owner's boards), full-screen stereo,
framelock, DVI on IP35, the Fuel's and Onyx 350's digital output (odsy `odsy_dvi` is read, not exercised).

**Pixel formats.** Depth is a property of the frame-buffer configuration (`odsyConfigFb`: bytes per pixel 4, 2 or 1 select the tile divisor) and of
per-window display-mode words (`0x2900` to `0x291f`). First mode: 32 bits per pixel, 8 bits per channel, a pixel is red in bits 7:0, green in
15:8, blue in 23:16 (software expectation, OpenBSD; the board's "ABGR bytes" code 0xc). 8-bit colour index (visual id 0x10, colour map in the
display FIFO's lookup RAM `0x0000` to `0x1fff`, 30-bit entries) is the second mode. A 16-bit mode is not offered: odsy's visual table has no
16-bit scan-out visual (odsy `display/README.md`, "Which visuals a board offers").

## 5. The display DLL, `odsy.dll`

`odsy.dll` is `gdi-core` plus `odsy::gdi`, a head in the chip crate that implements `gdi_core::Chip`. The mirror model of
[graphics 3.2](graphics.md#32-the-mirror-model-and-the-calls-hooked) applies unchanged: VPro has no host-addressable pixels, so every read is
served from the mirror and a push is the only way a pixel reaches the board.

### 5.1 Which Drv calls reach the hardware

| Hook | Board path | First version |
|---|---|---|
| `DrvBitBlt`, `DrvPaint`, `DrvStrokePath` and `DrvFillPath` as fills | a solid quad per rectangle: begin `0x14400` operand 7, colour word `0xc580cc08` with three operands, four `0x8080c800` vertices with x and y, end `0x14001`. 19 words, then the 4-word quick settle group | built. A software expectation (OpenBSD fills with exactly this) and an observed shape (the X module's `odsyPolyFillRectSolid`) |
| `DrvCopyBits` screen to screen, `DrvBitBlt` with `SRCCOPY` | the eight-word class-0 copy (id `0x031`) after block `0x258` with `0x00120000` and block `0x053`, source and destination as x low and y high (OpenBSD's copy) | built. Observed (X module's `odsyCopyRectBody`; semantics inferred); the board's behaviour on overlapping rectangles is unknown, so overlapping copies, and any outside the 16-bit operand fields, are declined and pushed |
| `DrvCopyBits` host to screen, large images | descriptor DMA (section 4.5) | after V4; until then PIO |
| image pushes and every punt | the PIO rectangle write cut into cells at most 16 pixels wide: the ten-operand destination, the unnamed pair `0x4570` and `0x71` whose operand carries the row's first burst length in bits 23:20, bursts of at most 14 words led by `0x00014011 \| (n << 10)` | built. About 1.3 words a pixel plus about 60 words of set-up a cell (counted from the page's sequence; inferred). OpenBSD's fixed row operand `0x0fd1104c` counts 13, which QEMU's model takes as the first burst's length, so a 14-pixel burst drew 13; the IRIX form counts the burst (odsy `rectangle-write.md`, established for both senders; the board's reading is inferred) |
| `DrvTextOut` | cell push first (built; glyphs punt); later the stipple route (blocks `0x04e`, `0x04f`, `0x03f` and a quad), which the X module's terminal-emulator path uses | `glyph_accel` false at first. Which stipple bit is which pixel is unknown (odsy `opengl.md`), so the stipple waits for V6 |
| `DrvSetPointerShape`, `DrvMovePointer` | decline at first: the engine draws the pointer into the mirror and the push follows | later the board cursor through the display FIFO (32x32 glyph at 4 bits, alpha at 2 bits, 15 colours at `0x2590`, position at `0x2580`, control at `0x2581`). The glyph half is observed; alpha codes 1 and 2 and the control word's fields are unknown (V6) |
| `DrvSetPalette` | colour-map entries by display FIFO type-3 writes (8-bit mode only) | with the 8-bit mode |
| `DrvStretchBlt`, `DrvPlgBlt` | not hooked, as everywhere | |

A hardware fill needs raster state the shipped senders set first: window descriptor `0x04b`, drawable `0x017`, logic op `0x022`, raster mode
`0x004`, draw mask `0x024`, and colour-mode select words `0x22008000`/`0x23008002` (odsy `opengl.md`, "State sent before any draw"). The
DLL sends the minimal set OpenBSD sends (the state generation below is not built: the DLL draws on the state the console driver left). Because the ICD changes the same state, the DLL carries a **state generation** (section 6.4):
a counter the miniport bumps at every context switch, compared with the generation the DLL last sent. A mismatch makes the next batch resend the
state. This is cheap and removes any assumption about what another context left.

**Push arithmetic** (for 16-pixel cells). A full-screen push at 1280x1024x32 by PIO is 1,310,720 pixels at 21 words per 16 (1.3125) plus 80 cells of about 65 words of set-up:
about 1.73 million 32-bit uncached stores. Newport's packed 8-bit push sends a quarter of a store per pixel
([graphics notebook](../notebooks/graphics.md#2026-11-27-the-vc2-cursor-and-packed-image-pushes)), so VPro pays over five times as many stores
a pixel. The count is inferred from the word grammar, not measured. It is why fills and copies matter and why the DMA path is worth the V4 answer.

### 5.2 Modes, `DrvAssertMode` and the mirror

The miniport sets the mode. The mirror's channel order is a choice. The board's own (red in bits 7:0) makes the push a straight copy and declares the masks `0xff`,
`0xff00` and `0xff0000` to GDI. NT's usual `0x00RRGGBB` needs a swizzle in the push. Pushes are bound by bus stores, so the board's order goes first;
neither is measured (step 3 counts it). `DrvAssertMode(FALSE)` waits for the board idle
(status bit 16) and leaves the mirror. `DrvAssertMode(TRUE)` pushes it all.

### 5.3 What the DLL does not do

It does not draw into GL windows: those are drawn by the ICD and read back or hidden from the mirror ([graphics 5.4](graphics.md#54-gl-windows-and-the-mirror)).
On VPro a GDI read of a GL window returns the mirror, since there is no host-addressable pixel and the board's read-back path is a DMA
transfer with the unproven binding (V4). Which applications read their own GL window through GDI is unknown, as the parent page says.

## 6. The OpenGL driver, `odsygl.dll`, and its kernel half

### 6.1 What the hardware does and what the CPU keeps

| Stage | Where | Rating and source |
|---|---|---|
| API entry, state machine, display lists, evaluators, pixel-store and texture-object bookkeeping, selection and feedback | host: `gl-core` (the whole of it for state; its raster is the fallback) | |
| Transform, lighting, clip, viewport, rasterisation, texture sampling, blending, depth, stencil, fog, logic ops, antialiasing | board (BUZZ microcode and pipeline) | software expectation: libGLcore sends vertex words and raster-state blocks, no triangles; observed in `libGLcore` senders |
| Raster position, `glDrawPixels` depth, selection and feedback | host (`__glOdysseyRasterPosGeneral` computes it; the board is asked back only for lit or textured raster positions) | observed (odsy `opengl.md`) |
| Vertex arrays, display lists | host expands to the per-vertex words (immediate mode), as the IRIX library does | observed |
| Software fallback | `gl-core`'s CPU rasteriser into a host buffer, pushed through the display DLL's image path | for states with no board encoding yet |

### 6.2 The command stream and the escape set

**Format.** The ICD writes the board's own words into a ring, as libGLcore does. The grammar it needs (odsy `buzz/README.md`, `tokens.md`,
`words.md`): primitive begin `0x14400` with the type as operand and end `0x14001`; attribute words `0x80xxxxxx` for Vertex (opcodes 0x00 to 0x05),
`0xc5...` colour (0x06 to 0x15), `0xc1...` normal, `0xc3...` texture coordinates; slots 6 to 13 for the clipped-vertex and material forms; raster
state blocks by id (alpha test `0x01e`, depth test `0x020`, logic op `0x022`, polygon mode `0x015`, scissor `0x01d`, line stipple `0x048`, polygon
offset `0x058`, polygon stipple `0x04e`/`0x04f`/`0x03f`, fog `0x01a`, mode words `0x004`, `0x005`, `0x006`, write masks `0x052`, texture
`0x013`, `0x016`, `0x01b`, level descriptors `0x280 + i`, blender `0x021`); the settle group (`0x10443` operand 250, two `0x10046`, `0x10019`,
`0x10443` operand 150, four `0x10046`, `0x10443` operand 250, two `0x10046`); sequencer register words
`((0x20 + r) << 24) | 0x8000 | value`. All **established** as values and senders. The per-field meaning is established only for the blocks
named in the rows of the state table below; the rest the library sends as opaque values it computes from GL state.

**The ring.** One non-paged ring per context, allocated by the miniport, mapped into the ICD's process (the miniport allocates; the board
never sees a user address), as Cobalt's packet pools are (software expectation, cobalt `nt-opengl-icd.md`). The ICD fills it and sends
a **submit** escape naming a closed range. A range always ends on a command boundary, so the kernel half never copies a half command. It may end inside a begin and end pair:
the board saves an open primitive at a context switch (inferred, section 6.4). The display DLL checks the range lies inside that context's ring (as SGI's display driver does for
Cobalt) and calls the miniport.

**Why not map the FIFO.** The user FIFO window at `+0x100000` is mapped by IRIX for every client and takes the same words (inferred). A
direct mapping would remove one copy, but (a) [D-0007](../decisions/D-0007-ip27-hal-patches-nothing.md) gave up user mappings of device memory,
(b) IRIX's clients write under a host credit scheme that this driver does not attach, and the effect of an overrun is unknown, and (c) the context
switch must be kernel-ordered. The ring copy is what the ICD kit describes (established) and what Cobalt's driver does. Revisit only if a
measured scene is bound by the copy; the next step would be a mapped user FIFO with credits, which needs V2 (what differs between the two ports)
and V3.

**Validation while copying.** The copy loop reads each word's count field and tracks framing. It refuses, with no board store: the DMA kick
ids (`0xe01`, `0xe03`), any write to the registers and ports outside the pipeline (sequencer registers `0x20` to `0x35` are the ICD's to set
and are allowed; the `0x4000` group and the display FIFO are not reachable from the FIFO anyway), and a range whose last command is cut short.
The framing rule is inferred (a word with a nonzero top byte and bit 23 clear takes no operands, QEMU's reading of traces); a framing
the loop cannot parse is refused whole. This is a safety net with no board proof, graded inferred.

**Escapes.** `OPENGL_GETINFO` and `OPENGL_CMD` are Microsoft's; the sub-escapes are ours. The set, modelled on Cobalt's 0x40 to 0x64 table
(cobalt `software/windows/opengl-escapes.md`), minus everything that exists only for a packet-fetching engine (chain, kick, packet-table loads, drops
as a scheduler type):

| Sub-escape | Does | Cobalt analogue |
|---|---|---|
| create, delete, share | a context record, a ring, a board save record, an `EngCreateDriverObj` for cleanup on process death | `0x42`, `0x43`, `0x46` |
| first set, set, release | first make-current maps the ring and returns its address and size; set binds the window's buffers and clip; release unbinds | `0x41`, `0x40`, `0x44` |
| submit | a closed range of the ring | `0x4d` kick, restated |
| finish | wait for the fence of section 6.4 | `0x4c` |
| clear | window clear for the buffers named; the board path of `gfP_OdsyClearBuffer` (word `0x8f80a92f`), or a quad | `0x4e` |
| swap | the sequence of section 6.5 | `0x48` |
| pixel upload and read-back | descriptor DMA of a locked user buffer, or PIO | `0x4f`, `0x51` |
| buffer create, free, bind, unbind | board memory objects (section 6.6) | `0x53`, `0x54`, `0x55`, `0x56` |
| cache op | flush or invalidate a user range for DMA | `0x50` |
| layer, palette, describe | overlay planes, if offered | `0x47`, `0x4b` |

The display DLL's escape handler runs inside win32k's lock, one thread at a time (established, ICD kit), and so do GDI calls on the same
device: all board writes are single-writer from the DLL's side (inferred for the GDI half). The miniport additionally serialises its own
(HwResetHw excepted, section 7).

### 6.3 Pixel formats and registration

`gdi-core`'s one device pixel format (double-buffered RGBA 8888, 24 depth) is not enough here. VPro's visual table has colour 8, 12, 15, 24 and
30 bit visuals, depth 0 or 24, stencil 0 or 8, single and double buffered, no stereo or multisample on the configurations listed (odsy
`opengl.md`, "10/10/10/2 visuals"). First version offers one: 24-bit RGBA double-buffered, 24-bit depth, 8-bit stencil, in 1280x1024x32.
Later: single-buffered, no-depth and the 10/10/10/2 forms, by a format table the head supplies (a gdi-core change, section 9).
`OpenGLDrivers\odsy = odsygl`, per the ICD kit. `GL_RENDERER` follows what the shipped library prints, `VPRO/<A|B>/<memory MB>` derived from the
strap word and the revision nibble (software expectation from shipped code; the table is in odsy `opengl.md`), in the form of `newptgl`'s (`Launcher ...`), so no one mistakes it for SGI's.

### 6.4 Context switch

The board holds the context. A switch to a different context than the one last submitted from is the miniport's, before the range is copied:

1. Announce the incoming context's save record: its physical address to `+0x4004` (bits 47:32) and `+0x400c` (low 32).
2. Zero the outgoing record's completion word, store the doubleword `(7 << 40) | (slot << 16) | 1` to `+0x118000` (slot of the incoming
   context, 127 for none), `sync`, then poll the completion word with a bound.
3. Send the select word (block `0x050` with the slot field, the primitive begin and end, the two `0x340`/`0x341` writes) as the shipped switch
   does. For the first switch-in of a context, or after a failed save, replay the complete state: transform, raster, geometry engine, restart.
   The replay sets are known as block lists with the shadow offsets they read (odsy `buzz/README.md` section 4 and 8).

Established as the IRIX kernel's sequence (IP30 read in full, IP35 call lists identical). Inferred: the board writes the save record and the
completion word, and saves an open primitive of every type (the kernel carries a restore walker per type). **Unknown**: the record's layout from
the board's side, and the reset values of every drawing state, so **a fresh context always replays everything** and no code relies on a reset
value (odsy `interrupts-fifo-reset.md`, "First switch-in after board start replays everything"). The context's CPU-side shadow, which the
replay reads, lives in the ICD's own state: the ICD keeps the shadow of what it sent, as libGLcore does, and the replay is a ring the ICD
supplies at first set (a "restore" range), not a kernel copy of it. This keeps GL state knowledge in the ICD where `gl-core` has it.

The display DLL is a context too (the X server's role). Its 2D state is small and sent from the generation counter of section 5.1.

**Fence.** A frame ends with block `0x05a` carrying a host slot and a 16-bit token; the board writes the token into a host page, and the
miniport polls the page (observed driver side; the board writing it only after all earlier work is inferred). This is both the finish and the
back-pressure counter (the ICD counts swaps, clears and unbinds per ring and forces a finish past a limit, as Cobalt's wrapper does with its
`droplimit`; borrowed architecture). The tag page is the same mechanism as DMA completion (section 4.5).

### 6.5 Swap, windows and clip

Double buffering is per window id, 0 to 31. Observed: a swap sets or clears the window id's bit in `+0x10c4` and `+0x10cc`, latched at retrace;
`+0x10d4` reads the latched state; `+0x10b4` and `+0x10bc` are pending maps; a swap not completing in 300 retraces is forced; the drawable
descriptor block `0x017` is sent three times around the swap by the library and ioctl 1005 asks the kernel to schedule it. The ids are
assigned by the X server on IRIX (the kernel stores what it is told); here the display DLL assigns them, one per GL window, from its
`WNDOBJ` list (inferred policy; the shipped allocation was not read).

Clip: the board takes four rectangles in block `0x04b` plus the buffer locations in registers `0x608` to `0x60f` and the origin in `0x040`/`0x041`
(odsy `opengl.md`, "The clip push"; sent in that order with the settle group around it). A window with more than four clip rectangles is drawn
once per set of four, as the kit describes for hardware that cannot clip complex regions (established); a submitted range is atomic and
carries no state across sets. Which fields of `0x017` the swap needs, what bit 23 of its third word does and what `0x608` to `0x60f` carry beyond
the buffer select are unknown (V8). A swap is first implemented as a copy (correct for any window; Cobalt's driver copies partly covered tiles): an image copy of the window rectangle by the
board's own copy command (section 5.1), which needs only the 2D grammar. The flip comes after V8.

### 6.6 Buffers, textures and board memory

The IRIX kernel keeps a memory manager of objects over board memory in tile units, committing and paging them to host memory when a small
board fills (`MMalloc`, `MMmakeResident`, `MMxfr`). The miniport needs the same, smaller: a tile-extent allocator over the board's memory after
the FIFO (the first 16 tiles) and the reserved shadow, objects for window buffers (front, back, depth, stencil) and textures, level descriptors
`0x280 + i`, a "resident" flag, and pixel DMA in and out. First version: no paging; allocation fails with `GL_OUT_OF_MEMORY`, and a 32 MB board
offers a texture limit of 512 and a 128 MB board 2048, as the shipped library does (observed). The description words (width in 16-texel tiles,
element size byte, extent address shifted by 5) are established as driver side; the board's use is not (V9).

## 7. The STOP-screen hand-back

The HAL owns the screen before the miniport loads and after a bug check, as [graphics section 6](graphics.md#6-hand-off-and-stop-screens)
sets out. For VPro the in-flight command is not padded.

**What IRIX does (observed).** A panic runs the early console initialisation: a full `odsyReset` (abort pulse to `+0x100c`, widget link reset,
interrupt and engine registers zeroed, memory configuration, flow-control clear pulse `+0x1084` 0, 1, 0), then the textport start (drain wait,
another flow-control clear, `+0x1074` zero, `+0x107c` one, FIFO set-up and microcode load, display timing, the stored stream, textport
state), repeated up to six times if the microcode check fails. A serial console skips all of it. When the board manager dies IRIX does the same.
IRIX never finishes a cut command. The board's reaction to a command stopped between two stores is **unknown** (odsy checked every shipped
route); a pad would rest on that unknown. The takeback is therefore the same as the bring-up from power-on, with bounded waits.

**Built so far (2026-12-05).** The HAL does the restart itself: `TextHead::driver_ran` resets the board and runs `odsy::startup` and `odsy::setup` again, with no microcode and no timing tables (the HAL holds neither), and the miniport sets no `HwResetHw`. `octane2-vpro-stop-cut` and `fuel-vpro-stop-cut` leave a command half-written first (`odsy-cut.dll`'s test escape) and pass on the model. The context save and the slot 127 deselect are not used: the save needs a record address the HAL lacks. On a real board this restart draws nothing until the array and the timing are loaded; that and the stall (a no-op in the HAL, so the reset's pause is not waited) remain.

**`HwResetHw`** (the callback the HAL stores) runs the whole of it:

1. No locks, no allocation, no pageable code, interrupts off, other processors stopped. The microcode array is in non-paged memory (section 4.2).
2. Abort pulse and link reset, with delays as stalls (about 0.4 s on the older form, about 1.2 s on the IP35 form: acceptable on a crash path).
3. The sequence of section 4.2 to a drawable console: reset, FIFO set-up, microcode, timing for the boot mode (the boot-mode timing is the
   1280x1024 60 Hz `.vfo` already converted into the structure, kept non-paged), the 24-bit mode words, gamma.
4. Return. The HAL's head ([hal-boot-display](hal-boot-display.md)) then draws the text by the PIO rectangle write, one cell at a time, after the
   same state words OpenBSD's console sends. After the takeback that state is wholly known, which is why the head needs nothing from the DLL.

The stored 4,165-word stream is SGI's data (a data object in the shipped kernel, present in both PROMs). We do not copy it. OpenBSD's console
rewrites everything it relies on, and the replacement for the stream is the set OpenBSD sends (sequencer registers `0x20` to `0x35`, two
transform tables, the raster blocks, the 32 mode words at `0x2900`, cursor control, gamma ramp), written from odsy's cross-check page.
Whether that set alone gives a drawable console after a reset, with no stream, is unknown: OpenBSD starts from the PROM's already started
board. This is the biggest risk of the takeback and gets its own check (section 10, step 4).

The HAL head's own cold path (serial console, board reset and quiet) is the same sequence: **one shared bring-up module** serves the HAL head,
the miniport at start and `HwResetHw`.

**Shared block.** The miniport allocates a small non-paged block (which board, the writer's lane rule, words sent, whether a store burst is
open, the generation counter) and hands it to the DLL and the ICD's kernel half by private IOCTL at `DrvEnablePDEV`, as the parent page
specifies. With no padding, its use is diagnosis: the STOP check logs whether a burst was open and the post-takeback status is read. On a
timeout of the takeback itself, the HAL falls back to the serial console it never stopped.


## 8. Required facts, status and requests to the graphics reverse-engineering notes

Status of each fact the drivers need, then the gaps as numbered requests (V1 to V12; G1 to G7 are the parent page's).

| Needed for | Fact | Status |
|---|---|---|
| Probe and map | widget identity, placement, window layout | established / observed |
| Text console | PIO rectangle write, state set, settle group, status gating | software expectation (runs on real boards under OpenBSD); several fields unknown |
| Bring-up and takeback | reset order and delays, FIFO set-up, microcode load, timing load, display-mode words | observed as sequences; roles mostly inferred or unknown |
| Modes | `.vfo` container, field to 320-byte structure map, FIFO destinations of each field | established (kudzu, odsy); chip meaning of the fields unknown |
| Command writer | burst gating by status bit 17, no overrun | inferred; overrun behaviour unknown |
| 2D | quad fill, copy command, 16-pixel cells | software expectation / observed |
| GL state | blocks and their fields | partial: see the state table below |
| Context switch | save, select, replay | observed (driver side); board side inferred |
| DMA | descriptor, kick, tag | observed (driver side); board side unknown |
| Swap | per-id registers, retrace latch | observed; semantics inferred |

State table for the first ICD (what block each GL state needs and how known it is; all from odsy `buzz/tokens.md`):

| GL state | Block | Rating |
|---|---|---|
| alpha test, depth function, logic op, polygon mode, line stipple, polygon offset, scissor | `0x01e`, `0x020`, `0x022`, `0x015`, `0x048`, `0x058`, `0x01d` | observed fields (value layouts read from the senders) |
| cull, depth and stencil enables, blend enable, shade model, lighting bits | `0x004` (bits 8, 12, 15, 16, 17) | observed for the listed bits, the rest unknown |
| write masks | `0x052` (stencil mask bits 19:12, depth write bit 24, colour mask) | observed |
| fog | `0x01a` (colour, cubic function) | software expectation for the form; the arithmetic is unknown |
| blend equation and factors | `0x021` | observed word layout; rounding unknown |
| texture environment, modes, LOD, level descriptors | `0x01b`, `0x016`, `0x013`, `0x280 + i` | partly observed; filtering weights unknown |
| lights, materials | attribute slots 6 to 13, `0x01c`, per-light scalar packets | software expectation; the layouts of the light and material blocks are the open part |
| matrices, viewport, depth range | the transform tables (`0x9080bda2`, `0x9080bdc8`, `0x908091df`) and register `0x31` | unknown field layouts; the sender's values are observed |
| drawable, clip, buffer select, swap | `0x017`, `0x04b`, `0x040`, `0x041`, `0x024`, registers `0x608` to `0x60f` | words observed; fields unknown |
| stencil function and ops | one block with function, reference, mask and three ops | software expectation |

**Requests.** Each is for the graphics reverse-engineering notes, in order of what it unblocks.

- **V1, byte lanes from a little-endian CPU.** Which half of a doubleword a 32-bit store to the command FIFO lands on, the byte order of 64-bit
  stores to the display FIFO, and of the DMA entry, page list, tag halfword and save record, for IP30 (HEART) and IP35 (Bedrock and
  XBridge). From the host-chip pages in chips, odsy's own stores, and whatever the CPU-mode strap documents say. If no source settles it, say
  so: the probe of section 4.3 then carries it. Unblocks every step on hardware.
- **V2, the two FIFO ports.** What differs between `+0x100000` and `+0x110000`: which ids the user port accepts (`0xe01`, register writes),
  whether flow control or the context owner differs, whether the kernel's port is privileged. Unblocks the direct-mapped user FIFO option.
- **V3, FIFO overflow and the host's flow control.** What a store to a full FIFO does (flag 27 is the only visible effect); whether a status-
  polling writer with no credits is safe on IP30 and IP35 beyond console traffic; the HEART flow-control and Bedrock registers a miniport
  would need (chips). Unblocks credits.
- **V4, the board's side of DMA.** The entry fetch, the tag write, the `0x8000` flag and bit 31 of word +28; whether a transfer with no drawable
  bound reaches the displayed buffer; coherence of host memory under the board's DMA on IP30 and IP35; the VPro-side address form on IP35
  (chips `xio-graphics-dma.md` gives the host side only). Unblocks the DMA push and image read-back.
- **V5, the mode-set sequence.** The ordered display-FIFO and I2C write list of one mode set for a non-compositor board (the clock-part writes
  with their delays, the option and monitor probes `odsyInitDBE` makes, what to do when a probe fails), in the form of
  `bringup-without-prom.md`. Step 6 there is established as call structure only. Unblocks modes beyond the PROM's.
- **V6, cursor and stipple.** The alpha codes 1 and 2 of the cursor, the control word `0x2581` fields, and which bit of the 32x32 stipple is
  which pixel (and its origin). Unblocks the board cursor and stippled text.
- **V7, microcode.** Which GL features need the file `buzz_xform.bin` rather than the array, the paging above record 1799, and whether the
  array's 2048 records are enough for a lit, textured triangle. Unblocks the ICD's start-up choice.
- **V8, GL state per feature (graphics request G7 for VPro).** A page per feature giving the words a validate sends for that state, with field
  meanings graded, in this order: clear, flat and smooth triangles, lines and points, depth, scissor and clip, matrices and viewport, lights and
  materials, swap, texture, blending, fog, stencil. Each as a minimal replayable sequence. Unblocks each ICD step.
- **V9, board memory objects.** The meaning of the allocation description words, the extent arithmetic, which buffers a window needs and how
  large, and what is reserved at the board's start. Unblocks windows for GL.
- **V10, a fresh context.** The minimal state a context must replay at first switch-in, and what the save record's layout is from the
  board side. Unblocks a context switch without IRIX's full replay if one is wanted.
- **V11, takeback without the stored stream.** Whether the PROM's console install needs the 4,165-word stream, or whether OpenBSD's set
  after a full reset gives a drawable console. If no source settles it, say so; the STOP check settles it on the bench and then on a board
  after the owner proposes a test.
- **V12, interrupt routing.** The HEART and Bedrock interrupt-header layouts against the three ten-bit groups of `+0x105c`, so the HAL can
  allocate the five sources. Unblocks interrupts.

No physical test is proposed here (policy: documents, captures and clean-room research first). V1, V3 and V4 are the ones documents may not
settle; if so, a proposal naming each register and its side effects goes to the owner before any read.

## 9. Test plan

Check names follow [D-0037](../decisions/D-0037-graphics-driver-names.md): `<machine>-gdi-scene` and `<machine>-gl-scene`. The two others are
proposed names, following the `origin300-stop7b` and parent-page conventions; D-0037 names no STOP check. None of them exists yet: the
`octane2` and `fuel` checks in `tools/bootcheck/checks` are desktop checks without the board.

| Check | Runs | Proof |
|---|---|---|
| `tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p odsy` | host | the chip crate against a recording backend: the exact word stream of a fill, a copy, a cell push, a reset and the takeback, wait counts and bounds, the lane rule, the `.vfo` to 320-byte map against odsy's table and a file from the user's media (skipped without one) |
| the same for `-p gdi-core` and `-p gl-core` | host | the platform and the GL back end's state-to-blocks mapping against recorded streams |
| `octane2-gdi-scene` | QEMU octane2 with `sgi-odyssey` at widget 11 | `gdiscene.exe`'s screen hash equals the all-punting DLL's (the parent page's proof), and FIFO words per scene reported: fills as quads, copies, pushes, against the punt baseline. The write count is the DLL's `Counted` and QEMU's FIFO trace, not elapsed time |
| `fuel-gdi-scene` | QEMU fuel with a V12 at widget 13 | as above on the IP35 HAL. Waits for the IP35 desktop check, which exists on a VGA fixture |
| `octane2-gl-scene`, `fuel-gl-scene` | same | `glscene.exe` reports our `GL_RENDERER`; exact-coverage primitives hash equal to the host `gl-core` reference or the cases are documented as board rules (QEMU's model follows its own snap and 8-bit store rules, approximations); engine words per frame reported |
| `octane2-stop7b-vpro` (proposed) | same, serial console off, `ql10wnt` disabled | the HAL's banner and STOP 0x7B drawn by the VPro head over a board the PROM started; crop hash equal on each run |
| `octane2-stop-over-desktop` (proposed) | same with the driver loaded | a STOP over the logged-in desktop, idle and during a forced `gdiscene` burst: the crop hash equals the boot-time STOP's. On QEMU, which executes each store synchronously, a cut command cannot be produced, so the mid-burst case is a host test of the shared block and takeback, not a boot proof |

The bench (QEMU's `sgi-odyssey`, iris's engine crate on its fork) is a bench: a pass shows the stream and the model agree, never that a board
accepts it ([graphics section 7](graphics.md#7-shared-knowledge-with-the-iris-and-qemu-engines)). The model's approximations (section 12) mean a failing probe,
switch or fence on the bench first asks whether the model or the driver is wrong; QEMU's `odyssey.rst` cites what it took from where. Register
definitions come from `odsy-defs` (odsy `generated/rust`) at a pinned commit by the build, per [D-0035](../decisions/D-0035-register-definitions-are-generated.md),
never from the model. The shared engine crates (`sgi-vpro` on the iris fork, `sgi-gpu-core`) stay out of the drivers: they are the replay target
of the host test that feeds a recorded ring into the engine and hashes the frame.

## 10. Order of work

Each step builds only what the one before proved. Bench: QEMU octane2 then fuel. Steps 1 to 6 need no answer to V1 to V12 beyond the lane probe.

| # | Step | Proof |
|---|---|---|
| 1 | The `odsy` chip crate: widget probe, the FIFO writer with its lane rule, the words of a quad fill and a PIO cell, over `odsy-defs`; host tests. Built; its expected streams are written from OpenBSD's driver source, not from odsy's pages | `-p odsy`; the word streams match odsy's sequences word for word |
| 2 | `odsy.sys` inherits the PROM's state; mode is the PROM's; `odsy.dll` with every call punting to the PIO cell push. Built; `octane2-vpro-desktop` runs it (the fill is a quad already) | `octane2-gdi-scene`: no `framebuf.dll` reference exists on a VPro board, so the reference is the same scene with every call punting. Not run: the check does not exist yet; `octane2-vpro-desktop` shows the desktop |
| 3 | Hardware fills and copies; state generation | same hash; FIFO words per scene below the punt baseline, per hook |
| 4 | Takeback: the shared bring-up module, `HwResetHw`, the HAL head's cold path | `octane2-stop7b-vpro`, then `octane2-stop-over-desktop`; settles V11 on the bench |
| 5 | `.vfo` files from the user's media: reader, structure map, mode list; disk preparation extracts them | a second mode on the bench; a host test, skipped without the user's media, compares the converted `1280x1024_60` structure with the 60 Hz table the PROM carries |
| 6 | Writer measurements: burst size, one `sync` per burst, status gating cost | words and stalls per scene reported; changes made only on a result |
| 7 | ICD skeleton on `gl-core`: ring, submit, create, set, swap by copy, a clear, flat triangles, depth. State blocks only for the rows rated observed | `octane2-gl-scene` on a reduced scene; frame hash against `gl-core`'s host reference where the board rules agree |
| 8 | Context switch with two processes drawing; finish by the fence page | two `glscene.exe` copies produce each other's frames unmixed |
| 9 | Texture and board memory objects; lights and materials; blending | the full `glscene` scene; engine words per frame |
| 10 | DMA push and read-back, after V4; board cursor and stippled text, after V6 | scene write counts against step 3 |
| 11 | The IP35 hosts: Fuel, Tezro, Onyx 350 with the HAL's flags and interrupts (V3, V12) | `fuel-gdi-scene`, `fuel-gl-scene` |
| 12 | Swap by flip, 8-bit mode, the remaining pixel formats, display lists and evaluators in `gl-core` | per feature |

**State on `main`.** Two checks have run on the Setup-made `octane2-setup` disk, both passed on 2026-12-18: `octane2-vpro-desktop` and `octane2-vpro-gl-scene` (the CPU path through `odsygl.dll`). The other checks named exist and are unrun there; their only passes are from 2026-12-04 and 05 on hand-made disks.

- Steps 1 to 3: built for the quad fill and the non-overlapping copy (`odsy::gdi`); the state generation is not built. Step 2's check `octane2-vpro-gdi-scene` exists (screen hash against the all-punting build `ODSY_DLL=odsy-punt`) and has passed only on a hand-made disk (2026-12-04).
- Step 4: the HAL head's takeback (`driver_ran`, `with_takeback` in `odsy::head`, called by the Octane2 HAL at a bug check) is built. The checks `octane2-vpro-stop`, `octane2-vpro-stop-cut`, `fuel-vpro-stop` and `fuel-vpro-stop-cut` exist and have not run on a Setup-made disk.
- Step 5: `tools/odsy-modes` converts the user's `.vfo` files into the registry value `odsy::timing` reads, and `odsy::modeset::set_mode` follows the board manager's order with the clock part written over the two-wire controller (`odsy::i2c`, odsy 43cb44d5 `devices/pbj/i2c-controller.md`). The miniport offers every mode the converter accepts: plain and stereo formats, not full-screen stereo (the format reader refuses it in modes the pages do not name) or the `2@` dual-head formats. `irixfw` writes the install INF from the user's media (`ODSYMODE.INF`, run from the answer sets' `CMDLINES.TXT`). The registry DWORD `GenlockSource` = 1 sets a mode in the external-sync form (`odsy::modeset::set_mode_sync`: steps 11 to 13 of the loader's order, the clock part retuned for locking) and the flags interrupt's bit 31 runs the lock-event handler from a DPC (`odsy::genlock`, from `odsyGenlockInterrupt`); framelock (timing word 224) is refused. No second mode has been set on a board or the model; the controller sequence is tested against a fake. The Dual Channel Display card is detected (`odsy::modeset::dual_channel_fitted`: register 0 of the device at 0x1f, low nibble 3) and a board with it loads the card's registers last in a mode set, as `odsy_LoadDCD2Regs` does (`odsy::dcd2`: the DAC series of `odsy_initDCD2DAC`, odsy d03f81ab, and the logic reprogramming), after the main clock part; external sync on such a board is still refused.
- Step 7: `odsygl.dll` (`drivers/odsy-gl`) is `gl-core` with the board's own triangle path for untextured, unblended, depth-off triangles once the microcode-ready word reads `0x003d0046`; a depth-tested frame goes as pixels because the depth scale is unknown. Steps 8 to 10 and 12 are not built.
- Step 11: the Fuel, Tezro and Onyx 350 checks `fuel-vpro-desktop`, `fuel-vpro-setup`, `tezro-vpro-up-setup` and `onyx350-vpro-up-setup` exist and have not run on a Setup-made disk; `fuel-vpro-desktop` passed on 2026-12-05 on an older one.

CPU rasteriser speed is a separate item: `gl-core`'s rasteriser is the fallback only here ([graphics-shared section 14](graphics-shared.md#14-optimising-the-cpu-rasteriser)).

## 11. What is shared, and what VPro wants

Reused as they stand today:

| Piece | Used for |
|---|---|
| `gdi-core` `Platform`, `Mirror`, `Dirty`, `Chip`, `Stats`, `Counted` | the display DLL, with `odsy::gdi` as the chip; write counts in the same unit as Newport's and the O2's |
| `gdi_core::nt::Driver`, `gdi_driver!` and the `Drv*` glue, mode and palette plumbing through video requests, private escapes and `IOCTL_SAY` | the DLL's connection to win32k and the miniport |
| `gl-core` `Gl` (state, matrix stacks, lights, materials, texture objects, client arrays), `slots` (336 entries), `icd` exports and `Drv*` entry points, `scene::Api` | the API half and the fallback |
| `mmio::Block`, `nt-mem`, `check-videoport.py` | register access, mapped memory, the image checks (with `--allow-sd` and floating-point allowances as needed) |
| `hal-display` `Head` | the boot-mode text on the HAL side |

The new shared pieces VPro asked for here are designed in [graphics-shared](graphics-shared.md) (sections 5 to 8, 10, 12 and 15), which names the crates. The old table with VPro's reasons is `git show 9299e33b:docs/designs/graphics-odsy.md`.

## 12. Unknowns that remain, in one place

- Byte lanes of every store from a little-endian CPU (V1), and whether 32-bit stores can be coalesced or reordered by the host chips on the way.
- The board's behaviour when a command stops short (the VPro half of big-iron request 17, still open) or the FIFO overflows (V3). It is why the takeback resets.
- Whether the shipped start-up stream is needed for a drawable console after a reset (V11).
- The DMA contract (V4), and everything about interrupts on HEART and Bedrock (V12).
- Most field layouts of the GL state blocks (V8), which bound how much of OpenGL the first ICD can send.
- Where the microcode array and the display timing tables come from on a bench with no PROM: both are SGI's bytes, never committed, and the stage skips them.
  `irixfw` copies the array to `System32\ucode\buzz_ucode.bin`, and `odsy.sys` loads it with `odsy::ucode::load` when our own stage started the board (the display node is
  there); the path is the driver's own because no shipped binary names a registry value. A boot PROM's board already has its program, so a board with no node is not reloaded.
  The miniport keeps the checked array in non-paged memory and hands it to the HAL through `HalSetDisplayMicrocode`, a private export of the Octane and IP35 HALs (`hal-extra.def`), so the HAL's takeback loads it; the timing needs the `.vfo` reader (step 5).
- How many pixels one PIO burst may carry: the public driver sends bursts of 14 under a row operand that counts 13, and the model draws only 13 of them. The IRIX form counts the burst, and the head sends it, so bursts of 14 draw whole. The count field is four bits, so a burst of 15 cannot be written (IRIX splits it), and the head sends none. How a real board reads the count is inferred.
- Whether QEMU's `sgi-odyssey` is faithful in any of the above. It is an approximation in the context switch port, save record, fence layout,
  command self-test and DMA table packing, per its own page, so passing on it says the driver and the model agree.
