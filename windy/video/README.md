# windy/video

`newport.sys`, a VideoPort miniport for the Indy's Newport graphics, run under
stock `videoprt.sys` and `framebuf.dll`. The mode, palette and pixel-push logic
is in [`crates/ip22hw`](../../crates/ip22hw) (`rex3`, `vc2`, `xmap9`, `cmap`,
`newport`, `newport_cfg`) and runs on the host; this crate is the NT glue: the
entry points the video port calls, the register and shadow mappings and the
refresher timer.

Build and check the image (kits unpacked in `$W/kits` by
`tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/windy/video/build.sh
```

It ends with `check-image.py`: machine `0x166`, native subsystem, relocations,
no `.bss`, imports from `videoprt.sys` and `ntoskrnl.exe` only and only from a
fixed list of names, and no doubleword store in the code.

## Design

`framebuf.dll` draws into one linear buffer and reports nothing about what it
touched; Newport has no host-addressable pixels. So the miniport reports one
mode (1280x1024, 8 bits, palette-driven) with a linear **shadow** in the 1.25 MiB
the firmware reserved, and a DPC timer (33 ms) pushes it to the screen. Each
tick scans up to 8 bands of 16 lines against a pool copy of what was last pushed
and pushes at most 2 changed ones: block draw over the band with colour from the
host, then one word write per pixel to HOSTRW0's GO address with the colour index
in the top byte (`px << 24`, unpacked, as Linux's console logo path does). Every
REX3 access is a word: its registers are 64-bit pairs and `Backend` has no
doubleword access.

Mode set follows the firmware's state: VC2 display, timing, display-ID and cursor
functions on (the timing tables stay the firmware's), clipping off, then all 32
XMAP9 mode entries set to colour index, 8 bits, gamma bypassed. The colour map
takes `IOCTL_VIDEO_SET_COLOR_REGISTERS` at 8 bits per channel. The requests
`framebuf.dll` sends (read from the DDK sample and the shipped binary's calls)
are answered: number of modes, available and current mode, set mode (with the
no-zero flag), reset, colour registers, map and unmap video memory, pointer
capabilities (none, so the engine draws the cursor into the shadow). Colour
capabilities are refused and `framebuf.dll` uses its defaults.

`HwResetHw` is the HAL's hand-over for a bug check: it stops the refresher and
reloads the 16 console colours, taking no lock.

## What it reads

The display controller node's configuration data, through
`VideoPortGetDeviceData(VpControllerData)`: the registry's full resource
descriptor, with a device-specific block of little-endian words: version 1, REX3
base, width, height, bits per pixel, bitplanes, XMAP9 mode in use, shadow base,
shadow size. The miniport refuses to start (`ERROR_DEV_NOT_EXIST`) unless the
mode is 1280x1024x8 and the shadow holds a frame.

## Not yet run under NT

Running it needs the Windy HAL (`HalTranslateBusAddress` for the `Internal` bus
and uncached mappings of physical addresses below 512 MiB, `HalAcquireDisplayOwnership`,
which `videoprt.sys` imports), an ARC tree with the `DisplayController` node
above and the shadow reserved as firmware-permanent memory, and a setup image
whose `TXTSETUP.SIF` `[Display]` entry and `Services\newport` key install and
select the miniport with `framebuf.dll`.

Unverified until it runs:

- The cost of a tick. A band is 20480 word writes and a scan of 8 bands is 41 K
  uncached reads; neither is measured. `TICK_MS`, `SCAN_BANDS` and `PUSH_BANDS`
  are guesses. RWPACKED (four pixels a word) is the first speed-up.
- Which bytes of DCBDATA0 and HOSTRW0 REX3 takes from a word store on a
  little-endian CPU. The values here are the ones a big-endian driver writes
  (Linux and NetBSD, and the REX3 specification's most-significant-first
  layout); the design relies on the chips following the CPU's endian bit.
- That block draw with colour from the host needs the SETUP write the
  specification asks for (Linux's logo path omits it; it is sent here), and
  that the console's 8-bit board leaves DRAWMODE1 compatible with colour index.
- The by-value 64-bit arguments (`PHYSICAL_ADDRESS` to
  `VideoPortGetDeviceBase`, `VideoPortMapMemory`; `LARGE_INTEGER` to
  `KeSetTimerEx`). The first call's register use matches the shipped
  `jazzg364.sys`'s; the others are not compared.
- That `VideoPortVerifyAccessRanges` accepts the shadow range, which is RAM the
  firmware reserved.
- The XMAP9 mode-write strobe is stretched for the slowest pixel clock, and the
  XMAP9 configuration register (8 or 24-bit system) is left as the firmware set it.
- A refresher pass interrupted by a bug check can leave a block draw half
  sent when the HAL starts drawing text.
