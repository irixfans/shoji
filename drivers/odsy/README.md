# odsy

`odsy.sys`, the VideoPort miniport of the VPro (Odyssey) board, under stock `videoprt.sys` with our display driver
[`odsy.dll`](../odsy-dll/README.md) ([D-0037](../../docs/decisions/D-0037-graphics-driver-names.md)). Step 2 of the
[VPro design](../../docs/designs/graphics-odsy.md#10-order-of-work): it inherits the board as the firmware left it and offers the one mode that
firmware scans out.

Serves the VPro boards (V6 to V12) on the Octane2, revision nibble as `odsy::probe` accepts it. Sources: the [`odsy`](../../crates/odsy)
chip crate over `odsy-defs` (pinned to the odsy reverse-engineering repository), the public OpenBSD console driver for the set-up words
(attribution in `crates/odsy/src/setup.rs`), and the design.

**Finding the board.** The widget sits at the Octane2's widget 11, physical `0x1b000000`, a `0x410000`-byte window mapped by
`VideoPortGetDeviceBase` (the HAL passes an internal-bus address through). The miniport tries each byte-lane rule on the identity word
(`odsy::probe::probe_lane`) and refuses to start when none or several read it, or when the microcode-ready word (`+0x201594`) is not what a
started board gives. A board found down leaves the HAL's serial console.

**Set-up.** `HwInitialize` sends the console driver's words once: sequencer registers, transform tables, raster blocks, the drawable (origin
`0x2000`, 80 tiles of pitch), the 32 display-mode words, cursor control and the gamma ramp. The microcode, the timing and the scan-out size
are the firmware's; `devarc`'s `vpro` feature does its half on the bench (below).

**Modes.** One: 1280 x 1024 at 60 Hz, 32 bits, red in bits 7:0 (the board's own order, so the display driver's mirror needs no conversion).
Setting it changes nothing on the board. There is no frame buffer to map (the board has no host-addressable pixels), no colour map, no
pointer and no interrupt, and a client that maps video memory, such as `framebuf.dll` or Setup's text mode, is refused.

**Private requests** (`odsy::gdi`): `IOCTL_REGS` returns the mapped window and the lane rule; `IOCTL_SAY` prints a line on the HAL's console.

**Not done:** the takeback for a STOP screen, bring-up without firmware, modes from `.vfo` files, hardware fills beyond the quad, copies,
interrupts, and the Fuel, Tezro and Onyx 350 (other widgets and the host chip's flags).

Build and check the image (kits unpacked in `$W/kits`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/odsy/build.sh
```

Run: `tools/bootcheck/boot octane2-vpro-desktop`. Results: the [graphics notebook](../../docs/notebooks/graphics.md).
