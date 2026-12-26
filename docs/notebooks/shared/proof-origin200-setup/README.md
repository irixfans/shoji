# origin200-setup on main: STOP 0x2E in text mode, proof failed

`tools/bootcheck/boot origin200-setup`, run once through `tools/bootslot/bootslot`.
shoji `origin/main` `ed0b370b` (HAL and drivers built from that tree by `stage-build`),
QEMU `sgi-origami` `b5d0e2ed2da` (`build-fast`), the RAD4 in Bridge slot 5, 128 MiB, one processor.

**Result: failed.** Text mode stops with STOP 0x2E before Setup draws anything, so the check never reaches the logon, the desktop or the proof stage.
The run was not a load timeout: the stage waited at the STOP screen for the `install-done` screen until the check's 1800 s ran out
(`run-qemu.py` then raised `ValueError: sleep length must be non-negative` in `idle`, called from `wait_screen`, and `boot` exited before `bootcheck verify`).

- Banner: `OrigiNT HAL (IP27): Hub 0x1c10106d, Bridge 0x4c00206d at widget 8, nasid 0, cpu A, Count 89999004 Hz`.
- Last driver line before the error: `ioc3kbd: ready`.
- `HAL: bus error at pc 0xf54a3484`, then `HAL: Hub error pending 0x0: address 0x8023000, command 0x0, request 0, type 0, overrun`.
- `*** STOP: 0x0000002E (0x00000000,0x00000000,0x00000000,0x00000000)`, DATA_BUS_ERROR, bug-check PC `800F92A8`, RA `800F92A8`, PSR `A000FF81`, IRQL 8.
- Module list on the STOP screen: `ntoskrnl.exe` 80060000, `hal.dll` 80183000, `Ql10wnt.sys` 8020E000, `SCSIPORT.SYS` 80217000, `Disk.sys` 80223000, `CLASS2.SYS` 80229000, `Fastfat.sys` 8022E000. No display driver is listed.
- The bus error's PC `0xf54a3484` is in no listed module; it lies in the `0xf54xxxxx` range that holds the stack (`SP` `F540A138`) and the registers `S3` `F54A26D0`, `S4` `F54A48B8`, so it is probably a driver image mapped after the list was built (not established).
- The Hub address `0x8023000` falls at offset 0x23000 of the widget, which fits slot 3's PCI configuration space if each slot has 0x1000 bytes from 0x20000 (an inference from the address, not checked against the model).

For the next fix: the reader of Bridge slot 3 at that address during text mode, after the keyboard driver is ready and before any display driver is in the list. The HAL on main now prints the bus-error line before the Hub line, which this run confirms.

No screendumps exist: the check's screen gates never fired, and the run's own screen capture was not kept. Not run a second time: the failure is a stop in the guest, not a timeout.

Model gap for the record (QEMU and iris were not changed): the read of Bridge slot 3 at the address above returns a bus error on QEMU's Origin 200 topology.

Files: `origin200-setup.boot.txt` (the serial console with terminal escapes removed), `origin200-setup.boot.raw` (as captured).
