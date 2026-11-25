# Big-iron graphics: IMPACT, VPro and InfiniteReality under NT 4.0

Status: design, not implemented. Nothing here has run under NT. It covers the display drivers (a VideoPort miniport under
stock `framebuf.dll`) and the HAL boot-display backends for SGI's XIO workstation and big-iron graphics: IMPACT (the
MGRAS board family), VPro (Odyssey) and InfiniteReality (KONA). The [replan](../plans/replan.md) section 2.6 summarises it.
Names are placeholders until the owner names them.

## 1. Answer first

| | IMPACT (MGRAS) | VPro (Odyssey) | InfiniteReality (KONA) |
|---|---|---|---|
| Host interface | 64-bit register-addressed command FIFO in a 2 MiB XIO window; DMA by page list | 32-bit command FIFO and 64-bit display FIFO in an XIO window of about 4 MiB; DMA by 128-byte descriptors | 16 MiB XIO window: command FIFO page, host-interface registers, map RAM for DMA |
| Host-addressable frame buffer | no | no | no |
| Simplest NT path | shadow buffer, push dirty bands as rectangle fills; DMA push later | shadow buffer, push by DMA (PIO pixel chunks as the fallback) | shadow buffer, push with the X server's pixel tokens; DMA above 4096 bytes |
| Who brings the board up | firmware, as OpenBSD assumes | IP30 PROM (observed driver in the image); IP35 PROM no (inferred) | the PROM's text console; microcode only for graphics |
| Microcode we must load | none expected (firmware state, unknown) | none on IP30 (unknown); one program on IP35 | none for text; the ARM firmware and engine programs for the desktop |
| First test bench | QEMU Origin 2000 with an SI at IO3 (a transplant) | QEMU Octane2 (emulator-only NT) or Fuel (after the IP35 HAL) | QEMU Onyx2 (the authentic host) |
| Biggest RE gap | DMA write format; what the PROM leaves behind | bring-up without a PROM; minimal pixel grammar | minimal X pixel grammar; flow control; textport background |

Recommendation, in order (section 9): IMPACT text then desktop on the Origin 2000 bench; the InfiniteReality text backend
on the Onyx2; VPro when an IP30 or IP35 HAL runs; InfiniteReality desktop and the IMPACT DMA push last. The first
milestone is the NT kernel banner and a STOP 0x7B screen drawn by the HAL on an IMPACT board, with a boot check
that hashes the screen (section 9.1).

The three families share one shape, because none has a frame buffer the CPU can address. Pixels reach the board
through command streams or DMA, so every desktop driver is a shadow buffer with a refresher, the Newport pattern
([windy 5.5](windy-nt-platform.md#55-display)). The boot-display backends are smaller still: filled rectangles, glyph
rows and a palette.

## 2. Rules and sources

Ruling 24 of the replan decides what a driver may be written from. In order: our reverse-engineering repositories, then other
operating systems' drivers (BSD-licensed code may be adapted with attribution), shipped binaries read for behaviour, vendor
datasheets, and PROM behaviour. QEMU, iris and the graphics-arch emulator engines are test benches. Nothing below takes a
register fact from them, and where this document names a QEMU device it is to say what can test the driver.

Ratings are the six of QEMU's SGI manual pages, as in the other designs: **established** (a published specification states
it), **observed** (a shipped binary, capture or run shows it), **software expectation** (a public driver or the shipped PROM
assumes it), **inferred**, **approximation** (a stated model choice) and **unknown**. The reverse-engineering repositories grade what
a shipped binary does as "established"; here that is **observed**, and what the hardware must do for that binary to work is a
**software expectation**. None of it is a hardware measurement.

| Tag | Source | Revision read |
|---|---|---|
| gr4 | `gr4`, branch `origami-re`, IMPACT | `390b3e0` |
| odsy | `odsy`, VPro | `aa560398` |
| kona | `kona`, InfiniteReality | `653fd5be` |
| chips | `chips`, widget identity, crossbar, PROM console | `2ff3c09d` |
| OpenBSD | `openbsd/src` at `7011342f6a72`, the last commit before the `sgi` port was retired (`sys/arch/sgi/dev/impact.c` revision 1.12, `impactreg.h`, `impactvar.h`; `sys/arch/sgi/xbow/impact_xbow.c`, `odyssey.c`, `odysseyreg.h`) | as listed |

gr4's `devices/re4/2d-transactions.md` cites a later community revision of the same driver, which I did not fetch. Paths inside a tag are relative to that repository.

What I did not read: the restricted source tree, the Library, any leaked Windows source or the WRK. gr4 carries a
vendor-source submodule; I did not open it. No wording or table is copied from a repository page. The `hal-boot-display.md`
design (the backend trait) was not on `origin/main` when this was written; section 3.3 states what a backend needs
without the trait's names, and must be reconciled with it when it lands. I ran no guest and no emulator for this document.

## 3. What every family needs

### 3.1 The driver shape

- **Miniport under stock `videoprt.sys` and `framebuf.dll`** (ruling 20). All three report a linear mode and a frame-buffer
  range the miniport owns, not device memory. NT 4.0 display drivers run in kernel mode, so the shadow is a system-space
  mapping; the user-mapping question of replan 3.6 does not arise (inferred from the RAD4 result there).
- **Shadow and refresher**, as Newport: the miniport allocates the shadow, keeps a pool copy, compares per band of 16 lines
  and pushes what changed ([windy 5.5](windy-nt-platform.md#55-display), software expectation for the pattern, observed on
  Newport only). Cost per full frame is **unknown** for all three and is measured at milestone 2.
- **Channel order.** The push path rebuilds pixels, so each board's component order costs nothing; the miniport reports the
  masks of the shadow it presents and converts on the way out.
- **No frame-buffer window.** The evidence per family is in sections 4 to 6. It is a negative, so each is **inferred**: every
  window the shipped software and OpenBSD map is accounted for and none is pixel memory.

### 3.2 Where the board sits

| Fact | Rating | Source |
|---|---|---|
| The three boards are XIO widgets, not PCI devices. Widget part numbers: IMPACT `0xc003`, VPro `0xc013`, InfiniteReality `0xc102` | observed (the node PROM's classifier gives board types `0x53`, `0x54`, `0x51` for them; the numbers match Linux's published headers) | kona `devices/xg/README.md` "Widget identity and board type"; chips `devices/crosstalk/README.md` |
| On IP27 the widget's small window is 16 MiB, which holds all three register windows (IMPACT 2 MiB, VPro 4 MiB, InfiniteReality 16 MiB) | inferred (window sizes below; IP27 widget windows from the replan) | replan 3.2; sections 4 to 6 |
| One more 16 MiB wired page per graphics widget; the odd half of the pair that already holds the Bridge window is free | inferred | replan 3.2 and 3.6 |
| Octane widgets: graphics at 9 to 12 | software expectation | [octane design](octane-nt-platform.md) section 5 |

The HAL's backend and the miniport reach the board through the same address-space-1 pointer the IP27 HAL already hands
out (replan 3.1), so no kernel patch is needed. Octane devices sit in KSEG1 and need no wired entry.

The ARC stage describes the board in a display node, as the Indy design does ([windy 5.6](windy-nt-platform.md#56-the-configuration-tree)):
widget number, part number, mode, shadow base and size. The stage finds the widget by reading the identity word of each widget
(offset `0x04`) and matching the part numbers above (inferred; the classifier is observed in the node PROM). The tree carries
no register facts.

### 3.3 What a HAL boot-display backend needs

The shipped MIPS HALs export four display calls: `HalDisplayString`, `HalQueryDisplayParameters`,
`HalSetDisplayParameters` and `HalAcquireDisplayOwnership` (observed, [hal-boot-display-shipped-hals](../research/hal-boot-display-shipped-hals.md)).
A backend has to supply the following. Each item says what the three families differ in.

1. **Find the board** from the ARC display node. No probing of its own.
2. **Map the window** through the HAL's wired entry, before any driver loads.
3. **Check, never initialise**, the firmware's state with one bounded read, and give up in bounded time. A machine whose
   board is down must still boot to the serial console. OpenBSD attaches only when the firmware reports the board as
   alive; it does not bring a board up from cold (software expectation, `impact_xbow.c`, `odyssey.c`). VPro on IP35 is the
   exception (section 5.5).
4. **Text** as filled rectangles and glyph rows into the current pixel format, with a character-cell backing store in static
   memory. Scrolling repaints from the cell store: OpenBSD does so because framebuffer-to-framebuffer copies are not
   reliable on IMPACT (software expectation, `impact.c` header comment).
5. **No mode switch.** None of the boards has a text mode; the boot display is the pixel mode the firmware left. The
   ownership and reset calls reduce to stopping the refresher and restoring the colours (palette entries, colour index) that
   the text path uses.
6. **Callable at any IRQL**, in a bug check, with interrupts off: polled FIFO waits, no allocation, no pageable code, one
   spin lock for SMP.
7. **Position and mode report**: columns, rows and cursor in character cells, from the pixel mode and the 8x16 font the HAL
   carries.

## 4. IMPACT (MGRAS)

### 4.1 Host interface

| Fact | Rating | Source |
|---|---|---|
| Register window: 2 MiB from widget offset 0. FIFO status at `0x020008` (low byte, zero means empty), host status at `0x020000`, the numeric command FIFO at `0x020400` written as aligned 64-bit words, FIFO threshold registers at `0x040000` to `0x040030` | software expectation | OpenBSD `impact_xbow.c`, `impactreg.h`; gr4 `devices/re4/2d-transactions.md` |
| A command word carries a nine-bit register selector in bits 48 to 40, a 32-bit value in the low half, and an execute mark; a write without the mark only stages | software expectation | OpenBSD `impact.c` (`impact_cmd_fifo_write`); gr4 `devices/re4/2d-transactions.md` |
| The Octane's board (HQ4) uses this layout; the pre-ImpactSR boards of the Indigo2 use a different offset set (the `0x070000` group) | software expectation | OpenBSD `impactreg.h`, `impact.c` (`has_hq4`) |
| A second, privileged command window sits at `0x120400`; a DMA source-mapping port at `0x130400` | observed (what the kernel writes) | gr4 `software/kernel/hq4-host-interface.md`, `software/opengl/gl-commands.md` |
| Display state sits behind the same window: the main-mode register of the pixel-routing chip at `0x071c00` + `0x200`, the video controller at `0x072000` | software expectation | OpenBSD `impactreg.h` |
| What OpenBSD writes after firmware: FIFO thresholds (command: high `0x47`, low `0x14`, delay `0x64`; data: `0x40`, `0x10`, `0`), cursor off in the video controller, colour and transfer masks, a pointer register, a config register, the window origin, the pixel-routing chip's select, index and main mode `0x7a4` | software expectation | OpenBSD `impact.c` (`impact_setup`) |
| A filled rectangle is six staged writes: fill mode, a second fill mode, packed colour (red bits 7:0, green 15:8, blue 23:16), the two corners (inclusive, x in the high half), and the alias write `0x18` with the execute mark | software expectation | gr4 `devices/re4/2d-transactions.md`; OpenBSD `impact_rop` |
| A glyph row is the character-row registers written with the execute mark after the same corners; background is 4:8:4 in the driver | software expectation | gr4 `devices/re4/2d-transactions.md`; OpenBSD `impact_putchar` |
| 1280 x 1024 at 32 bits per pixel, hard-coded | software expectation | OpenBSD `impact.c` (`IMPACT_WIDTH`, `IMPACT_DEPTH`) |
| Completion of an execute is not signalled; a FIFO that reads empty is not a finished primitive | unknown | gr4 `devices/re4/2d-transactions.md` open questions |

### 4.2 Frame buffer and DMA

| Fact | Rating | Source |
|---|---|---|
| No host-addressable frame buffer: the register map above has no pixel aperture, OpenBSD's `mmap` entry returns failure, and its copies repaint through the FIFO because board-to-board copies are unreliable | inferred (negative) | OpenBSD `impact.c`, `impactreg.h` |
| Host to board pixels by DMA: a host kick and a raster-side start; Octane's source list is an array of 32-bit 4 KiB page frame numbers | software expectation | gr4 `software/opengl/gl-commands.md` "Raster DMA read start"; `software/kernel/hq4-host-interface.md` "Octane page list" |
| The page-list entry-size selector, the address form the board expects on IP27 against IP30, and what ends a transfer | unknown | gr4 `software/kernel/hq4-host-interface.md` open questions |
| An inline path (pixel words through the FIFO with no DMA) exists in the GL client and goes through the geometry engine | observed | gr4 `software/opengl/gl-commands.md` "Pixel images" |

### 4.3 The simplest authentic NT path

**Shadow plus rectangle runs.** The refresher turns each dirty band into horizontal runs of one colour, merges equal runs
on adjacent rows into rectangles, and issues OpenBSD's six-write fill for each. It uses only the registers a working public driver (OpenBSD) already writes, and no microcode of ours.
It is an approximation of cost, not of behaviour: a desktop is many runs. The cost per frame is **unknown** and is the first
thing milestone 2 measures.

**Shadow plus DMA** is the same driver with a different push, and is blocked on RE requests 1 and 2. The X server and the
public X.Org driver both write host images this way (observed, gr4), which is why it is the target.

### 4.4 Boot-display backend

All of section 3.3 holds with the OpenBSD set: the console path is the fill and glyph sequences above, and nothing else. The
backend writes the register set `impact_setup` writes after firmware, as OpenBSD does.
Whether the Origin 2000 PROM's state needs that is unknown (request 3).

### 4.5 Firmware and microcode

OpenBSD loads no microcode, so if the board needs any, firmware loaded it (inferred). Whether the Octane PROM or the IO6 PROM loads the
host-interface and geometry microcode before the console runs, and whether it does so when `console=d`, is **unknown**
(request 3). Our own position (replan decision 21 and section 5.1): we ship no SGI microcode. If a load turns out to be
necessary, the driver reads the file the user's disk-preparation step copied from the user's own IRIX media; it is not embedded
and not published.

### 4.6 What can test it

| Bench | What it gives | Rating |
|---|---|---|
| QEMU Origin 2000 (IP27), `-device sgi-mgras,slot=io3,product=si` | NT already boots here to the desktop (replan); the HAL needs only the widget mapping. The SI in an Origin 2000 is the model owner's transplant, not a captured SGI configuration | approximation (topology) |
| QEMU Octane (IP30), SI by default | the authentic host, but NT there is emulator-only and needs work area K | approximation (NT on IP30) |
| iris | the project notes say iris carries an engine for this family; which machines take it and whether NT can boot there was not checked | unknown |
| Real hardware | none proposed | none |

The model-versus-driver rule of ruling 24 applies: when the driver written from OpenBSD and gr4 disagrees with the QEMU
device, the device is checked against those sources.

### 4.7 RE gaps

Requests 1 to 5 in section 10.

## 5. VPro (Odyssey)

### 5.1 Host interface

| Fact | Rating | Source |
|---|---|---|
| Widget part `0xc013`, manufacturer `0x23`. The kernel maps `0x401000` bytes; OpenBSD maps `0x410000` | observed; software expectation | odsy `software/kernel/kernel.md` "Attach and probe"; OpenBSD `odysseyreg.h` |
| Command FIFO at `+0x110000`, 32-bit writes only. Status at `+0x1064`: bit 17 command FIFO below low water, bit 15 above high water | software expectation | OpenBSD `odysseyreg.h`, `odyssey.c`; odsy `devices/buzz/README.md` section 11 ("agrees") |
| Display FIFO at `+0x400000`, 64-bit stores, a header word then a data word; its fill level is the low seven bits of `+0x106c`; OpenBSD waits for empty before each group of sixteen | software expectation | OpenBSD `odyssey.c`; odsy `devices/buzz/README.md` section 11 |
| Display writes (gamma ramp, 32 pixel-format entries, cursor, timing) all go through the display FIFO; an X server never stores to it itself, it asks the kernel by ioctl | observed | odsy `devices/display/README.md` "Scanout path" |
| Command stream: class-1 words naming a block number and operand count; a fill is a quad primitive with `Color3ub` and four `Vertex2i` words; sequencer set-up words in the form `((0x20 + r) << 24) \| 0x8000 \| value` | software expectation | OpenBSD `odyssey.c`; odsy `devices/buzz/README.md` section 11 |
| The reset sequence, interrupt set-up and flow control are the kernel's; OpenBSD does none of them and never touches interrupts or DMA | observed | odsy `software/kernel/kernel.md`; `devices/buzz/README.md` section 11 |

### 5.2 Frame buffer and DMA

| Fact | Rating | Source |
|---|---|---|
| The frame buffer lives in board memory in 16 x 16 pixel tiles and is addressed only through commands; the windows a client maps (`+0x000000`, `+0x100000`, `+0x110000`, `+0x118000`, `+0x120000`, `+0x200000`, `+0x220000`, `+0x400000`) are registers and ports | inferred (negative) | odsy `devices/display/README.md` "Scanout path"; `devices/buzz/README.md` section 9 |
| Host to board pixels by DMA: one 128-byte descriptor per piece, a 32-byte header plus up to twelve 16 KiB page entries, at most `0x24000` bytes a piece, kicked through a register pair; completion by a tag the board writes to a host page and a flags bit | observed (driver side); inferred (what the board does) | odsy `software/kernel/kernel.md` "Host DMA" |
| Host to board pixels by PIO: a primitive set-up, then chunks of 14 or 15 pixel words, each led by a word `0x00014000 \| (count << 10) \| id`, one 32-bit colour per pixel | observed | odsy `software/opengl/opengl.md` "The X server's image paths" |
| The id field comes from a per-visual format record; the meaning of one block number and one bare word in the set-up is unnamed by any software | unknown | odsy `software/opengl/opengl.md`, `questions/README.md` |
| Start of the minimal valid sequence for a 32-bit rectangle write | unknown | request 8 |

### 5.3 The simplest authentic NT path

**Shadow plus DMA push**, as the X module does for large images, with the PIO chunk path as the fallback and first
implementation if the DMA kick and address form are not closed by the time the driver starts (request 9). The mode is
1280 x 1024 x 32, the only one OpenBSD drives and the one the firmware's built-in timing gives.

### 5.4 Boot-display backend

The command FIFO is enough: OpenBSD's fill is a quad and its glyph is a pixel-chunk draw with a colour per pixel, so an 8 x 16
glyph is over a hundred colour words. The backend keeps the cell backing store of section 3.3 and redraws whole cells. It needs OpenBSD's
start-up sequences (sequencer registers, raster blocks, the pixel-format entries and gamma ramp) only if the firmware did not leave them
(request 6).

### 5.5 Firmware and microcode

| Fact | Rating | Source |
|---|---|---|
| The IP30 PROM carries a standalone VPro driver (reset, memory sizing, the display-bus bring-up, cursor tables, a stored command stream) and prints a board line in its hardware listing | observed | odsy `software/firmware/firmware-images.md` |
| The IP35 PROM only identifies the board by widget identity and leaves bring-up to the kernel driver | inferred (from absence of the driver strings) | odsy `software/firmware/firmware-images.md` |
| The kernel sends one built-in program to the sequencer at start-up (2048 instructions of 12 bytes, 27196 bytes in the array, identical on IP30 and IP35 across 6.5.22, 6.5.30 and two patches) and checks a board identity word first | observed | odsy `software/ucode/buzz_ucode.md`; `software/firmware/firmware-images.md` |
| A fuller 33528-byte program ships as a file and replaces the start-up one through a user-space tool and a driver call | observed | odsy `software/firmware/firmware-images.md` |
| OpenBSD's driver has no microcode load, and requires the firmware to have set the board up | software expectation | OpenBSD `odyssey.c` |

So on IP30 the NT driver depends on the PROM's state, as OpenBSD does, and ships nothing. On IP35, with no PROM bring-up,
a VPro driver needs the whole kernel sequence including a microcode load; that makes IP35 VPro a later and larger driver.
Whether the file program can replace the built-in one at start-up, and whether the IP30 PROM holds the same program, are
**unknown** (requests 6, 7).

### 5.6 What can test it

| Bench | Notes | Rating |
|---|---|---|
| QEMU Octane2, V12 at `widget-11` only | NT on IP30 is emulator-only and work area K is not started | approximation |
| QEMU Fuel, V12 at XBridge widget 13 by default; Tezro and Onyx 350 at `widget-12` | IP35 HAL work first ([ip35 design](ip35-nt-platform.md)) | approximation |
| iris | the project notes say iris carries an engine for this family; which machines take it and whether NT can boot there was not checked | unknown |
| Real hardware | the owner's Octane2 takes VPro; a read on it needs an agreed plan that names each register and its side effects, and none is proposed here | none |

### 5.7 RE gaps

Requests 6 to 10.

## 6. InfiniteReality (KONA)

No open operating system drives this board. OpenBSD, Linux and GXemul know only its widget identity (kona `AGENTS.md`).
Every register fact below rests on shipped IRIX binaries and published papers, so none rises above **observed** and
**software expectation**.

### 6.1 Host interface

| Fact | Rating | Source |
|---|---|---|
| Widget part `0xc102`, manufacturer `0x2aa`. A 16 MiB window: widget registers, a map RAM of 32-bit entries at `+0x100000` (one entry per 16 KiB page), host-interface registers at `+0x800000`, a flow-controlled alias of them at `+0xc00000`, the user command FIFO page at `+0xc10000` | observed | kona `devices/xg/README.md` "The rest of the window" |
| A command is a token word (0 to `0x1ff`) then payload words, no length field; a 64-bit store delivers two words, lower address first | observed (the software's contract) | kona `platforms/ir/architecture.md` section 2 |
| Attach and reset: widget control, interrupt destination, three vectors, error and water-mark registers, written in a fixed order; a one-bit reset pulse at `+0x800300`; the driver rewrites everything but the map RAM afterwards | observed | kona `devices/xg/README.md` "Attach", "Reset", "Pipe reset" |
| The board has a credit-based flow-control layer in the kernel; what a driver that ignores it can lose is not recorded | unknown | request 14 |
| The kernel uses three interrupt vectors (error, host-interface and engine). Whether a polled driver can do without them, DMA completion included, is not shown | unknown | kona `devices/xg/README.md`; request 14 |

### 6.2 Frame buffer and DMA

| Fact | Rating | Source |
|---|---|---|
| No host-addressable frame buffer. Frame-buffer memory sits on the raster boards behind the geometry engines; the host reaches it through tokens and DMA | inferred (negative) | kona `platforms/ir/architecture.md` sections 1 and 3; `devices/xg/README.md` window table |
| DMA: pages mapped into the map RAM (16 KiB, size code 1), then a transfer-start token with the address as `(A >> 12)` and `(A & 0xfff) \| 0x9000`; no DMA engine is programmed by register | observed (names); inferred (effect of `0x9000`) | kona `platforms/ir/architecture.md` section 2 |
| The X server writes images with a pixel-setup token, a position token, a pixel-write token carrying a header word and pixel data, and a pixel-finish token (token numbers `0x139` for write, `0x13a` for finish); images over 4096 bytes go by a driver DMA request instead | observed | kona `software/xsgi/kona-ddx.md`; `devices/ge/GE.h` |
| The X drawing tokens are routed in hardware and run on the geometry engines, so they need the engine microcode | observed | kona `platforms/ir/architecture.md` section 6 |
| Map RAM page-size codes 0, 2 and 3; its reset contents; the width the attach test really checks | unknown | kona `devices/xg/README.md` |

### 6.3 The textport

The pipe's EEPROM holds a display-only ARM program that answers one token with eleven sub-commands: blank, set colour index,
define a colour-table entry, set text position, fill a box, draw a point, move the cursor, re-initialise for a size, a liveness
word, a 1-bit glyph (header of six words: size, origin, advance), and a configuration report (observed, kona
`platforms/ir/textport.md`, `software/ucode/tport.md`). The kernel's console uses these through the command page. The IO6 PROM
selects a graphics textport as its console unless `console` starts with `d` (observed, chips `platforms/ip27/prom-console-input.md`).
That it drives the pipe through this same token is inferred; how it does is **unknown**, because no PROM image is among
the files kona reads (kona `platforms/ir/textport.md` "Open"). None of the textport needs the geometry microcode (inferred: the
EEPROM program has no geometry path).

### 6.4 The simplest authentic NT path

Two stages, because the textport is not a desktop.

1. **Text only, no microcode.** `HalDisplayString` and the bug-check screen use the textport: colour entries, glyphs, boxes. The
   board stays as the PROM left it. This is the boot-display backend and the first milestone for the family.
2. **Desktop: shadow plus the X server's pixel tokens**, with DMA over 4096 bytes. It needs the ARM firmware and the engine
   programs loaded the way the kernel does (a host download of one file, after which the ARM finds the others itself:
   inferred from the firmware's start-up code and the driver's download entry, kona `software/ucode/arm1_firmware.md`),
   a flow-control layer, the display tokens for colour map and window IDs, and the per-depth pixel packing. The EEPROM
   program must not be overwritten by the load (inferred: the load replaces it in RAM, and the EEPROM write is a separate tool). This is
   the largest driver in the set and comes last.

A textport-only desktop (every dirty run as a box in an indexed palette) is possible without microcode. It is an
approximation of the driver, and slow by the same arithmetic as IMPACT's fills; I do not recommend building it before the X
path unless request 11 shows the microcode cannot be loaded by an NT driver.

### 6.5 Boot-display backend

The backend sends the textport sub-commands through the command page, with the HAL's font as 1-bit glyphs. Needs: a bounded
wait on the FIFO fill level (`+0x800208`, observed as read in the credit-wait path), the box edge convention (the low edges
are sent one pixel lower than asked: observed), and colour entries for NT's sixteen text colours.

### 6.6 Microcode and the redistribution question

| Item | Rating | Source |
|---|---|---|
| Files the driver tools name under `usr/gfx/ucode/KONA` on the 6.5.30 media: the ARM firmware, two engine-side programs, the engine program and the EEPROM image | observed | kona `software/ucode/`; `references/irix-files.md` |
| The host downloads one image to the ARM, which finds and loads the engine programs | inferred | kona `software/ucode/arm1_firmware.md` |
| Text needs none of this | inferred | section 6.3 |

Position, from replan decision 21 and section 5.1: the driver may load the files as IRIX does and ships none of them. The
disk-preparation step copies them from the user's own IRIX media into the NT disk. The model accepts the load and does not run
the code. This is already ruled; I raise nothing new, and flag it only because the InfiniteReality desktop and VPro on IP35 cannot
start without SGI-copyrighted programs, where IMPACT and VPro on IP30 depend on firmware state.

### 6.7 What can test it

| Bench | Notes | Rating |
|---|---|---|
| QEMU Onyx2 deskside (IR2) or rack (IR3, `io3`, second pipe `io7`) on the IP27 HAL | the authentic host; the IP27 HAL boots the Origin 2000 topologies, and the Onyx2 topologies are not in `tools/bootcheck` (unverified) | approximation (model) |
| QEMU Onyx 3000 G-brick topologies | IP35 hosts; not an NT target in the replan | out of scope |
| iris | the project notes say iris carries an engine for this family; which machines take it and whether NT can boot there was not checked | unknown |

### 6.8 RE gaps

Requests 11 to 15.

## 7. Cross-family decisions

- **Order of bring-up responsibility.** Firmware first, driver second. The boot backends check state and never initialise
  (section 3.3 item 3), except VPro on IP35. This keeps microcode out of every first milestone.
- **Microcode.** One rule for all three: never embedded, never published, copied by the disk-preparation step from the user's
  media into the NT disk, named by a registry value. It does not need a new decision; ruling 21 and section 5.1 cover it.
- **Wired pages.** Each XIO graphics board costs one half of a 16 MiB wired pair on IP27. The IP27 design must state the
  count per configuration (replan 3.2); an Onyx2 with two pipes adds one page more.
- **DMA addresses.** The three boards take different address forms (requests 1, 9, 15, 16), and the HAL's DMA code so far
  serves the Bridge and the IOC3. Whether it can describe memory to an XIO graphics widget is unknown. Every DMA push waits
  on it; text does not.
- **Polling.** All first versions poll. Interrupts stay masked, as the Newport miniport does.

## 8. What stays unverified

Everything in sections 4 to 6 is a reading of other people's reading. I confirmed OpenBSD's constants against the source I
fetched. I did not re-read any shipped binary, and I did not run NT on any of these boards. The topology claims for QEMU come
from `docs/NOW.md` in the Launcher repository and are model facts, not hardware facts.

## 9. Order and the first milestone

| # | Item | Needs | Bench |
|---|---|---|---|
| 1 | IMPACT boot-display backend | ARC display node, IP27 HAL window mapping | QEMU Origin 2000 with an SI |
| 2 | IMPACT miniport, shadow and rectangle runs, desktop | 1; measure the push cost | same |
| 3 | InfiniteReality textport backend | 1's node format; request 12 | QEMU Onyx2 |
| 4 | VPro backend, then miniport on IP30 | an IP30 HAL, or the IP35 HAL plus request 7 | QEMU Octane2, then Fuel |
| 5 | IMPACT DMA push | requests 1, 2; the HAL's XIO DMA addresses | same as 1 |
| 6 | InfiniteReality desktop | requests 11 to 14; the download, flow control, pixel packing | QEMU Onyx2 |

Why this order: the IP27 HAL is the only HAL that runs NT on a host that takes these boards today. IMPACT goes first because
its text and desktop paths need no microcode, the firmware does the bring-up, and OpenBSD already proves the sequences. The
cost is a transplant bench: the SI in an Origin 2000 is the model owner's choice, and the board's authentic host (the Octane)
cannot run NT. KONA text is next on the Onyx2, a real product on the same HAL, and needs no microcode. VPro waits for a HAL
on its hosts, the Octane2 or the Fuel. The two largest pieces, the InfiniteReality desktop and the IMPACT DMA push, wait for RE.

### 9.1 First milestone: the HAL draws the kernel banner on an IMPACT board

Check file `origin2000-mgras-stop7b`, in the form of `origin300-stop7b`: the boot is the one-node Origin 2000 with the
IMPACT SI at IO3 (`-device sgi-mgras,slot=io3,product=si`), the NT ARC stage, and the system disk with `ql10wnt.sys` disabled, so NT prints its
banner and stops at 0x7B (the method `origin300-stop7b` uses; not yet run on the Origin 2000, so unverified). The test passes when:

1. the serial log shows the kernel banner and `STOP: 0x0000007B` markers in order, as the existing check requires;
2. `screendump` of the SI after the stop matches the check file's crop hash of the text region (the banner and STOP lines at
   the HAL's 8x16 font, no clock or counter inside the crop), taken with `bootcheck gate`;
3. the same image on the one-node Origin 2000 with no graphics board reaches the same serial markers in the same order, the
   backend having given up within its bounded wait (a regression check for headless machines);
4. `lint-mmio` passes: the backend lives in an `mgras` chip crate and the machine HAL crate issues no volatile access.

It does not need a miniport, a shadow or any DMA. It does need the ARC display node and the HAL's graphics-widget window.
The check discriminates: if OpenBSD's sequences do not draw on QEMU's board, the screen is blank and the hash differs. Per
ruling 24 that sends the model to be checked against OpenBSD and gr4, not the backend bent to the model. If a request-3 answer
shows the PROM leaves different state from what OpenBSD assumes, the backend's re-initialisation set grows and the same check
still covers it.

Milestone 2 follows as `origin2000-mgras-desktop`: the desktop at 1280 x 1024 x 32 under the miniport, crops of the Logon
Information dialog and the Start button hashed like `origin200-desktop`.

## 10. RE requests

For the graphics-arch session. Each names what blocks and the routes I could not use. Where a request is for a PROM, the
route is a shipped PROM image, which these repositories cannot yet settle.

1. **IMPACT, DMA write.** The minimal sequence for a host-to-board image write on IP27 and IP30: the entry-size selector of
   the page list, the address form (node, offset, attribute) the board expects from a widget on IP27's Hub against IP30's
   HEART, the completion signal. Blocks the DMA push. gr4 `software/kernel/hq4-host-interface.md` lists it unknown.
2. **IMPACT, inline write.** The register sequence for writing N pixels of one row through the FIFO without DMA, and whether
   it needs the geometry engine's microcode. A plain-FIFO way would make the rectangle-run push unnecessary.
3. **IMPACT, firmware state.** What the Octane and IO6 PROMs leave in the board before the console draws: microcode loaded, video
   timing, pixel-routing mode, visual and displayed buffer; and whether any of it happens with `console=d`. OpenBSD rewrites
   some registers itself; which of those the PROM already set decides how small the backend can be.
4. **IMPACT, pixel format.** The pixel routing for packed colour in the visual OpenBSD assumes: component order, alpha, whether
   a double-buffered visual draws to the displayed buffer. Needed to make the miniport's shadow match the screen.
5. **IMPACT in an Origin 2000.** Whether any SGI-shipped configuration put an IMPACT board in an XIO slot of an Origin. The
   datasheets call the placement a model choice; a published manual, if one exists, settles it. Not a hardware question.
6. **VPro, IP30 handoff.** What the IP30 PROM leaves: microcode state, display mode word, scan-out base, pitch, depth, pixel
   formats, gamma, timing. Whether `console=d` leaves the board down.
7. **VPro, bring-up without a PROM.** The ordered list for IP35: reset, memory sizing, display-bus start, microcode load,
   timing, display mode, with delays; the reset fields odsy lists as unsettled; whether the file program can serve the start-up
   load in place of the built-in array.
8. **VPro, minimal pixel grammar.** The shortest valid sequence for a 32-bit rectangle write by PIO chunks and by DMA, including the
   format record's id field and the two unnamed words in the set-up.
9. **VPro, DMA.** The kick register pair and the completion tag's semantics, and the address form on IP30 and IP35.
10. **VPro, widget placement.** The XBridge widget numbers and interrupt routing for a V12 in a Fuel, Tezro and Onyx 350 from
    a published capture (QEMU's widget 13 and 12 are model facts).
11. **InfiniteReality, loading from an NT driver.** The exact sequence for a download of the ARM firmware: arguments, image order,
    the state the board must be in, the EEPROM state it needs, and whether a driver may skip the engine-program files.
12. **InfiniteReality, textport behaviour.** The glyph sub-command's background (transparent or filled), the colour-index
    range and the depth, how the PROM drives the port (waits, retries, the doorbell), and why a display-only ARM program can
    draw with no geometry path.
13. **InfiniteReality, X pixel grammar.** The minimal state and payloads for an 8-bit and a 32-bit image write: the load-position,
    load-GC and clip tokens, the packing per depth, and the display tokens for colour map, gamma and window IDs.
14. **InfiniteReality, flow control.** What an NT driver must do with the credit layer to keep the FIFO from overflowing: the
    minimum protocol, and what happens if it only polls the FIFO fill level.
15. **InfiniteReality, DMA.** The map RAM page-size codes, reset contents and entry width; the effect of the `0x9000` attribute;
    the address form from IP27's Hub.
16. **IP35 XIO DMA** (all three). Which address a graphics widget presents to the XBridge and Hub for host memory, and how
    that differs from the Bridge's mapped DMA.
