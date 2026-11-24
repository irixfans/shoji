# origint

The NT 4.0 platform layer for the SGI Origin 200 and Origin 2000 (IP27 software platform,
R10000): a HAL and, later, the drivers NT needs. All Rust, `no_std`, built with the toolchain in
`tools/toolchain`.

| Crate | What |
|---|---|
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports |
| `video` | `originfb.sys`, the display miniport for QEMU's `VGA` card |
| `kbd` | `originkbd.sys`, the keyboard and mouse port driver for the IOC3's PS/2 block (installed as `i8042prt.sys`) |

Shared with the other ports: `crates/hal-common` (export list, IRQL tables, clock arithmetic and
the target-only helpers) and `crates/nt-bindings` (DDK structures, generated at build time). The
chips are crates of their own: `crates/mmio` (every device access through the KX window, CACHE
operation and coprocessor 0 access, as a trait with a hardware and a recording implementation),
`crates/hub`, `crates/bridge`, `crates/xbow` and `crates/ioc3` (register maps and the byte-order rule
for each), and `crates/ps2` for the scan-code table `originkbd.sys` uses.

## Build and test

Unpack the kits once (`tools/toolchain/extract.sh`, see the top-level README), then, with `W` a
scratch directory and `NT_KITS` the mirror:

```sh
tools/toolchain/ctr $W sh /src/origint/test.sh          # host unit tests
tools/toolchain/ctr $W sh /src/origint/build.sh hal     # $W/out/hal/hal.dll
tools/toolchain/ctr $W python3 -I /src/tools/toolchain/check-hal.py /w/out/hal/hal.dll /w/nt4/MIPS
```

## What it covers

Device access through the KX window and wired TLB entry 4 (port-I/O pointers for stock miniports),
Hub interrupt dispatch (IRQL 3 for every Bridge pin, IRQL 7 for the clock, Hub errors and IPIs),
the Count/Compare clock calibrated against the Hub real-time counter, R10000 cache sweeps over both
ways, coherent DMA with a bus-master adapter, PCI configuration data and slot resource assignment
through Bridge device windows, the calendar clock and the phase 0 sequence with its banner on the
IOC3 UART. Every export not built yet stops the machine with bug check `0x4f524947` ("ORIG") and
its ordinal as parameter 1: the adapter-less DMA calls, environment variables (the PROM's checksum
rule is unread).

Not run: the cache-error vector (QEMU models no caches), the calendar clock on the model.
A PCI display needs a card: QEMU's `VGA` in option slot 5 (devarc feature `display5`). Stock
`vga.sys` probes the legacy VGA ports and never sets a mode here, and without a card its first port
read is a bus error; `video/` is `originfb.sys`, a miniport for the card's linear frame buffer under
stock `framebuf.dll` (`video/build.sh`). `MmMapVideoDisplay` fills wired entry 3 itself, which is
why the port pair is in entry 4. Device memory (a frame buffer, a register BAR) is reached through
the refill extension, `hal/src/refill.rs`: `HalTranslateBusAddress` marks such a page with physical
address bit 35, and the kernel's refills and its large-entry routine give a marked page the I/O
attribute. Each patch is checked against the words of NTOSKRNL.EXE build 1381 and skipped, with a
console line, if they differ.

## Two processors

`KERNEL_MP=1` in `guest/bigdisk.sh` installs `NTKRNLMP.EXE` as the kernel; with `DEVARC_SMP=2` (QEMU `-smp 2`) the
second processor parks in devarc and `HalStartNextProcessor` starts it. The HAL gives it its own clock and IPI mask
once it idles (the kernel rebuilds its interrupt table after `HalInitializeProcessor`), and a change to the wired port
pair on one processor is sent to the other as an IPI.

## Guest run under devarc

`guest/bigdisk.sh` builds an ISP1040 disk from an installed NT 4.0 MIPS disk, the CD and this HAL
with `ql10wnt.sys` as a boot-start driver, and `guest/run.sh` starts devarc (`ip27`, with feature
`bridge-le` for QEMU's Bridge little-endian mode) on QEMU's Origin 200. `DISPLAY_SYS=originfb.sys`
installs the display miniport, `KBD_SYS=originkbd.sys` the input driver (`kbd/build.sh`; keys and mouse go in with
`DEVARC_INPUT="SECONDS:sendkey ctrl-alt-delete|..."`), and `QEMU_EXTRA="-device VGA,romfile=,addr=5,vgamem_mb=1"` with
devarc feature `display5` provides the card; the logon screen appears after about 200 s. With a HAL built with
`FEATURES=trace,tick-log` the console shows the banner, the HAL's bus calls, a `tick` line per
clock interrupt and, with the display drivers removed (`novideo`), STOP `c0000143` for the missing
display driver after the kernel has booted from the SCSI disk.

On QEMU's one-node Origin 2000 (`DEVARC_MACHINE=origin2000,topology=origin2000-deskside,nodes=1`,
devarc feature `origin2000`) the same boot runs unchanged except for one platform word: the
BaseIO Bridge sits behind a Crossbow, and its DMA and interrupts must name the Hub's Crossbow
widget (9 here). devarc leaves the platform block's `hub_widget` at `0xff` and the HAL finds the
port from the Crossbow's link status (`crates/xbow`).

Against an older QEMU Origin 200 branch that predates the Bridge little-endian change, build the
HAL with `FEATURES=spike-model` and devarc without `bridge-le`; stock miniports do not work there
(the model has no natural byte lanes). The host tests of `hal` assume the default model, so run
only `test-host.sh . -p bridge -p ioc3 --features bridge/spike-model,ioc3/spike-model` for it. The HAL stops with its own bug check if the
Bridge is still in big-endian system mode (Control bit 9): the stage before it must clear that bit.
