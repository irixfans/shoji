# sgiaudio

The shared code of the user-mode audio DLLs for the SGI wave devices on NT 4.0: wave out and in (`wodMessage`, `widMessage`), aux (`auxMessage`) and the mixer (`mxdMessage`), over each chip driver's wave device. Windows sits behind a `Sys` trait, so the host tests run the message flow against a fake. `drivers/audioglue` supplies the Win32 half and `maceaud-dll`, `hal2-dll` and `rad1-dll` build it as `maceaud.dll`, `hal2.dll` and `rad1.dll`. The crate was `wave-mixer` while it held only the mixer.

**State.** Run in guests (2026-11-29, on a stage build of an older main): `o2-audio` and `octane-audio` passed with `maceaud.dll` and `rad1.dll` as the only audio client in `Drivers32` (wave out, wave in, the mixer volume), `octane-audio-install` installed `rad1.dll` through the Add button, and `indy-audio` passed two of three runs with `hal2.dll` (the first run failed with every wave device in use, unexplained). `origin2000-audio`, `origin200-audio`, `o2-audio-install` and `indy-audio-install` have not run with the per-chip DLLs.

**Wave and aux.** `wodMessage` and `widMessage` open the chip driver's `\\.\WaveOut0` and `\\.\WaveIn0` and do what the stock `mmdrv.dll` was read to do: questions on a read-only handle, a pended write or read for each buffer, `SET_STATE` for pause, restart, record and reset. Looped playback and pitch are not offered, since no driver claims them. `auxMessage` is one auxiliary device, the output's master volume, over the same volume codes as the mixer.

**Mixer.** The mixer driver interface NT 4.0's `winmm.dll` calls (`mxdMessage`, eight messages) for an SGI wave device whose only control is its volume: one destination, the speakers, with one stereo volume control. The wave device's own `IOCTL_WAVE_GET_VOLUME` and `SET_VOLUME` carry the value, 32 bits a side with the 16-bit mixer value in the high word, which every wave driver here already handles (`maceaud`, `hal2`, `rad1`). Host-tested against a fake wave device.

**Product and chip.** None: the logic is NT 4.0's multimedia driver interfaces (wave, aux, mixer) and serves every wave driver. Which chip a volume change reaches, and how, is each driver's own (O2: the AD1843's DAC1 analog gain; Indy and RAD1: applied to the samples).

**Sources.** The structure layouts and constants are `mmsystem.h` (Visual C++ 4.0 for MIPS) and `mmddk.h` (NT 4.0 DDK); the wave client's use of the device was read from the shipped `mmdrv.dll`; the mixer's message set and open protocol were read from the shipped `sndblst.dll`'s `mxdMessage` (a switch on message and the call that stores the instance through the third argument); `winmm.dll` was read for how it finds the driver (the `Drivers32` values `mixer`, `mixer1` to `mixer9`, then `DriverProc` and `mxdMessage`). No source of Microsoft's was opened ([research note](../../docs/research/nt4-mips-sound-path.md)).

**Unsure.** The mixer structures reach the driver in their UNICODE form: read from the shipped `sndblst.dll`, which loads strings with `LoadStringW`; not otherwise confirmed. Notifications (`MM_MIXM_CONTROL_CHANGE`) are not sent, so a volume control open in one program does not follow a change made in another until it asks again.

**Build and test.** `tools/build -w DIR check` runs the host tests; alone: `tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p sgiaudio`.

**Design and notes.** [Audio design](../../docs/designs/audio.md).
