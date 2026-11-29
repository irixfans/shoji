# The stock NT 4.0 MIPS sound path

What `winmm.dll` and `mmdrv.dll` expect of a kernel wave device, for [maceaud](../../drivers/maceaud/README.md) and the other audio drivers of the [audio design](../designs/audio.md). Every fact is rated observed (read from a shipped file) unless it says otherwise.

**Sources.** The NT 4.0 Workstation MIPS CD (`NTWKS40A.iso`, build 1381) files `MMDRV.DL_`, `WINMM.DL_`, `SNDSYS32.DL_`, `SNDBLST.DL_`, `SNDVOL32.EX_`, `SNDREC32.EX_`, `MPLAY32.EX_` and `MMSYS.CP_`, expanded and read as strings, import tables and MIPS disassembly of `mmdrv.dll`; the NT 4.0 DDK (`ddk40x`) headers `ntddwave.h`, `ntddsnd.h`, `ntddmix.h`, `soundcfg.h`, `devioctl.h` and `ntddk.h`; the registry of the Jazz-made install the boot checks use. No Windows source, the Windows Research Kernel or DDK sample source was opened.

## Registry

- `HKLM\Software\Microsoft\Windows NT\CurrentVersion\Drivers32` of the install has `wave=mmdrv.dll`, `midi=mmdrv.dll`, `aux=mmdrv.dll`, `wavemapper=msacm32.drv` and `midimapper=midimap.dll`, and the ACM codecs. With the stock client a new wave driver needs no entry of its own: `mmdrv.dll` is the user-mode client of every kernel wave device. Our per-chip DLL takes the `wave`, `aux` and `mixer` values instead and leaves `midi` to `mmdrv.dll`.
- `winmm.dll` also holds the value names `mixer`, `wavemapper`, `midimapper` and `auxmapper`. The mixer is not in `mmdrv`: the card configuration DLLs on the CD (`sndblst.dll`, `sndsys32.dll`) export `mxdMessage`, `wodMessage` and `widMessage` beside `modMessage` and `auxMessage`, and `mmdrv.dll` exports no `mxdMessage`. A mixer needs user-mode code of its own, and `sndvol32.exe` says "There are no active mixer devices" without it. The stock card DLLs carry it beside their wave and aux entry points, one DLL per card. Ours do the same: `maceaud.dll`, `hal2.dll` and `rad1.dll` each carry wave, aux and the mixer, and replace `mmdrv.dll` for their chip. The kernel side the DDK describes (`\Device\MMMix` and the control codes of `ntddmix.h`) is optional: a mixer may reach its card any way it likes, which ours do through the wave device's own volume codes ([mixer](#the-mixer)).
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

## The mixer

Read from the shipped `winmm.dll`, `sndblst.dll` and `sndvol32.exe` (disassembly of MIPS code) and the DDK headers `mmddk.h` and `mmsystem.h`, rated observed unless it says otherwise; the Octane run that shows it is in the [octane notebook](../notebooks/octane.md).

- **Finding the driver.** At start `winmm` tries the `Drivers32` values `mixer`, `mixer1`, `mixer2` up to `mixer9`, opens each as an installable driver (so the DLL needs a `DriverProc` that accepts load, enable and open) and takes `mxdMessage` from it with `GetProcAddress`. The function at `0x77fc98f8` of the build 1381 MIPS `winmm.dll` builds the names.
- **The messages.** `mxdMessage(uDeviceID, uMessage, dwInstance, dwParam1, dwParam2)` with `MXDM_GETNUMDEVS` 1, `GETDEVCAPS` 2, `OPEN` 3, `CLOSE` 4, `GETLINEINFO` 5, `GETLINECONTROLS` 6, `GETCONTROLDETAILS` 7, `SETCONTROLDETAILS` 8 (`mmddk.h`) and `MXDM_INIT` 100 (which `sndblst.dll` answers with zero). `MXDM_OPEN` takes a pointer to a `DWORD` in the third argument and stores the new instance through it (`sndblst.dll`'s handler stores the address of a 28-byte block there). The structures are the UNICODE ones (`sndblst.dll` loads its strings with `LoadStringW`; software expectation for the rest).
- **What `sndvol32` asks.** It opens mixer 0, finds the speakers by component type, and reads the volume of each control with `cChannels` of 1 (its code at `0x29f8c40`). `winmm` passes a one-channel read of a two-channel control through to the driver (a trace of the DLL shows it). Its first question about a control is a lookup by type, then one by control id (`MIXER_GETLINECONTROLSF_ONEBYID`) with the line id all ones: a driver that refuses the second as an unknown line gets no value reads at all, and the volume slider stays at its default.
- **No source lines needed.** One destination with a volume control and no source lines opens in `sndvol32` as a single "Speakers" strip with Balance and Volume sliders and a disabled "Mute all" box.
- **Where it lives now.** The Octane run above used a mixer-only DLL, `sgimix.dll`, beside the stock `mmdrv.dll`. The mixer now lives in each chip's own DLL ([`sgiaudio`](../../crates/sgiaudio/README.md): `mxdMessage` beside `wodMessage`, `widMessage` and `auxMessage`), which `winmm` finds through the same `mixer` value; the message handling is carried over unchanged and the DLLs have not run yet.

## What the first proof player needs

`mplay32.exe /play /close FILE` (the registry's own open verb for `MPlayer`, with `mciwave.dll` over `winmm.dll`) and `sndrec32.exe /play /close FILE` both carry the switch strings. The wave mapper (`msacm32.drv`) converts when a device refuses a format, and the CD carries the PCM, IMA, Microsoft ADPCM, GSM 6.10, A-law and mu-law converters.

## The Add button

`mmsys.cpl`'s Devices tab, Add (Alt+A), "Unlisted or Updated Driver" and a directory reads `oemsetup.inf` there. Observed on the Octane (three runs, 2026-11-28, installing `rad1.sys` with the earlier `sgimix.dll`) with the same file layout as the install's own `mmdriver.inf` and the CD's driver disks (`DRVLIB\AUDIO\ESS`): `[Source Media Descriptions]` with a `TAGFILE`, `[Installable.Drivers]` lines `name = 1:FILE.DLL, "types", "description", , ,` and a section named `name` listing the kernel driver `1:FILE.SYS`. The applet copies the DLL to system32 and the section's files to system32\drivers, opens the DLL as an installable driver and sends `DRV_INSTALL` (an answer of `DRVCNF_CANCEL`, which a `DriverProc` that does not know the message gives, is reported as "Cannot load the driver"), and registers the DLL for each type in `Drivers32` (`mixer`, `wave`, `midi`, `aux`; the first free of `mixer`, `mixer1`, ...). It creates no service: the stock sound DLLs import the service control functions and the DLL's `DRV_INSTALL` does that. The per-chip audio DLL's entry lists `wave,aux,mixer` as its types, so one line registers the three values, and its `DRV_INSTALL` creates only its own chip's service; that combination has not run yet. It ends with "The driver has been added. For the new driver to take effect, you must quit and restart Windows NT" with Don't Restart Now as the default.

## Wave in

`mmdrv.dll` serves `waveIn*` through `\Device\WaveIn0`, `WaveIn1` and so on, found by opening each for read as the wave-out devices are. Read from its code and observed on the O2 and the Octane: the control codes are the wave-out set (`SET_FORMAT`, `QUERY_FORMAT`, `GET_CAPABILITIES` returning a `WAVEINCAPSW`, `SET_STATE`, `GET_POSITION`) with `WAVE_DD_RECORD` (3) to start; `waveInStop` is `WAVE_DD_STOP` and the buffer being filled comes back with its bytes recorded; each `waveInAddBuffer` is a `ReadFileEx` that stays pending until the buffer is full; every question opens the device for read, so a driver cannot take ownership on an open. Observed with a 78-byte `WAVEINCAPSW` (the structure of `mmsystem.h` packed, 4 bytes fewer than the output's).

## Not settled

- Whether the Sounds applet needs the mixer for its volume control: untested. (`sndvol32` with no mixer DLL says "There are no active mixer devices" is from the shipped binary's text; with one it works, see above.)
- What winmm's private message `0x802`, sent right after `MXDM_OPEN`, asks for: the DLL answers "not supported", as `sndblst.dll` does, and `sndvol32` works.
- `IOCTL_WAVE_GET_STATE` and `IOCTL_WAVE_PLAY` are in the DDK header but not in `mmdrv.dll`; another client could send them.
- The stock `mipssnd.sys` and `sndsys.sys` were listed, not disassembled.
