# Origin 350 (IP35)

[Status overview](README.md)

Windows NT 4.0 on the SGI Origin 350, in emulation (QEMU). It boots from SGI's PROM 6.210, through our chain loader, to a logged-in desktop on one processor, and on NT 4.0 Server to a logged-in desktop on four. The two-processor Workstation check and the network check pass. Nothing has run on a real Origin 350.

Last checked against the notebooks on 2026-12-03; the serial rows were updated for the runs of 2026-12-06 on 2026-12-10. Every check named below is a boot check in [`tools/bootcheck`](../../tools/bootcheck/README.md): it starts the emulator, drives the guest and compares what it sees.

## What works now

- **Four processors on NT 4.0 Server.** Check `origin350-mp-prom-desktop-server` passed 2026-12-02 (`bootcheck: origin350-mp-prom-desktop-server: ok`, `main` `ae6060f5` plus the check's crops). The disk is the one `origin300-server-setup` made by running NT Setup on the Origin 300 model, with this HAL and the Origin 350's drivers put on by `tools/ntsetup/refresh`. The console reads `4 System Processors [256 MB Memory] MultiProcessor Kernel`; Ctrl+Alt+Delete and Return log on at 640 x 480 (see the next paragraph); winmsd's System tab lists CPUs 0 to 3 (`MIPS-R14000`, `SGI-IP35`) and its Version tab reads "Microsoft (R) Windows NT (TM) Server". The finished SYSTEM hive has `ProductType = ServerNT` and `RegisteredProcessors = LicensedProcessors = 4`. Log: [serial log](../notebooks/ip35/2026-12-02-origin350-mp-prom-desktop-server-ok.boot.txt). Screens: [desktop](../notebooks/ip35/2026-12-02-origin350-mp-prom-desktop-server-ok.desktop.png), [System Properties](../notebooks/ip35/2026-12-02-origin350-mp-prom-desktop-server-ok.sysdm.png), [winmsd Version](../notebooks/ip35/2026-12-02-origin350-mp-prom-desktop-server-ok.winmsd-version.png), [winmsd System](../notebooks/ip35/2026-12-02-origin350-mp-prom-desktop-server-ok.winmsd-system.png). A second processor sometimes does not start on the Origin 300 model's Setup boots (below).

  **Display mode changed.** That 2026-12-02 pass ran the stock VGA driver at 640 x 480: `tools/ntsetup/refresh` left an `lh` subkey list NT 4 does not read, so osloader booted Setup's own hive. With that fixed, the Origin 350 runs `originfb`, whose one mode is 800 x 600 x 16, and `refresh --mode` now writes that as its `DefaultSettings`. On 2026-12-03 the check reached the logon dialog and the desktop at 800 x 600 with four processors (`bootcheck: origin350-mp-prom-desktop-server: ok` on two runs), but both runs' proof stages ended early on gates still recorded for the Workstation, so System Properties is the last screen seen: [logon dialog](../notebooks/ip35/2026-12-03-o350-res-800x600-run1.logon-dialog.png), [System Properties](../notebooks/ip35/2026-12-03-o350-res-800x600-run2.sysdm.png). The winmsd gates need a recording run. Cause and evidence: [IP35 notebook](../notebooks/ip35.md), 2026-12-03. The disk of that run came from a `origin300-server-setup` run whose verdict was FAILED on the processor-count marker (the known one-processor boot), though the install finished.

  ![winmsd System tab on the Origin 350 under NT 4.0 Server: four MIPS-R14000 rows](../notebooks/ip35/2026-12-02-origin350-mp-prom-desktop-server-ok.winmsd-system.png)

- **The low 128 KiB, 2026-12-27.** `origin350-mp-prom-desktop-server` passed again after the layer stopped giving NT the pages other processors' uncached low stores reach ([notebook](../notebooks/ip35.md)).

- **Two processors on NT Workstation.** Check `origin350-mp-prom-desktop` ended `ok` on 2026-12-02 with `2 System Processors`: Workstation's licence allows two, so NT starts one of the other three. See the [IP35 notebook](../notebooks/ip35.md).

- **Logged-in NT desktop, one processor.** Check `origin350-prom-desktop`, passed 2026-11-28 on main `05fb6935`, the rerun that shows the current HAL name. The machine has four R16000 processors and 2 GiB in QEMU, and NT's uniprocessor kernel runs on one of them. System Properties reads `MIPS-R14000`, `SGI-IP35`, 262,144 KB. winmsd's System tab reads `Sindows HAL (IP35)`. Log: [serial log](../notebooks/ip35/origin350-prom-desktop-codename-20261128.boot.txt). Screens: [desktop](../notebooks/ip35/origin350-prom-desktop-codename-desktop-20261128.png), [System Properties](../notebooks/ip35/origin350-prom-desktop-codename-sysdm-20261128.png), [winmsd System](../notebooks/ip35/origin350-prom-desktop-codename-winmsd-system-20261128.png).

  ![The NT desktop on the Origin 350](../notebooks/ip35/origin350-prom-desktop-codename-desktop-20261128.png)

  ![winmsd System tab on the Origin 350: SGI-IP35, Sindows HAL (IP35), two processor rows](../notebooks/ip35/origin350-prom-desktop-codename-winmsd-system-20261128.png)

  winmsd lists CPU 0 and CPU 1, although the kernel reports one System Processor. See the known issues below.

- **Keyboard and logon.** The same check uses `ioc4kbd.sys` on the IOC4's PS/2 port. Its log shows the keyboard's reset and enable replies, and Ctrl+Alt+Delete and Return log on. The first 2026-11-28 run had the same keyboard; its log is linked under the evidence.

- **Clock.** The HAL reads the IOC4's calendar clock. With the guest clock set to 11:30, the desktop read 11:36 and then 11:44, so the clock runs. The first run had an Invalid System Time box over the desktop, because the HAL's clock read worked only on the IOC3. The 2026-11-28 notes record the fix.

- **COM1 loopback at load.** `ioc4ser.sys` passes its loopback at 9600 and 115200 baud, and the log says `COM1 is the IOC4's UART 1`. Log lines, from the 2026-11-28 `ioc4ser` run ([serial log](../notebooks/ip35/origin350-prom-desktop-ioc4ser-20261128.boot.txt)): `ioc4ser: loopback at 9600 bytes ok`, `ioc4ser: loopback at 115200 bytes ok`. Its screens are [System Properties](../notebooks/ip35/origin350-prom-desktop-ioc4ser-sysdm-20261128.png) and [winmsd System](../notebooks/ip35/origin350-prom-desktop-ioc4ser-winmsd-system-20261128.png). Data sent over COM1 is not yet shown; see below.

- **Firmware stage on the model.** Check `origin350-prom-stage` passed 2026-11-27. The chain-loaded stage prints on the IOC4's UART 0, brings both PIC heads to little-endian mode, finds the IO9's three devices and reads the shim disk through the ISP12160. Log: [serial log](../notebooks/ip35/origin350-prom-stage-20261127.boot.txt).

- **Boot to the logon screen.** Check `origin350-prom-boot` passed 2026-11-27. NT's kernel starts our HAL on the PIC, the system disk on bus 0 reads, and the Begin Logon screen shows. Log: [serial log](../notebooks/ip35/origin350-prom-boot-20261127.boot.txt). Screen: [logon](../notebooks/ip35/origin350-prom-boot-logon-20261127.png).

## How it boots

SGI's stock PROM 6.210 is the firmware, and it runs unchanged on the model. We add a chain loader and a stage, the same route as the Origin 300 and the Fuel.

1. Power-on. The stock PROM runs. A shim is installed in the flash, then a cold reset starts the stage. The shim status check reads the flash through the stock PROM and reports the same state as on the Fuel ([log](../notebooks/ip35/origin350-shim-status-20261126.boot.txt)).
2. The stage runs on the little-endian side. It brings both PIC heads to little-endian mode, prints on the IOC4's UART 0, finds the IO9's devices and reads the NT disk through the ISP12160 behind head 0.
3. The stage hands over to `osloader`, which loads NT's kernel and our HAL. The HAL banner `Sindows HAL (IP35)` prints on the IOC4 console, with the PIC at widget 15.
4. NT's uniprocessor kernel starts `ql12160.sys` for the disk, `originfb.sys` for the VGA card in head 0 device 2, and the keyboard and COM1 drivers.
5. The logon dialog and the desktop follow.

The model's processor is an R16000, but the stage and NT report `R14000`. That is the model's own implementation number and is not yet explained.

## Firmware

**Stock PROM 6.210 with a chain loader and a stage.** The PROM is SGI's image, unchanged. The stage is our ARC front end for the IP35 family. Evidence: the [stage check](../notebooks/ip35/origin350-prom-stage-20261127.boot.txt) and the [design](../designs/ip35-nt-platform.md).

**Not yet shown.**
- A return to IRIX. The Origin 300 has a switch back to IRIX on the model; the Origin 350 is not built for it. See the [IP35 notebook](../notebooks/ip35.md).
- The four-processor restart blocks that the stock PROM leaves for the other three processors. The multiprocessor checks test only the stage's blocks.

## Drivers and hardware

| Device | Driver | State |
|---|---|---|
| CPU, interrupts, timer, clock | `Sindows HAL (IP35)` on the PIC | Starts four processors on NT Server (2026-12-02). The clock is read from the IOC4 calendar. |
| PIC (two heads at widget 15) | the HAL | Both heads come up little-endian in the stage run. Interrupts work on one and on four processors. |
| SCSI disk (ISP12160) | `ql12160.sys` | Works. The system is read from bus 0. |
| Display (QEMU VGA card in head 0 device 2) | `originfb.sys` | Works to the logon screen and the desktop. Other cards: not yet shown. |
| Keyboard (IOC4 PS/2) | `ioc4kbd.sys` | Works. The checks type into the guest. The model keeps the keyboard on controller port 0; the real IO9's wiring is not known. |
| Serial, COM1 (IOC4 UART 1) | `ioc4ser.sys` | Loopback passes at 9600 and 115200 baud when the driver loads. `origin350-serial` ok 2026-12-06, two runs (evidence `serial-drain-race-20261206`): the host's capture of COM1 holds the 4 KiB pattern twice byte for byte, so the file went both ways. |
| Ethernet (BCM5701 on the IO9) | `bcm570x.sys` | Works on the bench QEMU: `origin350-net` passed on 2026-12-02 after the stage set the card's BAR ([notebook](../notebooks/ip35.md)). It failed three times on 2026-11-29. |
| Multiprocessor kernel | NT's `ntoskrnl` multiprocessor build | Works: two processors on Workstation, four on Server (2026-12-02). |
| Audio | none | Not yet shown. The Origin 350 has no audio check. |
| OpenGL | none | Not yet shown. |
| NT Setup | the CD's own files | `origin350-setup` passes to the desktop and its facts (2026-12-12). See the section above. The Server disk is still the one made by Setup on the Origin 300 model. |

## NT Setup on the model, 2026-12-12

`origin350-setup` (Setup run by the stage on the PIC head, 2 GiB, four R16000) passes on `main` `33786f94`: setupldr, text mode, GUI mode and the installed system to the desktop, with `FACTS.TXT` read off the disk and the install checks holding (18 of 18). Two things had stopped the installed system earlier:

- **Window exhaustion, fixed in `d719b4cd`.** The PIC has four device windows. The CD's `vga.sys` takes two (the legacy ports and the 0xa0000 aperture), `ioc4ser.sys` takes a third for its port, and the stage had put the IOC4, disk and Ethernet BARs where each needed a window of its own, so the display miniport got none and the kernel stopped with `STOP: c0000143` (`DISPLAY_DRIVER.DLL`) before the desktop. The stage now places the IOC4 in its own megabyte and the disk and Ethernet BARs below 0xa0000 in megabyte 0 (host test in `crates/pic`).
- **Intermittent hang after the `Service Pack 1` banner.** One 2026-12-12 rerun on `d719b4cd` printed the banner of the installed system and then nothing until the check's timeout. It did not recur in the passing run, and the Tezro's GUI-mode hang has the same signature (see its [status page](ip35-tezro.md)); the cause is open.

The Setup stage names every PCI display `S3` to the CD's `[Map.Display]`, so it loads `vga.sys`. The CD's `cirrus.sys` recognises the CL-GD5446 as "Cirrus Logic 5446" in the installed hives but the earlier analysis found it keeps no mode for it; that analysis conflicts with the hives and is not settled (James decided to use the CD's cirrus driver).

- Nothing has run on a real Origin 350. Every result is from QEMU's `origin350` machine, on the `sgi-origami-pic-le` branch at `e5558ae9d39`.
- **The four-processor stage no longer panics, but finds no disk on current QEMU.** The 2026-11-29 panics came from the processors the stage parks. Processors 1 to 3 wrote Status without KX in `secondary_wait`, took a Reserved Instruction exception on their first 64-bit load, and ran the exception handler on one shared fixed stack, whose frames landed on the stage's ARC tree counters. One run under a write watchpoint found the writer; that the missing KX raises the exception is inferred from the fix removing it. `e98b5e08` keeps KX, with a host test that fails on the old code. The one-processor Tezro check has no parked processor and was clean. With the fix, `origin350-net` builds its tree and lists four R14000 processors and the IOC4, then stops at `nothing to boot`: the stage's scan of the onboard SCSI chip finds no disk. On the bench QEMU (`811656ae350`) the PIC's 32-bit DMA byte swap ignores control bit 9, so the stage's request words arrive with their bytes exchanged; QEMU's own page calls that an approximation. A QEMU change fixes it and is not merged. The HAL's `pic::check` also clears bit 19, so `ql12160.sys` and `bcm570x.sys` should meet the same exchange, but no run got that far. `bootcheck verify` was not run on the stopped run. Logs: [after the fix](../notebooks/ip35/2026-11-30-origin350-net-park-fixed.boot.txt), [no-disk diagnosis](../notebooks/ip35/2026-11-30-origin350-prom-stage-nodisk-diag.boot.txt), [the panic before the fix](../notebooks/ip35/2026-11-30-origin350-net-stage-tree-panic.boot.txt).
- **The 2026-11-29 multiprocessor failure, since fixed.** The check `origin350-mp-prom-desktop` ran once on 2026-11-29 and exited 1. The stage panicked with `devarc: panic: index out of bounds: the len is 4 but the index is 2684394076`, and NT never started. The same message and index appear in two runs of the network check, on two different revisions. The 2026-11-30 notebook entries find the cause (first bullet above). Logs: [mp run](../notebooks/ip35/origin350-mp-prom-desktop-prove-20261129.boot.txt), [network stage panic](../notebooks/ip35/origin350-net-stage-panic-20261129.boot.txt).
- **The 2026-12-02 rerun of `origin350-mp-prom-desktop-server` failed.** `4 System Processors` and `ioc4kbd: ready` printed, then the screen never reached the desktop crop; it showed a partly drawn Begin Logon box with a fragment of the splash on a black 800 x 600 screen ([screen](../notebooks/ip35/2026-12-02-recheck-origin350-mp-prom-desktop-server-FAILED.screen.png), [log](../notebooks/ip35/2026-12-02-recheck-origin350-mp-prom-desktop-server-FAILED.boot.txt)). Not diagnosed; one run.
- **Second processor not always started.** Two `origin300-server-setup` boots on the two-processor Origin 300 model printed `1 System Processor`. `HalStartNextProcessor` returns false when no restart block is ready, which a late-parking processor would cause; not traced. See the [IP35 notebook](../notebooks/ip35.md).
- **Two processors under a one-processor kernel.** winmsd lists CPU 0 and CPU 1. The stage describes two processors for the Origin 350, as it does for the Origin 300, while the kernel is uniprocessor. Not fixed. Screen: [winmsd System](../notebooks/ip35/origin350-prom-desktop-codename-winmsd-system-20261128.png). Log: [serial](../notebooks/ip35/origin350-prom-desktop-codename-20261128.boot.txt).
- **Network works on the bench QEMU.** `origin350-net` passed on 2026-12-02 (20 of 20 pings each way). The stage had left the BCM5701's BAR unset, so `bcm570x.sys` mapped bus address 0 and failed to initialise; the stage now sets it. The 2026-11-29 failures (a stage panic, fixed as described above) are in the [first log](../notebooks/ip35/origin350-net-20261129.boot.txt) and [second log](../notebooks/ip35/origin350-net-r2-20261129.boot.txt); the pass is in the [ip35 notebook](../notebooks/ip35.md).
- **COM1 data passed twice on 2026-12-06.** Commit `3e6d623e` (2026-12-02) had recorded a first passing `origin350-serial` run with no verdict line in its kept log; two runs on 2026-12-06 end `bootcheck: origin350-serial: ok`. The model's trace lines carry no device name, so the check cannot show that a `mode` command changed the baud rate. The earlier record shows the check missing before it landed: [log](../notebooks/ip35/origin350-serial-not-on-main-20261129.boot.txt).
- **Model points still open.** Six points for the PIC machines were recorded on 2026-11-29, P12 to P17 in the [IP35 notebook](../notebooks/ip35.md). P16 matters here: what the stock PROM leaves in the other three processors' restart blocks is not known.
- **Load-sensitive timeouts.** On a busy host the stage's shim install ran past the default wait three times. The runs that passed used a longer wait. Host load was 100 to 400 on 224 processors, so run times say nothing about speed.
- **Hardware.** The real IO9, its PIC, its keyboard and COM1 wiring, and the multiprocessor restart path are unknown until a machine runs.

## Evidence

All paths are in this repository.

Passing runs:
- [2026-12-02-origin350-mp-prom-desktop-server-ok.boot.txt](../notebooks/ip35/2026-12-02-origin350-mp-prom-desktop-server-ok.boot.txt) (four processors on NT Server, 2026-12-02)
- [origin350-prom-desktop-codename-20261128.boot.txt](../notebooks/ip35/origin350-prom-desktop-codename-20261128.boot.txt) (desktop, 2026-11-28, main `05fb6935`)
- [origin350-prom-desktop-ioc4ser-20261128.boot.txt](../notebooks/ip35/origin350-prom-desktop-ioc4ser-20261128.boot.txt) (keyboard and COM1 loopback, 2026-11-28)
- [origin350-prom-desktop-20261128.boot.txt](../notebooks/ip35/origin350-prom-desktop-20261128.boot.txt) (first desktop run, 2026-11-28, with the Invalid System Time box)
- [origin350-prom-stage-20261127.boot.txt](../notebooks/ip35/origin350-prom-stage-20261127.boot.txt) (stage, 2026-11-27)
- [origin350-prom-boot-20261127.boot.txt](../notebooks/ip35/origin350-prom-boot-20261127.boot.txt) (boot to logon, 2026-11-27)
- [origin350-shim-status-20261126.boot.txt](../notebooks/ip35/origin350-shim-status-20261126.boot.txt) (shim status, 2026-11-26)

Failing runs:
- [origin350-mp-prom-desktop-prove-20261129.boot.txt](../notebooks/ip35/origin350-mp-prom-desktop-prove-20261129.boot.txt) (multiprocessor desktop)
- [origin350-net-20261129.boot.txt](../notebooks/ip35/origin350-net-20261129.boot.txt) and [results](../notebooks/ip35/origin350-net-20261129.result.txt) (network, first run)
- [origin350-net-r2-20261129.boot.txt](../notebooks/ip35/origin350-net-r2-20261129.boot.txt) and [results](../notebooks/ip35/origin350-net-r2-20261129.result.txt) (network, second run)
- [origin350-net-stage-panic-20261129.boot.txt](../notebooks/ip35/origin350-net-stage-panic-20261129.boot.txt) (network, stage panic)

Screens:
- [desktop](../notebooks/ip35/origin350-prom-desktop-codename-desktop-20261128.png), [System Properties](../notebooks/ip35/origin350-prom-desktop-codename-sysdm-20261128.png), [winmsd System](../notebooks/ip35/origin350-prom-desktop-codename-winmsd-system-20261128.png), [winmsd Version](../notebooks/ip35/origin350-prom-desktop-codename-winmsd-version-20261128.png) (2026-11-28, main `05fb6935`)
- [System Properties](../notebooks/ip35/origin350-prom-desktop-ioc4ser-sysdm-20261128.png), [winmsd System](../notebooks/ip35/origin350-prom-desktop-ioc4ser-winmsd-system-20261128.png) (2026-11-28, keyboard and COM1)
- [logon](../notebooks/ip35/origin350-prom-boot-logon-20261127.png) (2026-11-27)
- [display frame of the stopped network run](../notebooks/ip35/origin350-net-desktop-20261129.png), [final display](../notebooks/ip35/origin350-net-r2-final-display-20261129.png) (2026-11-29, failing runs)

Full history: the [IP35 notebook](../notebooks/ip35.md), the [IP35 platform design](../designs/ip35-nt-platform.md) and the [IP35 family note](../designs/ip35-family.md).
