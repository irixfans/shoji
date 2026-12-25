# O2: Windows NT 4.0

For the SGI O2 (IP32), R5000 or R10000, on QEMU. It has only run in emulators, never on a real O2.

`VERSION` and `QEMU-VERSION` in the file names below are to be filled in at release.

## Run the ready-made disk

Download:

- QEMU: release `sgi-origami-QEMU-VERSION` from [qemu-sgi-origami](https://github.com/jamesbraid/qemu-sgi-origami/releases), Linux x86-64
- `shoji-VERSION-ip32.tar.gz`, the firmware, from [shoji.irix.fans/downloads](https://shoji.irix.fans/downloads/)
- `shoji-VERSION-nt4-o2.chd`, a disk with Microsoft's Windows NT 4.0 Workstation installed, from the same page

Unpack the archive, copy the disk into the `shoji-VERSION-ip32` folder, and run this there:

```
qemu-system-mips64 \
  -M o2,rom-image=firmware/rebuilt-prom/prom.bin,rom-size=524288,rom-offset=0,rom-pad-byte=238,rom-at29c040a-protection=disabled,rom-at29c040a-lower-lock=unlocked,rom-at29c040a-upper-lock=unlocked,emu-id=42,processor=r5000-200mhz-1mb,password-clear-input=0 \
  -cpu R5000,x-r5000-ec=3,x-r5000-ep=5,big-endian=off -m 1G -accel tcg,thread=single -icount shift=4,sleep=off \
  -drive if=none,id=d0,file=shoji-VERSION-nt4-o2.chd,format=chd -device scsi-hd,bus=aic0.0,scsi-id=1,drive=d0 \
  -serial stdio
```

For an R10000 O2 use `processor=r10000-195mhz-1mb` and `-cpu R10000,big-endian=off`. Keep `-icount`: without it the PROM's settings write
can fail.

You need no SGI PROM. `prom.bin` is built from our source and SGI's art, sound and data files.

QEMU writes your changes back into the disk file when it exits, so keep a copy of the download. The disk logs on as Administrator with no
password: do not connect it to a network you care about.

The disks are not published yet, and no test has booted a CHD. The tests booted the same firmware with a raw disk file.

## What works

- Unattended install from your own CD, and starting to the desktop (R5000 and R10000)
- Keyboard and mouse
- Network (tested with ping only)
- Accelerated 2D graphics at 8, 16 and 32 bits
- OpenGL, in software (tested on test scenes only)
- Shut down
- Crash dumps

## What does not work

- Sound: Windows installs the driver, but playback has no current passing test.
- Serial works in most runs. One failed receiving at 115200 baud.
- No USB.
- Going back to IRIX needs firmware that is not in this release.

The emulator is told the CPU is little-endian. What a real O2 CPU module does is not known.

[Known issues](known-issues.md) has the rest.

## Install from your own CD

You need:

- A Windows NT 4.0 Workstation for MIPS CD image: build 1381 with Service Pack 1.
- QEMU and the `ip32` archive above.

### Make the install CD

Run this in the `shoji-VERSION-ip32` folder:

```
bin/sgimkiso --machine ip32 --nt-iso NTWKS40A.iso --drivers built -o ip32.iso --disk nt.raw
```

`sgimkiso` copies your CD, adds our HAL and drivers and writes a new ISO. Your CD is not changed. `--disk` also writes a 2 GiB disk for an
unattended install. Leave it out to partition a blank disk and answer Setup's questions.

### Choose the firmware

| Firmware | Use it for | Limit |
|---|---|---|
| Rebuilt PROM, a tech preview (`firmware/rebuilt-prom/prom.bin`) | Unattended install, and every later start | Cannot write disks, so it cannot partition a blank one |
| Bring-up firmware (`devarc`), ours (`firmware/devarc/flash-o2.bin`) | Installing on a blank disk | A test firmware, not a PROM |

SGI's own PROM with a chain loader does not work on the O2: the CPU module fixes the byte order, and software cannot change it.

### Unattended install

Start QEMU with the command under [Run the ready-made disk](#run-the-ready-made-disk), with this disk and CD in place of the CHD:

```
  -drive if=none,id=d0,file=nt.raw,format=raw -device scsi-hd,bus=aic0.0,scsi-id=1,drive=d0 \
  -drive if=none,id=c0,file=ip32.iso,media=cdrom,readonly=on -device scsi-cd,bus=aic0.0,scsi-id=4,drive=c0 \
```

The PROM waits five seconds for Esc, then runs Setup from the CD. Setup restarts twice.

### Blank-disk install

1. Make the CD without `--disk`, and an empty disk with `truncate -s 2G nt.raw`.
2. Start QEMU as for the unattended install, with `firmware/devarc/flash-o2.bin` in place of `prom.bin`.
3. The firmware starts `arcinst` from the CD on the serial console. Choose Configure Partitions, create the system partition and let it
   format.
4. Text-mode Setup finds our HAL, display, keyboard and mouse by itself.
5. GUI-mode Setup asks for a name, CD key, computer name and Administrator password. After the third digit of the CD key's first box,
   press Tab.
6. On the network page, press Start Search, then Select from list, and pick "SGI O2 MACE Ethernet Adapter".

Starting a disk installed this way with `prom.bin` has not been tested.
