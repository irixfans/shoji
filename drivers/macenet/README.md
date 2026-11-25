# macenet

`macenet.sys`, an NDIS 3.0 miniport for the O2's MACE Ethernet MAC-110, in place of `sonic.sys` on a Jazz-made install.
The ring, the receive cluster FIFO, the filter and the link check are in [`crates/mace-eth`](../../crates/mace-eth) and run on the host;
the request answers are in [`crates/ndis-eth`](../../crates/ndis-eth); this crate is the NDIS glue.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/macenet/build.sh
```

Design: the MAC is on the MACE's internal bus, not PCI. Its registers are mapped with `NdisMMapIoSpace` (physical `0x1f280000`, the
HAL's pass-through for bus type 0) and read and written as doublewords with `ld` and `sd`; its interrupt is CRIME cause 3, which the HAL
reaches at bus level 3. `NdisMAllocateMapRegisters` is called once only to make NDIS create the DMA adapter that
`NdisMAllocateSharedMemory` needs; the transmit ring, the 16 receive clusters and the transmit buffers are one 136 KiB common
buffer aligned to 8 KiB, which the HAL hands out uncached. Send copies into a transmit buffer and completes at once; receive indicates
from the cluster with the whole frame as lookahead. The interrupt handler latches and acknowledges the event flags and switches the
receive and transmit interrupts off, which follow a condition and would fire again at once; `MiniportHandleInterrupt` does the work and
switches them on. The hang check polls the PHY for speed and duplex.

Needs: the adapter's registry key has `BusType` 0 (the Jazz adapter's own) and a `NetworkAddress` value (`bigdisk.sh` with `NET_SYS`,
`NET_MAC` and `NET_BUSTYPE=0`): the station address is not read from the PROM yet. Descriptors are read and written as big-endian by byte
address, which is an approximation for a little-endian CPU (no source says how the O2 shows them to one).

Run: `tools/bootcheck/boot o2-net` (a Jazz-made install with TCP/IP, see the bootcheck README) pings both ways.
