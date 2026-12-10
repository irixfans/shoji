# ql12160

`ql12160.sys`, a ScsiPort miniport for the QLogic ISP12160 on the IP35 machines' onboard head: an XBridge head, which NT sees as PCI
bus 1 (Fuel and Origin 300 IO-8), or head 0 of the Origin 350's PIC, which is bus 0 (the IO9). Microsoft's `ql10wnt.sys` claims only the ISP1040 (`1077:1020`), so this
chip had no NT driver. The chip logic is [`crates/qlogic-isp`](../../crates/qlogic-isp); this crate is the NT glue.

It finds the adapter by its PCI identity on bus 1, then bus 0, through the HAL's configuration calls, maps BAR1, and expects the firmware
stage to have set that BAR and turned on memory decode and bus mastering (the stage does so for the ISP12160 on the Fuel). Both buses
and all 16 targets per bus are exposed, interrupt-driven: INTA of device N is head F pin N, which the HAL reports as bus 1 level N+1; behind a PIC it is pin N-1 of head 0, level N. Up
to 16 commands are in flight, 64 KiB transfers, scatter/gather with 32-bit bus addresses, auto request sense. The microcode is
loaded in `HwInitialize`.

Install: Setup takes it as an OEM SCSI entry, not as a replacement for `ql10wnt.sys`. `ip35/setup-origin350`, `-tezro`, `-onyx350` (each with a `-server` set) and `-fuel` carry `txtsetup.oem` `[scsi]` and `[Files.scsi.QL12160]` lines, and their `winnt.sif` selects it with `[MassStorageDrivers] = OEM`. Text mode copies `ql12160.sys` and makes service `ql12160` under its own name; no Setup run of these sets has happened yet, so the service's start value is expected to be boot (0), not observed.

Build and check the image (kits unpacked in `$W/kits`, this checkout at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ql12160/build.sh
```

It ends with `tools/toolchain/check-scsiport.py` (machine `0x166`, native, relocations, imports from `scsiport.sys` only).

Run under NT on QEMU's `fuel`: `tools/bootcheck/boot fuel-prom-desktop` boots from a Jazz-made NT disk on the onboard
controller's first bus to the desktop (the ip35 notebook, 2026-11-26). Under NT on QEMU's `origin350` (PIC little-endian mode, QEMU an earlier change): `tools/bootcheck/boot origin350-prom-boot` reads the system from the IO9's chip on bus 0 to the Begin Logon screen (the ip35 notebook, 2026-11-27); no keyboard there yet. Not run: Tezro, two disks, any
hardware, bus resets with commands in flight.
