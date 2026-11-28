# audiotool

`audiotool.exe`: a Win32 test program the audio boot checks start from the Run box. `audiotool rec RATE` records about three seconds of 16-bit stereo from the first wave-in device through winmm (`waveInOpen`, sixteen buffers of 16 KiB, `waveInStart`, polling each buffer's done flag, `waveInStop`) and writes `D:\rec.wav` and, with each call's answer and each buffer's byte count, `D:\audiorec.txt`; the same API path `sndrec32` uses, without its window. `audiotool mix LEFT RIGHT` opens the first mixer (`sgimix.dll`), finds the speakers' volume control by type, sets it to the two 16-bit values and reads it back through the mixer and through `waveOutGetVolume`, writing each call's return code and value to `D:\audiotool.txt` for the host to read from the disk image (the check's `audiotool.txt`). It links `kernel32` and `winmm` only (`mix`: `mixer*` and `waveOutGetVolume`; `rec`: `waveIn*`).

**Build.** `tools/build drivers` runs `build.sh` (target `mipsel-nt-user`).
