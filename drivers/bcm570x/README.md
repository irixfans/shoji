# bcm570x

`bcm570x.sys`, an NDIS 3.0 miniport for the BCM5701's Ethernet MAC on the IO9 of the Origin 350, Onyx 350 and Tezro. The rings, the PHY and the interrupt latch are in [`crates/bcm570x`](../../crates/bcm570x) and run on the host; the request answers are in [`crates/ndis-eth`](../../crates/ndis-eth); this crate is the NDIS glue, written as [`ioc3net`](../ioc3net) is.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/bcm570x/build.sh
```

Design: the card is found by scanning bus 0 (the PIC's head 0; the boards with an XBridge head 1 have no BCM5701) for `14e4:1645`, memory decoding and bus mastering are turned on, the 64 KiB BAR0 is mapped with `NdisMMapIoSpace` and INTA is registered at the HAL's level for the card's device number (the PIC's pin is the device number minus one and the HAL's level is the pin plus one, as `ql12160` uses). Configuration space is reached through `HalGetBusDataByOffset` and `HalSetBusDataByOffset` in 32-bit units. `NdisMAllocateMapRegisters` is called once for no reason but to make NDIS create the DMA adapter that `NdisMAllocateSharedMemory` needs; the rings, the status block and the buffers are one 236 KiB common buffer. Send copies into a ring buffer and completes at once; receive indicates from the ring buffer with the whole frame as lookahead. The interrupt handler acknowledges and masks; the work is in `MiniportHandleInterrupt`, which unmasks first so an update that arrives while it reads the indices interrupts again. The hang check polls the PHY for the link, speed and duplex and puts them in the MAC's port mode.

The station address is the adapter's `NetworkAddress` registry value if the key has one (the user's override, refused with its reason if it is zero, broadcast or multicast), else the chip's (the boot code fills the first MAC address registers). With neither the adapter does not start and logs why. The key needs `BusType` 5, as `ioc3net`'s does.

Needs: the HAL's PIC head 0 window and pin routing for device 4 (`ip35/hal`), which the stage describes.

Install: [`oemsetup.inf`](oemsetup.inf) is the script-form adapter INF the Network applet reads (Adapters, Add, Have Disk) and an unattended `[Network] InstallAdapters` names. It copies `bcm570x.sys`, makes the driver's and the adapter's services and writes `BusType` and `BusNumber` for PCI, `BusType` 5; it never writes `NetworkAddress`. Checked on the host by `crates/ndis-eth/tests/oemsetup_inf.rs`; the script has not run under NT.

Run: `tools/bootcheck/boot origin350-net` (a Jazz-made install with TCP/IP, see the bootcheck README) pings both ways.
