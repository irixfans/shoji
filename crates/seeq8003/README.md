# seeq8003

The Seeq 8003 (80C03 in this code) Ethernet controller behind the Indy's HPC3 Ethernet DMA. `lib.rs` has the
chip's registers and bits, and bank select. `enet` is the NIC logic: 16-slot transmit and receive rings in shared
memory, the interrupt path, and the filter and counters that `ndis-eth` provides. `enet_cfg` parses the adapter's
resource list: the interrupt, the memory range and a device-specific block that carries the station address.

The ring protocol follows Linux `sgiseeq`, a software expectation. The register bank select and control register
also come from `sgiseeq`.

**Hardware.** Seeq 8003 (80C03) on the Indy (IP24). Unsure: which package revision the code was written against.

**Consumer.** `drivers/seeq8003`, which builds `seeq8003.sys`, an NDIS 3.0 miniport. The driver is not yet run
under NT.

**Sources.** The Seeq 8003 data sheet, pages 1-5 to 1-7, cited in the code. Unsure: the design's source list says
the data sheet was not read, because its text layer is unreadable. The notebook for 2026-11-23 records 17 page
scans, but the note does not say which copy the page citations came from.

Chips reading repository: the commit the windy design pins (`07d75a13`). The pages were not re-read for this README.

**Build and test.** The crate's own tests (`station_tests.rs`) cover the station address order, the registry
value before the node's block. The rest of its code runs under the host tests of `ip22hw`
(`tests_enet.rs` and `tests_enet_cfg.rs`):

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ip22hw
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windy-nt-platform.md](../../docs/designs/windy-nt-platform.md) (section 5.2).
The Seeq 8003 entries under "Early attempts" in [windy.md](../../docs/notebooks/windy.md) (2026-11-23) cover the miniport's work.
