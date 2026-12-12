# kona

`kona.sys`, the VideoPort miniport of the InfiniteReality (KONA) pipe on an Onyx2's XIO widget, under stock `videoprt.sys`, with our
display driver `kona.dll` ([`drivers/kona-dll`](../kona-dll)) and our OpenGL client driver `konagl.dll` ([`drivers/kona-gl`](../kona-gl/README.md)).
The chip logic is in [`crates/kona`](../../crates/kona/README.md) and runs on the host; this crate is the NT glue. Design:
[graphics-kona](../../docs/designs/graphics-kona.md).

The pipe has no host-addressable pixels, so `kona.dll` draws through the command FIFO and the miniport does not map a frame buffer. It finds
the pipe, attaches to it, loads its firmware when the user's files are there, clears the screen, hands the display driver the register
window, and finishes the command `kona.dll` left open when the HAL takes the display over at a bug check.

**Finding the pipe.** `HwFindAdapter` asks the video port for the display controller node's configuration data. The device-specific block
in it is the firmware stage's ([`kona::display`](../../crates/kona/src/display.rs)): the widget, where its window is reached, the byte-lane
rule and `SYS_END` setting the stage's probe picked, the mode, and the board kind. No node, a node whose mode is not the one mode below, or a
block the parser rejects means `ERROR_DEV_NOT_EXIST`, and the display stays with the HAL.

**Attach.** The stage attached once; the miniport attaches again (`kona::bring_up`: identity under each lane rule, the lane probe, the XG
writes, the map RAM test of its first 4096 entries, the display-mode load), then makes IRIX's two board reads (`kona::board::probe`) and
refuses a node that names a different board than the pipe reads (`kona.sys: error: the display node says ...`). Then it paints display ID 0
over the screen (`paint_display_id`). Each refusal after the node is found puts one `kona.sys: error:` line on the HAL's console. The window is reached through
the KX window, as the HAL and the stage reach every device, because the HAL maps no XIO widget for a driver.

**Firmware.** Last in `HwFindAdapter`, because a loaded ARM has no textport. `fwfile.rs` opens `arm1.u`, `geif.u`, `ged1b.u` and `ge11.u`
through `ZwCreateFile` and friends, which `HwFindAdapter` may call at PASSIVE_LEVEL, and `kona::fw::load` checks all four before it writes a
register. None is bundled or committed: they are the user's, from `usr/gfx/ucode/KONA/` of an IRIX install, and no disk
preparation copies them yet. The directory is a `FirmwareDirectory` string value read through `VideoPortGetRegistryParameters` (which key the video port
reads it from is unverified), else `\SystemRoot\System32`. A missing or refused file leaves the pipe in its textport with one console line and the adapter still starts
(the model draws without firmware); a read that fails mid-load leaves the ARM stalled and fails the adapter.

**Modes.** One: 1280 x 1024 at 60 Hz, 32 bits, `0x00RRGGBB`. Setting it clears the screen to black through `kona::gdi::Chip::fill` unless
the caller keeps memory. No frame buffer to map, no palette, no pointer (the DLL draws its own into its mirror), no interrupt
(`HwInterrupt` is none, the video interrupt is not routed).

**Start-up.** A pipe whose firmware loaded gets the start-up packets here, with one contiguous block of pinned memory (event page, the desktop's context and four GL contexts) named to the pipe by map RAM runs and the physical form; `IOCTL_START` returns that record (`kona::pool::StartReply`) to the display driver. A start-up that fails fails the adapter.

**Private requests.** `IOCTL_REGS` returns the window's address, the lane rule, `SYS_END` and the map RAM entry count (`kona::gdi::RegsReply`);
`IOCTL_SAY` prints a line on the HAL's console; `IOCTL_STOP_BLOCK` returns the address and length of the STOP block that `kona.dll` keeps the writer's
accounting in. `HwResetHw` is the HAL's hand-over: it reads that block and pads the open command (`kona::stop::take_back`), or sends the
mop-up packet if the count is lost, with every wait bounded.

**Install.** [`oemsetup.inf`](oemsetup.inf) is the driver disk for the Display applet's Have Disk, and runs as `DefaultInstall` from an
unattended GUI-mode step. It copies `kona.sys` to `system32\drivers` and `kona.dll` and `konagl.dll` to `system32`, makes the service `kona` (group
`Video`, start 1), writes `Device0\InstalledDisplayDrivers` = `kona` and `VgaCompatible` = 0 under it, and, in its `[OpenGLDrivers]`
section, the value `kona = konagl` under `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\OpenGLDrivers` that `opengl32` reads to find the
ICD from the display driver's name. It carries no firmware. [`test_oemsetup.py`](test_oemsetup.py) checks that the INF names what the build
produces (sections, files, service, the display driver's name, the ICD's file). It is a file check: the INF has not been run through the
Display applet or `InstallHinfSection`. The form is the setupapi one that NT 4.0's own `DISPLAY.INF` is in (probe B of the
[OEM install design](../../docs/designs/oem-driver-install.md), section names only), the copy and service sections follow the shape probe C
ran from `cmdlines.txt`, and the `Class = Display` line, the `[OpenGLDrivers]` section as an `AddReg` list and the destination directory 11 are not
observed on NT 4.0. The boot checks do not use it: `onyx2-kona-desktop` has `refresh --display kona=...` put the files and the `kona` service on a Setup-made
disk, and `onyx2-kona-gdi-scene` and `onyx2-kona-stop` install `kona.sys` as the `jazzg364` service of the Magnum miniport's disk.

**Not working yet.** `konagl.dll` has no device pixel format from `kona.dll`, so `opengl32` has nothing to offer it and the registration does
nothing until the display DLL answers `OPENGL_GETINFO` and the sub-escapes ([`kona-gl` README](../kona-gl/README.md)). The Onyx 3000 and
Onyx 350 pipes (an IP35 Bedrock widget window, the Bedrock's credit rule) are not attached: the node parser and `bring_up` know only the
Onyx2's widget window, and the N-brick pipe widget is unknown. No Windows NT boot of real hardware exists, so everything here ran against
QEMU's `sgi-kona` model only, and no start-up packet sequence is sent (graphics-kona K1).

Build and check the image (kits unpacked in `$W/kits`, this checkout mounted at `/src`):

```sh
TOOLCHAIN_IMAGE=localhost/shoji-kits tools/toolchain/ctr $W sh -c 'ln -sfn /opt/nt/kits /w/kits; ln -sfn /opt/nt/nt4 /w/nt4; sh /src/drivers/kona/build.sh'
```

`build.sh` runs the chip crate's host tests, links `kona.sys` with the four `Zw` file calls added to the import library, and checks the
image's imports (`videoprt.sys`, the four `ntoskrnl.exe` calls and `HalDisplayString` from `hal.dll`). The INF test runs with
`python3 -m unittest` in this directory.

Run: `tools/bootcheck/boot onyx2-kona-desktop`, `onyx2-kona-gdi-scene` and `onyx2-kona-stop`.
