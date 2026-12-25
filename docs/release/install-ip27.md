# Origin 200 and Origin 2000: Windows NT 4.0

For the SGI Origin 200 and Origin 2000 (IP27) on QEMU. It has only run in emulators, never on a real Origin.

`VERSION` and `QEMU-VERSION` in the file names below are to be filled in at release.

## Run the ready-made disk

Download:

- QEMU: release `sgi-origami-QEMU-VERSION` from [qemu-sgi-origami](https://github.com/jamesbraid/qemu-sgi-origami/releases), Linux x86-64
- `shoji-VERSION-ip27.tar.gz`, the firmware, from [shoji.irix.fans/downloads](https://shoji.irix.fans/downloads/)
- `shoji-VERSION-nt4-origin200.chd` or `shoji-VERSION-nt4-origin2000.chd`, a disk with Microsoft's Windows NT 4.0 Workstation installed,
  from the same page

Unpack the archive, copy the disk into the `shoji-VERSION-ip27` folder, and run this there:

```
qemu-system-mips64 -M origin200 -m 128M -smp 1 -bios firmware/devarc/flash-origin200.bin -S \
  -drive if=none,id=d0,file=shoji-VERSION-nt4-origin200.chd,format=chd -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 \
  -device VGA,romfile=,addr=5 -monitor stdio
```

QEMU stops before the first instruction. At the `(qemu)` prompt, set the byte order and go:

```
qom-set /machine x-cpu-byte-order little
cont
```

A restart from Windows brings the machine back big-endian, so type both lines again.

For an Origin 2000, use its disk, `flash-origin2000.bin`, and `-M origin2000,topology=origin2000-deskside,nodes=1,baseio-preset=io6g`.

You need no SGI PROM. The firmware is our own.

QEMU writes your changes back into the disk file when it exits, so keep a copy of the download. The disk logs on as Administrator with no
password: do not connect it to a network you care about.

The disks are not published yet, and no test has booted a CHD. The tests booted the same firmware with a raw disk file.

## What works

- Installing NT from your own CD, and starting to the desktop
- Disk, keyboard and mouse
- Network (tested with ping only) and serial
- Sound playback and volume, with a RAD1 or the PCI Digital Audio Board
- A VGA card or a RAD4 board as the display (no 3D acceleration)
- IMPACT on the Origin 2000 and InfiniteReality on the Onyx2: Windows installs and reaches the desktop
- Crash dumps on the Origin 200

Network, serial and crash dumps were tested with the bring-up firmware. Sound was tested with SGI's PROM and our chain loader.

## What does not work

- Two processors or two nodes: some starts fail.
- No sound recording.
- No drawing or OpenGL tests of IMPACT or InfiniteReality have passed.
- No USB.
- Going back to IRIX.

[Known issues](known-issues.md) has the rest.

## Install from your own CD

You need:

- A Windows NT 4.0 Workstation for MIPS CD image: build 1381 with Service Pack 1.
- QEMU and the `ip27` archive above.

### Make the install CD

Run this in the `shoji-VERSION-ip27` folder:

```
bin/sgimkiso --machine ip27 --nt-iso NTWKS40A.iso --drivers built -o ip27.iso
```

`sgimkiso` copies your CD, adds our HAL and drivers and writes a new ISO. Your CD is not changed.

With `--disk nt.raw` it also writes a 2 GiB disk, and Setup runs unattended. Without it you start from a blank disk and answer Setup's
questions.

### Choose the firmware

| Firmware | Good | Bad |
|---|---|---|
| Bring-up firmware (`devarc`), ours | No SGI PROM needed. Installs on every machine | Not what a real machine runs. You set the byte order by hand |
| SGI's PROM and our chain loader | SGI's firmware does the work | Needs SGI's PROM. Setup has run this way on a one-processor Origin 200 only |
| Rebuilt PROM, a tech preview | No loader | Needs SGI's PROM. Origin 200 only, tested in one run |

SGI's PROMs:

- [ip27prom-6.156.img](https://origami-dist.irix.fans/prom/ip27prom-6.156.img), the processor PROM
- [io6prom-6.156.img](https://origami-dist.irix.fans/prom/io6prom-6.156.img), also needed for the Origin 2000

### Install with the bring-up firmware

```
truncate -s 2G nt.raw
qemu-system-mips64 -M origin200 -m 128M -smp 1 -bios firmware/devarc/flash-origin200.bin -S \
  -drive if=none,id=d0,file=nt.raw,format=raw -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 \
  -drive if=none,id=c0,file=ip27.iso,media=cdrom,readonly=on -device scsi-cd,bus=scsi.0,scsi-id=4,drive=c0 \
  -device VGA,romfile=,addr=5 -monitor stdio -serial telnet:127.0.0.1:4321,server=on,wait=off
```

Type the `qom-set` and `cont` lines, and connect to the serial console with `telnet 127.0.0.1 4321`. Setup restarts twice: type the lines
again each time.

Leave out `truncate` if `sgimkiso --disk` made your disk. Other machines:

| Machine | `-M` | Also |
|---|---|---|
| Origin 200, two processors | `origin200` | `-smp 2` |
| Origin 2000 | `origin2000,topology=origin2000-deskside,nodes=1,baseio-preset=io6g` | `flash-origin2000.bin` |
| Origin 2000, two nodes | `origin2000,topology=origin2000-deskside,nodes=2,baseio-preset=io6g` | `-smp 2 -m 256M`, `flash-origin2000.bin` |

On a blank disk:

1. The firmware starts `arcinst` from the CD on the serial console. Choose Configure Partitions, create the system partition and let it
   format.
2. Text-mode Setup finds our HAL by itself.
3. GUI-mode Setup asks for a name, CD key, computer name and Administrator password. After the third digit of the CD key's first box,
   press Tab.

### Start through SGI's PROM

1. Start QEMU with SGI's PROM and the loader's boot disk (`boot-origin2000.img` for the Origin 2000):

   ```
   qemu-system-mips64 -M origin200 -m 128M -smp 1 -bios ip27prom-6.156.img \
     -drive if=none,id=d0,file=nt.raw,format=raw -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 \
     -drive if=none,id=b0,file=firmware/chain-loader/boot-origin200.img,format=raw,snapshot=on -device scsi-hd,bus=scsi.0,scsi-id=2,drive=b0 \
     -device VGA,romfile=,addr=5 -serial stdio
   ```

   For an Origin 2000, add `,io-prom=io6prom-6.156.img` to its `-M`.
2. At the PROM menu choose 5, Enter Command Monitor, and run `boot -f dksc(0,2,8)shim install`. The machine resets.
3. Choose 5 again and run `boot -f dksc(0,2,8)shim commit`. NT starts. Add ` 2` to both commands on a two-node Origin 2000.

The loader rewrites the machine's boot flash. With `-bios` that lasts until QEMU exits, so do this at each start.

### Start from the rebuilt PROM

This needs Python 3.11 or newer. SGI's file has a 4096-byte header in front of the PROM code, which the first line removes.

```
tail -c +4097 ip27prom-6.156.img > ip27.payload
python3 -I join/tools/pack/freelink.py image ip27 ip27.payload firmware/rebuilt-prom/ip27prom-le.elf ip27.le.img ip27.le.map
python3 -I join/tools/pack/freelink.py check ip27 ip27.payload ip27.le.img ip27.le.map firmware/rebuilt-prom/ip27prom-le.elf
python3 -I join/tools/pack/ip27le.py image ip27.le.img firmware/chain-loader/layer-origin200.bin flash.bin --origin200
python3 -I join/tools/pack/ip27le.py check flash.bin ip27.le.img firmware/chain-loader/layer-origin200.bin --origin200
python3 -c 'import sys; sys.stdout.buffer.write(open("flash.bin", "rb").read().ljust(1 << 20, b"\xff"))' > flash.raw
```

Start `-M origin200,node0-flash=flash` with `-blockdev driver=file,filename=flash.raw,node-name=flash` in place of `-bios`. Install as with
the bring-up firmware, without the `qom-set` lines.
