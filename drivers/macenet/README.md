# macenet

`macenet.sys`, an NDIS 3.0 miniport for the O2's MACE Ethernet MAC-110. Every O2 answer set (`ip32/setup`, `setup-16`, `setup-32`, `setup-server`) installs it from `$OEM$\NET\MACENET` and binds it to TCP/IP; `o2-net` boots that disk.
The ring, the receive cluster FIFO, the filter and the link check are in [`crates/mace-eth`](../../crates/mace-eth) and run on the host;
the request answers are in [`crates/ndis-eth`](../../crates/ndis-eth); this crate is the NDIS glue.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/macenet/build.sh
```

Design: the MAC is on the MACE's internal bus, not PCI. Its registers are mapped with `NdisMMapIoSpace` (physical `0x1f280000`, the
HAL's pass-through for bus type 0) and read and written as doublewords with `ld` and `sd`; its interrupt is CRIME cause 3, which the HAL
reaches at bus level 3. The CRIME ID the byte-order rule reads is mapped with `MmMapIoSpace`: `NdisMMapIoSpace` claims the range
with the resource manager, and `crime.sys` already holds CRIME's base, so NDIS reported a memory conflict (event 5017) and the map
failed. `NdisMAllocateMapRegisters` is called once only to make NDIS create the DMA adapter that
`NdisMAllocateSharedMemory` needs; the transmit ring, the 16 receive clusters and the transmit buffers are one 136 KiB common
buffer aligned to 8 KiB, which the HAL hands out uncached. Send copies into a transmit buffer and completes at once; receive indicates
from the cluster with the whole frame as lookahead. The interrupt handler latches and acknowledges the event flags and switches the
receive and transmit interrupts off, which follow a condition and would fire again at once; `MiniportHandleInterrupt` does the work and
switches them on. The hang check polls the PHY for speed and duplex.

Needs: the adapter's registry key has `BusType` 0, which `oemsetup.inf` writes. A
`NetworkAddress` value is optional. The station address is the first that applies of: the `NetworkAddress` value (the user's
override, refused if malformed rather than replaced), the PROM's `eaddr` through `HalGetEnvironmentVariable`, and a 6-byte
device-specific block in the network controller's hardware-description node (`MultifunctionAdapter\n\NetworkController\0`, "Configuration Data"). With none the adapter does not start and says why on the debug port. Observed on QEMU's O2 (2026-12-11): the HAL returns `eaddr` when the guest runs under `-icount` (the HAL reads the DS2502 by bit-banging, which QEMU judges in virtual time, so a real-time run fails), and `NdisMQueryAdapterResources` fails with status `c00000bb` on the stand-alone stage (so the node is read from the registry instead). Whether the PROM route's node block reaches the driver that way is checked by `o2-net-node`; the ID chip itself is not read here. Descriptors are read and written as big-endian by byte
address, which is an approximation for a little-endian CPU (no source says how the O2 shows them to one).

Install: [`oemsetup.inf`](oemsetup.inf) is the script-form adapter INF the Network applet reads (Adapters, Add, Have Disk) and an unattended `[Network] InstallAdapters` names. It copies `macenet.sys`, makes the driver's and the adapter's services and writes `BusType` and `BusNumber` for `"IP32-Internal Bus"`, `BusType` 0; it never writes `NetworkAddress`. Checked on the host by `crates/ndis-eth/tests/oemsetup_inf.rs`; the unattended Setup of the O2 disk (`o2-setup`) ran it and the adapter came up.

Run: `tools/bootcheck/boot o2-net` (a Jazz-made install with TCP/IP, see the bootcheck README) pings both ways.
