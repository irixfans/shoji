# Visual Workstation 320 and 540 (x86)

[Status overview](README.md)

Windows 2000 SP4 and Windows XP reach their desktops on the Visual Workstation, in emulation (QEMU's `visws540` model). SGI's PROM 1.1005 starts our own OS loader, which reads files, maps the kernel and HAL, builds the boot block and jumps into the kernel. Nothing has run on a real Visual Workstation.

Last checked against the [visws notebook](../notebooks/visws.md) on 2026-11-30, its newest entry. The notebook has no entries for 2026-11-29. The port's directory, notebook and loader are named visws since 2026-11-30 (`a4be4727`); vixnt stays only as the project's name, and the loader image is `arcldrxp.exe`. The checks named below are runs of [`visws/loader/boot-check`](../../visws/loader/README.md). Desktop results are recorded in the notebook as single runs, not as named checks.

## What works now

- **Windows 2000 SP4 desktop through our loader.** Recorded 2026-11-27 with a Windows 2000 test disk. The screen shows the Windows 2000 Professional desktop. The repository keeps the screen and the loader's log up to the kernel's first instruction, not the full boot log to the desktop. Log: [COM2, up to the jump](../notebooks/visws/w2k-our-loader-m4.com2.txt). Screen: [desktop](../notebooks/visws/w2k-our-loader-desktop-20261127.png).

  ![The Windows 2000 desktop through our loader](../notebooks/visws/w2k-our-loader-desktop-20261127.png)

- **Windows XP SP3 desktop on a real XP install.** The install was made on a PC, then moved to the model's disk layout with SGI's patched HAL and boot video. Through our loader it boots with its own registry hive, 2.9 MB in format 1.5, which SGI's loader cannot read. The screen shows the XP desktop. The boot log to the desktop is not in the repository. Screen: [desktop](../notebooks/visws/xp-install-our-loader-desktop-20261127.png). Field-by-field diff of the loader block against SGI's loader, on a compact copy of the same registry: [195 rows, 147 equal, 48 expected, 0 different](../notebooks/visws/xp-install-block-diff-20261127.txt).

  ![The Windows XP desktop through our loader](../notebooks/visws/xp-install-our-loader-desktop-20261127.png)

- **Loader block matches SGI's loader.** On the Windows 2000 disk, the loader's block and SGI's loader's block are compared at the kernel's first instruction: [176 rows, 140 equal, 36 expected, 0 different](../notebooks/visws/w2k-block-diff-20261127.txt). On the XP test disk: [189 rows, 146 equal, 43 expected, 0 different](../notebooks/visws/xp-block-diff-20261127.txt). System Information under both loaders reads `System Model SG540` and `BIOS Version PROM Version 1.1005.SGI`: [ours](../notebooks/visws/w2k-our-loader-winmsd-20261127.png), [SGI's](../notebooks/visws/w2k-sgi-loader-winmsd-20261127.png). The two screens differ in 284 of 307,200 pixels.
- **File reads through the PROM, FAT and ISO 9660.** Check `boot-check` with no mode flags. It reads a 9,973-byte file from the boot disk three ways (by name through the PROM, through the loader's FAT reader on the raw partition, and through its ISO reader on the CD) and compares size and CRC-32 with the host's values. It passed on the second run on 2026-11-28, ending `arcldrxp: exit status 0`. Log: [COM2](../notebooks/visws/loader-m2-selftest-20261128.com2.txt). Screen: [PROM console](../notebooks/visws/loader-m2-selftest-20261128.png).

  ![The loader's file-read output on the PROM console](../notebooks/visws/loader-m2-selftest-20261128.png)

- **Stop screens.** A deliberately wrong boot device name stops the kernel with `0x0000007B` under our loader, on both disks: [Windows 2000](../notebooks/visws/w2k-our-loader-stop-7b-20261127.png), [XP](../notebooks/visws/xp-our-loader-stop-7b-20261127.png). On the XP test disk, both loaders stop with `STOP: 0x0000007F`, a double fault in the kernel's trap entry code, with the same saved state: [ours](../notebooks/visws/xp-our-loader-stop-7f-20261127.png), [SGI's](../notebooks/visws/xp-sgi-loader-stop-7f-20261127.png). The XP test disk is the Windows 2000 disk with XP's kernel and files swapped in, so it does not reach a desktop. The cause of the double fault has since been found (see the known issues).

## How it boots

1. SGI's PROM 1.1005 starts. The model's ARC environment, held in the flash image, names the loader and the boot partition. The keys that choose the boot are timed by `boot-check`: it holds Esc until the PROM's Welcome menu shows, then selects the boot entry.
2. The loader, a Rust `no_std` 32-bit PE, starts as an ARC client. It prints a banner on the PROM console and on the second serial port (COM2), which is the log the checks read.
3. It reads files with the FAT and ISO 9660 readers in [`crates/arcfw`](../../crates/arcfw/README.md).
4. It maps the kernel, the HAL, the boot video and the boot drivers as relocated PE images and snaps their imports. The Windows 2000 disk resolves every import. The test disk's log lists the boot drivers `atapi.sys`, `PartMgr.sys`, `disk.sys` and `Fastfat.sys` among the images it maps.
5. It builds the loader parameter block: the memory list from the PROM, the SYSTEM registry hive read whole from disk, the boot-start drivers in load order, the NLS tables and the OEM font. A hive too big for the first free run goes right after the kernel, as SGI's loader places it.
6. It calls the kernel entry with the block. The kernel then runs to the desktop.

## Firmware

**PROM.** The loader runs under SGI's PROM 1.1005 as the model runs it. It is not our build. The PROM starts the loader at its image base plus the entry address; the loader ships as a plain PE based at `0x300000`. The PROM accepts console writes to file id 1 without an open.

**Loader.** The loader's source is in [`visws/loader`](../../visws/loader/README.md). It reads Microsoft's images as data and was written from the published PE and ARC specifications. No Microsoft loader code was read.

**HAL.** No HAL is built in this repository yet. The kernel runs on the HAL from the boot disk, which SGI's loader also uses.

## Drivers and hardware

| Part | What runs it | State |
|---|---|---|
| Boot and kernel | Our loader, then the Windows kernel | Windows 2000 and XP desktops reached in emulation. Multiprocessor: not yet shown |
| HAL | SGI's HAL from the boot disk | Works in the desktop runs. Our HAL: not started |
| Boot video | `BOOTVID.dll` from the disk, mapped by the loader | Loads. The XP desktop balloon reports a very low colour depth. The desktop driver: not yet shown |
| Boot disk | The kernel's boot drivers (`atapi.sys`, `PartMgr.sys`, `disk.sys`, `Fastfat.sys`) | Works. Every desktop run reads its disk through them |
| Keyboard and mouse | None recorded | Not yet shown |
| Network | None recorded | Not yet shown |
| Sound (PCI Digital Audio Board) | `rad1.sys` and `rad1.dll`, on NT 4.0 SP4 on the 320 model | Partly shown (rerun 2026-12-04, SP4 and SP6a on the 320, SP4 on the 540): the driver loads unpatched and 22.05 kHz, 11.025 kHz and 48 kHz play at their own pitch, but the 44.1 kHz stereo tone is bit-exact in only 2 of 8 plays, with the breaks tied to long gaps between position-register reads (cause not settled). The first guest run, on 2026-11-30, found that the driver did not load (its registry path was never passed to the HAL) and that every format played at 44.1 kHz. Both are fixed on `main` (`8edbe45d`, `506209c4`) and the 2026-12-04 rerun confirms both. Two wave devices and a blue text screen after `net start rad1` are recorded, not fixed: [Octane notebook](../notebooks/octane.md) |
| Serial ports | The loader writes its log to COM2 | The loader's log works. No Windows serial driver recorded: not yet shown |
| Setup | None recorded | Not yet shown. The loader does not build Setup's block |

## Not done yet / known issues

- Nothing has run on a real Visual Workstation. Every result is from QEMU.
- Windows NT 4.0 and XP x64, both named as targets in the [loader README](../../visws/loader/README.md), have no desktop run through our loader in the repository. The [Octane notebook](../notebooks/octane.md) records one NT 4.0 SP4 guest run on the 320 model, the sound driver's first, and its logs are not in this repository.
- The Windows 2000 and XP desktop runs each exist once. The Windows disk checks (`--m3`, `--m4`, `--m4-boot`, `--m5`, `--m5-boot`) need a Windows disk, which is not in the repository, and none was rerun on 2026-11-28.
- The file-read check failed on the first of two runs on 2026-11-28. Its PROM-console screen was blank and the loader's output appeared twice, because the check's key timing let the PROM start the loader a second time. The check now holds Esc until the menu appears. Two runs after that change passed. That is two runs, so no failure rate is known.
- On the file-read check, the loader's read-write open of a FAT file returned status 0 where an earlier survey on the Windows 2000 disk gave 21. Not explained.
- **XP's test disk stopped with `0x7F` under both loaders because of its HAL, not the loader.** The earlier experiment's patch added three queued-lock routines as a section four bytes after the HAL's last discardable section. XP frees the discardable pages once start-up is done, the page it freed held the first stub bytes, and each lock the page-fault handler took then called the stub, which faulted again until the 12 KB kernel stack ran out. With the stub on a page of its own, both loaders end in the session manager (`0xC000021A`, XP's smss on a Windows 2000 registry) and the block diff is unchanged (`1a3c24db`). Why the earlier experiment's QEMU build survived the shared page is not known.
- The XP install's loader block names an INF file, `\WINDOWS\inf\biosinfo.inf`, that the loader does not pass. XP starts without it. The diff expects the three rows it causes.
- Two loader fixes on `main` have no guest run behind them. `1a3c24db` is a finding and a page-aligned stub on the test disk, rechecked on both loaders in the notebook. `70eab12d` (2026-11-30) fixes the loader's clearing of volatile keys: it walked to the end of the file and read the zero bytes a real XP hive leaves after its last bin as a bin, so it returned an error and could not hand that hive over. It now stops at the length the hive's base block gives. It has a host unit test that fails without it and no guest run, so the 2026-11-27 XP desktop run predates it.
- The loader's SYSTEM hive differs from SGI's in volatile key fields, which the loader clears, and in a scratch word, which it leaves. The desktop is reached with that.

## Evidence

All paths are in this repository.

Boot logs (COM2):
- [file reads, 2026-11-28](../notebooks/visws/loader-m2-selftest-20261128.com2.txt)
- [file reads, first run that failed](../notebooks/visws/loader-m2-selftest-first-attempt-20261128.com2.txt)
- [Esc-hold run 1](../notebooks/visws/loader-m2-hold-esc-run1-20261128.com2.txt), [run 2](../notebooks/visws/loader-m2-hold-esc-run2-20261128.com2.txt)
- [Windows 2000, up to the kernel's first instruction](../notebooks/visws/w2k-our-loader-m4.com2.txt)
- [Windows XP test disk, up to the kernel's first instruction](../notebooks/visws/xp-our-loader-m5.com2.txt)

Screens:
- [Windows 2000 desktop](../notebooks/visws/w2k-our-loader-desktop-20261127.png), [XP install desktop](../notebooks/visws/xp-install-our-loader-desktop-20261127.png)
- [Windows 2000 System Information, ours](../notebooks/visws/w2k-our-loader-winmsd-20261127.png), [SGI's](../notebooks/visws/w2k-sgi-loader-winmsd-20261127.png)
- [file reads on the PROM console](../notebooks/visws/loader-m2-selftest-20261128.png), [the blank screen from the failed run](../notebooks/visws/loader-m2-selftest-first-attempt-blank-20261128.png)
- Stop screens: [Windows 2000 `0x7B`](../notebooks/visws/w2k-our-loader-stop-7b-20261127.png), [XP `0x7B`](../notebooks/visws/xp-our-loader-stop-7b-20261127.png), [XP `0x7F`, ours](../notebooks/visws/xp-our-loader-stop-7f-20261127.png), [XP `0x7F`, SGI's](../notebooks/visws/xp-sgi-loader-stop-7f-20261127.png)

Other records:
- [Windows 2000 block diff](../notebooks/visws/w2k-block-diff-20261127.txt), [XP test disk block diff](../notebooks/visws/xp-block-diff-20261127.txt), [XP install block diff](../notebooks/visws/xp-install-block-diff-20261127.txt)
- [key timing and the boot-check fix](../notebooks/visws/boot-check-hold-esc-evidence-20261128.md)

Full history: the [visws notebook](../notebooks/visws.md) and the [loader README](../../visws/loader/README.md).
