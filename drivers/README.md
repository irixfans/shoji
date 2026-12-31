# drivers

The NT 4.0 drivers we write, one directory per `.sys`, named for the chip or family they drive (8.3
names, as Microsoft named its own). They link no dependency crates through `--emit obj`: each build
(`build.sh` in the directory, or `tools/build drivers` for all) compiles the crate and everything it depends
on to COFF objects, keeps the archive members reachable from `DriverEntry` and links them with LINK32 under
Wine (`tools/toolchain/driver-objs.sh`). Stock Microsoft drivers stay wherever they work (`ql10wnt` for the ISP1040,
`aic78xx`, `i8042prt`).

| Directory | Binary | Drives | Port |
|---|---|---|---|
| `wd33c93` | `wd33c93.sys` | WD33C93A behind the Indy's HPC3 | ScsiPort miniport |
| `seeq8003` | `seeq8003.sys` | Seeq 8003 behind the Indy's and Indigo2's HPC3; installed by the three `ip22` answer sets; `indy-net` and `indigo2-net` passed 2026-12-11 ([README](seeq8003/README.md)) | NDIS 3.0 miniport |
| `newport` | `newport.sys` | Indy Newport graphics: mode, palette, the register window for the display DLL | VideoPort miniport |
| `newport-dll` | `newport.dll` | Indy Newport graphics: drawing through REX3 over a cached mirror ([README](newport-dll/README.md)) | display driver DLL for `win32k.sys` |
| `newport-gl` | `newptgl.dll` | Indy Newport OpenGL: `gl-core` with its CPU rasteriser, each frame sent to `newport.dll` at the swap ([README](newport-gl/README.md)) | OpenGL installable client driver (user-mode DLL) |
| `crime-gl` | `crimegl.dll` | O2 OpenGL: `gl-core` with its CPU rasteriser, its pixels sent to `crime.dll` as a span stream the rendering engine draws ([README](crime-gl/README.md)) | OpenGL installable client driver (user-mode DLL) |
| `gr2-dll` | `gr2.dll` | Express (GR2) graphics: solid fills by the console tokens, the rest pushed from a cached mirror as FIFO runs ([README](gr2-dll/README.md)) | display driver DLL for `win32k.sys` |
| `gr2-gl` | `gr2gl.dll` | Express OpenGL: `gl-core` with its CPU rasteriser, each frame sent to `gr2.dll` ([README](gr2-gl/README.md)) | OpenGL installable client driver (user-mode DLL) |
| `glscene` | `glscene.exe` | the fixed OpenGL scene `indy-gl-scene` and `o2-gl-scene` draw and check ([README](glscene/README.md)) | Win32 test program |
| `gdiscene` | `gdiscene.exe` | the fixed GDI scene `indy-gdi-scene` draws and counts ([README](gdiscene/README.md)) | Win32 test program |
| `rad4modes` | `rad4modes.exe` | `origin200-rad4-modes` and `origin2000-rad4-modes`: sets every display mode NT lists for the RAD4, reads each back and draws a pattern the check hashes ([README](rad4modes/README.md)) | Win32 test program |
| `proftest` | `proftest.exe` | profiles its own process for `origin200-profile`, `origin300-profile` and `origin350-profile` ([README](proftest/README.md)) | Win32 test program |
| `mptest` | `mptest.exe` | runs pinned work on each processor and reports each one's time and interrupts for `octane-mp-desktop` ([README](mptest/README.md)) | Win32 test program |
| `highmem` | `highmem.exe` | the O2's proof that DMA reaches RAM above 256 MiB, for `o2-highmem` ([README](highmem/README.md)) | Win32 test program |
| `pageholes` | `pageholes.exe` | leaves an NTFS volume only gaps that end inside a page and moves the pagefile into them, for the `*-ntfs-dump` checks ([README](pageholes/README.md)) | Win32 test program |
| `stopdesk` | `stopdesk.exe` | the Indy's STOP-over-the-desktop check: a hard error from user mode makes the kernel bug-check with the display driver loaded ([README](stopdesk/README.md)) | Win32 test program |
| `crime` | `crime.sys` | O2 CRM graphics: GBE mode set at 8, 16 and 32 bits, the rendering engine's window and the tiles for the display DLL ([README](crime/README.md)) | VideoPort miniport |
| `crime-dll` | `crime.dll` | O2 CRM graphics: fills and copies by the rendering engine, the rest stored into the tiles from a cached mirror ([README](crime-dll/README.md)) | display driver DLL for `win32k.sys` |
| `kona` | `kona.sys` | InfiniteReality (KONA) graphics on an Onyx2's XIO widget: finds the pipe from the stage's display node, attaches (byte-lane probe, XG sequence, map RAM test), one 1280 x 1024 x 32 mode, the register window and attach result for the display DLL ([design](../docs/designs/graphics-kona.md)) | VideoPort miniport |
| `kona-dll` | `kona.dll` | InfiniteReality graphics: solid fills and image pushes through the command FIFO from a cached mirror; `kona-punt.dll` pushes every call from the mirror | display driver DLL for `win32k.sys` |
| `mgras` | `mgras.sys` | IMPACT (MGRAS) graphics on an Origin 2000's XIO widget: finds the board from the stage's display node, sets it up for 24-bit RGB as the public driver does, one 1280 x 1024 x 32 mode, the register window for the display DLL ([design](../docs/designs/graphics-mgras.md)) | VideoPort miniport |
| `mgras-dll` | `mgras.dll` | IMPACT graphics: solid fills by the command FIFO, the rest pushed from a cached mirror as runs of one colour; `mgras-punt.dll` writes every call from the mirror, `mgras-cut.dll` also leaves a command half-written for the STOP-over-a-cut-command checks | display driver DLL for `win32k.sys` |
| `gr2` | `gr2.sys` | Express (GR2) graphics of the Indy and Indigo2: one mode, 1280 x 1024 x 8; no NT bench has booted a GR2 board ([README](gr2/README.md)) | VideoPort miniport |
| `odsy` | `odsy.sys` | the VPro (Odyssey) board on the Octane2, the Fuel and, unrun, the Tezro: inherits the board as the firmware left it and offers its one mode ([README](odsy/README.md)) | VideoPort miniport |
| `odsy-dll` | `odsy.dll` | VPro graphics: solid fills as quads, board copies of blocks that do not overlap, the rest as PIO pixel cells from a cached mirror ([README](odsy-dll/README.md)) | display driver DLL for `win32k.sys` |
| `odsy-gl` | `odsygl.dll` | VPro OpenGL: `gl-core` with its CPU pipeline, pixels sent to `odsy.dll` as a span stream; board triangles only behind a ready microcode word ([README](odsy-gl/README.md)) | OpenGL installable client driver (user-mode DLL) |
| `kona-gl` | `konagl.dll` | InfiniteReality OpenGL: `gl-core` with the pipe's token geometry back end, sent to `kona.dll` as `SUBMIT` escapes ([README](kona-gl/README.md)) | OpenGL installable client driver (user-mode DLL) |
| `mgras-gl` | `mgrasgl.dll` | IMPACT OpenGL: `gl-core` with its CPU geometry and rasteriser, its pixels sent to `mgras.dll` as a span stream the board's solid fills draw; no GL token or microcode ([README](mgras-gl/README.md)) | OpenGL installable client driver (user-mode DLL) |
| `rad4` | `rad4.sys` | PsiTech RAD4 and RAD4-KM (Origin 200, Origin 2000), 13 modes at 32 bits | VideoPort miniport |
| `rad4disp-dll` | `rad4disp.dll` | the RAD4's display driver (the name is final): every call drawn on `gdi-core`'s mirror and stored to the frame buffer with CPU stores; `rad4disp-punt.dll` is the bench variant ([README](rad4disp-dll/README.md)) | display driver DLL for `win32k.sys` |
| `bochsvga` | `bochsvga.sys` | **emulated device, not an SGI product**: QEMU's `VGA` card (Bochs VBE), every mode its memory and frame buffer BAR allow at 8, 16, 24 and 32 bits; never the only display a machine has ([README](bochsvga/README.md)) | VideoPort miniport |
| `ioc3kbd` | `ioc3kbd.sys` | IOC3 PS/2 block (Origin 200, 2000; a Cad Duo card in the Origin 300's option slot, since the IO-8 has no PS/2 ports; takes the first IOC3 on bus 0 or 1 whose keyboard answers) | keyboard and mouse port driver |
| `ioc4kbd` | `ioc4kbd.sys` | the IOC4's PS/2 block (Origin 350, Onyx 350, Tezro; the IO9's IOC4 is bus 0) ([README](ioc4kbd/README.md)) | keyboard and mouse port driver |
| `macekbd` | `macekbd.sys` | MACE PS/2 ports (O2) | keyboard and mouse port driver |
| `maceaud` | `maceaud.sys` | the MACE audio interface and AD1843 codec (O2), wave out and in. Proven on QEMU's O2 by `o2-audio` (playback, volume and recording against the source WAV, 2026-12-04, [notebook](../docs/notebooks/origint.md)) ([README](maceaud/README.md)) | NT 4.0 wave device driver |
| `hal2` | `hal2.sys` | HAL2 audio chip (Indy), wave out proven on iris's Indy by `indy-audio` (every source frame equal, then the volume pass, 2026-12-04, [notebook](../docs/notebooks/origint.md)); wave in written, host-tested, not run on a guest ([README](hal2/README.md)) | NT 4.0 wave device driver |
| `rad1` | `rad1.sys` | the RAD1 audio ASIC on the Octane's base board (board 12), wave out and in, timer-driven since the chip has no interrupt. Proven on QEMU's Octane by `octane-audio` (playback, volume and recording, 2026-12-04, [notebook](../docs/notebooks/origint.md)) ([README](rad1/README.md)) | NT 4.0 wave device driver |
| `ice1724` | `ice1724.sys` | the ICE1724 audio controller of the DMediaPro DM8 PCI option (Tezro), wave out and in, timer-driven since the chip has no interrupt. Written and built, not yet run in a guest ([README](ice1724/README.md)) | NT 4.0 wave device driver |
| `maceaud-dll` | `maceaud.dll` | the user-mode audio client for `maceaud.sys`: wave out, wave in, aux and the mixer in one DLL, in place of `mmdrv.dll` and the mixer DLL; its `DRV_INSTALL` creates the `maceaud` service. Proven by `o2-audio` (mixer volume) and `o2-audio-install` (the applet's Add, `installcheck: ok`) on QEMU's O2 ([README](maceaud/README.md)) | user-mode audio driver DLL for `winmm.dll` |
| `hal2-dll` | `hal2.dll` | the same for `hal2.sys` (Indy); creates the `hal2` service. Proven by `indy-audio` and `indy-audio-install` on iris ([README](hal2/README.md)) | user-mode audio driver DLL for `winmm.dll` |
| `rad1-dll` | `rad1.dll` | the same for `rad1.sys` (Octane, the Origin 2000's MediaIO, the PCI board); creates the `rad1` service. Proven by `octane-audio` and `octane-audio-install` on QEMU's Octane ([README](rad1/README.md)) | user-mode audio driver DLL for `winmm.dll` |
| `ice1724-dll` | `ice1724.dll` | the same for `ice1724.sys`; creates the `ice1724` service. Written, not yet proven ([README](ice1724/README.md)) | user-mode audio driver DLL for `winmm.dll` |
| `audioglue` | none | the Win32 half the audio DLLs share: `Sys` over `kernel32` (overlapped transfers on one completion port), `DriverProc` and the service creation; the message logic is the [`sgiaudio`](../crates/sgiaudio/README.md) crate. Its `build.sh` links the three older DLLs; `ice1724-dll` has its own | |
| `audiotool` | `audiotool.exe` | the audio boot checks' guest program: sets the master volume through the mixer API and writes what each call answered to D: ([README](audiotool/README.md)) | Win32 test program |
| `ioc3net` | `ioc3net.sys` | the IOC3's Ethernet MAC (Origin 200, 2000, Octane; installed by those answer sets from `$OEM$\NET\IOC3NET`) | NDIS 3.0 miniport |
| `bcm570x` | `bcm570x.sys` | the BCM5701's Ethernet MAC on the IO9 (Origin 350, Onyx 350, Tezro) ([README](bcm570x/README.md)) | NDIS 3.0 miniport |
| `macenet` | `macenet.sys` | the MACE Ethernet MAC-110 (O2); no O2 answer set installs it yet | NDIS 3.0 miniport |
| `maceser` | `maceser.sys` | the O2's second MACE UART as COM1, under its own service beside stock `Serial`; `o2-serial` ran it in a guest (2026-12-10) ([README](maceser/README.md)) | serial port driver |
| `sccser` | `sccser.sys` | the Zilog SCC of the Indy's and Indigo2's IOC2, under its own service beside stock `Serial` ([README](sccser/README.md)) | serial port driver |
| `ioc3ser` | `ioc3ser.sys` | the 16550 behind the IOC3's port B, as COM1, under its own service beside stock `Serial` (run on the Origin 200; installed by the Origin 200, Octane, Origin 300 and Fuel answer sets, not yet run on the others) ([README](ioc3ser/README.md)) | serial port driver |
| `ioc4ser` | `ioc4ser.sys` | the 16550 behind the IOC4's UART 1, as COM1 under its own service beside stock `Serial` (Origin 350, Onyx 350, Tezro; the IO9's IOC4 is bus 0) ([README](ioc4ser/README.md)) | serial port driver |
| `usbohci` | `usbohci.sys` | the OpenHCI USB controller of the Origin 300's IO-8 (Lucent 11c1:5802), with the USB core, hubs and HID boot keyboard and mouse: key repeat, lock LEDs, the wheel and hot-plug, host-tested and not run in a guest ([README](usbohci/README.md)) | keyboard and mouse port driver, installed under its own service |
| `usbehci` | `usbehci.sys` | the EHCI function of the NEC uPD720101 card (Onyx 350): high speed devices on a root port, the rest left to the OpenHCI companions; run on QEMU's Onyx 350 ([README](usbehci/README.md)) | keyboard and mouse port driver |
| `ql12160` | `ql12160.sys` | the QLogic ISP12160 on the IP35 machines' onboard head (Fuel; the Origin 300's IO-8 has the same chip), two buses, interrupt-driven, with the public microcode ([README](ql12160/README.md)) | ScsiPort miniport |
| `serialport` | none | the serial port driver core `ioc3ser` and `ioc4ser` share; a [`Chip`](serialport/src/lib.rs) supplies the mapping and the register functions ([README](serialport/README.md)) | |
| `ps2port` | none | the port driver core the three above share (PS/2 chips or, for `usbohci`, USB events); a [`Chip`](ps2port/src/lib.rs) supplies the registers | |

"Proven" in the audio rows means a passing boot check on an emulator, not hardware, and every audio driver is installed unattended by the `unattend.inf` in its directory (a setupapi INF run from `cmdlines.txt`; [design](../docs/designs/oem-driver-install.md#37-sound)).

`ntglue` is what the IOC3 drivers share: console lines, status codes, IRP offsets, and finding and mapping the IOC3 through the HAL.
`ioc3ser` and `ioc4ser` are polled (a 10 ms timer drains the receiver into a 4 KB ring; reads and writes sleep between polls; no interrupt is enabled) and
leave the other port to the HAL as the console and debugger port. Each runs a loopback test of both rates when it loads; `tools/bootcheck/boot origin200-serial`
moves a pattern file over COM1 with NT's own `mode` and `copy` under `ioc3ser`, and the Origin 350 and Tezro desktop checks wait for `ioc4ser`'s loopback lines.

Chip register logic lives in `crates/` (`gdi-core` for the display DLLs' platform, `gl-core` for the OpenGL drivers', `ioc3::ps2`, `mace::ps2`, `mace-eth`, `mace-audio`, `rad1`, `ice1724`, `ioc3-eth`, `hpc3`, `wd33c93`, `seeq8003`, `newport`, `gbe`) and is tested on the host
against a recording backend; these crates hold only the NT glue. `bochsvga` (`bochsvga.sys`, for QEMU's
Bochs VGA card) is an emulated-device driver: no SGI machine has that card, and the authentic card is every machine's default display.
