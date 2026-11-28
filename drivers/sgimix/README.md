# sgimix

`sgimix.dll`, the mixer driver for the SGI wave devices on NT 4.0 MIPS. The stock `mmdrv.dll` has no mixer, so `sndvol32.exe` says "There are no active mixer devices"; `winmm.dll` loads a mixer driver from the `mixer` value of `Drivers32` (also `mixer1` to `mixer9`) through its `DriverProc` and calls `mxdMessage`. The logic is [`crates/wave-mixer`](../../crates/wave-mixer): one destination (the speakers) with one volume control, read and written through `IOCTL_WAVE_GET_VOLUME` and `SET_VOLUME` on `\\.\WaveOut0`, opened read-only for each call as `mmdrv.dll` opens it for its questions. The one DLL serves `maceaud.sys`, `hal2.sys` and `rad1.sys` alike.

The mixer count is 1 while `\\.\WaveOut0` opens, else 0. No source lines (wave, MIDI, line) and no mute: the cards have one gain each.

**Build.** `tools/build drivers` runs `build.sh` (target `mipsel-nt-user`, imports `kernel32` only, exports `DriverProc` and `mxdMessage`). `SGIMIX_FEATURES=trace` builds a copy that logs every message, its flags, its result and the first fields of its structure to `D:\sgimix.log`, for finding out what a program asks of the mixer.

**Test.** `tools/bootcheck/boot o2-audio` (and the Octane, Origin 2000, Origin 200 and Indy audio checks) install it with `ip27/guest/bigdisk.sh`'s `MIXER_DLL`, run [`audiotool.exe`](../audiotool/README.md) to set the master volume through the mixer API, play the test WAV again and check that the capture's gain follows the setting.
