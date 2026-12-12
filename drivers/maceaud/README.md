# maceaud

`maceaud.sys`, the NT 4.0 wave driver for the O2's MACE audio interface and AD1843 codec. The chip logic and the buffer queue are in [`crates/mace-audio`](../../crates/mace-audio) and run on the host; this crate is the NT glue.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/maceaud/build.sh
```

**What NT's sound path asks for** (read from the shipped NT 4.0 MIPS `mmdrv.dll` and `winmm.dll` and the DDK headers `ntddwave.h`, `ntddsnd.h`, `ntddmix.h`; no source):
- `winmm` loads `mmdrv.dll` for the `wave`, `midi` and `aux` values of the `Drivers32` key (the Jazz-made install already has them); `maceaud.dll` (below) takes `wave` and `aux` in its place. The client counts a device by trying to open `\\.\WaveOut0`, `\\.\WaveOut1` and so on, so the driver makes `\Device\WaveOut0` and the link `\DosDevices\WaveOut0`, and has to be running before the first `waveOutGetNumDevs` (system start).
- A handle opened for read asks questions (`IOCTL_WAVE_GET_CAPABILITIES`, `IOCTL_WAVE_QUERY_FORMAT`, `GET_VOLUME`); one opened for write plays. `SET_FORMAT` and `QUERY_FORMAT` take a `PCMWAVEFORMAT` (16 bytes) or a `WAVEFORMATEX`. Each `waveOutWrite` is a `WriteFileEx` on the device that stays pending until its bytes have played. Pause, restart and reset are `SET_STATE` with `WAVE_DD_STOP`, `PLAY` and `RESET`; the position is `GET_POSITION`; the volume is `SET_VOLUME` and `GET_VOLUME` with a 32-bit value a side. Pitch and playback rate are never sent when the capabilities do not claim them.
- There is no mixer in `mmdrv`: a mixer is user-mode code that the card's own DLL carries (`sndblst.dll`, `sndsys32.dll`: `mxdMessage`). `maceaud.dll` does the same, below.

**Design.** The ring block (3 rings of 4 KiB, 32 KiB aligned for the base register) is a common buffer from the HAL, uncached. Playback starts when the first buffer arrives: the driver fills the ring from the queued buffers (8 and 16 bit, mono and stereo, widened to the 16-bit stereo frames the ring carries) and arms the channel's threshold interrupt, ISA bit 4 (bus level 36 through `HalGetInterruptVector`). The interrupt routine turns the condition off, which follows the ring level and would fire again at once, and queues a DPC that fills the ring again and completes the buffers that have played. The last buffer's end is found with the "empty" threshold. A buffer completes when the ring has drained past its last frame, so the position and the completions follow the chip's read pointer.

**Wave in.** `\Device\WaveIn0` (link `\DosDevices\WaveIn0`) serves `waveIn*` with the same control codes as the output (a 78-byte `WAVEINCAPSW`, `SET_STATE` with `WAVE_DD_RECORD`, `STOP` and `RESET`, `GET_POSITION`) and a pended `ReadFileEx` for each buffer; a read-only open asks questions, so the recording is claimed by the file that sets the format. The capture channel's half-full interrupt (MACE ISA bit 2, bus level 34) only turns itself off and queues the DPC, which empties the ring into the queued buffers, completes the full ones and arms the interrupt again. The ADCs run on clock generator 2 (IRIX's choice: DAC1 is on generator 1, DAC2 on 3), so a recording does not disturb the output's rate.

**User-mode DLL.** `maceaud.dll` is the one user-mode half of this driver: wave out, wave in, aux and the mixer, in place of the stock `mmdrv.dll` and the mixer DLL we first used (`sgimix.dll`). The code is the [`sgiaudio`](../../crates/sgiaudio/README.md) crate over `drivers/audioglue`, built by `drivers/audioglue/build.sh` from [`drivers/maceaud-dll`](../maceaud-dll/src/lib.rs). The mixer has one destination, the speakers, with a master volume read and written through `IOCTL_WAVE_GET_VOLUME` and `SET_VOLUME`, which here set DAC1's analog gain codes (8 + (65535 - v) * 56 / 65536, 1.5 dB a step). Run on the O2 (2026-11-29, on a stage build of an older main): `o2-audio` passed with it as the only wave, aux and mixer client (wave out, volume through the mixer, wave in).

**Install.** [`oemsetup.inf`](oemsetup.inf) has one entry, `maceaud.dll` with the types `wave,aux,mixer`, and a section that lists `maceaud.sys`. The Multimedia applet's Add button copies both and registers the DLL in `Drivers32`; the DLL's `DRV_INSTALL` creates the `maceaud` service and nothing else needs to. The same route installed the RAD1 on the Octane with the earlier DLL pair; this INF and DLL have not been run on the O2 (the Octane's run, with `rad1.dll`, is the evidence for the route).

**Not done:** MIDI. The boot checks that skip the applet get the service key from `ip27/guest/bigdisk.sh` (`AUDIO_SYS`) and the `Drivers32` values from its `AUDIO_DLL`.

**Unsure.** Registers are read and written as the HAL's byte-order rule says (`crime::rule`); how the O2's little-endian CPU sees the ring is an approximation (see the crate README). The connector map (DAC1: headphone, speaker, side line out; DAC2: rear line out) is inferred; the mixer's one destination is named "Speaker" ("Speaker/Line Out" in full, IRIX's name for DAC1's outputs) and its volume is DAC1's gain.

Run: `tools/bootcheck/boot o2-audio` plays a known WAV through mplay32 and compares what QEMU's wav backend captured.
