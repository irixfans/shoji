# Audio for NT 4.0 on SGI MIPS machines

Status: the O2 driver is written (2026-11-27): [`mace-audio`](../../crates/mace-audio/README.md) and [`maceaud.sys`](../../drivers/maceaud/README.md), with
the `o2-audio` boot check ([windo2 notebook](../notebooks/windo2.md)). The Indy's HAL2 driver is written too (2026-11-27): [`hal2`](../../crates/hal2/README.md) and
[`hal2.sys`](../../drivers/hal2/README.md), with the `indy-audio` check ([windy notebook](../notebooks/windy.md)). RAD1 is written too (2026-11-27 and 28): [`rad1`](../../crates/rad1/README.md) and
[`rad1.sys`](../../drivers/rad1/README.md) drive the Octane (`octane-audio`, [octane notebook](../notebooks/octane.md)), the Origin 2000's MediaIO (`origin2000-audio`) and the PCI Digital Audio Board through its AES3 output (`origin200-audio`, [origint notebook](../notebooks/origint.md)).
The drivers install through the Multimedia applet's Add button from an `oemsetup.inf` (run for the Octane's `rad1.sys`, 2026-11-28; the other two INFs are written and not run). Wave in works on the O2 and on the Octane's RAD1 (2026-11-28): `\Device\WaveIn0` in `maceaud.sys` and `rad1.sys`, recorded through `waveIn*` against a WAV the emulator feeds its input (the `o2-audio` and `octane-audio` checks). All three have a master volume through the mixer API too (2026-11-28): each check sets a volume in the guest and finds the capture's gain at the volume set.
Every one of those runs used the first user-mode route: the stock `mmdrv.dll` for wave, and a separate mixer DLL, `sgimix.dll`, over the wave devices' volume codes. That route is replaced (2026-11-28, [D-0038](../decisions/D-0038-audio-names-and-sound-acceptance.md)) by one user-mode DLL per chip, [`maceaud.dll`, `hal2.dll` and `rad1.dll`](#one-user-mode-dll-per-chip), each carrying wave out, wave in, aux and the mixer over the shared crate [`sgiaudio`](../../crates/sgiaudio/README.md). The three DLLs have run in guests (2026-11-29, on a stage build of an older main): `octane-audio` (with wave in and the mixer volume) and `o2-audio` passed once each with the chip's DLL as the only wave, aux and mixer client in `Drivers32`, `indy-audio` passed two of three runs (the first failed, unexplained), and `octane-audio-install` installed `rad1.dll` through the Add button (`octane-audio` on the disk it left passed too). `origin2000-audio`, `origin200-audio`, `o2-audio-install` and `indy-audio-install` have not run with the per-chip DLLs. Before the change that replaces the stock `mmdrv.dll` on install, the Add button left it registered beside the chip's DLL and two wave devices opened the same driver device; that is unproven after the change. The rest of this page is design: the other chips have nothing built. The stock NT 4.0 MIPS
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
| 2 | HAL2 (inventory name "A2") | Indy, Indigo2 | Two public drivers (NetBSD's is BSD). The HPC3 side is in a held specification. No HAL2 specification is held and iris is the only model; it records what its codec reads, so no iris change was needed (built: `indy-audio`) |
| 3 | RAD1 | Octane and Octane2 (board 12), Origin 2000 and Onyx2 MediaIO (board 7), the PCI Digital Audio Board (board 13) | One driver, three board variants. QEMU models all three. The evidence is thin: IRIX binaries read by chips, plus a Linux driver that was posted and never merged. The Octane is emulator-only for NT |
| 4 | ICE1724 on the DM8 board | Tezro, Origin 350, Onyx 350, Fuel (option) | A standard PCI chip with a vendor data sheet. QEMU models it on branches that no NT-capable build carries yet, and the driver is unbuilt ([section 7](#7-ice1724-on-the-dm8-the-pic-machines)) |
| later | Indigo's DSP56001 and HAL1 gate array | Indigo | Needs a DSP program of our own and an HPC1 DMA path. No model |
| not planned | Creative EMU10K2, USB audio, Sonic HDSP card | IP35 options, Octane option | No register contract, no NT 4.0 USB audio class, or not SGI audio |

iris offers the capture (section 5), so the order stands. Section 9 gives the rule.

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
- The user-mode client is the chip's own DLL ([below](#one-user-mode-dll-per-chip)), which takes the place of the stock `mmdrv.dll`. `winmm` loads it through the `Drivers32` registry key, and it opens the numbered device
  objects. Wave data moves as pended read and write requests, and format, state, position and volume are device control codes.
  The code names come from the DDK's sound headers. Take them from the kit, do not retype them.
- The interrupt routine does the minimum. A DPC moves samples between the pended buffers and the chip's ring, and completes
  each request when its buffer has played.
- Registry settings live under the service's `Parameters` key. The user-facing install is the Multimedia applet's Add button reading an
  `oemsetup.inf` (run on the Octane, 2026-11-28, with the earlier DLL pair: see [the octane notebook](../notebooks/octane.md)). The INF has one entry
  per chip: the line names the chip's DLL with the types `wave,aux,mixer`, and a section of the same name lists the kernel driver. The applet copies the DLL
  to system32 and the `.sys` to system32\drivers, sends the DLL `DRV_INSTALL` and registers the DLL under `Drivers32` for each type. The DLL
  answers `DRV_INSTALL` by creating the service of its own chip only (`maceaud`, `hal2` or `rad1`, a kernel driver started at system start) and asking for a
  restart, the way the stock card DLLs do (`sndblst.dll` imports the service control functions: [research note](../research/nt4-mips-sound-path.md#the-add-button)). No other
  step creates the service. The boot checks that skip the applet write the same `Drivers32` values and service key
  by hand (`ip27/guest/bigdisk.sh`, as `tools/ntdisk` already does for `macenet` and `seeq8003`).

#### One user-mode DLL per chip

Owner decision, 2026-11-28 ([D-0038](../decisions/D-0038-audio-names-and-sound-acceptance.md)). Each chip ships one user-mode DLL,
named like its driver: `maceaud.dll` (O2), `hal2.dll` (Indy) and `rad1.dll` (Octane, the Origin 2000's MediaIO and the PCI board: one driver, one
DLL), and `ice1724.dll` for the DM8's chip under the same rule (not written). It has the layout of the stock card DLLs, `sndblst.dll` for one,
which export `wodMessage`, `widMessage`, `auxMessage` and `mxdMessage` beside a `DriverProc` (observed). For its chip it replaces the stock `mmdrv.dll` for
`wave` and `aux`, and our earlier `sgimix.dll` for `mixer`: wave out, wave in, aux and the mixer, all in the one image. `midi` keeps
the stock value; no chip here has MIDI.

Three layers build it:

- [`sgiaudio`](../../crates/sgiaudio/README.md) holds the message logic: wave out, wave in, aux and the mixer, over a `Sys` trait that stands
  for Windows. It is host-tested against a fake wave device. It was named `wave-mixer` while it held only the mixer.
- [`drivers/audioglue`](../../drivers/audioglue/src/lib.rs) is `Sys` over `kernel32`: transfers are overlapped writes and reads on one I/O
  completion port, completed by a thread of the DLL, so a buffer finishes whatever the program's own threads are doing. It also holds
  `DriverProc` and the service creation. It imports `kernel32`, `advapi32` and `winmm` only.
- [`maceaud-dll`](../../drivers/maceaud-dll/src/lib.rs), [`hal2-dll`](../../drivers/hal2-dll/src/lib.rs) and
  [`rad1-dll`](../../drivers/rad1-dll/src/lib.rs) are one line each: the chip's service name. The three images differ in nothing else.
  `drivers/audioglue/build.sh` links all three.

State: run in guests (2026-11-29, on a stage build of an older main). The images played, recorded (O2 and Octane) and set the volume through the mixer API in `o2-audio` and `octane-audio`, and in
`indy-audio` for play and volume (two of three runs); `tools/build host-tests` passed including the `sgiaudio` tests. Boot logs and screenshots are under `docs/notebooks/octane`, `windo2` and `windy`.
The Add button's route ran for `rad1.dll` only. It wrote the second and third type values with a trailing space (winmm still loaded them) and, before the change that replaces the stock `mmdrv.dll` on
install, left it as `wave` and `aux`, so two wave devices remained; that is unproven after the change. The Indy's first run of three failed at `mplay32` with every wave device in use; the cause was
not found and the reruns passed.

#### What winmm and the applets need from a device

- The Multimedia applet lists a device only if `waveOutGetNumDevs` counts it. The Sounds applet and `sndrec32` need a wave
  output, and the Sounds applet's event sounds need one that plays 8-bit and 16-bit PCM at 11.025, 22.05 and 44.1 kHz.
- A device that supports fewer formats is fine. The wave mapper converts through `msacm32`. Each driver reports the formats its
  chip does natively and leaves the rest to the mapper (unverified here: confirm on an install that the mapper's PCM
  converter is present on MIPS).
- `sndvol32` uses the mixer API. `mmdrv` builds no mixer from a kernel wave driver's volume controls: the mixer is user-mode code that `winmm` loads from the
  `mixer` value of `Drivers32` ([research note](../research/nt4-mips-sound-path.md#the-mixer)). Here it is part of the chip's DLL: a destination (the speakers) with
  a stereo volume control, read and set through the wave device's own `IOCTL_WAVE_GET_VOLUME` and `SET_VOLUME`, so a kernel driver needs no mixer code
  of its own beyond those two. The aux device is the same volume under another name. Playback and recording do not need the mixer.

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
- Recording (built, 2026-11-28): the capture channel's ring (ring ID 0) with the codec's ADC format fields set to signed 16-bit, clock generator 1 for the rate and the half-full threshold as a second interrupt (MACE ISA bit 2) that only queues the DPC, which empties the ring into the buffers `waveInAddBuffer` queued. The ADC source select stays at the reset value (line): which codec input the O2's connectors use is unknown (table above), and the model's one host input feeds whichever the select names.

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
showed the 12 dB the gain code needs (above). A second pass tests the volume: `audiotool mix 61440 49152` sets the master volume through the mixer API and the signal plays again; the capture shows 3 gain steps (0.5957) on the left and 13 (0.1059) on the right, as the data sheet's 1.5 dB steps say, within 1 per cent of each (gain 0.9983 and 0.9938 of those). A third step records: the emulator feeds the codec's input a looping WAV and `audiotool rec 22050` records about three seconds of it through winmm, `mmdrv.dll` and `maceaud.sys`'s wave-in device; the fit finds 1 kHz and 2 kHz in the two channels at gain 0.9986 and 0.9943.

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
| Interrupt: INT3 local 1, bit 4, raised by a descriptor's interrupt bit | established (chips) | The public Linux wiring and the HPC3 specification. The shipped IRIX driver sets no interrupt bit and polls |
| PBUS configuration word for channel 0: `0x08248844` (16-bit device: the specification, the shipped driver, the PROM) or `0x08208844` (8-bit device: Linux and NetBSD) | established as to who writes which; unknown as to what the chip needs | chips `devices/hal2` |
| How a sample sits in the ring for each word, and the byte order from a little-endian CPU | unknown | Every program that ran HAL2 ran on a big-endian CPU (chips) |
| Which converter parts HAL2 drives | unknown | Nothing held names them |
| The HAL2 specification | not held | Searched `launcher-docs` and `techpubs` artifacts; chips has a register page built from shipped software |

#### Our RE repositories

chips holds `devices/hal2` (`8d628e88`, corrected in `acee8eb5`): the indirect registers and the HPC3 PBUS registers the audio path uses, each graded
established, inferred or unknown, read from the shipped IP22 kernel driver and PROM, the public 6.5.7 headers and diagnostics, the HPC3 specification and the two
public drivers. It answers the request this page first made. It also records what no source settles: reset values, the `cfgdma` word, and the byte order from a
little-endian CPU. I read its README and both register files in full.

#### Public drivers

NetBSD's `haltwo.c` is BSD-licensed and short: indirect read and write with a busy wait, global and codec
reset, one Bresenham generator set for 44.1 or 48 kHz, the DMA endian bit chosen from the sample encoding, a looping HPC3
descriptor chain with an interrupt bit every block, and a master volume pair. It plays 16-bit stereo at 44.1 and 48 kHz and
does not record. Linux's `hal2.c` has both directions, an input gain and an output attenuator, and keeps the generator master, increment and
modulus per codec. I read NetBSD's `haltwo.c`, `haltworeg.h` and `haltwovar.h` in full for the driver, and Linux's `hal2.c` only as chips cites it.

#### Models

QEMU has no Indy or Indigo2. iris models HAL2 and needed no change for a capture: `IRIS_AUDIO_DUMP=FILE` records every burst the codec reads, as a rate, a frame count and
signed 16-bit pairs, before volume and conversion and with or without a host sound device, and `[audio] file` writes a real-time 48 kHz WAV. `no_audio = true` removes
HAL2 altogether, which the launcher's old configuration set. The check uses the dump, because a capture of what the codec read is exact. In `indy/nt`, iris's HAL2 reads each PBUS
sample as one 32-bit word with the 16 bits at 23:8 when the channel is set up as a 16-bit device, and takes one byte a word at 31:24 when it is set up as an 8-bit device, so it plays the
layout the specification's word implies and cannot play Linux's. It raises no interrupt for a PBUS channel and ignores HAL2's `dma_end` bit. iris's notes and code cite
IRIX source, so none of that is a source here. It is what the bench does.

#### Driver

As built ([`hal2`](../../crates/hal2/README.md), [`hal2.sys`](../../drivers/hal2/README.md)):

- Hardware reached through one mapping of the HPC3 block, 32-bit words throughout, as NetBSD does. Both configuration words the chip needs are written at start-up
  (the PROM may not have run), and each is read back.
- A looping ring of sixteen 4 KiB blocks and sixteen descriptors in a common buffer (the HAL's uncached alias), none with an interrupt bit. A 10 ms timer pumps it: the
  chip's read point (the channel's buffer pointer) says how much has played, the frames behind it are silenced so that a late poll plays zeros and never an earlier lap, and
  buffers complete as the read point passes them. An idle channel stops after a tail of silence and the timer is cancelled.
- The channel's own byte-order bit is set, as for every other HPC3 channel on this CPU; HAL2's `dma_end` stays clear. Whether the two are the same swap is unknown.
- Two layouts, selected at build time: the word-per-sample layout with the specification's `cfgdma` word (the default, the only one iris plays) and Linux's packed 16-bit
  frames with theirs (`HAL2_FEATURES=packed`).
- Rates: the generator is set to `master * increment / modulus` with both numbers reduced to 16 bits, as the shipped driver does it. Every rate from 4 kHz to 48 kHz that a master
  reaches exactly is accepted (all the common ones); the winmm mapper converts the rest.
- Volume: the 8-bit registers get the top byte of the 32-bit level; their scale is unknown.

#### From the HAL

Nothing. The first design wanted INT3 local 1 bit 4 enabled for the DMA interrupt. The shipped driver does not use it, iris does not raise it for this channel, and a polled driver needs no
row there, so the HAL is unchanged. [Windy section 4.2](windy-nt-platform.md#42-interrupts) still leaves the source masked.

#### Smallest first proof

Built as the `indy-audio` check ([windy notebook](../notebooks/windy.md), 2026-11-27). It boots the `indy-desktop` route with `hal2.sys`, iris recording what the codec reads and the O2 check's
test file on the disk: two seconds of 48 kHz 16-bit stereo, silence, a click, then 1 kHz on the left and 2 kHz on the right. After logon the Run box starts `mplay32` (NT's own logon
sound holds the device for ten seconds first), and the host compares the dump with the source. The recording has no converter in it, so the check asks for more than the O2's: every
source frame must be there, equal, where the click puts it. Two runs passed: all 96,000 frames equal, gain 1.0000 on both channels. The volume check follows: the driver applies the master volume to the samples (the registers' scale is unknown, so they stay at full), and a second pass after `audiotool mix 49152 24576` reaches the codec at 0.75 and 0.375.

#### Unknowns

Everything the HAL2 specification would settle: reset values, status bits, the volume registers' scale, what the codec does with a rate that is not a whole ratio of a master. The
three that decide whether the driver works on a real chip are the ring layout for each `cfgdma` word, the byte order from a little-endian CPU, and which of `dma_end` and the
channel bit carries it. The check passes on iris's reading of the first, which is not evidence about the chip: a play on an Indy or Indigo2 of an asymmetric 16-bit pattern in each
arrangement, or the HAL2 specification, would settle them. The Indigo2's INT2 differs from the Indy's INT3 and the wiring there is a windy open item (the driver needs no interrupt, but
the Indigo2 has had no desktop run). Recording is a further unknown: iris's codec B delivers silence, so a receive path could not be tested (request to the iris owner in the list at the end of this page).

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

Built for all three boards (2026-11-27 and 28): the Octane's board 12, the MediaIO's board 7 and the PCI board's board 13.

- One driver, with the board number choosing the start-up writes. The Octane and MediaIO variants expose an analog output
  (and input), and board 13 exposes no analog device, so there the one wave device plays through the AES3 output (type 3, clock generator 2, position at `0x24`; the same ring and word format is a software expectation). `rad1.sys` finds the chip by its PCI IDs on any bus (it scans bus 0, 1, 2 and so on, and stops at the first bus `HalGetBusData` returns nothing for; the scan order is host-tested in `crates/rad1`), has the HAL place BAR0 on that bus and takes its start-up from the board number. Board 7 differs from board 12 in two writes (`0x4c` = `0x05000000`, `0x84` = 0); the video-clock mux word is not written.
- Input (built, 2026-11-28, boards 12 and 7): the analog input ring is a 4 KiB loop (512 frames) after the output ring, described in descriptor RAM entry 0 and the working registers and run through `0x4c` bit 0; the same timer empties it. The QEMU model takes only that size for the Octane. The ring holds 11.6 ms at 44.1 kHz, so the 10 ms timer is the margin. The model's analog input runs at 44.1 kHz whatever its generator says, so the check records at 44.1 kHz.
- Output: one analog-out ring in host memory, described by address low and high and a control word `(tag << 3) | (-units << 7)`
  with 128-byte units, written to the working registers and to descriptor RAM entry 1 (the tag is the link). The engine wraps by itself. A frame is two 32-bit words with a
  24-bit sample, so the driver widens 16-bit samples (software expectation: the IRIX drivers and the Linux patch). Volume is applied to the samples in software: the gain
  register's mapping is unknown.
- No interrupt means a timer. The driver uses a 10 ms periodic timer and a 16 KiB ring (2048 frames, 46 ms at 44.1 kHz; IRIX's 4 KiB would be 11 ms), and takes the
  progress from the position counter at `0x2c` with the status ring never started (the chips answer: position advances without it). The ring holds silence when the queue is empty, so the loop never
  replays old samples; the output stops once everything queued has played. The 14-bit counter wraps every 16384 frames, so the timer must see it more often than 371 ms.
- Rates: exact divisions of the 176.4 kHz or 192 kHz master, 8 to 48 kHz, through clock generator 1 (`clockgen_load`, the master select at `0xb0`). The mapper does the rest. Fractional rates are not tried.

#### From the HAL

Interrupts: none. DMA: the bus address of a page-aligned common buffer through the Bridge's 32-bit direct
window. The byte order of sample words in memory, and so the right Bridge DMA swap setting for a little-endian CPU, is unknown
(chips); the driver leaves the swap bits clear and probes at load with a one-shot status transfer whose done word it knows (`0x80080000`): QEMU's Octane gives native order, which the log records
(a real board may not, and the driver then writes byte-reversed words). The IP35 design records the swap bit off for RAD1 under a big-endian host. PIO is plain 32-bit, with no swap (chips,
OpenBSD). The driver also needs the Bridge device window for device 3 (Octane) or 7 (BaseIO-G), which the Bridge accessors the
Octane and Origin HALs already have provide.

#### Smallest first proof

Built as the `octane-audio` check ([octane notebook](../notebooks/octane.md), 2026-11-27): the `octane-desktop` disk with `rad1.sys` and the same two-second WAV as `o2-audio`, played by `mplay32`
from the Run box, with QEMU's `wav` audiodev on the RAD1. The `octane` machine sets no audiodev, but `-global sgi-rad1-octane.audiodev=ID` reaches the device, so no QEMU change was needed. QEMU plays the ring's
frames unchanged, so the capture equals the source to within 1.5e-5 of the amplitude, at 48 kHz exactly, which also shows the generator words decode to the rate asked for. The Origin 2000 follows as `origin2000-audio` (`origin2000-desktop`'s machine with `io6g`) at 44.1 kHz: QEMU's MediaIO and PCI-card models hold the analog and AES3 outputs at 44.1 kHz whatever the clock generators say, so those two checks cannot show that the generator words are right (the Octane's check can). Capture matches the source at gain 1.0000 on both channels and a residual of 1.5e-5 on each. `origin200-audio` plays the same signal through a PCI Digital Audio Board in a fixture slot of the Origin 200 (slot 3 holds a placeholder the HAL never reads, so the card sits in slot 4; no Origin 200 has that slot as a product).
The Octane also records: the emulator feeds the analog input a looping WAV and `audiotool rec 44100` records it through winmm; each channel's sine comes back at gain 0.9986 and 0.9943 (the check's `[record]` table, `bootcheck record`). Each of the three also plays the signal a second time after `audiotool mix 49152 24576` and the capture shows 0.75 on the left and 0.375 on the right (the driver scales the samples; the gain register's mapping is unknown). The proof tests the driver against the model only, so the first RE request is a second reading of chips' board 12 start-up (the driver's own writes) by someone who did not write the model.

#### A RAD1 off PCI bus 0

`origin2000-audio-bus1` (written 2026-11-29, never run) puts the card where the scan has to leave bus 0. QEMU's `origin2000` takes its BaseIO from `baseio-preset`, and the plain `io6` preset (the default) has no MediaIO: devices 0, 1 and 2 only, and no RAD1 at device 7. `io6g` always has the RAD1 at device 7, and bus 0 comes first, so `origin2000-audio` can never reach the second bus. The fixture is `-M origin2000,topology=origin2000-deskside,nodes=1` with the RAD4-KM carrier of `origin2000-desktop` and, on its bus, `-device sgi-rad1-pci,bus=io2.0,addr=1` and `-device sgi-ioc3,bus=io2.0,addr=2,subsystem-id=0xffff`. The second card is needed because the `io6` IOC3 has no keyboard or mouse port and the check logs on with keys; an add-in IOC3 with an unlisted identity gets the Cad Duo's keyboard, and `ioc3kbd.sys` already scans buses 0 and 1 and takes the first IOC3 whose keyboard answers. The log must show `rad1: RAD1 on PCI bus 00000001`, and the WAV compare is `origin200-audio`'s (AES3 output, 44.1 kHz).

Read for this, QEMU `sgi-origami` `b5d0e2ed2da` (an older checkout; trunk not rechecked): `baseio.rst` (the preset table), `pci-expansion.rst` (the carrier takes devices 0 to 2), `rad1-audio.rst` (`sgi-rad1-pci` placement is `bus=BUS,addr=N`), `ip27.rst` (the plain BaseIO has no keyboard or mouse port), `tests/qtest/sn0-pci-carrier-test.c` (an `sgi-ioc3` at carrier devices 0 to 2 answers, and its keyboard takes host input) and the board table in `hw/misc/sgi-ioc3.c`. No QEMU option is missing. What the guest side has not shown:

- **DMA through the carrier's Bridge.** `HalAllocateCommonBuffer` computes the logical address from the primary Bridge's direct-map register, read once at start-up (`ip27/hal/src/exports.rs`, `direct_map`), and `HalGetAdapter` ignores the bus. A card behind the carrier's Bridge DMAs through that Bridge's own direct-map register, which the HAL never reads or sets. If the two differ the ring is read from the wrong address, and the HAL needs a per-bus direct map. This is the likely first failure.
- **The add-in IOC3.** No run has had `ioc3kbd.sys` on a carrier IOC3, or the HAL's resource assignment for it on bus 1 (an Origin 300 IOC3 on bus 1 works, on the IP35 HAL).
- The screen hashes are copied from `origin2000-audio` (same display, same NT), not taken from a run.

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

QEMU models it, newer than this page's first reading (2026-11-28): `sgi-dm8` (`hw/audio/sgi-dm8.c`, manual page `sgi-dm8.rst`, qtest `sgi-dm8-pic`) is an ICE1724 PCI device with two variants, `dm8` (the Revolution 7.1 wiring: AK4381 and AK4355 on the GPIO pins, a configuration EEPROM, subsystem ID `1412:3630`) and `ac97` (for the Tezro tower's onboard audio, inferred to be the same controller on its AC'97 link); it plays the interleaved and S/PDIF playback engines to a host audiodev and captures the first record engine from it. A further commit wires the Tezro tower's onboard audio behind a TI PCI2050 bridge. The model is on QEMU branches (`kasync-base` `3a2aeac067e` carries the card and its page; the Tezro wiring is `4373acc3e74` on `inferno2007-onyx2`), and none of the builds that exist also has the little-endian PIC (`e5558ae9d39`, QEMU an earlier change) the Origin 350's NT checks need, so no build runs both. iris has none. The model's page lists its approximations (soft reset, EEPROM image, converter behaviour); it is a test bench, not a specification.

#### What the IP35 machines carry (2026-11-28)

From chips (`software/kernel/audio-drivers.md`, `audio-survey.md`, `devices/dm8`, `devices/ice1724`, `devices/rad1`; the IP34 and IP35 platform pages and the system controller notes say nothing of audio) and SGI's own documents:

| Machine | Audio | Grade | QEMU model |
|---|---|---|---|
| Fuel | no onboard audio (hardware guide 007-4480-001 p. 28). Owners add cards: `MAD revision 1` (DM8) in 13 of 36 captures, a Creative PCI card (EMU10K2, three functions on one slot) in 6, no RAD | established (the guide), observed (captures); that SGI supports the DM8 here is unknown | `sgi-dm8` in head E's first free slot |
| Origin 300 | none onboard and no audio option in its documents; one of 10 captures lists a Creative card | observed | none for it; `sgi-rad1-pci` would fit any slot |
| Origin 350, Onyx 350, Onyx4 | the DM8 as an option (SGI note 007-4077-001 names all three as tested hosts); the RAD PCI Digital Audio Board (board 13) in 3 of 12, 5 of 10 and 2 of 3 captures; the Origin 350 guide has no audio text | established (note), observed (captures) | `sgi-dm8` and `sgi-rad1-pci`, on any free PCI slot of a PIC head |
| Tezro rackmount | the DM8 as an option (007-4643-003 p. 34) | established | as above |
| Tezro tower | onboard audio on the I/O daughtercard (007-4564-001 p. 32: four RCA jacks, a speaker-power port, two 3.5 mm jacks): `MAD revision 1` in captures; a RAD board (13.0) on the option buses in 5 of 17 | established for the jacks, inferred that the controller is the ICE1724 on an AC'97 link | `sgi-dm8,variant=ac97` behind the TI bridge (branch only) |

Nothing here has a driver or a check, so the Origin 350 has no audio (2026-11-29):

- No `ice1724.sys` exists. Writing it needs the vendor data sheet and chips for the controller, the DM8 recipe from chips and Linux's `revo.c` for the converters, the EEPROM, and an interrupt on the PIC.
- No QEMU build carries both the `sgi-dm8` model and the little-endian PIC. The model is on `kasync-base` and the PIC mode is QEMU an earlier change, so a driver would have nothing to run on.
- The shorter route is untried: `rad1.sys` on a PCI Digital Audio Board (board 13) in a free slot of an Origin 350. QEMU's `sgi-rad1-pci` fits any free slot of a PIC head, so a model exists. Two things stand between it and a run. The Origin 350 checks boot SGI's stock PROM 6.210 payload through the chain loader, and that payload was not available when this was written. And the IP35 HAL's PCI resource assignment (configuration space, the BAR0 window, the DMA swap setting, the interrupt pin) has only run for the IO9's devices and the VGA fixture, never for an audio card on a PIC bus.
- `rad1.sys` no longer looks on bus 0 only. It scans from bus 0 upward and stops at the first bus the HAL does not answer ([section 6](#6-rad1-octane-origin-2000-mediaio-and-the-pci-board)). The IP35 HAL answers bus 0 (head E's slots) and bus 1 (head F's, with the IO9) and nothing above, so the scan reaches a card in either head. That removes the bus as an obstacle and nothing else: the scan is host-tested over a fake fabric and has not run off bus 0 in a guest, and it leaves the stock PROM payload and the resource assignment open.

Next step: an `origin350-audio` check (name a placeholder) modelled on `origin200-audio`: the Origin 350 desktop with an `sgi-rad1-pci` in a free slot, `rad1.sys` installed, and a known WAV played in the guest. A "RAD1 on PCI bus N" line in the log and a capture equal to the source close the RAD1 route. If the HAL's assignment fails, the fix is in the IP35 HAL. The ICE1724 route closes only when `ice1724.sys` is written and a QEMU build carries both the DM8 and the PIC; that is a QEMU rebase, which this repository records and does not do.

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
| Model with a capture path | QEMU, set `audiodev` | iris, `IRIS_AUDIO_DUMP` | QEMU | QEMU, on branches without the IP35 little-endian PIC |
| Machine state in NT | green desktop checks | green on iris | emulator-only or unbuilt | unbuilt |

The rule: HAL2 second when iris offers a capture path by the time the O2 driver lands, RAD1 second otherwise. RAD1's model is
more ready and its evidence is worse. iris did offer one, and HAL2 was built second.

Requests this page implies:

- To graphics-arch: a second reading of RAD1's board 12 and board 7 start-up writes by a reader who did not write the QEMU model. Ruling 24 routes it there. (The HAL2 page
  this list first asked for is in chips.)
- To the iris owner, for HAL2, none is needed for the capture. Two would make the proof stronger: play a PBUS channel set up as an 8-bit device by assembling halfwords
  from bytes in the order HAL2's `dma_end` gives (the layout Linux and NetBSD use), raise the PBUS channels' descriptor interrupt on INT3 local 1 bit 4 so an interrupt driver can run.
  Both are emulator gaps, not driver faults; the first would let both layouts be tried.
- To the iris owner, for HAL2 recording (read at iris `0c410fe8c`, 2026-11-29): codec B writes zero words into its PBUS channel at the codec's rate (`arm_codecb`) and takes no input, and `iris-audio`'s input stream has no backend, so there is no way to feed the Indy a signal. The ask: let codec B take its frames from a looped WAV (as the QEMU O2 and Octane inputs do) or a host capture device, at the rate its generator selects, in the layout codec A's output reads (a 32-bit word per sample, 16 bits at 23:8). Until then the Indy has no wave in and no `[record]` pass in `indy-audio`; the driver and crate are not written for it.
- To QEMU: no change is needed for a wired `audiodev`. The O2 and the Octane need none: `-global sgi-mace.audiodev=ID` reaches the O2's device (the `o2-audio` check uses it) and `-global sgi-rad1-octane.audiodev=ID` the Octane's RAD1 (the `octane-audio` check uses it). `-global sgi-rad1-audio.audiodev=ID` reaches the Origin 2000's MediaIO (`origin2000-audio`) and `-global sgi-rad1-pci.aes-audiodev=ID` the PCI board's AES3 output (`origin200-audio`).
- To QEMU's owner, for a check that tests the rate: the MediaIO (`sgi-rad1-audio`) and the PCI card (`sgi-rad1-pci`) play their outputs at a fixed 44.1 kHz and store the clock generator registers (`0xa4` to `0xb4`, which the model leaves unimplemented) without acting on them, so a driver's generator words for 48 kHz or 22.05 kHz cannot be told from wrong ones on them, as they can on the Octane's type. The ask: let the MediaIO analog output and the PCI card's AES3 output follow the generator the control word selects (generator 1 for the analog output, 2 for AES3), as `sgi-rad1-octane` does for the analog pair, so `origin2000-audio` and `origin200-audio` can play a 48 kHz signal and fail on a wrong divisor.
- Settled by [D-0038](../decisions/D-0038-audio-names-and-sound-acceptance.md), 2026-11-27: the crate and `.sys` names (section 3),
  and sound counts toward acceptance on every machine that has audio.

## 10. Versions read

| Source | Revision |
|---|---|
| chips (reverse-engineering repository) | `7cd5dd46`: `devices/mace`, `devices/rad1`, `devices/dm8`, `devices/ice1724`, `devices/ak4381`, `devices/ak4355`, `devices/emu10k2`, `devices/hal1`, `devices/hollywood-dsp`, `platforms/ip20/audio*.md`, `platforms/ip22/prom-software.md`, `software/kernel/audio-drivers.md`, `audio-survey.md` |
| QEMU `sgi-origami` | `b5d0e2ed`: `docs/system/mips/sgi/hardware/mace.rst`, `ad1843.rst`, `rad1-audio.rst`, `sonic-hdsp.rst`, `hw/mips/sgi/mace-audio.c`, `hw/audio/sgi-rad1-audio.c` |
| OpenBSD sgi branch | `2df91d80c104`: `sys/arch/sgi/dev/mavb.c`, `mavbreg.h` |
| NetBSD | `07004b2a9dac`: `sys/arch/sgimips/hpc/haltwo.c`, `haltworeg.h`, `haltwovar.h`, `hpc.c` (the `haltwo` table entry) |
| Linux | `db2ddb871435`: `sound/mips/hal2.c` (first 130 lines), `sound/pci/ice1712` named, not read |
| iris | `8a9de6c8`: `docs/hal2.md` (first 200 lines, read for the model's behaviour only). `indy/nt` `2311cb13d` and `spike/indy-ps2-tab` `5919f98f4`: `src/dev/hal2.rs`, `audio_dump.rs`, `host_audio.rs`, the `[audio]` configuration and the PBUS read path of `hpc3.rs`, read for what the bench does; its note on the volume registers (`clanker/devices/hal2-cs4216-volume-and-clocking.md`, first 60 lines) is why the volume starts at full, which is an unknown here |
| chips, HAL2 | `acee8eb5` (`8d628e88`): `devices/hal2` README, `registers.md`, `registers-extra.md` |
| Library documents | AD1843 data sheet rev 0 (`library/cache/audio/ad1843-rev0-1996.pdf`), MACE specification rev 2.0, HPC3 chip specification (page 2 read) |

Read in full: NetBSD `haltwo.c`, OpenBSD `mavb.c` and `mavbreg.h`, the QEMU `ad1843.rst`, `mace.rst` and `rad1-audio.rst`
(`rad1-audio.rst` through its channel section), and the chips pages named above (`rad1` register pages in part). Read in part: Linux
`hal2.c`, iris `docs/hal2.md`, the HPC3 specification (page 2). Not read: the HPC3 PBUS chapter, the MACE specification and AD1843
data sheet themselves (the QEMU pages and chips quote them), the VIA ICE1724 data sheet, NetBSD `haltworeg.h` and `mavb.c`, Linux
`hal2.h`, `sgio2audio.c`, `ad1843.c` and the RAD1 posting, iris code, and the NT 4.0 DDK. The chips mirror was fetched on
2026-11-27 to read `7cd5dd46`.
