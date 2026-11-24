# ioc3net

`ioc3net.sys`, an NDIS 3.0 miniport for the IOC3's Ethernet MAC (Origin 200, Origin 2000 with an IOC3 base I/O board).
The rings, the filter and the link check are in [`crates/ioc3-eth`](../../crates/ioc3-eth) and run on the host; the
request answers are in [`crates/ndis-eth`](../../crates/ndis-eth); this crate is the NDIS glue.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ioc3net/build.sh
```

Design: the IOC3 is found by scanning the Bridge's slots through `HalGetBusData`; memory decoding and bus mastering
are turned on, BAR0 is mapped with `NdisMMapIoSpace` (the HAL returns a pointer, address space 1) and INTA is
registered at the Bridge pin of the card's own device number plus one (the HAL's bus level). `NdisMAllocateMapRegisters`
is called once for no reason but to make NDIS create the DMA adapter that `NdisMAllocateSharedMemory` needs; the
rings and buffers are one 352 KiB common buffer aligned to 16 KiB. Send copies into a ring buffer and completes at
once; receive indicates from the ring buffer with the whole frame as lookahead. The interrupt handler latches and
acknowledges the cause; the work is in `MiniportHandleInterrupt`. The hang check polls the PHY for the duplex.

Needs: the HAL sets the IOC3 slot's DMA swap bits (see `origint/hal/src/init.rs`), the adapter's registry key has
`BusType` 5 (`NdisMMapIoSpace` failed without a bus type in the key; the Jazz adapter's 0 was not tried) and a
`NetworkAddress` value: the station address is the chip's one-wire part, which is not read yet.

Run: `tools/bootcheck/boot origin200-net` (a Jazz-made install with TCP/IP, see the bootcheck README) pings both ways.
