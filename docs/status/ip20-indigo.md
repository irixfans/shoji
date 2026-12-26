# Indigo (IP20)

[Status overview](README.md)

Windows NT 4.0 on the SGI Indigo R4000. **Not started on NT.** The plan is a design only, not reviewed. Nothing has been built or run for this machine, and no Indigo is in the project's hands.

Last checked on 2026-11-29. The repository has no notebook for the Indigo. The [Indy and Indigo2 notebook](../notebooks/windy.md) covers the other IP22 and IP24 boards and has no entry on this machine. The facts below come from [the design](../designs/windigo-nt-platform.md) alone.

## Plan

The route follows the Indy's, on a board with a different I/O chip:

1. Read the two stock PROM images and find free space for a small hook. This needs no emulator.
2. Check the emulator's model of the board against the design's list of open questions, each as a test that fails when the model is wrong.
3. Boot the stock PROM from a modified chip image with the hook. A big-endian stub on a disk calls the PROM's own byte-order flip, and the little-endian restart should print `Config.BE = 0` on the serial line.
4. Run a little-endian loader layer with a RAM disk, so NT's loader can start.
5. Print a boot banner on the serial line, then drive the 1024 x 768 desktop on the LG1 graphics board. The GR2 board comes later.

After that come disk access, text Setup, an installed boot and the desktop. The design sets them out as steps 0 to 8.

## What has been done

- **Design.** Written and refreshed on 2026-11-27. It covers the board, byte order, the HAL, the drivers, the emulators and the risks. It is unreviewed.
- **Reverse-engineering pages.** The chips repository has pages for this board's address map, its I/O chip (HPC1), its memory controller, its clock, its keyboard and its PROM. The design cites them by commit. Nothing from them has been run here.
- **An emulator model.** QEMU's `indigo-r4000` machine exists only as QEMU commit `7123adc562c`, which was not yet on QEMU's `sgi-origami` branch when this was written. Its author reports that the stock PROMs reach their menu and that IRIX runs X on it. That is the author's report. We have not run it, and the design rates its results as approximations.

Not yet shown: anything on this board in this repository. There is no boot log, no check and no screenshot.

## What blocks it

- **No emulator on the main branch.** The only model is on a held draft. Any pass on it is a result about the model first.
- **Which I/O chip the board carries.** Whether the board's HPC1 has the register that sets byte order is unknown. One public log says it is a plain HPC1, which would make the disk and network data swap bytes in software.
- **RAM at address 0.** NT needs RAM at page 0 and a free block at 6 MiB. Whether the memory controller decodes a bank at base 0 is unknown.
- **The PROM image.** Whether the hook fits in the two stock PROM images, and whether the PROM is a socketed part, are both unknown. The first step reads the images to answer this.
- **Keyboard.** The board uses a serial keyboard, so NT needs a new port driver. The keyboard's non-reset commands, such as the LEDs and the bell, are not all known.
- **Graphics under a little-endian CPU.** Whether the LG1 board works under this CPU is unknown.
- **Hardware.** The byte-order hand-off, the EEPROM write and the memory controller's reading of the byte-order bit can only be settled on a real board.

## Evidence

Nothing for this machine is in the repository. The design is the source:

- [Windigo design](../designs/windigo-nt-platform.md), with its sources and risks.
- [Indy and Indigo2 notebook](../notebooks/windy.md), for the shared route.
