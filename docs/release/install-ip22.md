# Indy: Windows NT 4.0

For the SGI Indy (IP24, R4400) on the iris emulator. It has only run in emulators, never on a real Indy.

`VERSION` in the file names below is to be filled in at release.

## Run the ready-made disk

Download these from [shoji.irix.fans/downloads](https://shoji.irix.fans/downloads/):

- `shoji-VERSION-iris-linux-x86_64.tar.gz`, the emulator
- `shoji-VERSION-ip22.tar.gz`, the firmware
- `shoji-VERSION-nt4-indy.chd`, a disk with Microsoft's Windows NT 4.0 Workstation installed

Unpack both archives. Copy `iris` and the disk into the `shoji-VERSION-ip22` folder, and run this there:

```
echo 'devices = []' > iris.toml
./iris --machine indy_ip24 --prom firmware/devarc/flash-indy.bin --nvram nvram.bin --scsi2 shoji-VERSION-nt4-indy.chd
```

You need no SGI PROM. The firmware is our own.

iris writes your changes back into the disk file, so keep a copy of the download. The disk logs on as Administrator with no password:
do not connect it to a network you care about.

The disks are not published yet, and no test has booted a CHD. The tests booted the same firmware with a raw disk file.

The emulator needs Linux on x86-64 with glibc 2.39 or newer and a libstdc++ that has `GLIBCXX_3.4.30`.

## What works

- Installing NT from your own CD, and starting the installed system to the desktop
- Restart
- Network (tested with ping only)
- Sound playback and volume
- Newport graphics at 1280 x 1024, 8 bits, with accelerated drawing
- OpenGL (one test scene, geometry done by the CPU)
- Crash dumps

Network, sound, graphics, restart and crash dumps were tested starting from the rebuilt PROM. The firmware used above has been tested for
installing and for reaching the desktop.

## What does not work

- Shut Down sometimes stops before the machine is off.
- No sound recording.
- No R5000 Indy.
- No 24-bit colour.
- Going back to IRIX fails.

[Known issues](known-issues.md) has the rest.

## Install from your own CD

You need:

- A Windows NT 4.0 Workstation for MIPS CD image: build 1381 with Service Pack 1.
- The iris and `ip22` archives above.

### Make the install CD

Run this in the `shoji-VERSION-ip22` folder:

```
bin/sgimkiso --machine ip22 --nt-iso NTWKS40A.iso --drivers built -o ip22.iso
```

`sgimkiso` copies your CD, adds our HAL and drivers and writes a new ISO. Your CD is not changed.

With `--disk nt.raw` it also writes a 2 GiB disk, and Setup runs unattended. Without it you start from a blank disk and answer Setup's
questions.

### Choose the firmware

| Firmware | Good | Bad |
|---|---|---|
| Bring-up firmware (`devarc`), ours | No SGI PROM needed | Never tried with a real monitor |
| Rebuilt PROM, a tech preview | Starts little-endian from power-on | Needs your SGI PROM, and most of the result is still SGI's code |

SGI's own PROM with a chain loader does not work on the Indy: the PROM switches the processor back to big-endian.

### Install with the bring-up firmware

```
echo 'devices = []' > iris.toml
truncate -s 2G nt.raw
./iris --machine indy_ip24 --prom firmware/devarc/flash-indy.bin --nvram nvram.bin --scsi2 nt.raw --cdrom4 ip22.iso
```

Then follow [Setup on a blank disk](#setup-on-a-blank-disk).

### Install with the rebuilt PROM

You need SGI's IP24 PROM 5.3 Rev B10,
[ip24prom-5.3revb10.bin](https://origami-dist.irix.fans/prom/ip24prom-5.3revb10.bin), and Python 3.11 or newer.

Join it with our parts, then check the result:

```
python3 -I join/tools/pack/ip22dual.py image ip24prom-5.3revb10.bin firmware/rebuilt-prom/ip24prom-le.elf firmware/rebuilt-prom/layer-ip22.bin firmware/rebuilt-prom/ip24unpack.elf flash.bin
python3 -I join/tools/pack/ip22dual.py check flash.bin ip24prom-5.3revb10.bin firmware/rebuilt-prom/ip24prom-le.elf firmware/rebuilt-prom/layer-ip22.bin firmware/rebuilt-prom/ip24unpack.elf
```

Tell the machine to start NT, little-endian:

```
python3 -I join/tools/bootcheck/bootcheck indy-nvram-seed nvram.bin --os-type nt
python3 -c "import sys; sys.stdout.buffer.write(b''.join(w.to_bytes(2, 'big') for w in [0xfbff] + [0xffff] * 127))" > nvram.bin.cpu-eerom
```

Start the machine:

```
echo 'devices = []' > iris.toml
truncate -s 2G nt.raw
./iris --machine indy_ip24 --prom flash.bin --nvram nvram.bin --scsi2 nt.raw --cdrom4 ip22.iso
```

### Setup on a blank disk

1. The firmware starts `arcinst` from the CD. Its menus are on serial port B, on the socket named by `serial_socket_b` in iris's config.
   Choose Configure Partitions, create the system partition and let it format.
2. Text-mode Setup finds our HAL and the display by itself.
3. GUI-mode Setup asks for a name, CD key, computer name and Administrator password. After the third digit of the CD key's first box,
   press Tab.
4. On the network page, press Start Search, then Select from list, and pick "SGI Seeq 8003 Ethernet Adapter".
5. Setup restarts twice. When the desktop appears, start iris without `--cdrom4` from then on.

### If it does not start

- The rebuilt PROM boots IRIX or shows a menu: iris is not reading the `nvram.bin` you prepared.
- iris reads `nvram.bin.cpu-eerom` from beside `nvram.bin`. Without it the rebuilt PROM starts big-endian.
