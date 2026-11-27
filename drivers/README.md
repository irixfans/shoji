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
| `newport` | `newport.sys` | Indy Newport graphics | VideoPort miniport |
| `gbe` | `gbe.sys` | O2 GBE | VideoPort miniport |
| `rad4` | `rad4.sys` | PsiTech RAD4 (Origin 200), 13 modes at 32 bits | VideoPort miniport |
| `ioc3kbd` | `ioc3kbd.sys` | IOC3 PS/2 block (Origin 200, 2000; a Cad Duo card in the Origin 300's option slot, since the IO-8 has no PS/2 ports; takes the first IOC3 on bus 0 or 1 whose keyboard answers) | keyboard and mouse port driver |
| `macekbd` | `macekbd.sys` | MACE PS/2 ports (O2) | keyboard and mouse port driver |
| `ioc3net` | `ioc3net.sys` | the IOC3's Ethernet MAC (Origin 200, 2000), in place of `sonic.sys` on a Jazz-made install | NDIS 3.0 miniport |
| `macenet` | `macenet.sys` | the MACE Ethernet MAC-110 (O2), in place of `sonic.sys` on a Jazz-made install | NDIS 3.0 miniport |
| `ioc3ser` | `ioc3ser.sys` | the 16550 behind the IOC3's port B, as COM1 (run on the Origin 200), in place of `serial.sys` | serial port driver |
| `usbohci` | `usbohci.sys` | the OpenHCI USB controller of the Origin 300's IO-8 (Lucent 11c1:5802), with the USB core, hubs and HID boot keyboard and mouse ([README](usbohci/README.md)) | keyboard and mouse port driver, in `i8042prt.sys`'s place |
| `ql12160` | `ql12160.sys` | the QLogic ISP12160 on the IP35 machines' onboard head (Fuel; the Origin 300's IO-8 has the same chip), two buses, interrupt-driven, with the public microcode ([README](ql12160/README.md)) | ScsiPort miniport |
| `ps2port` | none | the port driver core the three above share (PS/2 chips or, for `usbohci`, USB events); a [`Chip`](ps2port/src/lib.rs) supplies the registers | |

`ntglue` is what the IOC3 drivers share: console lines, status codes, IRP offsets, and finding and mapping the IOC3 through the HAL.
`ioc3ser` is polled (a 10 ms timer drains the receiver into a 4 KB ring; reads and writes sleep between polls; no interrupt is enabled) and
leaves port A to the HAL as the console and debugger port. It runs a loopback test of both rates when it loads, and `tools/bootcheck/boot origin200-serial`
moves a pattern file over COM1 with NT's own `mode` and `copy`.

Chip register logic lives in `crates/` (`ioc3::ps2`, `mace::ps2`, `mace-eth`, `ioc3-eth`, `hpc3`, `wd33c93`, `seeq8003`, `newport`, `gbe`) and is tested on the host
against a recording backend; these crates hold only the NT glue. `origint/video` (`originfb.sys`, for QEMU's
Bochs VGA card) stays with the Origin port as a test fixture: no SGI machine has that card.
