# hal2

HAL2, the audio chip of the Indy (IP24) and Indigo2 (IP22), and HPC3 peripheral-bus DMA channel 0 that feeds its codec A: chip and codec bring-up, the three sample clock generators, one looping playback ring and the buffer queue a wave driver feeds it. `drivers/hal2` wraps it as the NT 4.0 wave-out driver `hal2.sys`. Host-tested against a software HAL2 and PBUS channel. Playback only: the codec B input, the AES transmitter and receiver and the synth are not driven.

**Hardware.** HAL2 behind the first HPC3 (IP24 and IP22), "A2 revision 4.1.0" on Indy captures and "1.1.0" on Indigo2 captures; the register contract is chips `devices/hal2` (`8d628e88`, corrected in `acee8eb5`). Run only against an emulated Indy.

**Established** (HPC3 specification rev 1.4 and the shipped IRIX and PROM start-up as chips records them): the indirect register protocol (four data words, the address write starts the access, the busy bit in `isr`), the reset and unreset writes, the generator formula `rate = master * increment / modulus` with the high word `(increment - modulus - 1) & 0xffff`, the two 48000 and 44100 Hz masters, the PBUS descriptor format and control word, interrupt-on-descriptor and its clearing by a read of the channel's control register, the `cfgpio` words of the control and volume windows.

**Software expectation** (NetBSD `sys/arch/sgimips/hpc/haltwo.c`, BSD licence, Copyright (c) 2003 Ilpo Ruotsalainen, its start and stop order adapted here; Linux `sound/mips/hal2.c`, facts only): the channel start order (stop the channel, close the codec port, descriptors, drive bit, descriptor pointer and control word, open the port), generator 1 and PBUS channel 0 for the DAC, the output unmute (`dac_c2` zero), and a looping descriptor ring with an interrupt per block.

**Unknown, and how the code is arranged around each.**
- *How a sample sits in the ring.* Two layouts, one `cfgdma` word each. `Layout::Words` is a 32-bit word per sample with the 16 bits at 23:8 and `cfgdma` `0x08248844` (a 16-bit device: the HPC3 specification, the shipped driver and the PROM write this word; the word layout itself is only what iris's model reads). `Layout::Packed` is Linux's and NetBSD's interleaved 16-bit samples with `0x08208844` (an 8-bit device, which both drivers run on real Indys). Nothing held says which one the chip needs for which word. The driver builds `Words`; `HAL2_FEATURES=packed` builds the other. Only `Words` has been seen to play correctly, and only on iris.
- *Byte order from a little-endian CPU.* The channel's own little-endian bit is set (as every other HPC3 channel is for this CPU) and HAL2's `dma_end` stays clear. NetBSD uses `dma_end` for little-endian samples instead, and no program has run HAL2 from a little-endian CPU. The two ought to be the same swap for halfwords and are not tried against each other: iris models only the channel bit.
- *The volume registers' scale.* Nothing held gives the range of the 8-bit registers (NetBSD starts them at 0 and calls that quiet). The driver leaves both at `0xff` and applies the volume to each sample as it writes the ring, `(high word + 1) / 65536` of its value, so the effect of a volume change is known and shows in what the codec reads. The hardware registers are not used.
- *Reset values, the converter parts, what the codec does with a rate that is not a whole ratio of a master.* The driver refuses rates the generator cannot make exactly.

**Tests** run against a model built from the chips pages, so they show that the driver keeps to that protocol, not that the chip does.

**Build and test.** `tools/build -w DIR check` runs the host tests; alone: `tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p hal2`.

**Design and notes.** [Audio design](../../docs/designs/audio.md#5-hal2-the-indy-and-indigo2). Driver: [hal2](../../drivers/hal2/README.md).
