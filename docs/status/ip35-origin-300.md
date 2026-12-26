# Origin 300 (IP35)

[Status overview](README.md)

Windows NT 4.0 on the SGI Origin 300, in emulation (QEMU's `origin300` machine). It boots from SGI's stock PROM 6.210 through a small program of ours that lives in the node's flash, to a logged-in desktop on two processors. On the model it can also hand the machine back to IRIX and boot NT again. Nothing has run on a real Origin 300.

Last checked against the notebooks on 2026-12-05. Every check named below is a boot check in [`tools/bootcheck`](../../tools/bootcheck/README.md): it starts the emulator, drives the guest and compares what it sees.

## What works now

- **Logged-in NT desktop on two processors, from SGI's stock PROM.** Check `origin300-prom-desktop`, passed 2026-11-28. The screens are from the run with the stage's menu built in, which reached the desktop. System Properties reads `MIPS-R14000`, `SGI-IP35`, 262,144 KB RAM. winmsd's System tab reads `Sindows HAL (IP35)` with CPU 0 and CPU 1, and its Version tab reads `MIPS Multiprocessor Free`. Log: [serial](../notebooks/ip35/origin300-prom-desktop-stagemenu-20261128.boot.txt). Screens: [desktop](../notebooks/ip35/origin300-prom-desktop-stagemenu-desktop-20261128.png), [System Properties](../notebooks/ip35/origin300-prom-desktop-stagemenu-sysdm-20261128.png), [winmsd System](../notebooks/ip35/origin300-prom-desktop-stagemenu-winmsd-system-20261128.png), [winmsd Version](../notebooks/ip35/origin300-prom-desktop-stagemenu-winmsd-version-20261128.png).

  ![winmsd System tab on the Origin 300: SGI-IP35, Sindows HAL (IP35), two MIPS-R14000 processors](../notebooks/ip35/origin300-prom-desktop-stagemenu-winmsd-system-20261128.png)

- **`os_type`.** NT sets the byte at `0x7c00` of the Timekeeper (address XOR 3, with the table's checksum): `origin300-os-type` ok 2026-12-04, one run. `origin300-return` failed on 2026-12-04 on a wrong Next Tip crop (on `main` too) and passed three of three after the first-logon fix.
- **Round trip: NT to IRIX and back.** Check `origin300-return`, passed once on 2026-11-29 (exit 0, on the model). NT's own program sets `OSMODE=irix` and restarts. The HAL stops the second processor, rewrites the firmware's first sector from the stock copy and resets the node. SGI's PROM comes up at its menu, `boot -f dksc(0,2,8)nt` runs our program again, and NT boots to the logon dialog and the desktop. The first boot's marker file is created; the second boot finds it (status `c0000035`, a name collision) and does not restart into IRIX again. Log: [serial](../notebooks/ip35/origin300-return-20261129.boot.txt). Screens: [desktop](../notebooks/ip35/origin300-return-desktop-20261129.png), [logon dialog](../notebooks/ip35/origin300-return-logon-dialog-20261129.png), [System Properties](../notebooks/ip35/origin300-return-sysdm-20261129.png), [winmsd System](../notebooks/ip35/origin300-return-winmsd-system-20261129.png), [winmsd Version](../notebooks/ip35/origin300-return-winmsd-version-20261129.png).

  The log shows the processor 1 stop as a node reset and SGI's PROM menu. It does not show that processor 1 took the interrupt.

  ![The Origin 300 desktop after the return from IRIX: the Welcome box on NT's desktop](../notebooks/ip35/origin300-return-desktop-20261129.png)

- **IRIX switch from the stage's own menu.** Check `origin300-switch`, passed once on 2026-11-28, with no NT disk. The stage's menu entry "Restart in IRIX" sets `OSMODE=irix` and restarts. The stage parks the other processor, rewrites sector 0 from the copy kept in the flash tail and resets. SGI's PROM reaches its menu, `nt` commits the same record and the stage runs again. Logs: [menu switch](../notebooks/ip35/origin300-switch-menu-20261128.boot.txt), [round trip from the big-endian shim](../notebooks/ip35/origin300-switch-20261128.boot.txt).

- **Keyboard and mouse over USB.** Check `origin300-usb`, passed 2 of 2 on 2026-11-28. The IO-8 board has no PS/2 ports, so NT's USB driver reads the keyboard and mouse from the board's OpenHCI controller. Ctrl+Alt+Delete and Enter log on, and the mouse clicks the Welcome box's Next Tip. The 2026-11-28 passes are recorded in the notebook; the serial log kept under a dated name is from 2026-11-26. Log: [serial, 2026-11-26](../notebooks/ip35/origin300-usb-20261126.boot.txt). Screen: [System Properties, 2026-11-28](../notebooks/ip35/origin300-usb-sysdm-20261128.png).
- **Boot variables kept in the PROM's NVRAM rows.** `origin300-store` passed on 2026-12-22 (it failed on the code before the change): NT sets `TimeZone`, the machine is powered off and started again, and `origin300-return` finds the value back in the PROM's own row. The five boot-path rows stay in a RAM page because IRIX boots from those fields. Evidence `shoji-ip35-env-store`. Notebook: [ip35](../notebooks/ip35.md). Only the Origin 300 was power-cycled; the Fuel, Origin 350, Tezro and Onyx 350 share the code and were not.
- **NT Setup from the SGI CD on a blank disk.** `origin300-blank-iso-setup` passed twice on 2026-12-22 (18 of 18 install assertions) on the bench VGA card, with `odsy` and `kona` registered but not drawing. Evidence `sgi-cd-blank-disk-20261221`. A first Origin 300 run hung at the network page of Setup because a Setup window had been left inactive; the check now clicks the window before it types.

## How it boots

1. Power-on. SGI's stock PROM 6.210 runs its diagnostics and its menu. The checks load the PROM from the user's own copy; no SGI image is in the repository.
2. The PROM boots our shim from a disk volume header on the onboard SCSI bus. The shim installs a boot block and a stub into sector 0 of the node flash. Before it erases that sector, it keeps a checked copy of SGI's sector 0 in the flash tail, for the way back.
3. The shim, run again under the name `nt`, commits. It writes the little-endian stage and its record into the flash tail, clears bit 15 of the mode word and resets the node. The stage is the firmware layer NT's loader calls (ARC, the firmware interface NT expects).
4. The processors start at the boot block. Its stub restores the memory configuration and starts the stage from RAM.
5. The stage finds the disk, NT's loader loads the kernel and our HAL, and NT's multiprocessor kernel starts both processors. The logon dialog and then the desktop follow.
6. To go back to IRIX, NT's `os_type.exe` ([`tools/os-type-nt`](../../tools/os-type-nt/README.md), a Win32 console program) runs from a Run value after logon. It sets `os_type` and `OSMODE=irix` and restarts. The HAL parks the other processor, runs the stage's way back, puts the bridge chips back and resets the node. SGI's PROM comes up at its menu, and `boot -f dksc(0,2,8)nt` runs the stage again with `OSMODE` absent.

See [architecture](../architecture.md) for the layers.

## Firmware

- **Stock PROM on the boot path.** The checks boot SGI's PROM 6.210 as shipped. Our Rust rebuild of the CPU PROM is in progress in [ip35/prom](../../ip35/prom/README.md): every function is in our source since 2026-12-03 (`16be82a1`), 563 `naked_asm!` uses remain, each round checked against the stock image on QEMU. The checks do not boot the rebuild.
- **Shim and flash.** The shim is ours. Sector 0 holds the boot block and stub. The flash tail holds the stock copy, the stage and its record. The switch and the commit each run from the shim, so no SGI code is copied into the repository.
- **Power-loss sweep.** A host test cuts the sector-0 rewrite at many write cycles: every cut outside one erase window leaves NT or IRIX booting, and a second try finishes the switch. Inside that window neither boots, which the design accepts. It counts write cycles, not seconds: the part's erase and program times are unknown. The little-endian side has its own sweep over the same cuts.
- **Byte order.** The boot block is built for both byte orders, and the model's processors start little-endian at it. Which byte order a real module starts in is not shown.

## Drivers and hardware

| Device | Driver | State |
|---|---|---|
| CPU, interrupts, timer | `Sindows HAL (IP35)` (our HAL) | Two processors in NT's multiprocessor kernel. The processor 1 stop and the return ran once, on the model (`origin300-return`). |
| Node flash, switch and return | Our shim and stage | Works on the model in the checks above. The flash's erase and program times, and the reset's effect on the flash, are not known on hardware. |
| SCSI disk (ISP1040 in head E) | `ql10wnt.sys`, NT's own QLogic driver | Works. The desktop checks read their disk through it. |
| Display (QEMU's VGA card) | `originfb.sys` | Works at 800 x 600, 16 bits, on QEMU's VGA card, a bench display in a head E slot. No Origin 300 graphics board driver. Speed and hardware not shown. |
| Keyboard and mouse, USB (IO-8's OpenHCI) | `usbohci.sys` | Works: the USB check logs on and clicks. |
| Keyboard and mouse, PS/2 | - | Not used on the Origin 300: the IO-8 has no PS/2 ports, and USB is its input. |
| Serial ports (IOC3) | `ioc3ser.sys` | Not yet shown. The 2026-11-25 `origin300-mp-logon` log has loopback lines, but no verdict is recorded. |
| Ethernet | `ioc3net.sys` on every IOC3, installed by Setup's adapter search | `origin300-blank-iso-setup` takes a DHCP lease. `origin300-dualnet`, a regression test of the adapter autodetect on the bring-up firmware, leased and pinged on the IO-8's IOC3 and a second card's at once (2026-12-23); it boots its own Setup disk (2026-12-23). The stage reads the station address from the IO-8's board record over the L1 (inferred layout). |
| Audio | No driver recorded | Not yet shown. |
| Setup | NT 4.0 Setup, unattended | Workstation: the STOP 0x1E and the one-processor boot after it came from the second processor trusting the dead boot's restart blocks after a restart; the HAL now invalidates the SPB before the reset, and `origin300-setup` passed with three two-processor boots on 2026-12-03 ([notebook](../notebooks/ip35.md)). Earlier it passed on 2026-12-02, but its rerun the same day failed: a STOP 0x1E in GUI-mode Setup's boot, and the boot after it started one processor ([log](../notebooks/ip35/2026-12-02-recheck-origin300-setup-FAILED.boot.txt)). Server: `origin300-server-setup` passed on 2026-12-02 and again in the rerun, which also had the STOP 0x1E and a one-processor boot after it ([log](../notebooks/ip35/2026-12-02-recheck-origin300-server-setup-ok.boot.txt)). |
| STOP screen | the HAL | `origin300-stop` passed 2026-12-18 (one run): the HAL's STOP text reaches the IOC3 console. Not drawn on the VGA card. |

## NT Setup on the model, 2026-12-12

`origin300-setup` runs through text mode and GUI mode and boots the installed system to the desktop with two processors; every serial marker and the desktop crop match (the check's gate for System Properties is `movable`, so it follows the dialog wherever the window cascade puts it). On `d719b4cd` the verdict was still FAILED because the guest's logon batch never wrote `FACTS.TXT`. **Fixed by the commit "ip35: keep the Welcome box off the autologon Setup disks"; the check ends `ok` with `FACTS.TXT` read off the disk.** The cause was not the batch: Explorer's startup runs the first-logon Welcome program and waits for it to exit before it starts the Run values, so on a disk nobody logs on to by hand neither Run value ever ran (the same was found on the IMPACT trees, from explorer.exe's startup code). Every IP35 answer tree that autologs on now ships `WELCOME.INF`, which sets `Explorer\Tips\Show` to 0 for Default User. An earlier rerun the same day failed in GUI-mode boot (the intermittent hang after the `Service Pack 1` banner, with no `2 System Processors` line), which belongs to the STOP 0x1E and second-processor work above.

- Nothing has run on a real Origin 300. Every result is from QEMU's `origin300` model.
- The return and the switch ran once each. There are no repeat counts, and the host's load was 100 to 380 on the runs, so run times say nothing about speed.
- The model does not stop a processor when its CPU enable is cleared; QEMU leaves that line unconnected. The stock PROM clears a failed partner's enable the same way, which is a software expectation, not a measurement on hardware.
- The stage's bridge-head settings survive the node reset on the model, which does not reset the heads with the node. What real hardware does is unknown.
- The record page sits in the same flash sector as the last bytes of SGI's payload. A second commit works only when the record is unchanged; a changed record is refused. Moving the record is not done.
- The first logon used to open Display Properties beside the Welcome box. The check now sets the display mode. Without the mode, 1 run showed the box; with it, 4 runs did not. The sample is small.
- The Fuel, Origin 350 and Tezro share this layout, and their return path is not run.

## Evidence

All paths are in this repository.

Boot logs and run output:
- [origin300-return-20261129.boot.txt](../notebooks/ip35/origin300-return-20261129.boot.txt)
- [origin300-switch-20261128.boot.txt](../notebooks/ip35/origin300-switch-20261128.boot.txt)
- [origin300-switch-menu-20261128.boot.txt](../notebooks/ip35/origin300-switch-menu-20261128.boot.txt)
- [origin300-prom-desktop-stagemenu-20261128.boot.txt](../notebooks/ip35/origin300-prom-desktop-stagemenu-20261128.boot.txt)
- [origin300-prom-desktop-20261128.boot.txt](../notebooks/ip35/origin300-prom-desktop-20261128.boot.txt) (the run with the display mode set)
- [origin300-usb-20261126.boot.txt](../notebooks/ip35/origin300-usb-20261126.boot.txt)
- [origin300-desktop-20261126.boot.txt](../notebooks/ip35/origin300-desktop-20261126.boot.txt)
- [origin300-mp-logon-20261125.boot.txt](../notebooks/ip35/origin300-mp-logon-20261125.boot.txt)

Screens:
- Return from IRIX (2026-11-29): [desktop](../notebooks/ip35/origin300-return-desktop-20261129.png), [logon dialog](../notebooks/ip35/origin300-return-logon-dialog-20261129.png), [System Properties](../notebooks/ip35/origin300-return-sysdm-20261129.png), [winmsd System](../notebooks/ip35/origin300-return-winmsd-system-20261129.png), [winmsd Version](../notebooks/ip35/origin300-return-winmsd-version-20261129.png)
- Stage menu build (2026-11-28): [desktop](../notebooks/ip35/origin300-prom-desktop-stagemenu-desktop-20261128.png), [System Properties](../notebooks/ip35/origin300-prom-desktop-stagemenu-sysdm-20261128.png), [winmsd System](../notebooks/ip35/origin300-prom-desktop-stagemenu-winmsd-system-20261128.png), [winmsd Version](../notebooks/ip35/origin300-prom-desktop-stagemenu-winmsd-version-20261128.png)
- USB (2026-11-28): [System Properties](../notebooks/ip35/origin300-usb-sysdm-20261128.png)

Check files: [origin300-return](../../tools/bootcheck/checks/origin300-return.toml), [origin300-switch](../../tools/bootcheck/checks/origin300-switch.toml), [origin300-prom-desktop](../../tools/bootcheck/checks/origin300-prom-desktop.toml), [origin300-usb](../../tools/bootcheck/checks/origin300-usb.toml).

Full history: the [IP35 notebook](../notebooks/ip35.md) and the [IP35 PROM rebuild](../../ip35/prom/README.md).
