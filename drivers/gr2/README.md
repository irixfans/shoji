# gr2

`gr2.sys`, the VideoPort miniport for the Express (GR2) graphics of the Indy and Indigo2, under stock `videoprt.sys`, with
[`gr2.dll`](../gr2-dll) as the display driver. The chip logic is in [`crates/gr2`](../../crates/gr2).

The firmware stage describes the board in the display node ([`gr2::display`](../../crates/gr2/src/display.rs)). The miniport maps the window, requires the
probe word and the console microcode's running state (the HAL's text head starts the board, since the reset it needs is the HAL's), probes the byte-lane
rule and decodes the board's ports without writing to them. It refuses a flat-panel adapter, monitor code 6 and 14, and any other mode than 1280x1024x8.
It answers the mode queries (one mode, at 60 or 72 Hz by the monitor code), clears the screen on a mode set, loads the palette, reports no hardware pointer (the display DLL drives VC1's cursor itself), and
maps a shadow frame for a client that draws into memory (Setup's text mode draws there and fails video start-up without one): the stage reserves 2 MiB below the top of RAM and describes it in the display node's version 3 block, and a timer pushes the changed 16-line bands to the screen as runs through the same head `gr2.dll` uses. The timer starts when a client maps the shadow and stops when it unmaps it or resets the device, so `gr2.dll` is never overdrawn. With it Setup's text mode starts on iris's Express board, but the screen stays as the PROM left it: iris's `gr2 metrics` counts no span from NT, so the pushes are unconfirmed (2026-12-11).
It also answers the private requests `IOCTL_REGS` (window and lane rule, for `gr2.dll`) and `IOCTL_CHECK_UCODE`, and in `gr2-bench.sys` (`test-hooks`) `IOCTL_SAY`.

`IOCTL_CHECK_UCODE` reads the user's `hq2.bin` and `ge7.bin` and checks them against the full pair (IRIX 6.5's), returning the outcome in the reply. It does not
start the full microcode: that needs the host's graphics reset, which the HAL owns. No microcode is in the repository.

**Not run.** No NT bench boots a GR2 board, so this driver has not loaded anywhere. The host tests are `crates/gr2`'s, against a board model built from the
gr2 pages. `build.sh` (in the toolchain image) runs them, builds `gr2.sys` and `gr2-bench.sys` and checks that it imports only the video port calls it uses.
