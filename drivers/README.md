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
| `seeq8003` | `seeq8003.sys` | Seeq 8003 behind the Indy's HPC3 | NDIS 3.0 miniport |
| `newport` | `newport.sys` | Indy Newport graphics: mode, palette, the register window for the display DLL | VideoPort miniport |
| `newport-dll` | `newport.dll` | Indy Newport graphics: drawing through REX3 over a cached mirror ([README](newport-dll/README.md)) | display driver DLL for `win32k.sys` |
| `newport-gl` | `newptgl.dll` | Indy Newport OpenGL: `gl-core` with its CPU rasteriser, each frame sent to `newport.dll` at the swap ([README](newport-gl/README.md)) | OpenGL installable client driver (user-mode DLL) |
| `glscene` | `glscene.exe` | the fixed OpenGL scene `indy-gl-scene` draws and checks ([README](glscene/README.md)) | Win32 test program |
| `gdiscene` | `gdiscene.exe` | the fixed GDI scene `indy-gdi-scene` draws and counts ([README](gdiscene/README.md)) | Win32 test program |
| `stopdesk` | `stopdesk.exe` | the Indy's STOP-over-the-desktop check: a hard error from user mode makes the kernel bug-check with the display driver loaded ([README](stopdesk/README.md)) | Win32 test program |
| `crime` | `crime.sys` | O2 CRM graphics: GBE mode set at 8, 16 and 32 bits, the rendering engine's window and the tiles for the display DLL ([README](crime/README.md)) | VideoPort miniport |
| `crime-dll` | `crime.dll` | O2 CRM graphics: fills and copies by the rendering engine, the rest stored into the tiles from a cached mirror ([README](crime-dll/README.md)) | display driver DLL for `win32k.sys` |
| `rad4` | `rad4.sys` | PsiTech RAD4 (Origin 200), 13 modes at 32 bits | VideoPort miniport |
| `ioc3kbd` | `ioc3kbd.sys` | IOC3 PS/2 block (Origin 200, 2000; a Cad Duo card in the Origin 300's option slot, since the IO-8 has no PS/2 ports; takes the first IOC3 on bus 0 or 1 whose keyboard answers) | keyboard and mouse port driver |
| `ioc4kbd` | `ioc4kbd.sys` | the IOC4's PS/2 block (Origin 350, Onyx 350, Tezro; the IO9's IOC4 is bus 0) ([README](ioc4kbd/README.md)) | keyboard and mouse port driver |
| `macekbd` | `macekbd.sys` | MACE PS/2 ports (O2) | keyboard and mouse port driver |
| `maceaud` | `maceaud.sys` | the MACE audio interface and AD1843 codec (O2), wave out through `mmdrv.dll` ([README](maceaud/README.md)) | NT 4.0 wave device driver |
| `hal2` | `hal2.sys` | HAL2 audio chip (Indy), wave out through `mmdrv.dll` ([README](hal2/README.md)) | NT 4.0 wave device driver |
| `rad1` | `rad1.sys` | the RAD1 audio ASIC on the Octane's base board (board 12), wave out through `mmdrv.dll`, timer-driven since the chip has no interrupt ([README](rad1/README.md)) | NT 4.0 wave device driver |
| `sgimix` | `sgimix.dll` | the mixer driver of the three wave drivers: one destination, the speakers, with a master volume over `IOCTL_WAVE_GET_VOLUME` and `SET_VOLUME`, which `sndvol32.exe` and the mixer API reach ([README](sgimix/README.md)) | user-mode mixer driver DLL for `winmm.dll` |
| `audiotool` | `audiotool.exe` | the audio boot checks' guest program: sets the master volume through the mixer API and writes what each call answered to D: ([README](audiotool/README.md)) | Win32 test program |
| `ioc3net` | `ioc3net.sys` | the IOC3's Ethernet MAC (Origin 200, 2000), in place of `sonic.sys` on a Jazz-made install | NDIS 3.0 miniport |
| `macenet` | `macenet.sys` | the MACE Ethernet MAC-110 (O2), in place of `sonic.sys` on a Jazz-made install | NDIS 3.0 miniport |
| `ioc3ser` | `ioc3ser.sys` | the 16550 behind the IOC3's port B, as COM1 (run on the Origin 200), in place of `serial.sys` | serial port driver |
| `ioc4ser` | `ioc4ser.sys` | the 16550 behind the IOC4's UART 1, as COM1 (Origin 350, Onyx 350, Tezro; the IO9's IOC4 is bus 0) ([README](ioc4ser/README.md)), in place of `serial.sys` | serial port driver |
| `usbohci` | `usbohci.sys` | the OpenHCI USB controller of the Origin 300's IO-8 (Lucent 11c1:5802), with the USB core, hubs and HID boot keyboard and mouse ([README](usbohci/README.md)) | keyboard and mouse port driver, in `i8042prt.sys`'s place |
| `ql12160` | `ql12160.sys` | the QLogic ISP12160 on the IP35 machines' onboard head (Fuel; the Origin 300's IO-8 has the same chip), two buses, interrupt-driven, with the public microcode ([README](ql12160/README.md)) | ScsiPort miniport |
| `serialport` | none | the serial port driver core `ioc3ser` and `ioc4ser` share; a [`Chip`](serialport/src/lib.rs) supplies the mapping and the register functions ([README](serialport/README.md)) | |
| `ps2port` | none | the port driver core the three above share (PS/2 chips or, for `usbohci`, USB events); a [`Chip`](ps2port/src/lib.rs) supplies the registers | |

`ntglue` is what the IOC3 drivers share: console lines, status codes, IRP offsets, and finding and mapping the IOC3 through the HAL.
`ioc3ser` and `ioc4ser` are polled (a 10 ms timer drains the receiver into a 4 KB ring; reads and writes sleep between polls; no interrupt is enabled) and
leave the other port to the HAL as the console and debugger port. Each runs a loopback test of both rates when it loads; `tools/bootcheck/boot origin200-serial`
moves a pattern file over COM1 with NT's own `mode` and `copy` under `ioc3ser`, and the Origin 350 and Tezro desktop checks wait for `ioc4ser`'s loopback lines.

Chip register logic lives in `crates/` (`gdi-core` for the display DLLs' platform, `gl-core` for the OpenGL drivers', `ioc3::ps2`, `mace::ps2`, `mace-eth`, `mace-audio`, `rad1`, `ioc3-eth`, `hpc3`, `wd33c93`, `seeq8003`, `newport`, `gbe`) and is tested on the host
against a recording backend; these crates hold only the NT glue. `ip27/video` (`originfb.sys`, for QEMU's
Bochs VGA card) stays with the Origin port as a test fixture: no SGI machine has that card.
