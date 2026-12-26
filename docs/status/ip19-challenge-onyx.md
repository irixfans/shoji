# Challenge and Onyx (IP19, IP25)

[Status overview](README.md)

Windows NT 4.0 on SGI's Challenge (IP19) and Onyx (IP25) machines, which share the Everest bus. **On hold** since the project owner's decision of 2026-11-27: reverse engineering and design only. Nothing has been built or run, and no emulator models these machines.

Last checked on 2026-11-29. The repository has no notebook for these machines, so the facts below come from [the design](../designs/sherpa-nt-platform.md) and its firmware pages.

## Plan

The design is a platform layer for NT: a HAL, a firmware stage and drivers for the Everest family. The route depends on each machine's byte order:

- **IP19 (Challenge).** SGI's stock start-up code can flip a CPU board to little-endian by setting a bit in a small per-CPU memory chip. The design's first route uses that.
- **IP25 (Onyx).** There is no such chip. The reset PROM holds a constant mode word, and a little-endian IP25 would need a different PROM chip.

The proofs, in order, each cheaper than the next: a monitor that reaches its prompt on a model, a loader with a RAM disk, a clock, a disk, two processors, and finally the byte-order flip on a model. A flip on real hardware waits for a PROM dump or a capture of the flip. The acceptance target is a logged-in desktop. The owner accepts a headless machine with a serial console and a network logon instead.

## What has been done

- **Design.** Written and updated on 2026-11-28. Nothing built, nothing run, unreviewed.
- **Byte order.** The design locates the byte-order bit on both CPU boards in the firmware source. On IP19 it is bit 2 of byte 0 of each CPU's memory chip, and the stock start-up code can change it. The IP25 mode word is a constant in the reset PROM. These are rated established from source. Whether a shipped image runs little-endian is unknown.
- **Firmware pages.** Pages in the chips repository describe the CPU board, the address map, the memory and the I/O board (IO4), read from firmware source and shipped headers. Eleven requests put to the chips repository were answered and reviewed on 2026-11-28.

Not yet shown: anything on a machine. No CPU board PROM image is held, and nothing has been measured on one. Nothing from these machines is in the repository as a boot log or a screenshot.

## What blocks it

- **The hold.** The owner's decision of 2026-11-27 stops implementation until it lifts.
- **Whether the stock PROM runs little-endian.** The firmware source has the little-endian code paths. No shipped image has been run to show they work.
- **The I/O board.** The endian register's polarity on the IO4 and the register contents of its SCSI chips are unknown.
- **The monitor.** The stock monitor is big-endian code only, and its loader refuses an executable of the opposite order. A little-endian route must avoid it.
- **No emulator.** No model of these machines exists. Building one is new work.
- **No hardware.** The owner holds none of these machines, and the only settling evidence is a PROM dump or a capture of a flip.

## Evidence

Nothing for these machines is in the repository yet. The sources are:

- [Everest design](../designs/sherpa-nt-platform.md), with its sources and ratings.
- [Crimson design](../designs/crimson-nt-platform.md), which was split out of the Everest design on 2026-11-27.
