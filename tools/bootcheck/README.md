# bootcheck

Boot checks stand in for golden transcripts. A check file in `checks/` names a machine's boot and what
must be true of it: marker lines the serial console shows in order, and the SHA-256 of a pixel crop
of each named screenshot (the Logon Information dialog, the taskbar's Start button). The crops avoid
anything that changes between runs: clocks, the pointer, the dialogs that follow first logon, the hand animated in the Begin Logon box.

| Check | Machine | Emulator |
|---|---|---|
| `origin200-desktop` | Origin 200, uniprocessor kernel, a PsiTech RAD4 under `rad4.sys` at 1280 x 1024 x 32 | QEMU |
| `origin200-prom-desktop` | Origin 200 reached through SGI's stock PROM 6.156 and the chain loader: the PROM boots the shim from a volume-header disk, which installs the dual-order boot block and later clears the mode word's bit 15, and the little-endian stage runs from the node flash and RAM to the desktop and the proof screens. No byte-order property is set. Needs `IP27PROM_PAYLOAD` | QEMU with an earlier change's mode-word replay |
| `origin2000-prom-desktop` | one-node Origin 2000 (deskside topology, io6g BaseIO) reached through SGI's stock CPU PROM 6.156 and base I/O PROM, then the same chain loader, to the desktop on the RAD4-KM and the proof screens. Needs `IP27PROM_PAYLOAD` and `IO6_PROM` | QEMU with an earlier change's mode-word replay |
| `origin200-mp-prom-desktop` | Origin 200 on two processors (NT's multiprocessor kernel, QEMU's VGA card) reached through SGI's stock PROM 6.156 and the chain loader, as `origin200-prom-desktop`: both processors take the node's one flash word and come up little-endian, and the proof stage shows both. Needs `IP27PROM_PAYLOAD` | QEMU with an earlier change's mode-word replay |
| `origin2000-mp2-prom-desktop` | two-node Origin 2000 (one processor per node, the RAD4-KM display) reached through the stock CPU PROM 6.156, the base I/O PROM and the chain loader run with node count 2: each node's flash gets the boot block and the cleared mode word and node 1 gets its own copy of the stage in RAM, and the proof stage shows two processors and 262,144 KB. Needs `IP27PROM_PAYLOAD` and `IO6_PROM` | QEMU with an earlier change's mode-word replay |
| `origin300-prom-desktop` | Origin 300 reached through SGI's stock IP35 PROM 6.210 and the chain loader: the PROM boots the shim from a volume-header disk on the onboard SCSI bus, which installs the dual-order boot block and a stub in sector 0 of the node flash, then writes the little-endian stage into the flash tail and clears the mode word's bit 15; the CPUs come up little-endian and the stub starts the stage from RAM. Two processors, keyboard and mouse over USB (`origin300-usb`'s devices), then the proof screens. No byte-order property is set. Needs `IP35PROM_PAYLOAD` | QEMU with an earlier change and an earlier change's mode-word replay |
| `origin200-mp-desktop` | Origin 200, two processors | QEMU |
| `origin2000-desktop` | one-node Origin 2000, a PsiTech RAD4-KM in the XIO PCI carrier (PCI bus 1, widget 12) under `rad4.sys` at 1280 x 1024 x 32; `STAGE=ntarc` only | QEMU `sgi-origami` with an earlier change's catalogue slots |
| `origin2000-mp2-desktop` | two-node Origin 2000, one processor per node, the same display; `STAGE=ntarc` only | QEMU as above |
| `origin200-setup` | Origin 200 running NT Setup itself, unattended, through the NT ARC stage: the stage starts `setupldr` from the CD, text mode loads our HAL as the OEM HAL and copies the files, the guest restarts twice (GUI mode, then the installed system) and the check logs on to the desktop at 640 x 480 on QEMU's VGA card. The CD copy and the disk come from `tools/ntsetup/prepare`; no `INSTALLED` | QEMU |
| `origin2000-setup` | the same Setup run on the one-node Origin 2000 (QEMU `origin2000`, deskside topology, io6g BaseIO), ending in the proof stage on the installed system | QEMU |
| `o2-setup` | NT Setup itself on the O2, unattended, through the NT ARC stage: text mode loads our HAL as the OEM HAL, stock `aic78xx.sys`, `crime.sys` under the frame-buffer entry's name (the CD's `framebuf.dll` cannot draw without the old shadow, so not run since the rename) and `macekbd.sys` under `i8042prt.sys`'s; the guest restarts twice (`run-qemu.py` resets the machine itself when the stage has not restarted after the HAL's cold-reset line, a labelled stand-in until QEMU #2416 makes the model act on CRIME's cold-reset bit; QEMU runs with `-icount` because the flash model's 150 us byte-load window follows the host clock without it) and the installed system logs on at 1024 x 768 on the GBE, then the proof stage. The CD copy and disk come from `tools/ntsetup/prepare` | QEMU O2 branches |
| `origin200-serial` | Origin 200 with `ioc3ser.sys`: a 4 KiB pattern file moved over COM1 (the IOC3's port B, on a host socket) both ways, at 9600 and 115200 baud, by NT's `mode` and `copy`; `fc` checks the copy | QEMU |
| `origin350-prom-stage` | Origin 350 (`origin350`, four processors, 2 GiB) through SGI's stock PROM 6.210 and the chain loader, as far as the stage: both PIC heads little-endian, the IOC4's UART 0 as console, the IO9's devices, the shim disk read through the ISP12160, then `nothing to boot` (no NT disk). Needs `IP35PROM_PAYLOAD`, `QEMU` and `qemu-sgi-machine-init` beside it (`QEMU_SGI_MACHINE_INIT`) | QEMU with an earlier change (the little-endian PIC) |
| `origin300-stop7b` | Origin 300 (IP35): the kernel banner and STOP 0x7B, ql10wnt off, through the NT ARC stage | QEMU with the IP35 byte-order restart and the XBridge little-endian mode |
| `origin300-logon` | Origin 300 booting from its ISP1040 to the logon screen on QEMU's VGA card | QEMU with an earlier change (head E's interrupts) as well |
| `origin300-mp-logon` | Origin 300 on two processors (NTKRNLMP; interface 0 and interface 1, slot A each), the IOC3 on PCI bus 1: `ioc3kbd.sys` and `ioc3ser.sys` find it, the serial loopback test passes, the logon screen shows (the IO-8 has no PS/2 ports, so nothing answers it) | QEMU with an earlier change as well |
| `octane-stop7b` | Octane (IP30): the kernel banner and STOP 0x7B, ql10wnt off, through the NT ARC stage. Emulator-only | QEMU with the Octane bank wrap and byte-order restart (an earlier change) |
| `octane-logon` | Octane booting from its onboard ISP1040 on HEART's interrupts to the logon screen on QEMU's VGA card in the Bridge's slot 5 (a fixture) | QEMU with an earlier change |
| `octane-desktop` | Octane with `ioc3kbd.sys` and the DS1687 clock: Ctrl+Alt+Delete and Return reach the desktop | QEMU with an earlier change |
| `octane2-desktop` | the same on the Octane2 (R12000, 256 MiB of which 255 MiB are given to NT) | QEMU with an earlier change |
| `origin300-desktop` | Origin 300 on two processors with a Cad Duo (an IOC3 card with PS/2 ports) in head E's option slot 2: `ioc3kbd.sys` passes over the IO-8's IOC3 (no PS/2 ports) and takes the card's, Ctrl+Alt+Delete and Return reach the desktop, and the taskbar clock reads the IO-8's calendar | QEMU with an earlier change, and an earlier change stacked on it for the IOC3 card's INTB change (run from qemu branch `sgi-origami-o300-cadduo`) |
| `origin300-usb` | Origin 300 on two processors with `usbohci.sys` in the keyboard port driver's place: the IO-8's OpenHCI on PCI bus 1 enumerates QEMU's `usb-kbd` and `usb-mouse` (one of them behind a hub the model adds); Ctrl+Alt+Delete, Enter, a Start button click, the Run box and `winmsd` are all USB input | QEMU with an earlier change as well |
| `origin200-net` | Origin 200 with `ioc3net.sys` in place of the Jazz adapter's driver: TCP/IP at 192.0.2.1, the machine's Ethernet on a tap device in a private network namespace (`netns`, no root) whose host side is 192.0.2.1; NT's `ping -n 10` writes to COM1 and the host pings the guest ten times | QEMU |
| `indy-desktop` | Indy, `newport.sys` and our display driver `newport.dll` | iris |
| `indy-gdi-scene` | Indy as `indy-desktop`, plus `gdiscene.exe` from the Run key: a fixed GDI scene whose screen hash must be the one `framebuf.dll` gives (`REF=1` makes that run), and whose register stores, printed on the serial line, must stay under a bound (`[[counter]]` entries), then the pointer is parked at two places and the screen saved at each. `gdiscene.exe` runs with `ack`: it holds each step until the host has saved the screen and pressed Ctrl, so the shots follow the program under any host load. Needs `BUILD/drivers/newport.dll` and `BUILD/tests/gdiscene.exe` | iris |
| `indy-gl-scene` | Indy as `indy-gdi-scene`, plus our OpenGL ICD: `glscene.exe` (from the Run key) and `newptgl.dll` (beside it on D:) register and load the ICD, draw a lit, depth-tested, textured scene through `opengl32` and swap; the renderer string must be the ICD's, the read-back frame's hash must equal the host test's, the counters must show the frame crossed to `newport.dll`, and the window's screen crop must hash to the recorded value. Needs `BUILD/drivers/newport.dll`, `newptgl.dll` and `BUILD/tests/glscene.exe` | iris |
| `indy-restart` | Indy: a native program (`envtest`, in `autochk.exe`'s place) sets a boot variable through the kernel's system-environment calls, Start > Shut Down > Restart brings NT back to logon and the desktop through the PROM's hook, and the program reads the variable again | iris |
| `o2-gdi-scene-8`, `o2-gdi-scene-16`, `o2-gdi-scene-32` | O2 under the NT ARC stage as `o2-desktop`, but 1280 x 1024 at 8, 16 and 32 bits, set by `crime.sys` and drawn by `crime.dll`, plus `gdiscene.exe` from the Run key: the scene's screen hash must be the one framebuf.dll gives on the Indy (8 bits) or the all-punting build gives (`PUNT=1`; 16 and 32), and the stores the driver prints on the serial line must stay under a bound (`[[counter]]`). Needs `BUILD/drivers/crime.sys`, `crime.dll`, `crime-punt.dll` and `BUILD/tests/gdiscene.exe` | QEMU O2 branches |
| `o2-ntdll` | O2 under devarc: stock `aic78xx.sys` reads the disk, Win32 starts, stops for want of a display driver | QEMU O2 branches |
| `o2-net` | O2 with `macenet.sys` in place of the Jazz adapter's driver: TCP/IP at 192.0.2.1, the machine's Ethernet on a tap device in the same kind of private namespace; NT's `ping -n 10` (started from the Run box, output redirected to D: and read back from the disk image) and the host's ten pings both ways, with the packet capture counted | QEMU O2 branches |
| `o2-prom-desktop` | The O2's primary check. O2 (R5000 module, little-endian from power-on: the module variant whose mode PROM selects little-endian, QEMU's `-cpu ...,big-endian=off` at launch and never changed) from the little-endian rebuild of SGI's PROM 4.18 with the NT ARC layer as a segment of its image (`windo2/prom`, `nt-arc`), no separate stage: the PROM starts, autoboots and hands Start System to the layer, which reads the disk through the PROM's SCSI layer. Needs `PROM_UNPACK`, the promkit unpack of the stock image | QEMU O2 branches |
| `o2-r10000-prom-desktop` | The same boot on the R10000 module (`processor=r10000-195mhz-1mb`, `-cpu R10000,big-endian=off`: little-endian because the module's mode word has bit 15 clear). Its own check file for `MIPS-R10000` | QEMU O2 branches |
| `o2-desktop` | The O2's proving path, retiring: O2 under the NT ARC stage at the reset vector (`STAGE=ntarc` only): the stage reads the disk, `crime.sys`, `crime.dll` and `macekbd.sys` give the logon dialog and the desktop | QEMU O2 branches |

- `BOOT_SCREEN="S1 S2 ..." boot CHECK` also takes a screendump of the HAL's boot text at each of those seconds (`boot-S.ppm`; `.png` on the Indy), for
  the Origin 200 on its RAD4, the Indy on Newport and the O2 (`o2-desktop`) on the GBE. A HAL built with its `stop-test` feature (`FEATURES=stop-test sh origint/build.sh hal`, passed as `boot`'s second argument)
  bug-checks when the video driver has taken the display (the Origin's 15 s of clock ticks after, so a mode set has happened), which shows the blue STOP screen; the check then fails, as it should.
  `DISPLAY_MODE="1024 768 32 60"` starts `rad4.sys` in another mode.
- The desktop checks of every machine with a keyboard (`origin200-desktop`, `origin200-mp-desktop`, `origin2000-desktop`,
  `origin2000-mp2-desktop`, `origin300-desktop`, `octane-desktop`, `octane2-desktop`, `indy-desktop`, `o2-desktop`, `o2-prom-desktop`, `o2-r10000-prom-desktop`, and the Setup checks `origin200-setup`, `origin2000-setup`, `o2-setup`) end with a proof stage: after the desktop, Ctrl+Esc and R open the Run
  box, `control sysdm.cpl` opens System Properties (General tab, with the processor, the HAL's identifier and the memory), and
  `winmsd` opens Windows NT Diagnostics, whose Version and System tabs are saved too. Each step waits for the screen it
  needs (a crop hash of the Run box or a dialog's title bar and tabs, the `[[proof]]` entries of the check file), so a slow host
  stretches the run. `origin300-desktop` types it on the Cad Duo's keyboard. `PROOF=0 boot CHECK` leaves it out.
  The screens' crops of the processors, the identifier, the memory size and the kernel type (`proof = true` entries) are verified
  too. On the Origin and Octane checks the identifier crop covers the whole line and every processor has a row crop, so junk after
  the identifier or a missing processor fails the check. `bootcheck proof CHECK OUTDIR` prints the script, `devarc/run-qemu.py` and `devarc/run-iris.py` run it (`DEVARC_SCRIPT`).
- `bootcheck verify CHECK --log SERIAL.LOG --shot NAME=IMAGE` compares one boot with a check file;
  `bootcheck hash IMAGE x,y,w,h` prints the digest to put in one (a `[[counter]]` entry bounds a number the guest printed); `bootcheck gate CHECK SHOT` prints a screen's
  crop and digest as the run script waits for it; `bootcheck png` converts a screenshot.
- `boot CHECK` runs the whole thing with the existing launchers: devarc, `origint/guest/bigdisk.sh`
  on a Jazz-made install, `devarc/run-qemu.py` or `windy/run-iris.sh`, then `verify`. The header of the
  script lists the environment it needs. A run takes about eight minutes. The Origin checks press
  Ctrl+Alt+Delete when the Begin Logon box shows and take their screenshots when the check file's crops
  match (`bootcheck gate`), so a slow host stretches the run instead of missing its keys; `SECS` caps it.
  `QEMU_O2` names a build of the O2 branches (`sgi-origami-o2-unified-20261122` with the AIC-7880 embedded-CDB commit `95cc855e628`, which the stock sequencer needs); `o2-desktop` takes about ten.
- `serialtest` is the host side of `origin200-serial`: the pattern file, the keystroke script (`serial.script`) and the socket on port B. `verify --blob NAME=FILE` checks bytes a host captured from a guest port against `[[blob]]` entries (a hash of a range, or a pattern).
- `serialtest seq` turns a script of delays, screen gates, keys, typed text and host commands into the `DEVARC_SEQ` text that `devarc/run-qemu.py` runs against the monitor, for a machine with no serial port the guest can use (`o2-net.script`).
  `bootcheck pcap` counts the ICMP echoes each way in a capture and the replies to them.
- `origin200-net` and `o2-net` need `INSTALLED` to be a Jazz-made install that has NT's networking. Make it once: boot the install on
  QEMU's `magnum` machine (`-nic user,model=dp83932`, the NT CD as `-cdrom`), log on, run `control ncpa.cpl`, say yes to
  installing networking, pick the "ARC Built-in Ethernet Adapter" from the list, keep TCP/IP, answer No to DHCP, enter
  192.0.2.1 and mask 255.255.255.0, give the CD's path (`E:\MIPS`) when asked, accept the workgroup, and restart.
  `qctl` sends the keys and takes the screenshots. The install then has the service `Sonic` and the adapter `Sonic1` with
  TCP/IP bound to it, and `bigdisk.sh` (`NET_SYS`) puts our miniport in `sonic.sys`'s place. `o2-prom-desktop` and `o2-r10000-prom-desktop` run on it too: without `NET_SYS`, `bigdisk.sh` ignores the failing `Sonic`, and their winmsd crops leave out the Network tab row.
- `bootcheck tlb TRACE --wired N` checks the HAL's wired TLB entries against QEMU's `mips_tlb_write` trace of the
  indices below 8: the HAL writes entry 4 (and the highest HAL index is `N - 1`) and nothing below it, nothing else
  writes a HAL index after the kernel's last flush of the fixed entries, and every processor holds the same entries.
  With `--user-device FILE` (a trace of writes that map a user address to a device page) it also fails if any user-mode
  device mapping was made. `TLB_TRACE=1 boot CHECK` records both traces for an Origin check and runs the check.
- `envtest` is the native program of `indy-restart` (built by `stage-build` to `BUILD/tests/autochk.exe`, installed by `bigdisk.sh`'s `AUTOCHK`):
  it prints `ENVTEST:` lines on the HAL's console for the boot variable `NTENVTEST`, absent on a first boot and kept across a restart.
- `../vhdisk/vhdisk` makes the chain loader's boot disk (an SGI volume header carrying `shim`, `layer` and `stock0`, and `stock1` for a second node) for the `*-prom-desktop` checks. `ip35flash` seeds the Origin 300's 16 MiB boot flash from SGI's payload, the fixture QEMU's own tests pin.
- `stage-build WORK BUILD` builds each port's HAL and the drivers the checks install.
- `imgcmp A B` says whether two PE images differ in anything but the linker's time stamp and
  checksum. A change that only moves code between crates should leave every HAL and driver identical.

Run with `localhost/shoji-kits` as `TOOLCHAIN_IMAGE` and leave `TMPDIR` unset for the container steps,
which makes wine segfault. QEMU's VGA card (the Origin 200's other checks' display) needs `vgamem_mb=1` to fit a Bridge device window; the RAD4's BAR2 goes through a Hub big window instead. Boots
recorded from main are in `docs/notebooks/shared/bootcheck/`.
