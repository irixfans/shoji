# ql12160

`ql12160.sys`, a ScsiPort miniport for the QLogic ISP12160 on the IP35 machines' onboard head: an XBridge head, which NT sees as PCI
bus 1 (Fuel and Origin 300 IO-8), or head 0 of the Origin 350's PIC, which is bus 0 (the IO9). Microsoft's `ql10wnt.sys` claims only the ISP1040 (`1077:1020`), so this
chip had no NT driver. The chip logic is [`crates/qlogic-isp`](../../crates/qlogic-isp); this crate is the NT glue.

It is a PCI miniport: it gives ScsiPort the chip's ids (`1077:1216`) and two access ranges, so ScsiPort scans the buses through the HAL, calls
`HalAssignSlotResources` for the slot (which places the BARs and turns on memory decode and bus mastering) and hands `HwFindAdapter` the I/O and memory
ranges, the bus and the interrupt. The register file is the memory range. `HwFindAdapter` reads no configuration space: the crash dump reruns it with
the ranges ScsiPort saved, and in a dump `ScsiPortGetBusData` always returns 0 (the stock `diskdump.sys` export is `return 0`, read from the Origin 350 disk's
copy), so an earlier version that found the chip by reading its header found nothing there and the dump stopped after "Beginning dump of physical memory".
It was an Internal-bus miniport then (`origin350-dump`, IP35-13). The change has not been run on a guest yet.
A dump's ScsiPort has one fixed 8 KiB buffer for the SRB extension (none here) and the uncached extension, and `ScsiPortGetUncachedExtension` there returns NULL for
a larger ask (`diskdump.sys` at `0x2fd8`; the room is `0x2000 - align8(align8(SrbExtensionSize) + 0x12)` = 8168 bytes, set up at `0x2174`-`0x2188`). The rings of 64 entries each
way asked for 8256, so the dump stopped after "Beginning dump of physical memory" again; the response ring is now 32 entries (at most 16 commands plus a marker per bus are
outstanding), 6208 bytes in all, and `qlogic-isp` tests that it fits. Not run on a guest. Both buses
and all 16 targets per bus are exposed, interrupt-driven; the HAL's resource list carries the interrupt (INTA of device N is head F pin N on an XBridge board, pin N-1 of head 0 behind a PIC). Up
to 16 commands are in flight, 64 KiB transfers, scatter/gather with 32-bit bus addresses, auto request sense. The microcode is
loaded in `HwInitialize`.

Install: Setup takes it as an OEM SCSI entry, not as a replacement for `ql10wnt.sys`. `ip35/setup-origin350`, `-tezro`, `-onyx350` (each with a `-server` set) and `-fuel` carry `txtsetup.oem` `[scsi]` and `[Files.scsi.QL12160]` lines, and their `winnt.sif` selects it with `[MassStorageDrivers] = OEM`. Text mode copies `ql12160.sys` and makes service `ql12160` under its own name; no Setup run of these sets has happened yet, so the service's start value is expected to be boot (0), not observed.

Build and check the image (kits unpacked in `$W/kits`, this checkout at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ql12160/build.sh
```

It ends with `tools/toolchain/check-scsiport.py` (machine `0x166`, native, relocations, imports from `scsiport.sys` only).

Run under NT on QEMU's `fuel`: `tools/bootcheck/boot fuel-prom-desktop` boots from a Jazz-made NT disk on the onboard
controller's first bus to the desktop (the ip35 notebook, 2026-11-26). Under NT on QEMU's `origin350` (PIC little-endian mode, QEMU commit `533beeb4c28`): `tools/bootcheck/boot origin350-prom-boot` reads the system from the IO9's chip on bus 0 to the Begin Logon screen (the ip35 notebook, 2026-11-27); no keyboard there yet. Not run: Tezro, two disks, any
hardware, bus resets with commands in flight.
