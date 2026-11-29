# D-0032: Flash-erase safety: the shortest erase window, a stock copy kept in flash, and a warning before install

- Date: 2026-11-26
- Decided by: owner
- Status: in force; the host sweeps cover the install and, on the Origin 300 layout, the switch back to IRIX (2026-11-28); the Origin 300's ARC stage runs it from the little-endian side through its firmware menu and `OSMODE=irix` at a restart (2026-11-28), and NT's own request for it, through the HAL, is not built

## Context

The mode word and the reset code share a sector, so setting bit 15 again, the way back to IRIX, needs an erase of the sector the CPU boots from. A power loss in the erase window leaves a one-node machine unbootable until the part is reprogrammed outside the machine. No real hardware is in play, and no part's data sheet is held. SGI's own flash tools are reported to refuse the local node for this reason (unverified).

## Decision

Design to two measures together:

1. The shortest possible window. Erase only the smallest erase unit the part allows, program and verify at once, and write nothing else in the window. Keep a verified copy of SGI's original sector in flash so `restore` can put it back without the disk.
2. A clear warning before the install that a power loss during the window needs external reprogramming on a one-node machine. A two-node Origin 2000 can reflash a node from the other with the stock PROM's own `flash` command.

This is an honest design: the reset code lives in the sector that must be rewritten, so the risk is reduced and not removed.

What follows from it:

- The window is erase plus programming of one sector. A layout that holds only the start-up block and the record in that sector makes the programming part about a kilobyte, so the erase dominates. On the IP35 family, where sector 0 is SGI's own code, the programming is the whole 64 KiB sector and comes from the stock copy in the tail.
- The shim and the console check the part's identity, read and verify the stock copy, and refuse to erase on any doubt, as chain-load section 5 has it. The window opens only after the copy and the new sector image both verify in RAM.
- Every switch from NT to IRIX opens the window again, so the warning belongs to that menu item too, and the program that does it runs from RAM.
- The stock copy is in flash on the IP35 family (65,536 bytes of 620,888 free). On the Origin 200 and 2000 it cannot be: the code area has 8,752 bytes free, and after the compressed layout the whole stock image no longer fits beside ours. There the copy of the whole stock image is a file on the install disk, saved and read back at install, and `restore` needs the disk.
- The first install on the Origin 200 and 2000 is a full reflash of the 14 code sectors, so the smallest-sector rule does not shorten it. Its window is the whole sequence, as long as SGI's own flasher takes. It is done one node at a time on a two-node machine.

## Alternatives rejected

- Run the erase from the PROM in flash: impossible, the sector holds the code that runs.
- Refuse to switch back from NT, and make IRIX a stock-flash step done by hand: rejected by the owner's one-reset-per-switch aim.
- A warning alone, with the sector size left as it is: the erase unit is the lever, so use it.

## Consequences

- A flash copy of the stock sector does not recover an interrupted erase: nothing can run to use it. It serves `restore` in normal operation only.
- The risk recurs at every NT to IRIX switch, not once. A flash part's erase endurance is not a concern at this rate (estimate; the part's figure is unknown).
- The host power-loss sweep must be extended to the switch back, with the new layout, before any code ships. Done on 2026-11-28 for the Origin 300: power-on finds NT booting for a cut before the erase and IRIX booting after the last programmed unit, and neither only inside the window, as this decision says. The same sweep runs through the byte-reversing window the little-endian stage writes with, and finds the same window.

## What settles the unknowns

- The erase unit and the time of one erase: unknown. The code accepts the identifiers `(0x01,0xd5)`, `(0x01,0xad)` and `(0x01,0x22da)` (chain-load section 4). chips (`platforms/ip27/dual-boot.md`, `platforms/ip35/dual-boot.md` and `platforms/ip35/boot-flash.md`, at `94de929d`) records the IP27 flash as 1 MiB in 16 sectors (established for the size) and the part, its sector map and the erase unit holding `+0x60` as unknown, and the IP35 part's number and capacity as unknown. sysco (`fd6ac043`) describes only the L1 controller's own flash, a different chip, with a top-boot map of small sectors that is not evidence for the node flash. The part's data sheet from a board, or the PROM's own flash routine read in full, settles it. Until then the window is planned as one 64 KiB sector.
- Whether a Hub or Bedrock reset during an interrupted erase leaves anything runnable: unknown, a hardware matter and not proposed.

## Links

- [chain-load section 5](../designs/chain-load.md#5-safety-rules-for-writing-flash)
- [ip27-compressed-prom](../designs/ip27-compressed-prom.md)
- [D-0031](D-0031-two-firmwares-alpha-style.md)
