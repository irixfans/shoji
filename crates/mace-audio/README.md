# mace-audio

The O2's MACE audio interface and the Analog Devices AD1843 codec on its serial link: codec bring-up, one playback ring and the buffer queue a wave driver feeds it. `drivers/maceaud` wraps it as the NT 4.0 wave-out driver `maceaud.sys`. Host-tested against a software MACE audio block and codec.

**Hardware.** MACE audio at `0x1f300000` (64-bit registers, ISA block with the ring base and interrupt status 64 KiB above it) and one AD1843, revision 1 in public O2 boot reports. Playback uses channel 1 (block offset `0x40`, ring ID 1). Playback 2 is not driven.

**Capture.** Channel 0 (block offset `0x20`, ring ID 0, the first 4 KiB of the ring block), with the codec's ADC format fields (register 26 bits 3:0) set to signed 16-bit, the input rate on clock generator 1 (register 17) and the threshold interrupt at half full (MACE ISA status bit 2, vector level 32 + 2). The chip owns the write pointer and software the read pointer, each in 32-byte blocks of four frames; a sample is taken from bits 23:8 of each word, the left word in the high half of the item, as the playback ring puts it (established for playback: the MACE specification; for capture, software expectation: Linux `sgio2audio.c` takes capture and playback samples from the same shifts, OpenBSD copies the ring raw). Which codec input the O2's connectors use is unknown, so the source select is left at its reset value (line).

**Established** (MACE specification rev 2.0 pp. 61 to 66, AD1843 data sheet rev 0, read through chips `devices/mace_audio` and `devices/ad1843` at `92a0517`): the register layout, the codec command word, the 4 KiB ring of 128 blocks of 32 bytes with one block never used, the sample word (16 bits at bits 23:8 of each 32-bit half, sign extended above, tag byte ignored), the codec's start-up order and rate and format registers.

**Software expectation** (OpenBSD `mavb.c`, BSD licence, adapted with attribution): the order and delays of codec bring-up, polling for PDNO after PDNI instead of the data sheet's fixed 470 ms, the Hz value written to the sample-rate register, DAC1 on clock generator 2, and a threshold interrupt that fires when the ring falls to the level (not when it rises to it).

**Unsure.**
- Ring words are written big-endian by byte address (`crime::rule` pattern, as `mace-eth`). No source says how an O2 with a little-endian CPU shows ring memory to the chip (approximation).
- Which of the AD1843's outputs the O2's connectors use: the driver unmutes DAC1, the headphone and the mono outputs together, as OpenBSD does (unknown).
- Whether a real AD1843 needs longer than the data sheet's power-up (a NetBSD report of an R12000 O2 prints a power-up failure).
- The tests run against a model built from the specification, so they show the driver keeps to that protocol, not that the chip does.

**Sources.** The documents above, chips `devices/mace_audio` and `devices/ad1843`, OpenBSD `sys/arch/sgi/dev/mavb.c` and `mavbreg.h` (Copyright (c) 2005 Mark Kettenis, ISC licence).

**Build and test.** `tools/build -w DIR check` runs the host tests; alone: `tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p mace-audio`.

**Design and notes.** [Audio design](../../docs/designs/audio.md). Driver: [maceaud](../../drivers/maceaud/README.md).
