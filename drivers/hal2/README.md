# hal2

`hal2.sys`, the NT 4.0 wave-out driver for the Indy's HAL2 audio chip. The chip logic and the buffer queue are in [`crates/hal2`](../../crates/hal2) and run on the host; this crate is the NT glue, shaped as [`maceaud`](../maceaud/README.md) is (the same device, the same control codes, the same buffer handling: see [the sound path note](../../docs/research/nt4-mips-sound-path.md)).

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/hal2/build.sh
HAL2_FEATURES=packed ...   # the 4-byte-frame variant, see the crate README
```

**Design.** `DriverEntry` maps the HPC3 block (`MmMapIoSpace`), takes a page-aligned common buffer (a page of descriptors, then a 64 KiB ring, uncached through the HAL), checks that the HAL set the descriptor byte order to little-endian and brings the chip up. The first buffer of a stream starts the looping ring and a 10 ms kernel timer; there is no interrupt, as in the shipped IRIX driver (its descriptors carry no interrupt bit and its progress is polled). The timer's DPC takes the channel's buffer pointer, silences what the chip has passed, copies the next frames in and completes the buffers it has passed. When everything queued has played and the tail has drained the channel stops and the timer is cancelled. A spin lock shares the player between the dispatch routines and the DPC. The driver prints `hal2: stream closed, frames played N` when the device that played is closed, which the `indy-audio` check waits for.

**User-mode DLL.** `hal2.dll` is this driver's one user-mode half: wave out, aux and the mixer (wave in waits for the driver's, which waits for iris), in place of the stock `mmdrv.dll` and the mixer DLL we first used (`sgimix.dll`). It is the [`sgiaudio`](../../crates/sgiaudio/README.md) crate over `drivers/audioglue`, built by `drivers/audioglue/build.sh` from [`drivers/hal2-dll`](../hal2-dll/src/lib.rs). Run on iris's Indy (2026-11-29, `indy/nt` `2311cb13d`): `indy-audio` passed with it as the only wave, aux and mixer client in two of three runs. The third failed at the first `mplay32` with every wave device in use and was not explained; two reruns of the same tree passed.

**Install.** [`oemsetup.inf`](oemsetup.inf) has one entry, `hal2.dll` with the types `wave,aux,mixer`, and a section that lists `hal2.sys`. The Add button copies both and registers the DLL in `Drivers32`; the DLL's `DRV_INSTALL` creates the `hal2` service. The same route installed the RAD1 on the Octane with the earlier DLL pair; this INF and DLL have not been run on the Indy (the Octane's run, with `rad1.dll`, is the evidence for the route).

**Volume.** `IOCTL_WAVE_SET_VOLUME` is applied to the samples in software (crate README), so what iris's codec reads follows the master volume that `hal2.dll`'s mixer sets through the mixer API.

**Not done:** wave-in (codec B, the same ring the other way; no `\Device\WaveIn0` and no `[record]` pass in the check, because iris's codec B delivers only silence and could not tell a working receive path from a broken one, see the crate README), the AES ports, MIDI and the Indigo2 (its INT2 wiring is a [windy](../../docs/designs/windy-nt-platform.md) open item). The boot checks that skip the applet get the service key from `ip27/guest/bigdisk.sh` (`AUDIO_SYS` with `AUDIO_SVC=hal2`) and the `Drivers32` values from its `AUDIO_DLL`.

**Unsure.** The ring's sample layout, the byte order from this CPU and the volume scale are unknown for the real chip (crate README). The proof is an emulator: iris's HAL2 reads the ring as the shipped IRIX convention has it, so a pass shows the driver and iris agree, not that the chip would.

Run: `tools/bootcheck/boot indy-audio` plays a known WAV through mplay32 and compares iris's recording of what HAL2's codec read with it, frame for frame.
