# qlogic-isp

The QLogic ISP12160 (dual-channel Ultra3 SCSI, PCI `1077:1216`) seen from the host: reset, microcode download, the mailbox
protocol, the request and response rings and the SCSI command entries, over a `Hw` trait that gives 16-bit register
access and a stall. `Isp::start` brings both buses up (initiator 7, asynchronous until negotiated; no bus reset), `submit`
queues a command (a marker first on a bus that needs one, continuation entries past four segments), `interrupt` collects
completions and async bus resets, and `run` polls one command to its end for callers without interrupts.

**Hardware.** The ISP12160 on the Origin 300 IO-8, the Fuel's system board and the Origin 350 IO9, PCI revision 6 on
the IO9 captures. Parts that differ from the ISP1040 (the stage's `devarc/src/isp.rs` serves that one): two buses
(target byte bit 7 and mailbox 2 name the bus), Ultra3, microcode loaded by the host at word `0x1000` and started with command `0x02`, 16
targets per bus, DMA burst bits in a banked register window, 64-byte queue entries, no init-control block.

**Sources.** `devices/isp12160` in the chips repository at `5577ffe4` (register map, mailbox list, entry layouts); OpenBSD
`qlw.c`, `qlwreg.h` and `qlw_pci.c` (`50f3b2c16c5b`, ISC licence): the initialisation order, the 32-bit queue entry forms and
the word-by-word RAM load are adapted from them. Linux `qla1280` was read for facts only. The ISP12160A data sheet gives the
bus width and channel count. QEMU's `qlogic-isp` is a test bench, not a source.

**Firmware.** `firmware/isp12160.bin` is QLogic's 10.04.41 image (14,025 words, little-endian) as distributed in
OpenBSD's `asm_12160.h`; `firmware/LICENSE` carries QLogic's notice, which the licence requires with any binary
redistribution. It is a later build than the 10.04 image in SGI's IRIX object, which is not used. That it runs on silicon is
expected, not observed.

**Unsure.** No register reset value is known. The SET PCI CONTROL (`0x37`) and SET SYSTEM PARAMETER (`0x45`) commands IRIX
sends are not sent here; the chip is configured with the BSDs' command set. Which channel serves the internal disks is unknown.
Never run on hardware.

**Build and test.**

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p qlogic-isp
```

The tests run a chip written from the protocol (`src/tests.rs`): it keeps RISC RAM, checks the image's sum, and answers a
doorbell with a status entry.

**Consumers.** `drivers/ql12160` (`ql12160.sys`) and the NT ARC stage's Fuel build (`devarc/src/isp12160.rs`).
**Design.** [ip35-nt-platform.md](../../docs/designs/ip35-nt-platform.md) section 5.1.
