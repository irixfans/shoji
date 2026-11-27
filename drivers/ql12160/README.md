# ql12160

`ql12160.sys`, a ScsiPort miniport for the QLogic ISP12160 on the IP35 machines' onboard XBridge head, which NT sees as PCI
bus 1 (Fuel and Origin 300 IO-8; the Origin 350's IO9 sits behind the PIC and is not served yet). Microsoft's `ql10wnt.sys` claims only the ISP1040 (`1077:1020`), so this
chip had no NT driver. The chip logic is [`crates/qlogic-isp`](../../crates/qlogic-isp); this crate is the NT glue.

It finds the adapter by its PCI identity on bus 1 through the HAL's configuration calls, maps BAR1, and expects the firmware
stage to have set that BAR and turned on memory decode and bus mastering (the stage does so for the ISP12160 on the Fuel). Both buses
and all 16 targets per bus are exposed, interrupt-driven: INTA of device N is head F pin N, which the HAL reports as bus 1 level N+1. Up
to 16 commands are in flight, 64 KiB transfers, scatter/gather with 32-bit bus addresses, auto request sense. The microcode is
loaded in `HwInitialize`.

Build and check the image (kits unpacked in `$W/kits`, this checkout at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ql12160/build.sh
```

It ends with `tools/toolchain/check-scsiport.py` (machine `0x166`, native, relocations, imports from `scsiport.sys` only).

Run under NT on QEMU's `fuel`: `tools/bootcheck/boot fuel-prom-desktop` boots from a Jazz-made NT disk on the onboard
controller's first bus to the desktop (the ip35 notebook, 2026-11-26). Not run: Tezro or Origin 350, two disks, any
hardware, bus resets with commands in flight.
