# odsy

`odsy.sys`, the VideoPort miniport of the VPro (Odyssey) board, under stock `videoprt.sys` with our display driver
[`odsy.dll`](../odsy-dll/README.md) ([D-0037](../../docs/decisions/D-0037-graphics-driver-names.md)). Step 2 of the
[VPro design](../../docs/designs/graphics-odsy.md#10-order-of-work): it inherits the board as the firmware left it and offers the one mode that
firmware scans out.

Serves the VPro boards (V6 to V12) on the Octane2 and the Fuel, and takes the Tezro's widget though no run has used it, revision nibble as `odsy::probe` accepts it. Sources: the [`odsy`](../../crates/odsy)
chip crate over `odsy-defs` (pinned to the odsy reverse-engineering repository), the public OpenBSD console driver for the set-up words
(attribution in `crates/odsy/src/setup.rs`), and the design.

**Finding the board.** The loader's display node (`SGI-ODSY`) says where: the miniport maps the window it names, `0x410000` bytes by
`VideoPortGetDeviceBase` (the HAL passes an internal-bus address through). Without a node it looks at the Octane2's widget 11, physical `0x1b000000`.
The widget numbers are the crossbar port numbers of the published `hinv` captures (odsy `devices/board/widget-placement.md`; chips
`platforms/ip35/graphics-widget-attach.md`): 11 on the Octane2 (9 on two Octane captures), 13 on the Fuel, 12 on the Tezro, Onyx 350 and Origin 350. A VPro is a
crossbar widget with no PCI bridge, so on an IP35 node its window is `widget << 24` (nasid 0). `odsy::display::Config` accepts those widgets in their host's window form
and refuses every other widget or window, and a node it refuses is not answered by a look at the Octane2's address: the miniport fails to start. The Onyx 3000's
N-brick pipe widget is unknown (no capture, no shipped text gives it), so it is refused too. The miniport tries each byte-lane rule on the identity word
(`odsy::probe::probe_lane`) and refuses to start when none or several read it, or when the microcode-ready word (`+0x201594`) is not what a
started board gives. A board found down leaves the HAL's serial console.

**Set-up.** `HwInitialize` sends the console driver's words once: sequencer registers, transform tables, raster blocks, the drawable (origin
`0x2000`, 80 tiles of pitch), the 32 display-mode words, cursor control and the gamma ramp. The timing and the scan-out size
are the firmware's; `devarc`'s `vpro` feature does its half on the bench (below). The stage starts the board without the microcode, so when the loader's
display node is there (only our stage writes one) the miniport first loads the user's array from `\SystemRoot\System32\ucode\buzz_ucode.bin`
(`odsy::ucode::load`: a fixed path, because no shipped binary names a registry value; a file that is missing or fails the SHA-256 check is left unloaded). A board
with no node was started by a boot PROM, which loaded its own program, and is not reloaded.

**Modes.** The firmware's: 1280 x 1024 at 60 Hz, 32 bits, red in bits 7:0 (the board's own order, so the display driver's mirror needs no
conversion). Setting it changes nothing on the board. There is no frame buffer to map (the board has no host-addressable pixels), no colour
map, no pointer and no interrupt, and a client that maps video memory, such as `framebuf.dll` or Setup's text mode, is refused.

**Modes from `.vfo` files.** [`tools/odsy-modes`](../../tools/odsy-modes/README.md) converts the user's `.vfo` files into the `REG_BINARY` value
`OdsyModes` under the service's `Device0` key (the miniport cannot read files), and `odsy::timing` walks it and refuses what no source gives a
value to. `odsy::modeset::set_mode` sets a mode in the order of IRIX's board manager: the display FIFO's levels, the clock-speed codes, the clock
part, both table areas, the scan-out and output words, the generator's words. **No extra mode is offered yet** (the timing words 260, 292 and 304 and the digital-output board's register writes are in odsy, `ClockPart::Dcd2`, but nothing drives them): the clock part is written over the
board's two-wire controller, whose register bits odsy-defs grades unknown, so the only clock port refuses and the miniport lists the firmware's mode
alone. The code that reads the value and sets a mode on request is built but unreachable until a port exists. Stereo, dual-head, external-sync and
genlock forms and modes above 1280 x 1024 are refused whatever the port.

**Private requests** (`odsy::gdi`): `IOCTL_REGS` returns the mapped window and the lane rule; `IOCTL_SAY` prints a line on the HAL's console.

**Interrupts.** IRIX gives the board's five sources (crossbar error, flags, DMA, retrace, software sync) one crossbar interrupt each and writes their vectors, target and
destination addresses into the widget (`odsy::intr`). The HAL has no crossbar interrupt allocator, so the driver takes the allocation from the display node: a version 2
block (`odsy::display::Irq`) carries the NT level and vector, the host widget's number, the five vectors and the two addresses. With one, `find_adapter` writes the routing
registers and sets the video port's interrupt, and `HwInterrupt` answers for the flags source as `odsyFlagInterrupt` does (flags AND enables, acknowledged once). Without
one the driver takes no interrupt, as before. No source is enabled yet (nothing services DMA, retrace or software sync, and `odsy::startup` leaves the flag enables off), so the
command FIFO writer still polls its flow gate. `odsy::intr` also holds what each host's allocator hands out, for the stage that writes the node: IP35 levels 10 to 14 after
the ten the Bedrock reserves, and on IP30 the lowest free HEART bits of the level-0 groups (3 to 7 first), both software expectation.

**Installing.** [`oemsetup.inf`](oemsetup.inf) is the Display applet's disk (Settings, Display Type, Change, Have Disk): the DDK's video script with the `odsy` service
(group Video, system start), `odsy.sys`, `odsy.dll` and the OpenGL client driver `odsygl.dll` ([`odsy-gl`](../odsy-gl)), and `[OpenGLDrivers] odsy = odsygl`, which the script
writes as the value `OpenGLDrivers\odsy` for `opengl32`. The disk needs the tag file `sgiodsy`. `test_oemsetup.py` checks the INF's names agree; no disk has been run through the applet.

**Not done:** the takeback for a STOP screen, bring-up without firmware, a two-wire clock port (so no extra mode is offered), hardware fills beyond the quad (waiting for odsy's page on them),
enabling any interrupt source and a stage that writes the version 2 node, the Tezro, Onyx 350 and Origin 350 (their widget 12 is accepted, but the stage's start-up of an IP35 node looks only at widget 13),
the Onyx 3000's N-brick pipe (widget unknown), a nasid other than 0, and the Display applet's disk (never run).

Build and check the image (kits unpacked in `$W/kits`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/odsy/build.sh
```

Run: `tools/bootcheck/boot octane2-vpro-desktop`. Results: the [graphics notebook](../../docs/notebooks/graphics.md).
