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
and refuses every other widget or window. The miniport looks for the board only where a display node of its own put it: a stage writes that node for every board it found, so a tree without one (a machine with no VPro, or a refused node) makes `HwFindAdapter` return `ERROR_DEV_NOT_EXIST` and no window is read. A node that names another board (a family CD registers every display miniport, and each is offered every display node) or has no data, as a VGA card's has, is not ours either (`odsy::display::Node::offer`). The Octane2's widget 11 is not tried as a fallback, since on a Fuel, a Tezro or any machine without that widget the read is a bus error (STOP 0x2E). The Onyx 3000's
N-brick pipe widget is unknown (no capture, no shipped text gives it), so it is refused too. The miniport tries each byte-lane rule on the identity word
(`odsy::probe::probe_lane`) and refuses to start when none or several read it, or when the microcode-ready word (`+0x201594`) is not what a
started board gives. A board found down leaves the HAL's serial console.

**Set-up.** `HwInitialize` sends the console driver's words once: sequencer registers, transform tables, raster blocks, the drawable (origin
`0x2000`, 80 tiles of pitch), the 32 display-mode words, cursor control and the gamma ramp. The timing and the scan-out size
are the firmware's; the Octane2's little-endian PROM (`ip30/prom`, feature `vpro`) does its half, and `devarc`'s `vpro` feature does it on the bench stage and the Fuel (below). Both start the board without the microcode, so when the loader's
display node is there (only our stage writes one) the miniport first loads the user's array from `\SystemRoot\System32\ucode\buzz_ucode.bin`
(`odsy::ucode::load`: a fixed path, because no shipped binary names a registry value; a file that is missing or fails the SHA-256 check is left unloaded). A board
with no node was started by a boot PROM, which loaded its own program, and is not reloaded. A loaded array stays in non-paged memory and goes to the HAL through its private export `HalSetDisplayMicrocode` (checked there again), so the
HAL's STOP-screen takeback loads it too.

**Modes.** The firmware's: 1280 x 1024 at 60 Hz, 32 bits, red in bits 7:0 (the board's own order, so the display driver's mirror needs no
conversion). Setting it changes nothing on the board. There is no frame buffer to map (the board has no host-addressable pixels), no colour
map, no pointer and no interrupt, and a client that maps video memory, such as `framebuf.dll` or Setup's text mode, is refused.

**Modes from `.vfo` files.** [`tools/odsy-modes`](../../tools/odsy-modes/README.md) converts the user's `.vfo` files into the `REG_BINARY` value
`OdsyModes` under the service's `Device0` key (the miniport cannot read files), and `odsy::timing` walks it and refuses what no source gives a
value to. `odsy::modeset::set_mode` sets a mode in the order of IRIX's board manager: the display FIFO's levels, the clock-speed codes (timing words 208, 212 and 216 into display
register 0x2b00 and bits 14:12 and 17:15 of 0x2700, as the driver copies them; the hardware's code-to-divisor table is unknown and not needed for that), the clock
part, both table areas, the scan-out and output words, the generator's words. The clock part is written over the board's two-wire controller (`odsy::i2c::TwoWire`, the option port at
display registers 0x2740 and 0x2741), by the driver's sequence for one register: start with the address byte, the register number, the value with the stop, each byte's done flag polled
(800 passes of 100 microseconds, then 400 for the acknowledge and for busy) and the driver's reset on any failure. The reset's wait for an idle controller has no limit in the driver and
is capped here at 100 ms. The part is chosen by the strap word's board revision, 0 the part at 0x26 and anything else the part at 0x58 (inferred). **Every `.vfo` mode the converter accepts is
offered** (18 of the 71 shipped files: no full-screen stereo or dual-head forms and nothing above 1280 x 1024, which the facts do not allow). A board with the Dual Channel Display card (the option card's register 0, low nibble 3, read over the option port at 0x1f when display register 0x2701 bit 10 is clear; `odsy::modeset::dual_channel_fitted`)
writes its main clock part as any board does and then, last, the card's own load in `odsy_LoadDCD2Regs`' order (odsy d03f81ab, `software/kernel/dcd2-dac-init.md`): device 0x1f register 3 = 0, the 1050 DAC writes (fifteen calls and the 256-entry ramp, each failure ignored but the first),
device 0x5c from words 284 to 312, 600 ms, device 0x1f from words 256 and 260, the logic reprogramming (register 3 = 8, registers 1 and 2 = 0, register 3 = 1, 600 ms) and device 0x17 from words 264 to 280. The driver's behaviour is established, the DAC registers' meanings are inferred; no model of the card exists, so this is tested against a fake controller only.
**Genlock.** The DWORD `GenlockSource` under the service's `Device0` key picks the sync source of every registry mode: 1 sets the external-sync form of the mode set (the generator
word with 0x42, the clock part retuned for locking, the genlock enable and the flags interrupt's bit 31) and keeps the lock state, 0 or absent runs free. The flags source's bit 31 then queues a DPC
that retunes the clock part to the locked or free values as IRIX's genlock handler does (`odsy::genlock`); it needs the stage's interrupt allocation, so without one an external mode is refused. Not
built: framelock (word 224 names a second format whose detector words the record would have to carry) and the digital-output board's retune.
No mode has been set on a board or on the model yet: the mode set and the controller sequence are tested only against a fake controller.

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

**Not done:** the takeback for a STOP screen, bring-up without firmware, the digital-output board's helpers and its fitted flag, hardware fills beyond the quad (waiting for odsy's page on them),
enabling any interrupt source and a stage that writes the version 2 node, the Tezro, Onyx 350 and Origin 350 (their widget 12 is accepted, but the stage's start-up of an IP35 node looks only at widget 13),
the Onyx 3000's N-brick pipe (widget unknown), a nasid other than 0, and the Display applet's disk (never run).

Build and check the image (kits unpacked in `$W/kits`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/odsy/build.sh
```

Run: `tools/bootcheck/boot octane2-vpro-desktop`. Results: the [graphics notebook](../../docs/notebooks/graphics.md).
