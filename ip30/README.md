# ip30

The NT 4.0 platform layer for the SGI Octane and Octane2 (IP30 software platform, R10000 and R12000), the
Octane port of [the design](../docs/designs/octane-nt-platform.md). It runs on QEMU's `octane` and `octane2`
with the emulator-only `x-heart-bank-wrap` and the CPU byte-order restart (QEMU commit `e5dd758b28e`) and nowhere else:
no real Octane has RAM at physical 0 or runs little-endian. All Rust, `no_std`, built with the toolchain in
`tools/toolchain`.

| Crate | What |
|---|---|
| `hal` | `hal.dll`: logic modules generic over the backend, and the 69 exports |

The chips are crates of their own: `crates/heart` (register map, interrupt vectors, bank descriptors),
`crates/bridge` (built with its `octane-map` feature: widget windows start at `0x10000000`), `crates/ioc3`,
`crates/ds1687` (the calendar clock) and `crates/mmio` (built with `uncached-xkphys`: the Octane's device
accesses go through plain uncached xkphys, `0x9000...`, not the Origins' `0x9200...`). The firmware stage is
devarc with its `ip30` feature.

This HAL began as a copy of `ip27/hal`, the Origin 200's, with the Hub and the wired TLB entry taken out: every Octane device sits inside KSEG1, so a device pointer is `0xa0000000 | physical`.

## Setup

Six answer sets for unattended NT 4.0 Setup, in the shape of `ip35/setup-*`. Each installs the HAL as `OCTANT.DLL` under an OEM computer id
(`SGI_IP30`, or `SGI_IP30_MP` in `setup-vga-mp` and `setup-vga-mp-octane2`, whose `_mp` ending makes Setup install the multiprocessor kernel), `ioc3kbd` under its own name for the nodes the stage
names `SGI-IOC3-KEYB` and `SGI-IOC3M`, the IOC3 Ethernet from `$OEM$\NET` (no station address: the driver reads the IOC3's one-wire part), `ioc3ser` for port B
and `rad1` through the drivers' own INFs run from `cmdlines.txt`. The OEM disk is "SGI Windows NT Drivers" with the one tag file `octant.tag`.

| Directory | Machine and display | Checks |
|---|---|---|
| `setup` | the Octane under its IMPACT SI board (`mgras`, 1280 x 1024 x 32); the stage names the head `SGI-MGRAS` | `octane-setup` |
| `setup-octane2` | the Octane2 ("SGI Octane2 (IP30)") under its V12 (`odsy`, with `odsygl.dll` as its OpenGL driver); `SGI-ODSY` | `octane2-setup` |
| `setup-vga` | the Octane with QEMU's VGA card in Bridge slot 5 (a fixture no Octane has), which the stage names `S3` so text mode uses stock `vga.sys`; the installed system draws with the CD's `framebuf.dll` over `bochsvga.sys`, an emulated-device driver under its own name | `octane-vga-setup` |
| `setup-vga-octane2` | `setup-vga` under the product name "SGI Octane2 (IP30)" and nothing else different | `octane2-vga-setup` |
| `setup-vga-mp` | the Octane fixture on two processors, computer id `SGI_IP30_MP` | `octane-vga-mp-setup` |
| `setup-vga-mp-octane2` | `setup-vga-mp` under the product name "SGI Octane2 (IP30) Multiprocessor" and nothing else different | `octane2-vga-mp-setup` |

`octane-vga-setup` has run `setup-vga` to the desktop on QEMU `cf00f64c5de` (2026-12-11): text mode, GUI mode and the first boot of the installed system, with ioc3net bound at 198.51.100.2 and ioc3ser claiming port B. `octane2-vga-setup` ran `setup-vga-octane2` and `octane-vga-mp-setup` ran `setup-vga-mp` the same way. `setup` (IMPACT) and `setup-octane2` (V12) stop in text mode with `(0x5, 0xc0000002)` (the status page has the detail). The answer files give the guest an address with no zero octet because NT's TCP/IP setup rejects one ("The IPAddress key has an invalid IP address"). The Octane2 has the one HAL and its own product name in `setup-octane2` and `setup-vga-octane2`.
`tools/bootcheck/boot` maps each desktop, network and serial check to the Setup check made under its display. The stage names the keyboard and pointer peripherals `SGI-IOC3-KEYB` and `SGI-IOC3M` (our identifiers, not retail names) and they stay as they are: the CD's own `TXTSETUP.SIF` maps its keyboard and pointer drivers by those names, so text mode needs them.

## Build and test

```sh
tools/toolchain/ctr $W sh /src/ip30/test.sh          # host unit tests
tools/toolchain/ctr $W sh /src/ip30/build.sh hal     # $W/out/hal/hal.dll
(cd ip30/setup && python3 -m unittest test_setup)    # the five answer sets
(cd devarc && python3 -m unittest test_ip30_pciassign) # the stage's PCI placement (and test_ip30_*)
```

## What it covers

Phase 0 of `HalInitSystem` over the onboard Bridge (widget 15), HEART's counter as the calibration reference for
Count/Compare, interrupt dispatch from HEART's level 0 (a Bridge pin raises HEART vector `8 + pin`), coherent
DMA through the Bridge's direct map, PCI configuration and resource assignment through the Bridge's device
windows (a 2 to 16 MiB memory BAR, QEMU's VGA frame buffer, moves to PCI `0x30000000` and a wired TLB entry maps its page in the widget's 2 GiB window, `bigbar.rs`: the window map is QEMU's, a software expectation, and that HEART decodes it this way is inferred, not run), the IOC3's UART as console and its DS1687 as the calendar clock and as the store of the other PROM variables (`bootvars.rs`, layout revision 7 with the PROM's checksum). The PCI module and a one-slot PCI adapter as PCI buses 1 and 2: their own Bridge, windows and interrupt vectors (0 to 7, below the onboard Bridge's 8 to 15), a card's INTA and INTC at the Bridge input of its device and INTB and INTD at the input with bit 2 flipped (the IRIX kernel's rule, a software expectation). The stage judges an empty widget by a bus error or by HEART's widget error (CAUSE bit 16, WID_ERR_TYPE bit 3) and the HAL clears what a probe left. A VPro board's interrupt is a HEART level 0 vector the stage allocates (3 to 7 first from HEART revision 3, below the pins' vectors) and writes in a version 2 display node; the HAL serves it for an Internal interface and clears HEART's pending bit before the driver's routine (software expectation, no guest has run it). A second processor: the stage parks it
on its restart block, `HalStartNextProcessor` releases it, and HEART's per-processor masks carry the IPIs (bit 46 + n). Each processor also arms its debugger-stop (42 + n, level 2) and bus-error (59 + n, level 4) bits as IRIX does (established); that both processors take them is a software expectation. A debugger stop is cleared and otherwise ignored, because NT stops a processor with an IPI. The stage's guarded probes can leave a bus error latched, so the HAL clears each processor's own bits before it arms them.
Two processors: `octane-vga-mp-setup` and `octane-mp-desktop` reached the desktop on `NTKRNLMP` on 2026-12-11 (the check file was edited after that pass, so it is not re-run). An earlier run stopped with STOP 0xA, which the Origin HALs show rarely; no HAL cause was found. `octane2-vga-mp-setup` and `octane2-mp-desktop` did the same on two R12000s (`2 System Processors [255 MB Memory]`) on 2026-12-18. NT writes FrameMask only on an R10000, so the HAL writes it on each further processor (`init::secondary`); before that the second processor took a bus error on its first kernel-stack store.

## What it does not cover yet

- Restart: the HAL sets HEART's software-reset bit (MODE bit 22) as the stock PROM does (software expectation) and QEMU's model resets the machine on it (qemu `eac1c112745`; bit 23 resets it too, `8b351c25dc7`). What a real reset restarts, and whether IRIX's reboot uses the bit, are unknown. Not run. `HalReturnToFirmware` restarts for Restart, Reboot and InteractiveMode and halts (the shutdown line, then Status 0) for the rest.
- First-boot protection of the serial ports: the stage lists both IOC3 UARTs as serial nodes at BAR0-relative addresses (A the console, B the one `ioc3ser` takes), and the HAL reports both ranges and stores port A in `KdComPortInUse` when the kernel debugger initialises it. Observed 2026-12-11: stock `Serial` asks `HalTranslateBusAddress` for those nodes as the Internal bus in memory space, which our translate used to answer with the address itself, so it mapped bus address 0x10020178 as physical memory and took STOP 0x2E on its first register read. The HAL now refuses that memory-space translation for both ports (`serial.rs`); `IoReportResourceUsage` translates the same range in port space for a claim and needs the answer, so that stays. With that, Setup finishes and `ioc3ser` claims port B and passes its loopback at 9600 and 115200. Whether the HAL's reported ranges keep `Serial` off the ports is still untested, because the refusal comes first (design probe P).
- HEART's other interrupt levels and the timer on IP5.
- A boot disk or a display on the PCI module or the adapter: the stage finds their Bridges and cards but sets nothing
  up on them (the ISP1040 boot disk and the display fixture are the onboard Bridge's, the fixture being QEMU's VGA card
  in its slot 5, which no Octane has). The stage lays the BARs of a card behind the module's or the adapter's Bridge out by the PROM's rule (`crates/pciprom`, from chips `prom-pci-assignment.md`: 2 MiB granules for slots 0 and 1, 1 MiB for the rest, 0x4000 minimum, stop at the first BAR that sizes to zero, the IOC3 special case), so NT finds them where the PROM puts them; whether the HAL's own resource assignment keeps those placements is not run. The module is PCI bus 1 (widget 13, slots 1 to 3 as devices 1 to 3, inferred) and
  a one-slot adapter (widgets 9 to 12, device 1) the next bus; whether devices 0 and 4 to 7 answer is unknown, so a card
  there is refused. At most two expansions. Host-tested only: no guest has run a card behind either.
- Boot variables in the flash PDS (`OSLoader`, `OSLoadFilename`, `OSLoadPartition`, `OSLoadOptions`, `SystemPartition`, `fastfan`): `pds.rs` follows the PROM's sequence (status read, block erase, word program, restore to array mode) on the last 64 KiB block of the 1 MiB boot flash, with the Bridge's flash write enable and a compacting rewrite when the block fills. A part whose identity read does not answer as an Intel-style device is refused, so a run with `-bios` (a ROM) cannot write: `DEVARC_IP30_PFLASH` gives a run a flash node of its own, and Setup runs set it. The sequence is the one chips `platforms/ip30/prom-environment.md` describes and has run only against a simulated part. `dbaud` takes the PROM's eight rates and replaces any other number with 9600 (the PROM's rule, read in its listing); `os_type` is refused. `eaddr` is read-only and comes from the IOC3's one-wire bus: Search ROM finds the Ethernet part among the three responders (the front plane and the power supply answer too), Match ROM addresses it, Read Memory reads the page, and the CRC-8 and the page's CRC-16 are checked, two tries; a part that does not answer gives an I/O error.
- On a blank machine the little-endian PROM (`ip30/prom`, `src/nvram.rs`) reinitialises a DS1687 store that fails the revision 7 check, as the stock PROM does: the defaults of the chips page's worked example, checksum last, and the message `NVRAM checksum is incorrect: reinitializing.`. Not modelled: the stray bytes after each default's NUL (they are NUL here), the tolerance for a crash in a CPU-mask update, and the conversion of layouts 2 to 6 (they are reinitialised). The bench stage (`OCTANE_STAGE=1`) still writes an empty store itself.
- `SystemPartition` for Setup is still a bench aid: Setup runs seed it in the flash PDS through `DEVARC_IP30_PDS` (`devarc/run-qemu.py`), which stands for an earlier `arcinst` or `setenv`. Without it Setup stopped at "No valid system partitions". Whether the stock PROM sets it from the disk (the O2's does, from the SGI volume header) or leaves it to `arcinst` is unknown, and so is the PROM's own PDS header write (the header's timestamp and the flash byte lanes), so the PROM does neither.
- No guest has run the graphics boards (IMPACT, VPro) from a Setup-made disk. `octane-net`, `octane-serial`, `octane-logon`, `octane-audio-install` and `octane-audio` passed live on 2026-12-11 and 12 on the disk `octane-vga-setup` made (`octane-audio` before it was changed to boot that disk; the disk it used is not recorded); the host's ten 1400-byte pings were answered 10 of 10 after the IOC3 transmit ring-size fix. Details: [Octane status](../docs/status/ip30-octane.md).
- HEART's timer, NMI and SYNC interrupt roles, the PROM tree strings for memory and CPU, device numbers beyond 1 to 3 on the module's Bridge, the module Bridge's revision, what silicon latches for a read of an empty widget and whether the VPro sends a clear packet are unknown, and the HAL refuses or leaves them alone rather than guess.
