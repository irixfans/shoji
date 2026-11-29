# rad1

`rad1.sys`, the NT 4.0 wave driver for the RAD1 audio ASIC on the Octane and Octane2 base board (board 12, PCI revision `0xc0`) and on the Origin 2000's MediaIO daughtercard (board 7, revision `0x70`, Bridge device 7 of the BaseIO-G), and the PCI Digital Audio Board (board 13, revision `0xd0`). The chip logic and the buffer queue are in [`crates/rad1`](../../crates/rad1) and run on the host; this crate is the NT glue. The PCI Digital Audio Board (board 13) has the same chip and no analog part, so on it the wave device plays through the card's AES3 output.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/rad1/build.sh
```

**What NT's sound path asks for** is the same as for [`maceaud`](../maceaud/README.md) (read from the shipped NT 4.0 MIPS `mmdrv.dll` and `winmm.dll` and the DDK headers; the [research note](../../docs/research/nt4-mips-sound-path.md)): `\Device\WaveOut0` with the link `\DosDevices\WaveOut0`, read access for questions and write access for playing, `SET_FORMAT`, `QUERY_FORMAT`, `GET_CAPABILITIES`, `SET_STATE`, `GET_POSITION`, `SET_VOLUME` and `GET_VOLUME`, and each `waveOutWrite` a pended write. The master volume comes from [`sgimix.dll`](../sgimix/README.md) through the volume codes.

**Design.** `DriverEntry` finds the chip by its PCI IDs on bus 0, has the HAL place BAR0 (`HalAssignSlotResources`, which also turns on memory decode and bus mastering), maps it and takes 16 KiB of uncached common buffer for the ring and one status slot. It runs the board 12 start-up, probes the byte order of the engine's DMA writes, programs 44.1 kHz and starts a 10 ms periodic timer. The chip has no interrupt, so the timer's deferred routine is the only clock: it reads the engine's position, tops the ring up from the queued buffers (8 and 16 bit, mono and stereo, widened to 24-bit words in two 32-bit words a frame), writes silence when the queue is empty so the loop never replays old samples, and completes each buffer once the engine has played past its last frame. The output stops when everything queued has played and starts again for the next buffer. Volume is applied to the samples in software, since the hardware gain mapping is unknown.

**Wave in (boards 12 and 7).** A second device, `\Device\WaveIn0` with the link `\DosDevices\WaveIn0`, serves `waveIn*`: the control codes are the same set (`SET_FORMAT`, `QUERY_FORMAT`, `GET_CAPABILITIES` with a 78-byte `WAVEINCAPSW`, `SET_STATE` with `WAVE_DD_RECORD`, `STOP` and `RESET`, `GET_POSITION`) and each `waveInAddBuffer` is a pended `ReadFileEx`. A handle opened for read asks questions on this device too, so the recording is claimed by the file that sets the format. The same 10 ms timer empties the input ring into the queued buffers (frames that arrive with no buffer queued are dropped) and completes full ones; `waveInStop` returns the buffer being filled with what it has. The analog pair shares one clock generator, so a recording cannot change the rate under a stream that is playing. The PCI board (board 13) has no analog input and no wave-in device.

**Install.** [`oemsetup.inf`](oemsetup.inf) is the driver disk the Multimedia applet's Add button reads with `sgimix.dll` (which creates the service when the applet sends `DRV_INSTALL`): `octane-audio-install` installs through the applet and `INSTALL_DISK=... boot octane-audio` runs the audio check on the result.

**Not done:** MIDI and the PCI board's ADAT output and AES3 input. The service key is added by `ip27/guest/bigdisk.sh` (`AUDIO_SYS`, with `AUDIO_SVC=rad1`).

**Unsure.** What a little-endian CPU's DMA looks like to a real RAD1 (the driver probes it at load and logs the result), the ring length the analog engine takes, and everything else the [crate README](../../crates/rad1/README.md) marks. The Octane is emulator-only for NT ([D-0013](../../docs/decisions/D-0013-octane-emulator-only.md)), so this is a test of the driver against QEMU's model; the MediaIO is a real product path, tested the same way.

Run: `tools/bootcheck/boot octane-audio`, `origin2000-audio` and `origin200-audio` (the last with a PCI Digital Audio Board in a fixture slot) play a known WAV through mplay32 and compare what QEMU's wav backend captured.
