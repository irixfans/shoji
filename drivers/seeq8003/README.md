# seeq8003

`seeq8003.sys`, an NDIS 3.0 Ethernet miniport for the Seeq 8003 behind the
Indy's HPC3 Ethernet DMA. The ring, interrupt and request logic is in
[`crates/seeq8003`](../../crates/seeq8003) (`enet`, `enet_info`, `enet_cfg`) over
[`crates/hpc3`](../../crates/hpc3) and
runs on the host; this crate is the NT glue: the entry points NDIS calls, the
register windows and the packet and buffer plumbing.

Build and check the image (kits unpacked in `$W/kits` by
`tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/seeq8003/build.sh
```

It ends with `tools/toolchain/check-ndis.py`: machine `0x166`, native subsystem, relocations,
no `.bss`, and imports from `ndis.sys`, `hal.dll` and `DbgPrint`, from a fixed
list of names.

Design: NDIS 3.0 characteristics (NT 4.0 takes them, and every NDIS call is an
export rather than a header macro). The HPC3 channels and the Seeq are mapped
with `NdisMMapIoSpace`; `NdisMAllocateMapRegisters` makes NDIS create the DMA
adapter (shared memory fails without it) and is freed on halt and on every
failed start; the 16-entry receive and transmit rings and their
buffers are one uncached `NdisMAllocateSharedMemory` block (the NT 4.0 headers
make `NdisMUpdateSharedMemory` an empty macro, so there is nothing to flush).
Transmit copies the packet into a ring buffer and completes it at once;
receive indicates from the ring buffer with the whole frame as lookahead and
hands the buffer back after the indication. The interrupt handler clears the
HPC3 interrupt with `clrint` and latches the cause; the work is in
`MiniportHandleInterrupt`. Station address: the `NetworkAddress` registry value (the user's
override, refused if malformed rather than replaced), else a 6-byte device-specific block in the
network node's resources, else the miniport does not start. It logs which applied, or why none
did, on the debug port (`DbgPrint`).

Scope: one adapter, no link-state detection (the media always reads
connected), multicast takes the Seeq's all-multicast mode and leaves the list
to NDIS, collision counters are per interrupt, not per frame. A buffer that is
not a mapped nonpaged MDL fails the send.

Run under NT on iris: `indy-net` and `indigo2-net` passed 2026-12-11, ten of ten echoes answered by iris's gateway.
`ip22/setup`, `setup-indigo2` and `setup-indigo2-express` install it from `$OEM$\NET\SEEQ8003` and bind it through `[Network]`
in `winnt.sif` (interface type and bus number 0, an address leased by DHCP). It needs the Windy HAL (interrupt level 0 vector
3 through `HalGetInterruptVector`, `HalAllocateCommonBuffer` giving uncached
memory on this machine, GIO_MISC bit 1 set with
`hpc3::set_descriptor_endian_little`), an ARC tree with a
`NetworkController` node (`Memory 0x1fbd4000/0x100`, `Memory 0x1fb94000/0x4000`,
`Interrupt 0/3`, the 6-byte station address from PROM NVRAM offset 250 as
device-specific data), and a setup image whose `TXTSETUP.SIF` and
`Services\seeq8003` entry install and bind the miniport. The by-value 64-bit arguments of `NdisMMapIoSpace` and `NdisMAllocateSharedMemory` worked (the rings ran). The echo test does not show that
`TransferData` is only called during the indication, or the MAC option bits (it sends and
receives whole frames through the lookahead). `NdisMQueryAdapterResources` returns no
list for this adapter on iris (observed 2026-12-11: every field came from the
defaults and the adapter refused to start for want of an address), so the driver
reads the node with `IoQueryDeviceDescription` for `NetworkController` and takes
from it what NDIS lacks. Nothing about a real Seeq 8003 or a real network is shown.

Install: [`oemsetup.inf`](oemsetup.inf) is the script-form adapter INF the Network applet reads (Adapters, Add, Have Disk) and an unattended `[Network] InstallAdapters` names. It copies `seeq8003.sys`, makes the driver's and the adapter's services and writes `BusType` and `BusNumber` for `"IP22-Internal Bus"`, `BusType` 0; it never writes `NetworkAddress`. Checked on the host by `crates/ndis-eth/tests/oemsetup_inf.rs`; the unattended Setup of `indy-net` and `indigo2-net` ran it from `$OEM$\NET\SEEQ8003`. Setup's Network applet (Add, Have Disk) route has not been run.
