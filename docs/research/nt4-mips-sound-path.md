# The stock NT 4.0 MIPS sound path

What `winmm.dll` and `mmdrv.dll` expect of a kernel wave device, for [maceaud](../../drivers/maceaud/README.md) and the other audio drivers of the [audio design](../designs/audio.md). Every fact is rated observed (read from a shipped file) unless it says otherwise.

**Sources.** The NT 4.0 Workstation MIPS CD (`NTWKS40A.iso`, build 1381) files `MMDRV.DL_`, `WINMM.DL_`, `SNDSYS32.DL_`, `SNDBLST.DL_`, `SNDVOL32.EX_`, `SNDREC32.EX_`, `MPLAY32.EX_` and `MMSYS.CP_`, expanded and read as strings, import tables and MIPS disassembly of `mmdrv.dll`; the NT 4.0 DDK (`ddk40x`) headers `ntddwave.h`, `ntddsnd.h`, `ntddmix.h`, `soundcfg.h`, `devioctl.h` and `ntddk.h`; the registry of the Jazz-made install the boot checks use. No Windows source, the Windows Research Kernel or DDK sample source was opened.

## Registry

- `HKLM\Software\Microsoft\Windows NT\CurrentVersion\Drivers32` of the install has `wave=mmdrv.dll`, `midi=mmdrv.dll`, `aux=mmdrv.dll`, `wavemapper=msacm32.drv` and `midimapper=midimap.dll`, and the ACM codecs. A new wave driver needs no entry of its own: `mmdrv.dll` is the user-mode client of every kernel wave device.
- `winmm.dll` also holds the value names `mixer`, `wavemapper`, `midimapper` and `auxmapper`. The mixer is not in `mmdrv`: the card configuration DLLs on the CD (`sndblst.dll`, `sndsys32.dll`) export `mxdMessage`, `wodMessage` and `widMessage` beside `modMessage` and `auxMessage`, and `mmdrv.dll` exports no `mxdMessage`. A mixer needs its own user-mode DLL named by a `mixer` value, which the DDK describes with `\Device\MMMix` and the control codes of `ntddmix.h` (`IOCTL_MIX_GET_CONFIGURATION`, `GET_CONTROL_DATA`, `GET_LINE_DATA`, `REQUEST_NOTIFY`). `sndvol32.exe` says "There are no active mixer devices" without one.
- A kernel driver is an ordinary service (Type 1). The DDK's `soundcfg.h` names the values sound drivers read from their `Parameters` key (`Port`, `Interrupt`, `DmaChannel`); none applies to the O2.

## Device names

`mmdrv.dll` carries the strings `\Device\WaveOut`, `\Device\WaveIn`, `\Device\MidiOut`, `\Device\MidiIn` and `\Device\MMAux` and the format `\\.%ls%d`. It skips the first seven characters (`\Device`) of the name and opens `\\.\WaveOut0`, so the kernel driver makes the device `\Device\WaveOut0` and the symbolic link `\DosDevices\WaveOut0` (the DDK's `ntddwave.h` describes the device name rule). The device count is found by opening index 0, 1, 2 and so on, for read access, until an open fails (the function at `0x77fb2388`). The device type is `FILE_DEVICE_WAVE_OUT` (`0x26`).

## How `mmdrv` talks to a wave-out device

- Every question opens the device with `GENERIC_READ`, share mode `FILE_SHARE_WRITE`, no overlapped flag, makes one `DeviceIoControl` call and closes it again. Playing opens it with write access and `FILE_FLAG_OVERLAPPED`, and keeps the handle until `waveOutClose`.
- Buffers move as `WriteFileEx` on that handle (its import table has `WriteFileEx` and `ReadFileEx`, not `IOCTL_WAVE_PLAY`): each `waveOutWrite` is a write that stays pending until its bytes have played, and the completion routine marks the header done.
- The codes it sends, from the immediates in its code, are the `ntddwave.h` set with function numbers in `CTL_CODE(FILE_DEVICE_SOUND = 0x1d, function, METHOD_BUFFERED, access)`: `QUERY_FORMAT` (1), `SET_FORMAT` (2), `GET_CAPABILITIES` (3), `SET_STATE` (4), `GET_POSITION` (6), `SET_VOLUME` (7), `GET_VOLUME` (8), `SET_PITCH` (9), `GET_PITCH` (10), `SET_PLAYBACK_RATE` (11) and `GET_PLAYBACK_RATE` (12). It never sends `GET_STATE`, `PLAY`, `RECORD` or `BREAK_LOOP`.
- `SET_FORMAT` and `QUERY_FORMAT` pass the format as the input buffer: 16 bytes when `wFormatTag` is 1 (PCM), else `18 + cbSize`. A failed `SET_FORMAT` with Win32 error 50 (`STATUS_NOT_SUPPORTED`) becomes `WAVERR_BADFORMAT` (32).
- `SET_STATE` takes one `ULONG`: `WAVE_DD_STOP` (1) for pause, `WAVE_DD_PLAY` (2) for restart, `WAVE_DD_RECORD` (3), `WAVE_DD_RESET` (4).
- `GET_POSITION` returns eight bytes, `SampleCount` and `ByteCount` (`WAVE_DD_POSITION`), and `winmm` gives back the second for `TIME_BYTES` and the first otherwise.
- `SET_VOLUME` and `GET_VOLUME` are eight bytes, a `ULONG` a side with the 16-bit value of `waveOutSetVolume` in the high word.
- `GET_CAPABILITIES` returns a `WAVEOUTCAPSW` (`mmsystem.h`, packed to one byte: 82 bytes, name 32 wide characters at offset 8, formats at 72, channels at 76, support at 78). The formats word names only 11.025, 22.05 and 44.1 kHz; other rates are tried through `QUERY_FORMAT`.

## What the first proof player needs

`mplay32.exe /play /close FILE` (the registry's own open verb for `MPlayer`, with `mciwave.dll` over `winmm.dll`) and `sndrec32.exe /play /close FILE` both carry the switch strings. The wave mapper (`msacm32.drv`) converts when a device refuses a format, and the CD carries the PCM, IMA, Microsoft ADPCM, GSM 6.10, A-law and mu-law converters.

## Not settled

- Whether the Sounds applet needs the mixer for its volume control, and whether `sndvol32` works against a driver with no mixer DLL: untested.
- `IOCTL_WAVE_GET_STATE` and `IOCTL_WAVE_PLAY` are in the DDK header but not in `mmdrv.dll`; another client could send them.
- The stock `mipssnd.sys` and `sndsys.sys` were listed, not disassembled.
