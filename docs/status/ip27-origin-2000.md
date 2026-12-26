# Origin 2000 (IP27)

[Status overview](README.md)

Windows NT 4.0 on the SGI Origin 2000, with one node and with two, in emulation (QEMU). It boots through SGI's stock CPU PROM, 6.156, and a chain loader of our own, to a logged-in desktop. Nothing has run on a real Origin 2000.

Last checked against the notebooks on 2026-12-05, and against the evidence store for the runs of 2026-12-05 and 2026-12-06 on 2026-12-10, and by the guest pass of 2026-12-11 (below). Every check named below is a boot check in [`tools/bootcheck`](../../tools/bootcheck/README.md): it starts the emulator, drives the guest and compares what it sees.

## What works now

- **Logged-in desktop, one node.** Check `origin2000-prom-desktop`, passed 2026-11-28 on QEMU `26d07c743ec`. System Properties reads `MIPS-R10000`, `SGI-IP27` and 131,072 KB RAM. winmsd's Version tab reads `OrigiNT HAL (IP27)` and `MIPS Uniprocessor Free`. Logs: [serial](../notebooks/origint/origin2000-prom-desktop-20261128.boot.txt). Screens: [desktop](../notebooks/origint/origin2000-prom-desktop-desktop-20261128.png), [System Properties](../notebooks/origint/origin2000-prom-desktop-sysdm-20261128.png), [winmsd System](../notebooks/origint/origin2000-prom-desktop-winmsd-system-20261128.png).

  ![The one-node Origin 2000 desktop](../notebooks/origint/origin2000-prom-desktop-desktop-20261128.png)

- **Logged-in desktop, two nodes.** Check `origin2000-mp2-prom-desktop`, passed 2026-11-28 on QEMU `26d07c743ec` and again 2026-12-02 on `main` `d9b8423b` with QEMU `a6d4df441a5`, on a disk `origin2000-mp2-setup` made and `refresh` put the RAD4 on (`2 System Processors [256 MB Memory]`; [log](../notebooks/origint/2026-12-02-recheck-origin2000-mp2-prom-desktop-ok.boot.txt), [console](../notebooks/origint/2026-12-02-recheck-origin2000-mp2-prom-desktop-ok.serial.txt), [System Properties](../notebooks/origint/2026-12-02-recheck-origin2000-mp2-prom-desktop-ok.sysdm.png)), with two nodes. System Properties reads 262,144 KB. winmsd lists CPU 0 and CPU 1 and reads `MIPS Multiprocessor Free`. Logs: [serial](../notebooks/origint/origin2000-mp2-prom-desktop-20261128.boot.txt). Screens: [desktop](../notebooks/origint/origin2000-mp2-prom-desktop-desktop-20261128.png), [System Properties](../notebooks/origint/origin2000-mp2-prom-desktop-sysdm-20261128.png), [winmsd System](../notebooks/origint/origin2000-mp2-prom-desktop-winmsd-system-20261128.png).

  ![winmsd System tab on the two-node Origin 2000, both processors listed](../notebooks/origint/origin2000-mp2-prom-desktop-winmsd-system-20261128.png)

- **NT Setup runs unattended, two nodes.** Check `origin2000-mp2-setup`: text-mode Setup from the NT 4.0 Workstation MIPS CD (build 1381) onto an empty disk, two restarts, the GUI stage, then the installed system logs on to the desktop. Passed 3 of 3 on 2026-11-28 on QEMU `b5d0e2ed2da`. The installed system runs the multiprocessor kernel on both processors. Log: [serial](../notebooks/origint/origin2000-mp2-setup.boot.txt). Screens: [System Properties](../notebooks/origint/origin2000-mp2-setup-sysdm-20261128.png), [winmsd System](../notebooks/origint/origin2000-mp2-setup-winmsd-system-20261128.png), [winmsd Version](../notebooks/origint/origin2000-mp2-setup-winmsd-version-20261128.png), [Setup's closing dialog](../notebooks/origint/origin2000-mp2-setup-install-done-20261128.png).

- **NT Setup runs unattended, one node.** Check `origin2000-setup` passed again on 2026-11-28 after a change to its script. No log or screen from that run is in the repository, so treat this as recorded in the notebook only.

- **Desktop on a RAD4-KM display card in the PCI carrier.** Checks `origin2000-desktop` (one node) and `origin2000-mp2-desktop` (two nodes) pass with a PsiTech RAD4-KM in the carrier, at 1280 x 1024. The one-node run's log is [origin2000-desktop-20261126.boot.txt](../notebooks/origint/origin2000-desktop-20261126.boot.txt) and its [winmsd System](../notebooks/origint/origin2000-desktop-winmsd-system-20261126.png). The two-node check passed 128 of 128 boots on QEMU `fcb8415d77e`: 64 on the tree at that time and 64 after a rebase. Its newest log is [origin2000-mp2-desktop-proof-fixed-20261125.boot.txt](../notebooks/origint/origin2000-mp2-desktop-proof-fixed-20261125.boot.txt), with [winmsd System](../notebooks/origint/origin2000-mp2-desktop-winmsd-system-fixed-20261125.png).

  ![The Origin 2000's desktop on the RAD4-KM](../notebooks/origint/origin2000-rad4km-desktop-20261125.png)

- **Desktop on an IMPACT SI board in XIO slot 3, one node.** Check `origin2000-impact-desktop` passed 2026-12-04 in one run on QEMU `a6d4df441a5` (`-device sgi-mgras,slot=io3,product=si`, no carrier). The stage finds the board on Crossbow widget 15, `mgras.sys` sets it up and our `mgras.dll` draws the logon screen and desktop through the board's command FIFO at 1280 x 1024 x 32. Its logon-dialog and Start-button crops equal the RAD4-KM check's. The run is of QEMU's model, not a board: whether a power-on board needs the context selection the miniport adds, and the display-enable bit, are not established. No proof stage, drawing check or OpenGL on this board. Logs: [verdict](../notebooks/graphics/impact-desktop-verdict-20261204.txt), [serial](../notebooks/graphics/impact-desktop-serial-20261204.txt). Screens: [logon dialog](../notebooks/graphics/impact-desktop-logon-dialog-20261204.png), [desktop](../notebooks/graphics/impact-desktop-desktop-icons-and-welcome-20261204.png).

- **Audio playback and volume, one node.** Check `origin2000-audio` passed 2026-12-04 on QEMU `a6d4df441a5` and 2026-11-28 on `b5d0e2ed2da`. NT plays a 2-second test WAV through the MediaIO's analog output (RAD1 at Bridge device 7). QEMU captures the output, and the captured signal matches the source: gain 1.0000 on both channels, residual 1.51e-05 of the amplitude. Volume set through the mixer changes the level as expected. The 2026-12-04 run, on the fixed harness, matched the same way and added the volume pass at 1.0000 of 0.7500 and 0.3750. It failed on the same day before the stage fix (see the Origin 200 page and the notebook). Logs: [2026-12-04](../notebooks/origint/2026-12-04-origin2000-audio-ok.boot.txt), [before the fix](../notebooks/origint/2026-12-04-origin2000-audio-before.boot.txt), [playback](../notebooks/origint/origin2000-audio-20261128.boot.txt), [volume](../notebooks/origint/origin2000-audio-volume-20261128.boot.txt). Screens: [after playback](../notebooks/origint/origin2000-audio-done-20261128.png), [volume control](../notebooks/origint/origin2000-audio-sndvol-20261128.png).

- **STOP screen on the card.** Captured 2026-11-25 with the test feature `stop-test`: the deliberate STOP text is legible on the RAD4-KM once the display mode is set. This is a capture, not a passing check. Log: [serial](../notebooks/origint/origin2000-rad4km-stop.boot.txt). Screen: [STOP screen](../notebooks/origint/origin2000-rad4km-stop-20261125.png).
- **NT Setup from the SGI CD on a blank disk, on an IMPACT board.** `origin2000-impact-blank-iso-setup` passed twice on 2026-12-22 (21 of 21 install assertions) with no VGA card: the text-mode hardware list names "SGI IMPACT display adapter", GUI mode's Detected Display box names `mgras`, and the desktop is drawn by the board at 1280 x 1024. Evidence `sgi-cd-blank-disk-20261221`. Notebook: [shared](../notebooks/shared.md).

## How it boots

1. Power-on runs SGI's stock CPU PROM 6.156 with the base I/O PROM 6.5.30 on the BaseIO board. Neither payload is in the repository. The checks take them from the user.
2. The chain loader is a shim. It writes a boot block into the node flash, keeps a copy of the stock flash, and hands the machine to our stage. On two nodes it does the same for the second node's flash and copies the boot record into that node's memory. The boot block runs when the flash word arrives unchanged or in the CPU's byte order. QEMU builds that read node flash bytewise cannot run it, and `tools/bootcheck/boot` refuses them.
3. Our stage is the bring-up code between the PROM and NT. It finds the RAD4 card behind the carrier's Bridge, maps the windows the card and the disk need, and builds the machine's configuration for NT's loader. The HAL then reports itself as `OrigiNT HAL (IP27)`.
4. NT's loader starts the kernel and the HAL. Setup picks the kernel from the computer name's suffix (`_mp` or none), not from the processor count. A control run with the one-node name on the two-node machine installed the uniprocessor kernel, shown in [its winmsd Version](../notebooks/origint/origin2000-mp2-setup-no-mp-suffix-winmsd-version-20261128.png) ([log](../notebooks/origint/origin2000-mp2-setup-no-mp-suffix.boot.txt)).

The QEMU model restarts every node when the Hub reset register is written. Whether a real Hub sends a reset to the other node's processors in the same way is not known; see the known issues below.

## Network and processors

- **Network.** `origin2000-net` passed 2026-12-05 (one run): ten pings each way through `ioc3net.sys` on the BaseIO-G's IOC3, one node, ping only. The [network screen](../notebooks/origint/2026-12-05-origin2000-net-done.png) is the same file as the Origin 200's and does not name the machine.
- **Four-processor check.** `origin2000-mp4-desktop` (`-smp 4`) passed 2026-12-05. The serial log shows processor 1 started on node 0, and NT's banner reads `2 System Processors`, the licence limit for Workstation. Processors 2 and 3 are never asked to start, so they are untested.

## Firmware

- **Stock PROM, not rebuilt.** Every chain-loaded check boots SGI's 6.156 payload as the stock image. No rebuilt CPU PROM is in these checks. The Rust rebuild is described in [ip27/prom](../../ip27/prom/README.md): every function is in our source since 2026-12-03, many as SGI's instructions in `naked_asm!`.
- **Chain loader.** The shim clears the processor-enable bit for the other processors before it writes any flash, so their launch code does not read the part while it is being programmed. Evidence: [the 2026-11-27 install-stall entry](../notebooks/origint.md). The design is in [chain-load](../designs/chain-load.md).
- **Two nodes.** The shim takes a node count and writes both nodes' flash. Without the second node's flash, node 1's processor read its own, still stock, flash word and never joined NT. Evidence: [the 2026-11-26 two-node entry](../notebooks/origint.md).

## Drivers and hardware

| Device | Driver | State |
|---|---|---|
| CPU, interrupts, timer (R10000) | `OrigiNT HAL (IP27)` | Works on one processor and on two nodes with two processors under QEMU's default threading. Single-threaded QEMU stops with STOP 0x3B; see the known issues. |
| Memory | HAL | Reported as 131,072 KB on one node and 262,144 KB on two. |
| Disk | `ql10wnt` | Works: Setup installs to it and every desktop check boots from it. |
| Keyboard | `ioc3kbd` | Works: the checks press Ctrl+Alt+Delete at the logon box and type the logon. |
| Display (RAD4-KM in the carrier) | `rad4.sys` | Works at 1280 x 1024 on one and two nodes. OpenGL is NT's software OpenGL, with no driver of ours. `origin2000-rad4-gdi-scene` passed 2026-12-18 (one run): the same scene hash as the Origin 200's RAD4. The IMPACT SI board in XIO slot 3 (`mgras.sys`, `mgras.dll`) passed the desktop, drawing (`origin2000-impact-gdi-scene`) and STOP (`origin2000-impact-stop`) checks on 2026-12-04, one run each, and OpenGL by CPU geometry with board fills. |
| Display (IMPACT SI board in XIO slot 3) | `mgras.sys`, `mgras.dll` | Works at 1280 x 1024 x 32 on the model, one node (`origin2000-impact-desktop`, 2026-12-04). Accelerated fills. OpenGL through `mgrasgl.dll` (`origin2000-impact-gl-scene`, 2026-12-04): CPU geometry, board solid fills, no GL token or microcode. NT Setup's text mode draws through a shadow frame in RAM that `mgras.sys` refreshes to the board, and the disk Setup made boots to the desktop (`origin2000-impact-setup`, 2026-12-12). |
| Audio, MediaIO (RAD1, board 7) | `rad1.sys` | Playback and volume passed 2026-12-04 on the fixed harness. Recording is not yet shown. |
| Audio, PCI Digital Audio Board in the carrier | `rad1.sys` | `origin2000-audio-bus1` ok 2026-12-05 (one run, QEMU `a6d4df441a5`): `rad1.sys` on PCI bus 1 plays the WAV through the carrier's Bridge, gain 1.0000 on both channels and the volume pass at 0.75 and 0.375. The keyboard is the carrier IOC3, made the active keyboard by the check. |
| Ethernet | `ioc3net.sys` | `origin2000-net` passed 2026-12-05 on QEMU `a6d4df441a5`: NT's `ping` reached the host ten times out of ten and the host's ping reached NT ten times out of ten, behind the BaseIO-G's IOC3 ([COM1](../notebooks/origint/2026-12-05-origin2000-net.com1.txt), [host ping](../notebooks/origint/2026-12-05-origin2000-net.host-ping.txt)). One node, ping only. |
| Serial ports | `ioc3ser.sys` | `origin2000-serial` FAILED 2026-12-05 (one run): NT's `copy` to COM1 reaches the host byte for byte at 9600 and 115200 baud; the host's data back keeps its length and bytes, but one byte arrives late (24 positions late from offset 615 at 9600, 44 from offset 569 at 115200). A rerun the same day passed (`fc` clean at both rates), and the first run of 2026-12-06 failed again before a rerun passed. The cause was a race between the receive drain and the 10 ms timer, fixed in `68d783ce`. On the fix 6 of 7 runs passed (two on the final tree, evidence `serial-drain-race-20261206`). The one failure is the check's own padding, which leaves the host's leftover bytes at the start of the second echo; the check is not fixed for that. |
| Other PCI slots | none | Not yet shown. |

## Guest pass of 2026-12-11

Every row is one run on QEMU `cf00f64c5de` (the bench's binary build) with shoji `main` `fb751e4c` and the bootcheck changes of the same day, on a loaded host. Setup checks ran before the checks that boot their disks. Evidence: `ip27-guest-pass-20261211` in the evidence store.

| Check | Result | Notes |
|---|---|---|
| `origin2000-rad4km-setup` | ok | One node, RAD4-KM in the carrier: Setup to the desktop at 1280 x 1024. |
| `origin2000-desktop` | ok | Proof crops re-recorded; the hashes equal the RAD4's. |
| `origin2000-prom-desktop` | ok | |
| `origin2000-rad4km-mp2-setup` | ok | Two nodes. The first run failed only because a marker was out of order in the check file. |
| `origin2000-mp2-desktop` | ok | Both processors start (`2 System Processors [256 MB Memory]`). |
| `origin2000-mp2-prom-desktop` | ok on the second run | The first run stopped with STOP 0xA `(0x0, 0x2, 0x0, 0x804F96CC)` after CHKDSK, with `win32k.sys` and `rad4disp.dll` already loaded. The rerun on the same disk passed. See the known issues. |
| `origin2000-setup` (QEMU VGA) | ok | Whole check including the proof stage. |
| `origin2000-mp2-setup` (QEMU VGA) | ok | Two nodes, as above. |
| `origin2000-net` | ok | Ten replies each way at `198.51.100.2` and `198.51.100.1`. |
| `origin2000-mp4-desktop` | ok | `-smp 4` on the two-node RAD4-KM disk; the log prints `2 System Processors [256 MB Memory]`. |
| `origin2000-impact-setup` | ok (2026-12-12, one run, QEMU `cf00f64c5de`) | Text mode, GUI mode and the installed first boot to the desktop, with the three crops of `rad4-setup`'s hashes matching. The run printed the stage's IMPACT line out of order for the check's marker list, which stopped it; the marker moved and the unchanged log and screens then passed `bootcheck verify`. The check has not been rerun end to end since that fix to the marker order. |
| `origin2000-impact-desktop` | ok (2026-12-12, one run) | Boots the disk `origin2000-impact-setup` made. |
| `origin2000-impact-gdi-scene` | scene proven, start-up open | `gdiscene.exe` was not started: 45 minutes after the logon the screen still showed the first-logon Welcome box over an empty desktop, and the Task Manager's process list held no `gdiscene.exe`, with the Run value `cmd /c if exist D:\BENCH.BAT call D:\BENCH.BAT` in the disk's SOFTWARE hive and `D:\BENCH.BAT` on the volume. This is the symptom of `origin200-gdi-scene` ([Origin 200](ip27-origin-200.md)); neither cause is found. Started by hand from the Start menu's Run box (`cmd /k D:\bench.bat`) on the same guest, the scene drew and the check then printed `ok`: its screen hash equals the all-punting build's and the four store counts sum to 5,830,170, under the 6,000,000 bound. That is not a pass of the check as written, because a person typed the command. |
| `origin2000-impact-gl-scene`, `-stop` | not run | They start their program the same way, so they wait on the Run value. |
| `onyx2-setup` | ok 2026-12-12 | Text-mode Setup draws through the stage's text-mode frame; see the [Onyx2 page](ip27-onyx2.md). |
| `onyx2-kona-desktop`, `-gdi-scene`, `-stop` | ok 2026-12-12 | One run each on the disk `onyx2-setup` made. The firmware start-up, contexts, windows and swaps code is still unrun on a guest: the pipe model has no firmware, so the pipe keeps its textport. |
| `onyx2-desktop` | ok | On QEMU's VGA card in the BaseIO, from `origin2000-setup`'s disk, as the check file says. |
| `origin2000-rad4km-server-setup`, `origin2000-server-desktop` | ok | Server answer set under the RAD4-KM; the check has no proof stage. |
| `origin2000-rad4-gdi-scene`, `-audio*`, `-serial`, the Server 3- and 4-node checks | not run in this pass | Queued for the next guest run. `origin2000-rad4-gdi-scene` passed 2026-12-18 (one run, on a fresh `origin2000-rad4km-setup` disk) with `origin200-gdi-scene`'s scene hash, `8e53945b`, and saves `BENCHRUN.LOG` like it. |
| `origin2000-rad4-stop`, `origin2000-mp2-net`, `origin2000-mp2-server-setup`, `origin2000-rad4km-mp2-server-setup` | written, not run | New since the pass (a STOP on the carrier's RAD4-KM; the ping check on two nodes) and the two-node Server Setups the 3- and 4-node checks boot. |

**Why the IMPACT and InfiniteReality Setups stopped, and what fixed the IMPACT one.** Text-mode Setup draws its screens through the frame buffer that `IOCTL_VIDEO_MAP_VIDEO_MEMORY` maps, and `mgras.sys` and `kona.sys` have no linear frame buffer, so they answered that request with `ERROR_INVALID_FUNCTION` (`STATUS_NOT_IMPLEMENTED`, `0xc0000002`), as the Indy's `newport.sys` and the O2's `crime.sys` did before they were given a shadow. The stage now reserves a shadow frame in RAM for each board and names it in the display node, and the miniport maps it for that request while a 33 ms timer pushes changed bands to the board ([design](../designs/graphics-shared.md#56-text-mode-shadow-frame)). The first guest run of that change stopped with STOP 0x2E: the kernel's `MmMapVideoDisplay` maps the frame with a TLB page that grows with its length (1 MiB pages for 1.25 MiB, 4 MiB pages for the 5 MiB frame) and rounds the base down to it, so a frame on a 1 MiB boundary was mapped from below its start and Setup's first screens overwrote NT's own memory. The placement now aligns the frame to its page pair, which cost an 8 MiB reserve for the 1280 x 1024 x 32 frame. The installed boot then stopped with STOP 0x2B (kernel stack overflow) because the microcode load's kernel work (a registry read, then file opens) ran in the display driver's call chain, which had left too little of its 12 KiB stack. The miniport now reads the directory in `find_adapter` and runs the load on a system worker thread. With both changes `origin2000-impact-setup` and `origin2000-impact-desktop` pass. The InfiniteReality Setup (`onyx2-setup`) takes the same shared frame placement, and has not been rerun.

Faults found in answer sets and check files (shared with the [Origin 200](ip27-origin-200.md#guest-pass-of-2026-12-11) page): the VGA Setup sets named `bochsvga.sys` as an OEM display without a display DLL, and every answer set used an address with a zero octet that NT's unattended TCP/IP setup rejects. The address is fixed for the Origin and Onyx2 sets; the VGA display entry is back with a DLL line, not yet run on an Origin guest.

## Not done yet / known issues

- **STOP 0xA in the 2026-12-11 pass, second occurrence of a known stop.** One of two `origin2000-mp2-prom-desktop` runs stopped with `0x0000000A (0x00000000, 0x00000002, 0x00000000, 0x804F96CC)`, a read through a null pointer at DISPATCH_LEVEL with two processors running. The faulting address is the one the Origin 350 notebook traced to `KeWaitForSingleObject` reading a null wait object ([notebook](../notebooks/ip35.md)), and the Origin 2000 note linked below records the same null wait object in the same function at another kernel address. Who passes the null is still unknown (a static look at the kernel confirms the fault is the load of the object's header with the object null at DISPATCH_LEVEL, nothing more), and a run that stops now leaves `stop-ram.raw` for the caller to be read from. The same offset in a saved Octane RAM image is NT 4.0's own race in `MiMapImageHeaderInHyperSpace`, so the null wait object is the kernel's, not the HAL's ([D-0040](../decisions/D-0040-stop-a-image-mapping-race.md)); [D-0029](../decisions/D-0029-multiprocessor-stop-3b.md) stands for the 0x3B. With the one `origin200-mp-setup` stop on the Origin 200 page, this is two 0xA stops in this pass. Serial logs: `origin2000-mp2-prom-desktop-stop-a` in the evidence folder.
- Nothing has run on a real Origin 2000. Every result is from QEMU.
- **`origin2000-audio-bus1` passes (2026-12-05).** QEMU sends the monitor's keys to the first PS/2 keyboard it registered, the RAD4-KM's, so the check makes the carrier IOC3's keyboard the active one (`qom-set` on its `kbc`) before its first key. Log and notes: [2026-12-05](../notebooks/origint.md).
- **`origin2000-desktop`, `origin2000-mp2-desktop` and `origin2000-mp2-prom-desktop` failed in `wave2-land-20261205`** at their System Properties screen gate (at (133,133) for the PROM variant). Both two-node desktops reached the desktop with `2 System Processors`. System Properties was open and complete in another cascade position than the crop expects. After `0fc67890` `origin2000-desktop` passed 3 of 3 and `origin2000-mp2-desktop` 1 of 1 on 2026-12-05, and `origin2000-mp2-prom-desktop` 1 of 1 on 2026-12-06. Evidence: `desktop-proof-robust-20261205`, `wave6-gate-20261206`.
- **Setup stalls on one QEMU build.** On QEMU `26d07c743ec` the Setup checks stopped with an empty serial log, about twelve minutes in the first two runs and again in a later one. They passed on `b5d0e2ed2da`. The cause was not traced. The reverse holds for the desktop checks: they fail on `b5d0e2ed2da`, which reads node flash bytewise.
- **STOP 0x3B with one QEMU thread.** `-accel tcg,thread=single` stops most two-node boots with 0x3B: 5 of 6 on 2026-11-28, and 29 of 32 in an earlier batch. Default threading, which every check uses, shows none in 256 boots. A HAL change does not fix the single-threaded stop. The decision and its open cause are in [D-0029](../decisions/D-0029-multiprocessor-stop-3b.md). The cause is unverified.
- **Multiprocessor sample size.** The notebook's usual bar is 64 boots for a multiprocessor check. The two-node desktop check has 128 passes on the default threading, but the 2026-11-28 runs were only 6.
- **Hub reset on real hardware.** The model restarts every node on a Hub reset write. Whether a real Hub reaches the other node's processors with a cold entry that re-reads their flash is not known. Hardware is the only way to settle it.
- **Carrier interrupt levels.** The HAL gives the carrier's Bridge Hub levels 24 to 31. IRIX takes the first free level in a block (10 in the first, 64 or 65 in the second) and any free level works when the pin's vector, target and mask agree, so the choice is legitimate (chips `devices/xbow/README.md`, `devices/hub/README.md`; inferred from the allocator, no page states it). What IRIX gets on a populated machine depends on probe order and is not recorded.
- **Onyx2.** The IP27 kernel has no Onyx2 test: what differs from an Origin 2000 is the presence of the pipe and what the PROM wrote into the configuration list, so `Board::Onyx2` needs no HAL branch (chips `platforms/ip27/graphics-pipe-in-the-kernel.md`, established for the InfiniteReality driver archive). The Onyx2 page is [here](ip27-onyx2.md).
- **Launcher.** The QEMU launcher does not offer the RAD4 card in the Origin 2000's carrier. The checks put the carrier and card on the QEMU command line by hand.
- **More than two nodes.** The stage numbers up to four nodes through the two routers by the PROM manual's Table 6-1 vector routes (node 2 from node 1 is `0x4`, node 3 `0x56`, node 4 `0x46`; checked against the PROM's own route construction, chips `platforms/ip27/prom-routing-tables.md`), writes the routing tables between them and offers each node's RAM to NT. `origin2000-3node-server-desktop` and `origin2000-4node-server-desktop` exist and have never run, for the desktop or for Setup. A device interrupt from the Bridge is delivered to a processor of the Bridge's own node only: that a Hub forwards a Bridge's write to another node's `PI_INT_PEND_MOD` is inferred, not shown, so the HAL refuses it.

## Evidence

All paths are in this repository.

Boot logs and run output:
- [origin2000-prom-desktop-20261128.boot.txt](../notebooks/origint/origin2000-prom-desktop-20261128.boot.txt)
- [origin2000-mp2-prom-desktop-20261128.boot.txt](../notebooks/origint/origin2000-mp2-prom-desktop-20261128.boot.txt)
- [origin2000-mp2-setup.boot.txt](../notebooks/origint/origin2000-mp2-setup.boot.txt)
- [origin2000-mp2-setup-no-mp-suffix.boot.txt](../notebooks/origint/origin2000-mp2-setup-no-mp-suffix.boot.txt)
- [origin2000-audio, 2026-12-04, passed](../notebooks/origint/2026-12-04-origin2000-audio-ok.boot.txt), [before the stage fix](../notebooks/origint/2026-12-04-origin2000-audio-before.boot.txt), [bus1](../notebooks/origint/2026-12-04-origin2000-audio-bus1.boot.txt)
- [origin2000-audio-20261128.boot.txt](../notebooks/origint/origin2000-audio-20261128.boot.txt)
- [origin2000-audio-volume-20261128.boot.txt](../notebooks/origint/origin2000-audio-volume-20261128.boot.txt)
- [origin2000-desktop-20261126.boot.txt](../notebooks/origint/origin2000-desktop-20261126.boot.txt)
- [origin2000-rad4km-desktop.boot.txt](../notebooks/origint/origin2000-rad4km-desktop.boot.txt)
- [origin2000-mp2-desktop-proof-fixed-20261125.boot.txt](../notebooks/origint/origin2000-mp2-desktop-proof-fixed-20261125.boot.txt)
- [origin2000-rad4km-stop.boot.txt](../notebooks/origint/origin2000-rad4km-stop.boot.txt)
- [origin2000-mp2-mttcg-no-stop-20261128.boot.txt](../notebooks/origint/origin2000-mp2-mttcg-no-stop-20261128.boot.txt) (default threading, six boots, no stop)
- [origin2000-mp2-single-thread-stop-3b-20261128.boot.txt](../notebooks/origint/origin2000-mp2-single-thread-stop-3b-20261128.boot.txt) (single thread, 0x3B)
- [origin2000-two-node-stop-a-null-wait.boot.txt](../notebooks/origint/origin2000-two-node-stop-a-null-wait.boot.txt) (a 0xA stop, with a null wait object)

Other records:
- [tlb-wired-entries-carrier-20261125.txt](../notebooks/origint/tlb-wired-entries-carrier-20261125.txt) (the TLB entries the HAL sets for the carrier)

Screendumps:
- [desktop](../notebooks/origint/origin2000-prom-desktop-desktop-20261128.png), [System Properties](../notebooks/origint/origin2000-prom-desktop-sysdm-20261128.png), [winmsd System](../notebooks/origint/origin2000-prom-desktop-winmsd-system-20261128.png), [winmsd Version](../notebooks/origint/origin2000-prom-desktop-winmsd-version-20261128.png) (one node, 2026-11-28)
- [desktop](../notebooks/origint/origin2000-mp2-prom-desktop-desktop-20261128.png), [System Properties](../notebooks/origint/origin2000-mp2-prom-desktop-sysdm-20261128.png), [winmsd System](../notebooks/origint/origin2000-mp2-prom-desktop-winmsd-system-20261128.png), [winmsd Version](../notebooks/origint/origin2000-mp2-prom-desktop-winmsd-version-20261128.png) (two nodes, 2026-11-28)
- [logon dialog](../notebooks/origint/origin2000-mp2-setup-logon-dialog-20261128.png), [desktop with the first-logon Welcome box](../notebooks/origint/origin2000-mp2-setup-desktop-20261128.png), [System Properties](../notebooks/origint/origin2000-mp2-setup-sysdm-20261128.png), [winmsd System](../notebooks/origint/origin2000-mp2-setup-winmsd-system-20261128.png), [winmsd Version](../notebooks/origint/origin2000-mp2-setup-winmsd-version-20261128.png) (two-node Setup, 2026-11-28)
- [RAD4-KM desktop](../notebooks/origint/origin2000-rad4km-desktop-20261125.png), [RAD4-KM System Properties](../notebooks/origint/origin2000-rad4km-sysdm-20261125.png), [RAD4-KM winmsd System](../notebooks/origint/origin2000-rad4km-winmsd-system-20261125.png) (one node, 2026-11-25)
- [two-node winmsd System](../notebooks/origint/origin2000-mp2-desktop-winmsd-system-fixed-20261125.png) (2026-11-25)
- [audio after playback](../notebooks/origint/origin2000-audio-done-20261128.png), [audio volume control](../notebooks/origint/origin2000-audio-sndvol-20261128.png) (2026-11-28)
- [STOP screen on the RAD4-KM](../notebooks/origint/origin2000-rad4km-stop-20261125.png) (2026-11-25)
- [single-thread STOP 0x3B](../notebooks/origint/origin2000-mp2-single-thread-stop-3b-20261128.png) (2026-11-28)

Full history: the [Origin 200 and Origin 2000 notebook](../notebooks/origint.md), the [chain-load design](../designs/chain-load.md) and the [PROM rebuild notes](../../ip27/prom/README.md).
