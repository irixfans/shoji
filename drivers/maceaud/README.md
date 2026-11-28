# maceaud

`maceaud.sys`, the NT 4.0 wave-out driver for the O2's MACE audio interface and AD1843 codec. The chip logic and the buffer queue are in [`crates/mace-audio`](../../crates/mace-audio) and run on the host; this crate is the NT glue.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/maceaud/build.sh
```

**What NT's sound path asks for** (read from the shipped NT 4.0 MIPS `mmdrv.dll` and `winmm.dll` and the DDK headers `ntddwave.h`, `ntddsnd.h`, `ntddmix.h`; no source):
- `winmm` loads `mmdrv.dll` for the `wave`, `midi` and `aux` values of the `Drivers32` key (the Jazz-made install already has them). `mmdrv` counts a device by trying to open `\\.\WaveOut0`, `\\.\WaveOut1` and so on, so the driver makes `\Device\WaveOut0` and the link `\DosDevices\WaveOut0`, and has to be running before the first `waveOutGetNumDevs` (system start).
- A handle opened for read asks questions (`IOCTL_WAVE_GET_CAPABILITIES`, `IOCTL_WAVE_QUERY_FORMAT`, `GET_VOLUME`); one opened for write plays. `SET_FORMAT` and `QUERY_FORMAT` take a `PCMWAVEFORMAT` (16 bytes) or a `WAVEFORMATEX`. Each `waveOutWrite` is a `WriteFileEx` on the device that stays pending until its bytes have played. Pause, restart and reset are `SET_STATE` with `WAVE_DD_STOP`, `PLAY` and `RESET`; the position is `GET_POSITION`; the volume is `SET_VOLUME` and `GET_VOLUME` with a 32-bit value a side. Pitch and playback rate are never sent when the capabilities do not claim them.
- There is no mixer in `mmdrv`: a mixer is a separate user-mode DLL per card (`sndblst.dll`, `sndsys32.dll`: `mxdMessage`) over `\Device\MMMix`. This driver has none, so `sndvol32` finds no mixer device.

**Design.** The ring block (3 rings of 4 KiB, 32 KiB aligned for the base register) is a common buffer from the HAL, uncached. Playback starts when the first buffer arrives: the driver fills the ring from the queued buffers (8 and 16 bit, mono and stereo, widened to the 16-bit stereo frames the ring carries) and arms the channel's threshold interrupt, ISA bit 4 (bus level 36 through `HalGetInterruptVector`). The interrupt routine turns the condition off, which follows the ring level and would fire again at once, and queues a DPC that fills the ring again and completes the buffers that have played. The last buffer's end is found with the "empty" threshold. A buffer completes when the ring has drained past its last frame, so the position and the completions follow the chip's read pointer.

**Not done:** wave-in (the capture ring and `\Device\WaveIn0`), the mixer, MIDI and the Multimedia applet's Add button (`oemsetup.inf`). The service key is added by `origint/guest/bigdisk.sh` (`AUDIO_SYS`).

**Unsure.** Registers are read and written as the HAL's byte-order rule says (`crime::rule`); how the O2's little-endian CPU sees the ring is an approximation (see the crate README). Which output the connectors use is unknown.

Run: `tools/bootcheck/boot o2-audio` plays a known WAV through mplay32 and compares what QEMU's wav backend captured.
