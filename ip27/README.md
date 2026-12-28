# origint

The NT 4.0 platform layer for the SGI Origin 200 and Origin 2000 (IP27 software platform,
R10000): a HAL and, later, the drivers NT needs. All Rust, `no_std`, built with the toolchain in
`tools/toolchain`.

| Crate | What |
|---|---|
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports |

Shared with the other ports: `crates/hal-common` (export list, IRQL tables, clock arithmetic and
the target-only helpers) and `crates/nt-bindings` (DDK structures, generated at build time). The
chips are crates of their own: `crates/mmio` (every device access through the KX window, CACHE
operation and coprocessor 0 access, as a trait with a hardware and a recording implementation),
`crates/hub`, `crates/bridge`, `crates/xbow` and `crates/ioc3` (register maps and the byte-order rule
for each), and `crates/ps2` for the scan-code table `ioc3kbd.sys` uses. The keyboard driver is `drivers/ioc3kbd`; `drivers/bochsvga` is the emulated-device display driver for QEMU's VGA card, not a product driver.

## Build and test

Unpack the kits once (`tools/toolchain/extract.sh`, see the top-level README), then, with `W` a
scratch directory and `NT_KITS` the mirror:

```sh
tools/toolchain/ctr $W sh /src/ip27/test.sh          # host unit tests
tools/toolchain/ctr $W sh /src/ip27/build.sh hal     # $W/out/hal/hal.dll
tools/toolchain/ctr $W python3 -I /src/tools/toolchain/check-hal.py /w/out/hal/hal.dll /w/nt4/MIPS /src/ip27/hal-debug-strings.txt
```

## What it covers

Device access through the KX window and wired TLB entry 4 (a 16 MiB page onto the Bridge small window; drivers get pointers into it),
Hub interrupt dispatch (IRQL 3 for every Bridge pin, IRQL 7 for the clock, Hub errors and IPIs),
the Count/Compare clock calibrated against the Hub real-time counter, R10000 cache sweeps over both
ways, coherent DMA with a bus-master adapter, PCI configuration data and slot resource assignment
through Bridge device windows, the calendar clock and the phase 0 sequence with its banner on the
IOC3 UART, and the boot variables (`HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` read and write the PROM's environment in the
Timekeeper NVRAM through `arcfw::env`, the code the ARC stage uses, except NT's boot paths, `OSLOADER` and the four with it, which the stage derives at each start and hands over in a RAM page, because IRIX boots from the PROM's fields of those names; the name `os_type` is one byte at offset `0x7c00` of that window, `irix` or `nt`, written with the table's checksum updated: [os-type](../docs/designs/os-type.md)). Every export not
built yet stops the machine with bug check `0x4f524947` ("ORIG") and its ordinal as parameter 1: the adapter-less DMA calls.
`HalReportResourceUsage` marks the AT disk ports claimed: the machine has no ISA bus, and stock `atdisk.sys`, which `setupldr` always loads,
would otherwise probe the ports through a failed translation and store through a NULL base.

The calendar clock is read at the model's byte lanes (address XOR 3, as the IOC3's UARTs) with the year counted from 1970
(the IP27 machines' OpenBSD base; the model's cell is 56 for 2026), through `m48t35::Lanes`; whether a real IOC3 does the same is unknown.
Setting the clock writes only its eight bytes: the leap-cycle marker IRIX keeps at NVRAM 0x3883 (value 1 or 2, never touched by the PROMs) is left alone because which year takes which value is unknown.
Not run: the cache-error vector (QEMU models no caches).
A PCI display needs a card: QEMU's `VGA` in option slot 5 (devarc feature `display5`). Stock
`vga.sys` probes the legacy VGA ports and never sets a mode here, and without a card its first port
read is a bus error; `drivers/bochsvga` is `bochsvga.sys`, an emulated-device miniport for the card's linear frame buffer under
stock `framebuf.dll`. `MmMapVideoDisplay` fills wired entry 3 itself, which is
why the HAL's entry is 4. `HalTranslateBusAddress` returns a pointer into that page with address space 1 for memory and port
addresses alike, which `scsiport`, `videoprt` and `ndis` use without calling `MmMapIoSpace`; the HAL patches no NT code
(`hal/src/wired.rs`, design 4.3). Our own drivers test the address space (`originkbd.sys`).

## Two processors

The `setup-mp*` answer sets install `NTKRNLMP.EXE` as the kernel (the `origin200-mp-setup` check); with `DEVARC_SMP=2` (QEMU `-smp 2`) the
second processor parks in devarc and `HalStartNextProcessor` starts it. Not run in a guest since the checks moved to Setup-made disks. The HAL gives it its own clock and IPI mask
once it idles (the kernel rebuilds its interrupt table after `HalInitializeProcessor`); each processor writes the wired entry
itself in `HalInitializeProcessor`.

## Guest run under devarc

Unattended Setup (`ip27/setup*`, run by the `*-setup` checks of `tools/bootcheck`) builds the ISP1040 disk with this HAL and
`ql10wnt.sys` as a boot-start driver, and `guest/run.sh` starts devarc (`ip27`, with feature
`bridge-le` for QEMU's Bridge little-endian mode) on QEMU's Origin 200 from a disk directory. The `[[driver]]` tables of the setup
directory install the display miniport (`bochsvga.sys`) and the input driver (`ioc3kbd.sys`); keys and mouse go in with
`DEVARC_INPUT="SECONDS:sendkey ctrl-alt-delete|..."`, and `QEMU_EXTRA="-device VGA,romfile=,addr=5"` with
devarc feature `display5` provides the card; the logon screen appears after about 200 s on the earlier hand-built disk. With a HAL built with
`FEATURES=trace,tick-log` the console shows the banner, the HAL's bus calls, a `tick` line per
clock interrupt and, with the display drivers removed (`novideo`), STOP `c0000143` for the missing
display driver after the kernel has booted from the SCSI disk.

On QEMU's one-node Origin 2000 (`DEVARC_MACHINE=origin2000-deskside,nodes=1`,
devarc feature `origin2000`) the same boot runs unchanged except for one platform word: the
BaseIO Bridge sits behind a Crossbow, and its DMA and interrupts must name the Hub's Crossbow
widget (9 here). devarc leaves the platform block's `hub_widget` at `0xff` and the HAL finds the
port from the Crossbow's link status (`crates/xbow`).

An XIO PCI carrier (the Origin 2000's PCI card cage, in XIO slot 2) is a second Bridge and PCI bus 1. The platform block's two optional
words, its widget and slot mask, switch it on: phase 0 holds it to the BaseIO Bridge's rules (default system mode, no device swapping
bytes), `HalGetBusData`, `HalTranslateBusAddress` and `HalAssignSlotResources` answer for bus 1 from its own device windows and BAR
packers, and the Crossbow's Hub search leaves its port out. It takes one more half-entry of wired TLB (the carrier's small window), and a
16 MiB BAR on it (a RAD4-KM's BAR2) another, so Wired is 6 (design 4.3 and 4.8). Its interrupt pins are not routed. The Origin 2000 boot
checks put a RAD4-KM in it and need devarc's `ip27` front-end, which finds the carrier; its RAM-disk mode does not.
A RAD4 or RAD4-KM's text console draws with the 8 by 15 font in the card's expansion ROM when the stage could enable the ROM (display node version 2), else with the font NT's loader leaves; the ROM layout is the held 1.3k ROM's, and whether the emulated card has a ROM BAR is not known.

Against an older QEMU Origin 200 branch that predates the Bridge little-endian change, build the
HAL with `FEATURES=spike-model` and devarc without `bridge-le`; stock miniports do not work there
(the model has no natural byte lanes). The host tests of `hal` assume the default model, so run
only `test-host.sh . -p bridge -p ioc3 --features bridge/spike-model,ioc3/spike-model` for it. The HAL stops with its own bug check if the
Bridge is still in big-endian system mode (Control bit 9): the stage before it must clear that bit.
