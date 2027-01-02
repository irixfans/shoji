# mgras

The IMPACT (MGRAS) board's chip crate: identity read and byte-lane probe, the numeric FIFO packet writer
with bounded waits, the six-write solid fill, glyph rows, a read-only board-state check, and the `Chip` head
the display driver DLL links. `no_std`, over `mmio::Io`, tested on the recording double. Registers come from
`mgras-defs`.

Every packet is a numeric register write (a software expectation from the public driver and gr4's
`2d-transactions` page). The GL command stream is separate (see below). Nothing here initialises
the board; `check_state` only reads.

What is assumed, not known:

- The 64-bit packet store uses the lane the identity probe found. A read cannot confirm it.
- The FIFO writer sends while the level in the low byte of `0x020008` is below the driver's high threshold
  `0x47`. The FIFO's depth, the burst size (16) and the wait bound (1000 reads, 10 us apart) are not measured.
- A glyph background's 12-bit fields are the component shifted left four. The low nibble's treatment on the
  board is unknown, and gr4's two descriptions of the driver disagree for components that have one set.
- Glyph rows past 8 columns, and the 9 to 16 form's one-row arming, are inferred from the driver's loop.
  The `Chip` head does not draw glyphs; the encoder is here for the next batch.

Model gaps (from the QEMU `sgi-mgras` manual page, not run): the model reads FIFO status as always empty, so
the poll-timeout path and the open-command report cannot be exercised on it; it takes only the console fill
and glyph rows, so the burst and block pixel writes would be logged unimplemented; whether it answers the busy
word at `0x020200` was not checked.

## Host layouts

`Host` picks the register layout: an XIO widget (Octane, Origin; HQ4) or an Indigo2 GIO64 slot (HQ3). The display node's version 2 block
carries it (`Config::words_host`; a version 1 block is an XIO board); `Config::indigo2` names a board at `0x1f000000` or `0x1f400000`.
On a GIO board the crate sends each packet as two 32-bit stores (header at `0x70080`, payload at `0x70084`, as the PROM does), reads the
FIFO level as the low seven bits of `0x70004`, idles on `0x70000` and `0x70104`, and recognises the board by the GIO product word at `+0` or `+4`.

`gio::bring_up` starts a GIO board from cold for a 1280 x 1024 60 Hz frame with the writes SGI's PROM makes (gr4
`indigo2-host-startup.md`, `default-video-bringup.md`) and the raster back end's cold start as SGI's kernel does it (gr4
`indigo2-raster-cold-start.md`: PP1 link sync, RDRAM sync, drive-current calibration, raster registers), and `gio::GioHead`
is the text console over it. The video timing tables are not
in the tree: the firmware copies them from the user's IP22 5.3 Rev E PROM image in flash into a version 4 display node
(`Config::words_timing`), after checking their digest.

Tested only on iris's model (`indigo2-impact-blank-iso-setup`, `indigo2-impact-setup`, `-gdi-scene`, `-gl-scene`, `-stop`). Not done or not known, any of which may leave a real board dark or wrong:

- The raster back end's cold start has run on iris's model only, which needs none of it. The model's RDRAMs read back clean at
  any drive current, so the calibration's choice is untested; two branches of the sync are hand-read in gr4.
- **Byte lanes are probed.** Whether HQ3 follows the GIO bus's little-endian bit (words at their own address) or keeps a big-endian
  host's lanes (words in the other half of the doubleword) is unknown (gr4 `devices/hq3/byte-order.md`), and the GIO64 specification
  (section 4.2.1) allows either. `gio::probe_lane` sets a flag through the privileged flag set register (`0x50008`) and clears it
  through the clear register (`0x5000c`) under each rule. The wrong rule swaps the two, so only the right one reads set, then clear.
  It then writes the two command FIFO marks (`0x50020`, `0x50024`) and reads them back, since loads may not take the route stores do.
  It runs after the slot reset and again after each of the two configuration words, whose big-endian bits have an unknown effect. The
  HAL's head and the miniport each probe, and refuse a board if neither rule or both pass or the marks read back wrong. No real board
  has run either rule; the probe rests on the set and clear roles gr4 rates as inferred. iris models the first rule only.
- **What the probe does not test.** It makes 32-bit accesses to host-interface registers only. That a byte or halfword sits at the other
  end of its word under the first rule, and that the display-bus windows (`0x60000` up) follow the rule the host interface does while
  the GIO word's `display_bus_big_endian` bit is set, are assumptions.
- The PROM's endian bits in the GIO configuration word are left set; their effect is unknown.
- The GIO microcode load is refused and not supported (the kernel's steps are in gr4 `software/kernel/microcode-download.md`).

A GIO board's FIFO and display-bus waits have no deadline, as SGI's have none: a board that stops draining hangs the caller there.

## Board variants

`read_variant` decodes the two board-version words into product, engine counts and TRAMs per path (gr4 `board-identity.md`, inferred). On a
two-engine board (SSI, MXI and kin) `start_desktop` selects both raster engines and tells the pixel processors the count before the raster
state, as the IRIX kernel does (`two-re.md`). What a one-engine board needs of that is unknown, so nothing is written for it.

## Microcode load

`ucode`, `download` and `loader` put the host-interface and GE11 programs on an Octane or Origin board from the user's own IRIX files
(`usr/gfx/ucode`, its `MGRAS/` listings kept in place), as gr4's `microcode-download` page describes the kernel and `gfxinit` doing it.
Nothing is bundled. `loader::load_ucode` reads the board's product and engine count, picks and reads the three files, checks sizes and the
listing header, and only then stores: the host-interface RAM with a read-back, each engine's program and start stores, then the stall
bit cleared. A refusal before that writes nothing.

Not known, so not written: the GE read-back check (which words each of the kernel's two passes reads, from which port), so engines load
unverified and the reply says so; the engine revision, which IRIX gets from a probe program this crate lacks, so the caller names it; whether
the board runs the host-interface program from word 0 on the start; whether the numeric packet path still works under it; and the
Indigo2's GIO microcode RAM, which is refused.

## GL command stream

`token` encodes the words the IRIX OpenGL client stores to the board's command port, from gr4 `software/opengl/gl-commands.md` and
`icd-sequences.md`: context opener, matrices, viewport and scissor, depth, cull and shade state, lights, material, clear, primitive begin and
end, vertex, colour and normal attributes, flush, swap, the format and buffer words and a geometry-engine table load. `frame_len` and `check`
walk a stream by its own framing. `Fifo::send_stream` sends one to the command window as 32-bit stores (XIO: `0x120400`, the kernel's window;
GIO: the user FIFO `0x70080`), polling the FIFO level before each burst.

Every word is a software expectation (what the shipped client sends), not a board measurement. Not encoded because the page does not give the
words or their meaning: texture state and images, fog, polygon offset, stencil, the `0x9f04` and `0x9e00` visual words, the
contents and destinations of the five geometry-engine tables, and the per-context image. Open: whether `0x120400` is the FIFO the packets reach
at `0x20400` (gr4 `two-re.md`), so a caller that mixes the two should wait for idle between them; how many FIFO entries a 32-bit store takes (one
is assumed, the cautious reading); and the swap's second half (the buffer-select write at retrace), which is not done here.
The back end that drives this from OpenGL calls is `drivers/mgras-gl`'s `board`.

## Product, revision, sources, build and test

Product: the IMPACT (MGRAS) graphics board of the Octane. Chip revision: the HQ3 identity word's revision nibble (31:28) is reported and not checked;
the crate accepts the part and manufacturer pair `0xc003` and `0x2aa`, which `mgras-defs` rates inferred. Sources: `mgras-defs`, pinned to the gr4
reverse-engineering repository at `077eb45`; the public driver and gr4's `2d-transactions` page; the [IMPACT design](../../docs/designs/graphics-mgras.md).

Test: `cargo test -p mgras` runs on the host, in the toolchain image under `tools/build check`.
No_std: `cargo build --locked --release -p mgras --target ip32/targets/<mips|mipsel>-r5000-none.json -Zjson-target-spec -Zbuild-std=core,compiler_builtins`.

`take_back` (the HAL head's `driver_ran`) resets the board's Crossbow link and starts it again for the STOP screen after a display driver ran, as IRIX's panic path does, instead of finishing a command the driver left open (gr4 `hq4-host-interface.md`, "Taking the board back"). It writes no video timing and runs no raster back-end steps; `Fifo::send_cut` leaves a command open for the checks that need one.
