# Audio for NT 4.0 on SGI MIPS machines

Status: the O2 driver is written (2026-11-27): [`mace-audio`](../../crates/mace-audio/README.md) and [`maceaud.sys`](../../drivers/maceaud/README.md), with
the `o2-audio` boot check ([windo2 notebook](../notebooks/windo2.md)). The rest of this page is design: the other chips have nothing built. The stock NT 4.0 MIPS
sound path was read from the media ([research note](../research/nt4-mips-sound-path.md)), which settles section 3 below as observed.

This page names every SGI audio part on the machines we target or plan, says what we hold on each, and orders the work. It
settles no chip behaviour. Ratings follow the other designs: established (a published specification or an identified
measurement says so), observed (a shipped binary, capture or published boot report shows it), software expectation (a public
driver or shipped software assumes it), inferred, approximation and unknown.

Sources follow [ruling 24](../decisions/D-0016-driver-sources-ruling-24.md): our reverse-engineering repositories first, then
BSD drivers (adaptable with attribution), Linux for facts only, vendor datasheets. QEMU and iris are test benches. A fact graded
only from a model run does not count, and no register below is taken from a model. I opened no IRIX source, leaked Windows source
or Windows Research Kernel for this page. Library searches used public roots only. The chips pages rest on shipped binaries and, for
the Indigo's HAL1 alone, on the public 6.5.7 diagnostics, graded as such there. Versions read are in the
[last section](#10-versions-read).

## 1. The answer

| Order | Chip | Machines | Why here |
|---|---|---|---|
| 1 | MACE audio interface and AD1843 codec | O2 | The MACE specification and the AD1843 data sheet are both held. QEMU models both with qtests and a host audio path. OpenBSD's driver is BSD-licensed. The HAL already reserves the interrupt vectors |
| 2 | HAL2 (inventory name "A2") | Indy, Indigo2 | Two public drivers (NetBSD's is BSD). The HPC3 side is in a held specification. No HAL2 specification is held and iris is the only model, so its capture path needs a small iris change first |
| 3 | RAD1 | Octane and Octane2 (board 12), Origin 2000 and Onyx2 MediaIO (board 7), the PCI Digital Audio Board (board 13) | One driver, three board variants. QEMU models all three. The evidence is thin: IRIX binaries read by chips, plus a Linux driver that was posted and never merged. The Octane is emulator-only for NT |
| 4 | ICE1724 on the DM8 board | Tezro, Origin 350, Onyx 350, Fuel (option) | A standard PCI chip with a vendor data sheet, but no model anywhere and the PIC machines are not built |
| later | Indigo's DSP56001 and HAL1 gate array | Indigo | Needs a DSP program of our own and an HPC1 DMA path. No model |
| not planned | Creative EMU10K2, USB audio, Sonic HDSP card | IP35 options, Octane option | No register contract, no NT 4.0 USB audio class, or not SGI audio |

Orders 2 and 3 swap if the iris capture hook is not available when the O2 driver lands. Section 9 gives the rule.

## 2. What the chips are and where they sit

| Chip | Machines | Attachment | Evidence it is there |
|---|---|---|---|
| MACE audio interface, one AD1843 | O2 | MACE peripheral block at physical `0x1f300000`, 64-bit registers. The codec is on a serial TDM link to MACE | Established (MACE specification pp. 61 to 66). Observed: OpenBSD's report of an O2 prints the device at MACE offset `0x300000` with "AD1843 rev 1" and interrupt 6 and NetBSD's finds it at the same offset. 13 of 13 O2 `hinv` captures show "A3" |
| HAL2 | Indy (IP24), Indigo2 (IP22) | HPC3 peripheral bus (PBUS) DMA channels, with a register window in the HPC3 PBUS device space. Interrupt on INT3 local 1, bit 4 | Observed: "A2 revision 4.1.0" on 14 of 16 Indy captures and "1.1.0" on 10 of 11 Indigo2 captures. Software expectation for the wiring (NetBSD `hpc.c`, Linux `hal2.c`) |
| RAD1 (PCI `10a9:0005`) | Octane and Octane2: onboard, Bridge device 3, PCI revision `0xc0` (board 12). Origin 2000 and Onyx2: the MediaIO daughtercard on the BaseIO-G, Bridge device 7 (board 7). PCI Digital Audio Board in a PCI slot (board 13): seen on O2, Origin 2000, Tezro, Origin 350, Onyx 350, Onyx4 | PCI memory BAR0 of 8 KiB, plain 32-bit accesses, bus-master DMA through the Bridge | Observed: OpenBSD and Linux boot reports of an Octane, `hinv` captures (24 of 29 Octane, 18 of 22 Onyx2 and 4 of 5 Origin 2000 captures), board guide 007-3502-003. Not seen on a Fuel in 36 captures. The Origin 200 has no MediaIO |
| ICE1724 (VIA/IC Ensemble Envy24HT, PCI `1412:1724`) on the DM8 board, two AKM DACs | Option on Origin 350, Onyx 350, Onyx4, Tezro rackmount (SGI statement). User report on a Fuel. Likely the Tezro tower's onboard audio | PCI behind the PIC's XBridge. On the Tezro tower, behind a TI PCI-to-PCI bridge | Established: SGI's DM8 note 007-4077-001. Inferred: the onboard Tezro placement (listing order in captures) |
| HAL1 gate array and a DSP56001 | Indigo (IP12 and IP20) | HPC1: a DSP interface block, DSP SRAM window, and the gate array driven from the DSP | Observed: PROM loads a DSP program for the chime. The converters' parts are unknown |

Parts that came up and are not on the list:

- **EMU10K2.** A Creative Audigy card with FireWire and game port, seen in 14 captures on Fuel, Tezro, Origin 300, Origin 350
  and Onyx 350. No SGI document names it and chips holds a stub with no register meanings.
- **USB audio.** The Fuel's USB converter and the IP35 class driver. NT 4.0 has no USB stack and ours
  ([nt4-usb](nt4-usb.md)) stops at HID boot devices.
- **Sonic HDSP.** A third-party PCI audio processor sold for the Octane (QEMU `sonic-hdsp.rst`). It brings its own
  firmware and DSPs and is not the Octane's audio.
- **VICE.** The O2's video compression engine, not audio.
- **Jazz sound.** `mipssnd.sys` on the NT 4.0 MIPS CD drives the Magnum's sound hardware. It is no SGI part, and its use here is as a
  worked example of a shipped MIPS sound driver (section 3).

The Fuel has no onboard audio (hardware guide 007-4480-001 p. 28, established). The Origin 300 shows none either (one of its 10 captures lists an EMU card).

## 3. The NT 4.0 side, common to every chip

NT 4.0 has no WDM, so audio is a kernel-mode driver plus the multimedia DLLs. This section is software expectation, written from
memory of the NT 4.0 DDK and not re-read for this page. The [research note](../research/nt4-mips-sound-path.md) read the shipped Microsoft
binaries and the DDK headers afterwards and corrects it: the data moves as pended `WriteFileEx` writes, not `IOCTL_WAVE_PLAY`; `mmdrv` has no mixer, which is a separate
user-mode DLL; the device is found by opening `\\.\WaveOut0`, `WaveOut1` and so on until one fails.

What the NT 4.0 MIPS media carries, from the symbol inventory ([nt4-mips-symbols-inventory.tsv](../research/nt4-mips-symbols-inventory.tsv),
observed): `winmm.dll`, `mmdrv.dll`, `mciwave.dll`, `msacm32.dll` and its codec driver, `midimap.dll`, `dsound.dll`,
`sndvol32.exe`, `sndrec32.exe`, and kernel drivers `mipssnd.sys` (the Jazz machines), `sndsys.sys`, `sndblst.sys`, `mvaudio.sys`
and `necsnd.sys`.

#### Driver shape

- One `.sys` per chip. `DriverEntry` finds the chip itself, as `macenet` does, and creates `\Device\WaveOut0` and `\Device\WaveIn0`
  (plus MIDI or auxiliary devices if the chip has them). It has no class driver above it.
- `mmdrv.dll` is the user-mode client. `winmm` loads it through the `Drivers32` registry key, and it opens the numbered device
  objects. Wave data moves as pended read and write requests, and format, state, position and volume are device control codes.
  The code names come from the DDK's sound headers. Take them from the kit, do not retype them.
- The interrupt routine does the minimum. A DPC moves samples between the pended buffers and the chip's ring, and completes
  each request when its buffer has played.
- Registry settings live under the service's `Parameters` key. A hand-installed driver also needs its `Drivers32` entries and its
  service key, which `tools/ntdisk` already writes for `macenet` and `seeq8003`. The Multimedia applet's Add button and an
  `oemsetup.inf` is the user-facing route and follows later.

#### What winmm and the applets need from a device

- The Multimedia applet lists a device only if `waveOutGetNumDevs` counts it. The Sounds applet and `sndrec32` need a wave
  output, and the Sounds applet's event sounds need one that plays 8-bit and 16-bit PCM at 11.025, 22.05 and 44.1 kHz.
- A device that supports fewer formats is fine. The wave mapper converts through `msacm32`. Each driver reports the formats its
  chip does natively and leaves the rest to the mapper (unverified here: confirm on an install that the mapper's PCM
  converter is present on MIPS).
- `sndvol32` uses the mixer API. Whether NT 4.0's `mmdrv` builds a mixer from a kernel wave driver's volume controls, or the
  driver must expose its own mixer device, is unknown until `mmdrv.dll` is read. Playback and recording work without it, so it
  does not block the first proof.

#### Shared code

Each chip crate is pure register logic over `mmio` with a recording backend, as the other chips are. The
parts every audio driver repeats go in one more crate: format and rate selection, a ring with producer and consumer positions,
buffer-queue completion accounting, and the control-code parsing. It is host-tested like `ps2port`. Crate and `.sys` names are
set by [D-0038](../decisions/D-0038-audio-names-and-sound-acceptance.md). This page uses the chip names ([D-0003](../decisions/D-0003-crate-names-are-chip-names.md)).

#### The ARC tree

The Jazz sound driver finds its hardware through an `AudioController` node in the ARC configuration tree
([Magnum trace](../research/spike-magnum-arc-trace.md), observed). Our drivers probe their chips directly, so no front-end needs
to publish one.

## 4. MACE audio and the AD1843: the O2

#### Chip

The MACE audio block has one stereo input channel and two stereo output channels. Each is a 4 KiB ring in host memory,
with 64-bit items, four to a transaction. The rings sit at ring IDs 0 to 2 of a 32 KiB-aligned block that serial DMA shares, and
software owns the ring base register at `0x1f310000`. Control, codec command and status, ring pointers and depth sit at
`0x1f300000` to `0x1f300078`. The codec supplies the sample clocks. Thresholds at 25, 50 and 75 percent and a few edge cases raise
audio status bits 0 to 7 of the MACE ISA interrupt, which reach CRIME group 6. A volume-button latch and interrupt come with it.

The AD1843 is a 16-bit stereo codec with three clock generators (4 to 54 kHz), two DACs, a mixer and four PCM formats. Reset
leaves it busy for 400 to 800 microseconds and then powered down until software clears PDNI and waits about 470 ms.

#### Ratings

| Fact | Rating | Source |
|---|---|---|
| Register layout, codec command word (bit 16 read, 23:17 register, 15:0 data), ring structure, item format (output uses bits 23:8 of a 32-bit word) | established | MACE specification rev 2.0 pp. 61 to 66, read through chips `devices/mace` and the QEMU manual page |
| AD1843 register map, reset values, power-up and rate limits | established | AD1843 data sheet rev 0, held as `library/cache/audio/ad1843-rev0-1996.pdf` |
| Device present at MACE `0x300000`, AD1843 revision 1, interrupt 6 | observed | OpenBSD and NetBSD boot reports of real O2s |
| Ring and codec programming order | software expectation | OpenBSD `sys/arch/sgi/dev/mavb.c` (BSD, read). Linux `sound/mips/sgio2audio.c` and `ad1843.c`, as the QEMU pages cite them (not read) |
| DAC1 analog gain code 8 is 0 dB, code 0 is +12 dB, 1.5 dB a step to code 63 | established | AD1843 data sheet rev 0 p. 34 |
| How a little-endian CPU sees the ring words and the 64-bit registers | approximation | As `macenet`: ring words are written big-endian by byte address, registers go through `read64` and `write64` ([windo2 section 3.1](windo2-nt-platform.md)) |
| Which of the AD1843's analog outputs the O2's connectors use | unknown | The data sheet does not say and the OpenBSD driver unmutes the headphone and mono outputs together |

#### Our RE repositories

chips has the MACE audio registers, graded from the IRIX 6.5.30 audio driver's accesses and checked
against the specification (`devices/mace`, 12 audio registers from the control and status word through the channel depth registers). It has no AD1843 page. The data sheet is public, so none is needed.

#### Public drivers

OpenBSD `mavb.c` is the template: reset sequence, codec power-up sequence, a 16 KiB ring with 4 KiB per
channel, a copy loop in 1 KiB chunks, thresholds, and the AD1843 mixer layout. It copies with the CPU, since MACE audio has no
scatter-gather. I read all of it and the register header. I did not read Linux's `sgio2audio.c` and `ad1843.c`, which the QEMU
pages cite for the same sequences.

#### Models

QEMU's `sgi-mace` models both ends: `hw/mips/sgi/mace-audio.c`, manual pages
`mace.rst` and `ad1843.rst`, qtest `sgi-mace-audio-test`. The host path plays DAC1's line
output as 48 kHz signed 16-bit stereo and takes one host input voice into AUX1. Everything else is silent. The device has the
standard `audiodev` property and the `o2` machine does not set it, so a launch must set it. `-global sgi-mace.audiodev=ID` reaches the device (tried with `o2-audio`). The shoji research notes record an iris O2 branch with a `mace_audio.rs` ([spike](../research/spike-iris-o2-target.md)).
The public iris tree has no such file.

#### Driver

- Hardware reached through the 64-bit MACE accessors. The codec is brought up in the data sheet's order (reset, wait INIT,
  clear PDNI, wait PDNO, enable clocks, configure the format, enable the DAC and analog sections, unmute DAC1 and the
  output). The driver must unmute: the data sheet's reset values for the DAC gain registers have the mute bits set, and OpenBSD clears them at start-up.
- The driver reports 8-bit and 16-bit PCM, mono and stereo, and the rates the clock generators reach. The AD1843 does 4 to
  54 kHz and the mapper covers the rest.
- Playback: the DPC copies each pended wave buffer into the output-1 ring, widening 16-bit samples into bits 23:8 of 32-bit
  words, and tops the ring up on each 25 percent threshold. Underrun sends zeros, which the specification says the interface
  does by itself.
- Recording: the input ring read pointer and the same threshold, with AUX1 as the host-facing source in the model.
  Which codec input the O2's connectors use is unknown (table above).

#### From the HAL

- The audio group: CRIME bit 6, ISA bits 0 to 7, vectors `0x40` to `0x47`, IRQL 5, already in the table of
  [windo2 section 3.4](windo2-nt-platform.md) with "used: no". The audio driver turns it on and clears sources in the device.
  The volume-change status is a level (chips), so OpenBSD masks it in the handler and re-enables it from a timeout. Do the same.
- One uncached common buffer of 32 KiB aligned to 32 KiB, from `HalAllocateCommonBuffer`. The ring base register takes bits 31:15,
  so alignment is not negotiable. The O2's serial driver is still "later" in windo2, so the audio driver can own the base register. A serial driver that
  wants DMA would share the block, and the base may move only while all seven channels are in reset (QEMU's rule, unknown for
  hardware).
- MACE reads host memory in CRIME's MACE address space, which puts RAM at `0x40000000` (CRIME specification p. 50, via the QEMU
  page). The ring base takes the bus address of the common buffer. Check the translation against [windo2 sections 3.7 and 3.8](windo2-nt-platform.md), as `macenet`
  does for its ring.

#### Smallest first proof

Built as the `o2-audio` check ([windo2 notebook](../notebooks/windo2.md), 2026-11-27). It boots the `o2-prom-desktop` route with `maceaud.sys`, QEMU's `wav` audiodev on the MACE and a
known file on the disk: two seconds of 48 kHz 16-bit stereo, silence, a click, then 1 kHz on the left and 2 kHz on the right. `mplay32` plays it from the Run box and the
host compares the capture. Exact equality was the aim, and the model does not give it: its DAC interpolates between frames, so the check finds the click, fits each
channel's tone as a sine and asserts gain, the tone's phase against the click, the residual, each channel's own frequency and where the tone ends. The first run's gain
showed the 12 dB the gain code needs (above).

#### Unknowns

The real O2's connector wiring and input source. Ring-word byte order seen by a little-endian CPU. Whether a real
AD1843 needs a longer power-up than the data sheet's 470 ms (OpenBSD sleeps about 500 ms, and NetBSD's report of an O2 R12000 prints "can't power up conversion resources").

## 5. HAL2: the Indy and Indigo2

#### Chip

HAL2 is an audio ASIC reached through indirect registers: four 16-bit data registers (IDR0 to IDR3) and an address
register, with a busy flag in the interrupt-status register. It holds one or two codec channels, an AES transmitter and receiver,
and three Bresenham-style sample clock generators (software expectation, from the NetBSD and Linux drivers). The sample path is DMA
on an HPC3 PBUS channel with a descriptor chain. The HPC3 specification (held, confidentiality banner, p. 2) gives the audio FIFOs as four bytes each way, sizes them for a
32-bit sample (16-bit stereo) at 48 kHz, and defers the real rates to "the HAL2 specification".

| Fact | Rating | Source |
|---|---|---|
| HPC3 PBUS DMA channels, descriptor format, FIFO sizes, channel control register | established | HPC3 chip specification (`library/cache/io-chip/sgi-hpc3-chip-specification-bukosek.pdf`), used in [windy](windy-nt-platform.md) |
| HAL2's register map, clock generators, DMA enable and endian bits | software expectation | NetBSD `sys/arch/sgimips/hpc/haltwo.c` (BSD, play only) and `haltworeg.h`, Linux `sound/mips/hal2.c` and `hal2.h` (play and record) |
| Chip revision decode (board bits 14:12, chip 7:4 and 3:0) | observed | The same decode prints "A2 revision 4.1.0" in IRIX's `hinv` and in Linux |
| Interrupt: INT3 local 1, bit 4 | software expectation | NetBSD `hpc.c` |
| PBUS configuration word `0x8208844` for channels 0 and 1 | software expectation | NetBSD, copying Linux. No meaning is documented, so the value is unknown as hardware |
| Which converter parts HAL2 drives | unknown | Nothing held names them |
| The HAL2 specification | not held | Searched `launcher-docs` and `techpubs` artifacts, and chips has no page |

#### Our RE repositories

chips has no HAL2 device page. It mentions the chip in the IP22 PROM page (the PROM's audio probe) and
in the audio driver survey ("A2", no driver object held, the IRIX IP22 object directory is not held). Ruling 24 says to ask for
the reverse engineering there rather than repeat it in a driver workstream. This design therefore needs a graphics-arch request
for a HAL2 page, which section 9 lists.

#### Public drivers

NetBSD's `haltwo.c` is BSD-licensed and short: indirect read and write with a busy wait, global and codec
reset, one Bresenham generator set for 44.1 or 48 kHz, the DMA endian bit chosen from the sample encoding, a looping HPC3
descriptor chain with an interrupt bit every block, and a master volume pair. It plays 16-bit stereo at 44.1 and 48 kHz and
does not record. Linux's `hal2.c` has both directions, an input gain and an output attenuator, and keeps the generator master, increment and
modulus per codec. I read its first 130 lines and NetBSD's `haltwo.c` in full. I did not read `haltworeg.h` or Linux's `hal2.h`.

#### Models

QEMU has no Indy or Indigo2. iris models HAL2 (`src/hal2.rs`, notes in `docs/hal2.md`) and plays through the host sound API. Its
register notes cite IRIX diagnostic source, so under ruling 24 they are not a source for us. I did not read the model's code
and found no mention of a file output. If there is none, the proof needs an iris change: a switch that writes the codec's samples
to a WAV.

#### Driver

- Hardware reached through `ip22hw`, as the other Indy drivers do ([windy section 3](windy-nt-platform.md)). NetBSD uses 32-bit
  accesses throughout.
- The descriptor chain is a ring of HPC3 descriptors over one common buffer (the HAL's uncached KSEG1 alias). A block is
  4 KiB. NetBSD uses 16 descriptors at most.
- The endian bit in HAL2's DMA endian register has to be set for little-endian samples. NetBSD sets it for little-endian
  encodings. Whether that composes with the HPC3 channel's own endian bit on a little-endian CPU is unknown, and is part of
  the first proof.
- Rates: NetBSD fixes the generator ratio and so plays only 44.1 and 48 kHz. Linux computes a ratio per rate. Report 44.1 and
  48 kHz first and leave the rest to the mapper until a ratio is verified.

#### From the HAL

The HPC DMA interrupt is on INT3 local 1 bit 4, vector `0x2c`. [Windy section 4.2](windy-nt-platform.md#42-interrupts)
leaves it masked, so the HAL needs a row for it, IRQL 4 like its neighbours there. NetBSD's handler tests the interrupt bit in
the PBUS channel's control register and does not show how the bit clears. That is unknown until the HPC3 PBUS chapter is read.

#### Smallest first proof

On iris, after the iris hook exists: the `indy-desktop` disk with the driver, the same WAV as the O2 check at
48 kHz, and the iris-written capture compared as in section 4. Without the hook, the proof is host tests (indirect read and write,
descriptor ring, rate ratios) plus the guest's own report: the Multimedia applet lists the device and `waveOutOpen` succeeds,
which proves the driver and not the samples.

#### Unknowns

Everything the HAL2 specification would settle: reset values, status bits, clock generator constants, the PBUS
configuration word. The Indigo2's INT2 differs from the Indy's INT3 and the wiring there is a windy open item.

## 6. RAD1: Octane, Origin 2000 MediaIO and the PCI board

#### Chip

RAD1 is SGI's audio ASIC. It moves audio between rings in host memory and analog, AES3 and ADAT interfaces, and
reports progress through a status ring. The three board variants write different subsets of its registers at start-up. Board 12
(Octane) and board 7 (MediaIO) have analog converters, board 13 does not. All three have ADAT and AES3.

| Fact | Rating | Source |
|---|---|---|
| PCI identity, BAR0 size, board number in the high nibble of the revision byte | established (driver code), observed (captures) | chips `devices/rad1`, `hinv` captures |
| Interrupt pin 0 on the Octane2's RAD1 | established for that chip | A PROM-monitor read on the reference Octane2, via the QEMU page |
| No interrupt connected by the shipped drivers, completion polled | established (driver imports) | chips `facts-outside-registers.md` |
| Register file: position, control, descriptor RAM, status ring, clock generators | established or inferred per register, none from a specification | chips `registers.toml` (126 entries), IRIX 6.5.30 drivers |
| A public Linux RAD1 driver exists, never merged | observed (cited by chips) | chips cites a Linux/MIPS list posting of 2008-07-31. The IP30 patch post of that date is message `48914C74.6090309@gentoo.org`. I did not read its body, so the match is unconfirmed. Facts only |
| What the clock generators, status control and the several `config_*` words do | unknown | chips marks them so |
| Whether silicon can raise an interrupt, how the status ring behaves with no reader | unknown | No source |

#### Our RE repositories

chips holds a register contract of 126 entries and a facts page for the board variants. It is the best
RE input among the four chips here, and the weakest as a basis for a driver, because every grade comes from reading a shipped
driver and none from a specification or measurement. The page's own "not settled" list covers the board 13 start-up
writes, the descriptor and status-ring details and the unmeasured byte order.

#### Public drivers

None merged. OpenBSD attaches nothing, and gives the function the unswapped PCI accessors. The posted Linux driver is the one
public reading to check chips against, once we confirm which message holds it.

#### Models

QEMU models all three (`hw/audio/sgi-rad1-audio.c`, page `rad1-audio.rst`, qtests
`sgi-rad1-pci-test` and `sn1-rad1-pci-test`), with an `audiodev` for the analog pair. iris has none. The model is built from the
same IRIX reading as chips, so it cannot check the driver against independent evidence. A driver written from chips and Linux
that disagrees with it sends us back to the sources.

#### Driver

- One driver, with the board number choosing the start-up writes. The Octane and MediaIO variants expose an analog output
  (and input), and board 13 exposes no analog device.
- Output: one analog-out ring in host memory, described by address low and high and a control word `(tag << 3) | (-units << 7)`
  with 128-byte units. The engine wraps by itself. A frame is two 32-bit words with a 24-bit sample, so the driver widens
  16-bit samples (software expectation: the IRIX drivers and the Linux patch).
- No interrupt means a timer. IRIX uses a 4 KiB ring and a status ring with a completion every 250 microseconds. Our HALs tick at
  10 ms ([windy section 4.3](windy-nt-platform.md)), so the ring must hold well over that: at 44.1 kHz and 8 bytes a frame,
  16 KiB is 46 ms. The largest ring the control word's length field takes is unknown. So is whether the position register
  advances with the status ring off, which decides whether the driver needs the status ring.
- Rates: 44.1 kHz is the driver's own value. What `clockgen_load` and `clockgen_frac` do beyond that is unknown, so the driver
  reports 44.1 kHz and lets the mapper do the rest, until RE settles the generators.

#### From the HAL

Interrupts: none. DMA: the bus address of a page-aligned common buffer through the Bridge's 32-bit direct
window. The byte order of sample words in memory, and so the right Bridge DMA swap setting for a little-endian CPU, is unknown
(chips). The IP35 design records the swap bit off for RAD1 under a big-endian host. PIO is plain 32-bit, with no swap (chips,
OpenBSD). The driver also needs the Bridge device window for device 3 (Octane) or 7 (BaseIO-G), which the Bridge accessors the
Octane and Origin HALs already have provide.

#### Smallest first proof

The `octane-desktop` disk (QEMU's `octane` or `octane2`) with the driver and the same capture check as the
O2. Origin 2000 follows on `origin2000-desktop` with `io6g`. The proof tests the driver against the model only, so the first
RE request is a second reading of chips' board 12 start-up (the driver's own writes) by someone who did not write the model.

#### Unknowns

All of the "unknown" rows above, plus the Octane's Bridge device 3 interrupt wiring, which does not matter while
the driver polls. For NT the Octane is emulator-only ([D-0013](../decisions/D-0013-octane-emulator-only.md)), so board 12 is
a test of the driver, not of a product. The Origin 2000's MediaIO is a real product path.

## 7. ICE1724 on the DM8: the PIC machines

#### Chip

The DM8 option card is a stock M-Audio Revolution 7.1 design under an SGI name (inferred, strongly): an ICE1724
(Envy24HT) controller, two AKM DACs (AK4381 for the front pair, AK4355 for six channels, both inferred from the IRIX driver's
programming against Linux's `revo.c`) and an AK5380 input converter that nothing in software touches. The controller is a
standard bus master with PCI interrupt capability.

| Fact | Rating | Source |
|---|---|---|
| PCI identity, BAR sizes, controller and multitrack register layout | established | the VIA/ICE datasheet, as chips `devices/ice1724` reads it, plus the IRIX driver's accesses |
| DM8 is an ICE1724 on this board, its sub-device ID `0x3630`, tested hosts | established | SGI note 007-4077-001 and the IRIX driver |
| IRIX uses no interrupt on it (polls position) | established | driver imports |
| Converters AK4381 and AK4355 | inferred | chips `devices/ak4381`, `devices/ak4355` (stubs, no AKM data sheet held) |
| Which machines carry it | established for Origin 350, Onyx 350, Onyx4, Tezro rackmount. Inferred for the Tezro tower onboard. Inferred for a Fuel | chips `devices/dm8` |

#### Public drivers

Linux `sound/pci/ice1712` (facts only, GPL). Searches of the OpenBSD and NetBSD trees find no ICE1724 driver
(OpenBSD's `pcidevs.h` lists only the older Envy24, ICE1712).
The vendor data sheet is the first source for the register work, and the Revolution 7.1 GPIO sequences come from Linux and chips.

#### Models

None. Searching QEMU `sgi-origami` and the public iris tree for `ice1724` finds nothing. A driver proof needs a new
QEMU device first, written from the data sheet and landed under the manual-page-before-device rule.

#### Driver

A PCI wave driver that finds `1412:1724` through `HalGetBusData` or `HalAssignSlotResources`, maps BAR0 (32 bytes)
and BAR1 (128 bytes), reads the EEPROM at I2C address `0xa0`, runs the converter set-up over GPIO bit-banging, and plays
through the multichannel playback buffer registers. It has a PCI interrupt to use if the board wires it.

#### From the HAL

The PIC and XBridge PCI support the Origin 350 and Tezro work builds ([ip35-family](ip35-family.md)): bus-master
DMA with the right swap setting for a little-endian card ([ip35 design](ip35-nt-platform.md) records the Device swap bit
per card type) and interrupts on the PIC's pins. All unbuilt. This chip cannot start before the PIC machines' stage 3.

#### Smallest first proof

After the PIC machines boot and QEMU has an ICE1724, the same WAV and capture check as the others.
Before then, a host test of the controller and converter sequences against a recording backend.

#### Unknowns

Everything about the real board's EEPROM and crystals (24.576 or 49.152 MHz on XIN1 is allowed by the data sheet).
The interrupt wiring on the PIC. Whether the Fuel and Octane really support the board (SGI does not say).

## 8. The first steps that are not chip work

1. **Read the stock sound path.** Take `mmdrv.dll`, `winmm.dll`, `sndvol32.exe` and `mipssnd.sys` from the user's own NT media
   (shipped Microsoft binaries, no source) and from a Jazz-made install's registry. List the device names `mmdrv` opens,
   the control codes it sends, the `Drivers32` keys, and what it needs for a mixer. This turns section 3 from software expectation
   into observed. Nothing here needs a chip.
2. **Glue before chips.** The first driver doubles as the test of the shared wave crate and the NT glue, which is one more
   reason the O2 goes first. QEMU also has stock PCI sound cards (ES1370, AC'97). One in the Octane's PCI module would test the
   glue on a second machine, as the VGA fixture does for display. It is a test fixture, not a product route.
3. **A capture check in `tools/bootcheck`.** The harness needs three things it lacks: a launch option that adds the `wav`
   audio backend and ties it to the chip, a WAV on the guest's disk, and a verb in `bootcheck verify` that compares frames of the
   capture with the reference (click alignment, frame count, per-channel frequency and amplitude, exact match where the model's
   gain allows). The guest side is `sndrec32` or `mplay32` from the Run box with output to a file, as `o2-net` does for `ping`
   (the exact switches are unverified, and a small Win32 program built with our toolchain is the fall-back).

## 9. Order and decisions

The order in section 1 follows evidence strength and test-bench readiness together. They disagree between orders 2 and 3:

| | O2 | HAL2 | RAD1 | ICE1724 |
|---|---|---|---|---|
| Independent chip document | MACE spec, AD1843 data sheet | HPC3 spec only | none | vendor data sheet |
| Public driver | OpenBSD, Linux | NetBSD, Linux | a posted, unmerged Linux driver | Linux |
| RE in chips | MACE side | none | register file, thin grades | register file |
| Model with a capture path | QEMU, set `audiodev` | iris, needs a WAV hook | QEMU | none |
| Machine state in NT | green desktop checks | green on iris | emulator-only or unbuilt | unbuilt |

The rule: HAL2 second when iris offers a capture path by the time the O2 driver lands, RAD1 second otherwise. RAD1's model is
more ready and its evidence is worse.

Requests this page implies:

- To graphics-arch: a HAL2 device page (registers, clocks, DMA enable and endian, the PBUS configuration word, interrupt
  clearing) from the shipped IP22 audio objects, and a second reading of RAD1's board 12 and board 7 start-up writes by a reader
  who did not write the QEMU model. Ruling 24 routes both there.
- To the iris owner: a switch that writes HAL2 output to a WAV.
- To QEMU: a wired `audiodev` on the Octane and Origin 2000 machines. The O2 needs none: `-global sgi-mace.audiodev=ID` reaches the device (the `o2-audio` check uses it).
- Settled by [D-0038](../decisions/D-0038-audio-names-and-sound-acceptance.md), 2026-11-27: the crate and `.sys` names (section 3),
  and sound counts toward acceptance on every machine that has audio.

## 10. Versions read

| Source | Revision |
|---|---|
| chips (reverse-engineering repository) | `7cd5dd46`: `devices/mace`, `devices/rad1`, `devices/dm8`, `devices/ice1724`, `devices/ak4381`, `devices/ak4355`, `devices/emu10k2`, `devices/hal1`, `devices/hollywood-dsp`, `platforms/ip20/audio*.md`, `platforms/ip22/prom-software.md`, `software/kernel/audio-drivers.md`, `audio-survey.md` |
| QEMU `sgi-origami` | `b5d0e2ed`: `docs/system/mips/sgi/hardware/mace.rst`, `ad1843.rst`, `rad1-audio.rst`, `sonic-hdsp.rst`, `hw/mips/sgi/mace-audio.c`, `hw/audio/sgi-rad1-audio.c` |
| OpenBSD sgi branch | `2df91d80c104`: `sys/arch/sgi/dev/mavb.c`, `mavbreg.h` |
| NetBSD | `07004b2a9dac`: `sys/arch/sgimips/hpc/haltwo.c`, `hpc.c` (the `haltwo` table entry) |
| Linux | `db2ddb871435`: `sound/mips/hal2.c` (first 130 lines), `sound/pci/ice1712` named, not read |
| iris | `8a9de6c8`: `docs/hal2.md` (first 200 lines, read for the model's behaviour only) |
| Library documents | AD1843 data sheet rev 0 (`library/cache/audio/ad1843-rev0-1996.pdf`), MACE specification rev 2.0, HPC3 chip specification (page 2 read) |

Read in full: NetBSD `haltwo.c`, OpenBSD `mavb.c` and `mavbreg.h`, the QEMU `ad1843.rst`, `mace.rst` and `rad1-audio.rst`
(`rad1-audio.rst` through its channel section), and the chips pages named above (`rad1` register pages in part). Read in part: Linux
`hal2.c`, iris `docs/hal2.md`, the HPC3 specification (page 2). Not read: the HPC3 PBUS chapter, the MACE specification and AD1843
data sheet themselves (the QEMU pages and chips quote them), the VIA ICE1724 data sheet, NetBSD `haltworeg.h` and `mavb.c`, Linux
`hal2.h`, `sgio2audio.c`, `ad1843.c` and the RAD1 posting, iris code, and the NT 4.0 DDK. The chips mirror was fetched on
2026-11-27 to read `7cd5dd46`.
