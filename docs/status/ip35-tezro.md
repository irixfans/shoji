# Tezro (IP35)

[Status overview](README.md)

Windows NT 4.0 on the SGI Tezro, in emulation (QEMU). It boots from SGI's stock PROM 6.210 to a logged-in desktop on a board with one processor and one interrupt chip (PIC). With the second PIC added (`tezro-two-pic-desktop`, 2026-12-02) it also reaches the desktop, with the VGA card on the first PIC's head 1. Nothing has run on a real Tezro.

Last checked against the notebooks on 2026-11-29; the TI bridge note below was corrected against QEMU's manual page on 2026-12-10. Every check named below is a boot check in [`tools/bootcheck`](../../tools/bootcheck/README.md): it starts the emulator, drives the guest and compares what it sees.

## What works now

- **Logged-in NT desktop, one processor.** Check `tezro-prom-desktop`, passed 2026-11-28 on main `05fb6935`. System Properties reads `MIPS-R14000`, `SGI-IP35`, 262,144 KB RAM. winmsd's System tab reads `SGI-IP35`, `Sindows HAL (IP35)` and CPU 0. Its Version tab reads `MIPS Uniprocessor Free`, build 1381. One run: no rates. Log: [serial](../notebooks/ip35/tezro-prom-desktop-codename-20261128.boot.txt). Screens: [desktop](../notebooks/ip35/tezro-prom-desktop-codename-desktop-20261128.png), [System Properties](../notebooks/ip35/tezro-prom-desktop-codename-sysdm-20261128.png), [winmsd System](../notebooks/ip35/tezro-prom-desktop-codename-winmsd-system-20261128.png), [winmsd Version](../notebooks/ip35/tezro-prom-desktop-codename-winmsd-version-20261128.png). An earlier pass, before the HAL's display name changed, is kept as [serial](../notebooks/ip35/tezro-prom-desktop-20261128.boot.txt).

  ![The NT desktop on the Tezro](../notebooks/ip35/tezro-prom-desktop-codename-desktop-20261128.png)

  ![System Properties on the Tezro: MIPS-R14000, SGI-IP35](../notebooks/ip35/tezro-prom-desktop-codename-sysdm-20261128.png)

- **Serial port COM1.** Check `tezro-prom-desktop` with `ioc4ser.sys` in place of the stock serial driver passed 2026-11-28. The driver's loopback passes at 9600 and at 115200 baud (`ioc4ser: loopback at 9600 bytes ok`, and the same at 115200), and the log then names `COM1 is the IOC4's UART 1`. One run. Log: [serial](../notebooks/ip35/tezro-prom-desktop-ioc4ser-20261128.boot.txt). Screens: [System Properties](../notebooks/ip35/tezro-prom-desktop-ioc4ser-sysdm-20261128.png), [winmsd System](../notebooks/ip35/tezro-prom-desktop-ioc4ser-winmsd-system-20261128.png). The clock the driver reads (66.67 MHz) is the model's own setting, so the log shows the driver's divisor choice, not what a real Tezro reports.
- **Keyboard and mouse.** `ioc4kbd.sys` drives the IOC4's PS/2 port: the log shows the keyboard and mouse reset and then `ioc4kbd: ready`. The check types Ctrl+Alt+Delete and Return, and the desktop comes up after logon.
- **Disk.** NT boots from the ISP12160 disk through `ql12160.sys`. The stage reads `scsi(0) target 1`, runs `\os\winnt40\osloader.exe`, and NT loads.
- **Display.** `originfb.sys` on QEMU's VGA card in head 0's device 2 shows the Begin Logon box, the logon and the desktop. That card stands in for the Tezro's graphics slot, which takes a V12 at widget 12 (the model accepts one, no check runs it).
- **Switch to IRIX and back.** Check `tezro-return` passed 2026-12-18 (one run, QEMU `cf00f64c5de`) on the two-PIC board: NT's `os_type.exe` sets irix, the HAL rewrites the flash and puts all four PIC heads back, SGI's PROM boots the published IRIX image to its login prompt, and the shim's commit brings NT back to the desktop with the second PIC found again. That the second PIC needs the same restore is inferred from the stock PROM's code, which attaches every crossbar port alike; PIC Control bit 9's sense is inferred too.

## How it boots

The Tezro runs the Origin 350's stage, HAL and drivers unchanged. The one difference is the stage's board line, which names the machine from the L1's brick type: `IP53 (Tezro)` on the model's deskside Tezro (type `9`), `IP53 (Origin 350 or Onyx 350)` on the Origin 350.

1. Power-on. SGI's stock PROM 6.210 runs its checks, prints `1 CPUs on 1 nodes found` and shows its menu.
2. `shim install` from the menu rewrites the first flash sector with our boot block, and the node resets. The mode word still reads big-endian at this point.
3. `shim commit` writes our record and stage layer to the flash tail, clears bit 15 of the mode word, and resets the node again.
4. The boot block enters our little-endian stage. The stage finds both PIC heads little-endian, the PIC at widget 15, the IOC4, the ISP12160 at device 3, the BCM5701 at device 4 and the bench VGA card at device 2.
5. The stage hands over to `osloader.exe`, and NT's uniprocessor kernel starts our HAL, `Sindows HAL (IP35)`, on the PIC at widget 15. The model's CPU counter reads 350,000,996 Hz.
6. The keyboard driver reports ready, NT shows the logon dialog and then the desktop.

The route is described in the [chain-load design](../designs/chain-load.md). The byte order a real CPU module powers up in is not known.

## Firmware

**No rebuild.** The Tezro runs SGI's stock IP35 PROM 6.210 unchanged. Our code is the boot block and stage written into the flash, and the HAL.

**Shim status.** On QEMU's one-processor Tezro, the stock PROM reads the flash and reports the mode word `0x589bad85`, one CPU and 4096 MB. Nothing was written in that run: [log](../notebooks/ip35/tezro-one-processor-shim-status-20261126.boot.txt).

**Flash.** The part is QEMU's model of a flash device. Its sector layout and reset window on a real board are not known.

## Drivers and hardware

| Device | Driver | State |
|---|---|---|
| CPU, interrupts, timer | `Sindows HAL (IP35)` | Works on one processor, with one PIC at widget 15. The model's counter reads 350,000,996 Hz. |
| PIC heads 0 and 1 (widget 15) | the HAL and the stage | Works in the one-PIC layout. Both heads come up little-endian. |
| Second PIC (widget 11, buses 2 and 3) | the HAL and the stage | Works: `tezro-two-pic-desktop` passed on 2026-12-02. Widget 11's heads are empty in the model, so no card there is tested. |
| Disk (ISP12160) | `ql12160.sys` | Works: NT boots from it. |
| Keyboard and mouse (IOC4 PS/2) | `ioc4kbd.sys` | Works: the check logs on with them. |
| Serial port (IOC4 UART 1, COM1) | `ioc4ser.sys` | Loopback passes at 9600 and 115200. No pattern file has crossed COM1 on a Tezro. |
| Display (bench VGA card) | `originfb.sys` | Works on QEMU's card. The model has the TI PCI2050 bridge on `tezro-ip53` as the tower's audio path (IO9 head 0 device 2, the ICE1724 behind it). It is not the graphics slot. |
| Ethernet (BCM5701 at device 4) | `bcm570x.sys` | Not yet shown. The stage finds the chip. No Tezro check runs its driver. |
| Sound | none | Not yet shown. |
| USB | an optional PCI card | `tezro-usb-setup` fits the NEC card's three functions at head 1 device 3 (QEMU's Tezro builds none; the slot is the one capture's, inferred) and installs `usbohci.sys` alone (no `usbehci.sys`: with it no key reaches NT, IP35-74). Both checks ok 2026-12-18; the pointer is bound, not clicked. |
| Setup | the CD's own files | Text mode passes (the "No valid system partitions" stop is fixed); GUI mode hung in the system PTE allocator (2026-12-12) until the HAL invalidated the TLB entries the kernel does not flush; `tezro-setup` and `tezro-up-setup` now pass. See the section above. |
| Four processors | the HAL and the stage | Works: `tezro-mp-prom-desktop` passed on 2026-12-18 on NT Server's multiprocessor kernel (banner `4 System Processors`, `NUMBER_OF_PROCESSORS=4`, four `CentralProcessor` keys). NT Workstation stops at two, so the check needs the Server install. |

## NT Setup on the model, 2026-12-12

`tezro-setup` (the two-PIC board, four R16000, 4 GiB) starts. The stage finds no NT system and runs setupldr from the CD, and text mode loads our HAL as the OEM HAL and the CD's ISP12160 driver. It had stopped on "No valid system partitions are defined on this computer". **Fixed in `e1b261cb`.** The HAL finds the stage's words (boot variables, including `SYSTEMPARTITION`) after the platform block, and the block's length depends on its version. Version 7, which the stage writes when a PCI bridge sits on head 0 (the Tezro's TI PCI2050), was missing from the decoder, so the HAL read the words from the wrong place, found no `SYSTEMPARTITION` and Setup saw no system partition. A host test pins every version's length.

GUI mode on the Tezro then hung, on both `tezro-setup` and `tezro-up-setup`, every run (the Origin 350 and Onyx 350 passed the same stage). RAM dumps of the hung guest showed a processor spinning in `MiReserveSystemPtes` (the system page table entry allocator) inside the HAL's `MmMapIoSpace` of 0x5fff pages: the free list's second run read as two zero PTEs, so the walk started again from index 0 for ever. The HAL asks for that size because the Cirrus card's BAR is 32 MiB, and it reserves two 32 MiB pairs plus one more window; the first free run holds 0x5000 pages, so only the Tezro always needs the second run. **Fixed** by `ip35 hal: invalidate the TLB entries the kernel does not flush`. The dump (`ip35-tezro-gui-hang-2026-12-12`) holds the second run's node, `{next 0xfffff, size 0x77b8}`, in a freed frame (0x644) of the previous boot's page tables, while the page-table page this boot uses for those addresses (frame 0x647) holds zero PTEs. Text mode and GUI mode are two boots of one QEMU process, and a node reset keeps both RAM and the TLB. The kernel does not recognise these processors and flushes only the 48 entries of its generic R4000 path before the HAL raises the count to 64, so entries 48 to 63 still mapped the previous kernel's page-table pages, and the free-list writes went to them. Phase 0 now writes those entries invalid. A RAM dump holds no TLB, so the stale entry itself was not observed: the cause is read from the dump's two copies of the node, and the four passes after the change are what confirms it. The earlier write watch on the node gave only uninformative hits. After the change `tezro-setup` (18 of 18 install checks), `tezro-up-setup` (18 of 18), `origin350-setup` (18 of 18) and `origin300-setup` (11 of 11) each passed once. The same stale-entry cause fits the intermittent hang after the `Service Pack 1` banner on the Origin 300 and Origin 350 ([Origin 350 page](ip35-origin-350.md)), where the same allocator call is made; that is not shown by a repeat count.

- Nothing has run on a real Tezro. Every result is from QEMU.
- **Second PIC.** The HAL takes the second PIC's two heads as PCI buses 2 and 3, and the stage brings it up at widget 11 when it answers. `tezro-two-pic-desktop` passed on 2026-12-02 after the stage named each PCI bus with a card in NT's configuration tree and the HAL let head 1 take slot resources ([record](../notebooks/ip35.md)).
- **Open model points for the second PIC.** The model has the TI PCI2050 bridge at head 0 device 2 of widget 15 on `tezro-ip53`, the four-processor board, which the published four-processor listings have (`ip53.rst` at `8d5905327e1`); whether the one-processor, two-processor and rack boards carry it is unknown, and the 2026-11-29 dump linked below shows no bridge, so it is not evidence of the current model (not rechecked here). The widget 11 PIC has level-source base 0 (widget 15 has 16), and `bedrock-interrupts` is off on both, so no level reaches a card behind widget 11. The HAL expects levels 32 to 47 there. Whether widget 11's identity word reads as a PIC to the stage is unknown until the check runs. The topology is in [this dump](../notebooks/ip35/pic2-tezro-ip53-topology-20261129.txt). Which head of widget 11 is the guide's bus 3 is unknown. The stage and HAL take head 0 as NT bus 2.
- **Four processors.** The four-processor board needs four CPUs in QEMU. What restart blocks the stock PROM leaves for the other three is unknown. `tezro-mp-prom-desktop` starts all four through the stage's restart blocks, which the PROM hand-over builds from inference.
- **Memory.** QEMU starts the board with 4 GiB. The stage's board line and NT both report 256 MiB (`tezro-prom-desktop`, 2026-12-18). The stage takes the size from the PROM's memory configuration (2560 MiB from 0) but its read of the top gets no answer, so it keeps 256 MiB. With that read corrected, the stage describes 2560 MiB and NT stops 0x50 right after the HAL banner. Gap item IP35-77.
- **Processor name.** The model's CPU is an R16000, but NT names it `MIPS-R14000`, as the stage's board line does. The Origin 350 notes record the same mismatch.
- **Keyboard port.** The model keeps the keyboard on the IOC4's controller port 0. The real board's wiring is not known.
- **Ethernet.** The Origin 350 network check has failed three times on main (2026-11-29), so no PIC machine's Ethernet is shown yet.
- **COM1 data.** The Origin 350's pattern check over COM1 is on main but has not run on a guest. It is not part of the Tezro check.

## Evidence

All paths are in this repository.

Boot logs:
- [tezro-prom-desktop, codename run](../notebooks/ip35/tezro-prom-desktop-codename-20261128.boot.txt) (newest full pass)
- [tezro-prom-desktop, earlier pass](../notebooks/ip35/tezro-prom-desktop-20261128.boot.txt)
- [tezro-prom-desktop with ioc4ser.sys](../notebooks/ip35/tezro-prom-desktop-ioc4ser-20261128.boot.txt)
- [tezro-one-processor shim status](../notebooks/ip35/tezro-one-processor-shim-status-20261126.boot.txt)

Screendumps:
- [desktop](../notebooks/ip35/tezro-prom-desktop-codename-desktop-20261128.png), [System Properties](../notebooks/ip35/tezro-prom-desktop-codename-sysdm-20261128.png), [winmsd System](../notebooks/ip35/tezro-prom-desktop-codename-winmsd-system-20261128.png), [winmsd Version](../notebooks/ip35/tezro-prom-desktop-codename-winmsd-version-20261128.png)
- [ioc4ser System Properties](../notebooks/ip35/tezro-prom-desktop-ioc4ser-sysdm-20261128.png), [ioc4ser winmsd System](../notebooks/ip35/tezro-prom-desktop-ioc4ser-winmsd-system-20261128.png)

Other records:
- [Second-PIC topology dump](../notebooks/ip35/pic2-tezro-ip53-topology-20261129.txt) (QEMU's build, no guest run)
- [Second-PIC check, not runnable](../notebooks/ip35/tezro-two-pic-desktop-not-runnable-20261129.md)
- Checks: [`tezro-prom-desktop`](../../tools/bootcheck/checks/tezro-prom-desktop.toml), [`tezro-two-pic-desktop`](../../tools/bootcheck/checks/tezro-two-pic-desktop.toml)

Full history: the [IP35 notebook](../notebooks/ip35.md) and the [IP35 platform design](../designs/ip35-nt-platform.md).
