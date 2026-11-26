# ohci

An OpenHCI 1.0a USB host controller driven by polling, implementing `usb::HostController`. The registers are reached
through `mmio::Block`; the HCCA, endpoint and transfer descriptors and the buffers live in one `Pool` the driver gets from
the HAL. It does the firmware hand-off (OwnershipChangeRequest when HcControl.IR is set), controller reset, the control
list (one ED, every control transfer as SETUP, data and status TDs), interrupt pipes on the periodic list (two-slot TD
ring each) and the root hub's power, reset and speed. Bulk, isochronous and interrupts are not implemented.

**Hardware.** The AT&T/Lucent 11c1:5802 two-port OpenHCI controller on the Origin 300 IO-8 (and, per QEMU's page, the
Fuel board), and any OpenHCI 1.0 controller. The part's own facts (reset values of HcFmInterval's largest packet field,
HcRhDescriptorA and B) are in the `chips` repository's `devices/lucent_ohci` (commit `08c8955d`); the IO-8's interrupt
wiring and DMA settings are not known (see the design's list of requests).

**Sources.** OpenHCI 1.0a (Library, `library/cache/io-chip/openhci-usb-host-controller-spec-1.0a.pdf`), the Lucent USS-312
advance data sheet rev. 5, and OpenBSD `ohci.c` for sequencing. For the bus: USB 2.0 7.1.7.5 (a root port resets for 50 ms, so
five 10 ms pulses) and 5.7 (every pipe is visited every frame). The root hub setup and power order follow what IRIX does to the
same part, from the `chips` page `platforms/ip35/usb-ohci.md` (software expectation): `HcRhDescriptorA` 0x900, B 0xffff0000, ports
off then on one at a time. IRIX's interrupt enable mask 0xc000001b is not used while the driver polls. QEMU's `lucent-ohci` is a
test bench, not a source.

**Build and test.** The tests run a software OpenHCI written from the specification (`src/sim.rs`) over `usb::sim`; it
refuses DMA outside the pool, misaligned or stale descriptors, a control list walked without ControlListFilled, wrong
toggles and a wrong speed bit.

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ohci
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Unsure.** Byte order assumes a little-endian CPU and a bridge in natural-lane mode: descriptors are plain `u32` words.
Never run on hardware. No interrupt mode, no hot-plug, one controller.

**Design.** [nt4-usb.md](../../docs/designs/nt4-usb.md).
