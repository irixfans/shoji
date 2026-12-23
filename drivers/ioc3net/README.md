# ioc3net

`ioc3net.sys`, an NDIS 3.0 miniport for the IOC3's Ethernet MAC (Origin 200, Origin 2000 with an IOC3 base I/O board).
The rings, the filter and the link check are in [`crates/ioc3-eth`](../../crates/ioc3-eth) and run on the host; the
request answers are in [`crates/ndis-eth`](../../crates/ndis-eth); this crate is the NDIS glue.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ioc3net/build.sh
```

Design: one adapter instance drives one IOC3, up to four. It is the one `HalGetBusData` shows on the bus the adapter's `BusNumber` names (the bus NDIS maps the registers and connects the interrupt on; absent is 0): the device `SlotNumber` names if the key has one, else the first that no other instance drives. So an Origin 300 with a Cad Duo in head E runs both, the IO-8's on `BusNumber` 1 and the card's on 0. The Origin 200, Origin 2000 and Octane have it on bus 0; the Origin 300 and the Fuel on bus 1, which the IP35 CD's adapter script and the IP35 answer sets write; memory decoding and bus mastering
are turned on, BAR0 is mapped with `NdisMMapIoSpace` (the HAL returns a pointer, address space 1) and INTA is
registered at the bus level the IOC3's Interrupt Line byte carries (the IP35 HAL writes the Bridge pin plus one of the Ethernet INTA there: input 4, level 5, on the IO-8 and the Fuel; the SuperIO line `ioc3ser` and `ioc3kbd` share is input 0, level 1), or the device number plus one when it carries none (the IP27 boards). `NdisMAllocateMapRegisters`
is called once for no reason but to make NDIS create the DMA adapter that `NdisMAllocateSharedMemory` needs; the
rings and buffers are one 352 KiB common buffer aligned to 16 KiB. Send copies into a ring buffer and completes at
once; receive indicates from the ring buffer with the whole frame as lookahead. The interrupt handler latches and
acknowledges the cause; the work is in `MiniportHandleInterrupt`. The hang check polls the PHY for the duplex.

Needs: the HAL sets the DMA swap bits of the IOC3's slot, onboard or card, found by its PCI ID (`crates/bridge` `is_ioc3`), the adapter's registry key has
`BusType` 5 (`NdisMMapIoSpace` failed without a bus type in the key; the Jazz adapter's 0 was not tried) and a
`NetworkAddress` value is optional. The station address is the first that applies of: the `NetworkAddress` value (the
user's override, refused if malformed rather than replaced), the chip's one-wire part (`ioc3-eth`'s `onewire`; a card carries its own), the PROM's `eaddr` through
`HalGetEnvironmentVariable` (the system IOC3's, for the IO-8, which is not known to have a part) and a 6-byte device-specific block in the node's resources. With none the
adapter does not start and says why on the debug port. Unknown: whether the HAL returns `eaddr` on the Origin 200 (on the
probe stage it returned not-found) and whether the stage's node carries a block; the one-wire read has only run against
a software part built from Linux's `sgi_w1` and `w1_ds250x` drivers.

Install: [`oemsetup.inf`](oemsetup.inf) is the script-form adapter INF the Network applet reads (Adapters, Add, Have Disk) and an unattended `[Network] InstallAdapters` names. It copies `ioc3net.sys`, makes the driver's and the adapter's services and writes `BusType` and `BusNumber` for PCI, `BusType` 5; it never writes `NetworkAddress`. Setup sets no `!AutoNet` variable for the script, so an unattended answer section that is not on bus 0 names it with a `BusNumber` key (`ip35/setup-fuel`): `AddDefaultNetCardParameters` writes every key of the section after the script's own values, and NDIS takes the bus for `NdisMMapIoSpace` and `NdisMRegisterInterrupt` from that value. Checked on the host by `crates/ndis-eth/tests/oemsetup_inf.rs`; the script has not run under NT.

A second adapter is a second run of the script, or a second line in an unattended `[IOC3Adapters]` section with its own `BusNumber` (`ip35/setup-origin300-dualnet`). The script writes `BusNumber` 0 each time, so a hand install edits it, or `SlotNumber`, in the adapter's Parameters key.

Run: `tools/bootcheck/boot origin300-dualnet` leases and pings on both of an Origin 300's IOC3s. `tools/bootcheck/boot origin200-net` (a Jazz-made install with TCP/IP, see the bootcheck README) pings both ways.
