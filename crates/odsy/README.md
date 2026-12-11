# odsy

The VPro (Odyssey) chip crate over [`odsy-defs`](../odsy-defs), step 1 of the [VPro design](../../docs/designs/graphics-odsy.md#10-order-of-work).

- `probe`: the widget identity and strap word (revision nibble as the shipped driver accepts it, memory size), `probe_lane` (the one `mmio::Lane`
  rule under which the identity reads), and `microcode_ready` (the start-up probe word, for bring-up).
- `fifo`: `cmd-core`'s poll-then-burst writer with status0 bit 17 as the flow gate, a burst of 1,024 words, command framing from the count field
  (bits 13:10), and `mmio::Lane` as the store rule. One `sync` per burst is the default; `SyncPolicy::PerWord` is the shipped drivers' form,
  kept until a measurement says otherwise. `Stage` collects chunks into bursts.
- `words`: the quad fill (19 words and the 4-word quick settle), the screen-to-screen copy (the prelude block, the eight-operand copy block, the quick settle; OpenBSD's words) and the PIO pixel cell (state, full settle, destination box, per-row pairs and
  bursts of at most 14 pixels, end, restore), as the public OpenBSD console driver sends them. The cell leaves out that driver's cell-sized quad
  fill; whether the pixel path needs the state it leaves is unknown. Expected streams are kept in `tests/data/` and written from the driver's source, not from the encoder.
- `gdi`: the display driver head. `fill` is the quad, `copy` is the board's copy of a block that does not overlap its source (an overlapping one, or one outside the 16-bit operand fields, is declined and pushed, since the board's result on overlap is unknown) and `push` is cells at most 12 pixels wide (QEMU's model draws a 14-pixel burst one pixel
  short, so the cell is kept to one burst the public driver sends for a 12-pixel font); glyphs and the pointer punt. `Chip::bus` does not count.
- `gdi` also answers OpenGL: `with_window` lets it read the microcode-ready word, and `gl_ready` is true only when it reads `0x003d0046`. `gl_triangle` draws one triangle as begin (type 4), a colour and a float position per vertex, and end, on the console's state, from libGLcore's grammar (odsy `state-sequences.md`). It refuses a depth-tested triangle (the board's depth scale is unknown), a non-finite vertex and a dead board; `gl_window` and `gl_clear_depth` do nothing, since the console's clip is the whole screen and no depth triangle is drawn. Colour clears are the platform's quad fill.
- `ucode`: `load` reads the array through the caller's reader from `PATH` (the miniport's own fixed path, `System32\ucode\buzz_ucode.bin`: no shipped binary names a registry value for it), checks it and sends it with `startup::load_microcode`; a missing or wrong file sends nothing. `check` takes the user's 27,196-byte microcode array (never shipped here) and returns the 2,048 records the board's load sends, after the length and the whole SHA-256 match. `check_xform` does the same for the 33,528-byte `buzz_xform.bin` (all 2,794 records), the image IRIX installs over the array before a GL client runs. The caller is the disk-preparation step and the stage.
- `display`, `head`: the display node the stage writes for a started board (`SGI-ODSY`: widget, window, lane rule, size; `Host` names the widget each host's board has, 11, 13 or 12, and the parser refuses any other widget or a window that is not that host's form) and `TextHead`, the HAL's console head. It draws only solid quads, a glyph being its cell's background and one quad per run of set bits, sent as one burst; no copy, so the console repaints to scroll. `driver_ran` (the HAL calls it at a bug check, after a display driver had the board) resets the board and runs the start-up and the console driver's words again, since a driver may have stopped inside a command and what the board does with one is unknown; `with_takeback` gives it the window and the host's widget number. The start-up leaves out SGI's microcode and timing tables, so on a real board the restarted board would draw nothing.
- `startup`: what a boot PROM's graphics-console install does before a driver runs (reset, command FIFO set-up and self-test, scan-out surfaces
  and size), from odsy's `bringup-without-prom.md` and `prom-board-handoff.md`. It leaves out SGI's microcode (pass the array as `ucode`, or load it afterwards with `ucode::load`) and the
  display timing tables, so on real hardware it would give a board that scans out nothing; the bench stage uses it as the PROM's stand-in.
- `setup`: the words the public OpenBSD console driver sends after the firmware's start-up (sequencer, transform tables, raster blocks, the
  drawable, display-mode words, cursor control, gamma ramp).
- `mapped`: the register window as an OS driver sees it (volatile accesses, `ld` and `sd` for doublewords), and `gdi::IOCTL_REGS` and `RegsReply`,
  the miniport's private request.

Not here: an overlapping hardware copy, the console head's copy (it still repaints to scroll), DMA, the microcode and timing data, modes, the takeback, context switch and every row the design rates below observed.

## Bench

Bench-ready: `octane2-vpro-desktop` runs NT 4.0 to a logged-in desktop on a V12 under `odsy.sys` and `odsy.dll` ([drivers/odsy](../../drivers/odsy/README.md)).
The graphics notebook's 2026-11-29 judgement was that VPro moves to bench-ready when `octane2-desktop` runs with a V12 fitted, which it does as well;
the Fuel's check still runs on a VGA fixture. QEMU fits the board with `-M octane2 -device sgi-odyssey,slot=widget-11,product=v12`
(the pipe is also the default unless `-vga none`; `fuel` has a V12 at `widget-13`, `onyx350` and `tezro` at `widget-12`, and `octane` refuses VPro).
QEMU's model matches the microcode load by its stores, so it cannot prove the lane probe.

## Product, revision, sources, build and test

Product: the VPro (Odyssey) graphics board, as fitted to the Octane2, Fuel, Onyx350 and Tezro. Chip revision: the widget identity's revision
nibble, accepted as the shipped driver accepts it (`0x1`-`0x3` and `0x9`-`0xf`, established in `odsy-defs`); the probe reports the nibble and
refuses the rest. Sources: `odsy-defs`, pinned to the odsy reverse-engineering repository at `ed2b34b`; the public OpenBSD console driver for the
quad fill and PIO cell word streams; the [VPro design](../../docs/designs/graphics-odsy.md).

Test: `cargo test -p odsy` runs on the host, in the toolchain image under `tools/build check`. The data files in `tests/data/` are the expected streams.
No_std: `cargo build --locked --release -p odsy --target ip32/targets/<mips|mipsel>-r5000-none.json -Zjson-target-spec -Zbuild-std=core,compiler_builtins`.
