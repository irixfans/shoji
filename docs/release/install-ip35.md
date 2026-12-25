# Origin 300, Fuel, Origin 350, Tezro and Onyx 350: Windows NT 4.0

For SGI's IP35 machines on QEMU. It has only run in emulators, never on real hardware.

`VERSION` and `QEMU-VERSION` in the file names below are to be filled in at release.

## Run the ready-made disk

Download:

- QEMU: release `sgi-origami-QEMU-VERSION` from [qemu-sgi-origami](https://github.com/jamesbraid/qemu-sgi-origami/releases), Linux x86-64
- `shoji-VERSION-ip35.tar.gz`, the firmware, from [shoji.irix.fans/downloads](https://shoji.irix.fans/downloads/)
- the disk for your machine, with Microsoft's Windows NT 4.0 Workstation installed, from the same page:
  `shoji-VERSION-nt4-origin300.chd`, `-fuel.chd`, `-origin350.chd`, `-tezro.chd` or `-onyx350.chd`

Unpack the archive and copy the disk into the `shoji-VERSION-ip35` folder. These commands are for the Origin 300. For the others, see
[Other machines](#other-machines).

Pad the firmware to the size of the flash (once), then start QEMU:

```
python3 -c 'import sys; sys.stdout.buffer.write(open(sys.argv[1], "rb").read().ljust(1476264, b"\xff"))' firmware/devarc/flash-origin300.bin > flash.bin
qemu-system-mips64 -M origin300 -cpu R14000 -m 512M -smp 2 -bios flash.bin -S \
  -device qlogic-isp1040,bus=head-e.0,addr=1,id=isp0 \
  -drive if=none,id=d0,file=shoji-VERSION-nt4-origin300.chd,format=chd -device scsi-hd,bus=isp0.0,scsi-id=1,drive=d0 \
  -device cirrus-vga,bus=head-e.0,addr=2,romfile= -device usb-kbd -device usb-mouse -monitor stdio
```

QEMU stops before the first instruction. At the `(qemu)` prompt, set the byte order and go:

```
qom-set /machine x-cpu-byte-order little
cont
```

A restart from Windows brings the machine back big-endian, so type both lines again.

QEMU writes your changes back into the disk file when it exits, so keep a copy of the download. The disk logs on as Administrator with no
password: do not connect it to a network you care about.

The disks are not published yet, and no test has booted a CHD. The tests booted the same firmware with a raw disk file.

The display is a VGA card. The emulated machines have no SGI graphics by default.

## Other machines

Use the machine's disk and these settings. The disk goes on `bus=scsi.0` with `scsi-id=1`, and you leave out the `qlogic-isp1040` card and
the USB keyboard and mouse.

| Machine | `-M` | `-cpu` | `-m` | `-smp` | Firmware in `firmware/devarc/` | Display |
|---|---|---|---|---|---|---|
| Fuel | `fuel,topology=fuel,nodes=1` | R14000 | 512M | 1 | `flash-fuel.bin` | `-vga none -device VGA,bus=head-e.0,addr=2,romfile=,vgamem_mb=1` |
| Origin 350 | `origin350,topology=origin350-ip53,nodes=1` | R16000 | 2G | 4 | `flash-origin350-tezro-onyx350.bin` | `-device cirrus-vga,bus=pic-pic-head-0.0,addr=2,romfile=` |
| Tezro | `tezro,topology=tezro-ip53,nodes=1` | R16000 | 4G | 4 | `flash-origin350-tezro-onyx350.bin` | `-device cirrus-vga,bus=pic-pic-xio-f-head-1.0,addr=2,romfile=` |
| Onyx 350 | `onyx350,topology=onyx350-ip53,nodes=1` | R16000 | 8G | 4 | `flash-origin350-tezro-onyx350.bin` | `-device cirrus-vga,bus=pic-pic-head-1.0,addr=2,romfile=` |

The Origin 350, Tezro and Onyx 350 also need clock storage, made once from SGI's PROM,
[ip35prom-6.210.img](https://origami-dist.irix.fans/prom/ip35prom-6.210.img). Use the machine's `-M` value:

```
qemu-sgi-machine-init --machine tezro,topology=tezro-ip53,nodes=1 --boot-prom ip35prom-6.210.img state
```

Then add `,nvram0=n,nvram0-clock=c` to `-M`, and:

```
-blockdev driver=file,filename=state/nvram0.raw,node-name=n -blockdev driver=file,filename=state/nvram0-clock.raw,node-name=c
```

## What works

- Unattended install from your own CD on all five machines
- Blank-disk install on the Origin 300 and the Fuel
- Starting to the desktop through SGI's PROM and our chain loader
- Disk, keyboard and mouse
- Two processors (the most Windows NT Workstation uses)
- Sound playback and volume on the Tezro, and with a DM8 option board on the Fuel and Origin 350
- The Fuel's VPro as the only display: Windows installs and reaches the desktop
- Going back to IRIX on the Fuel, Origin 350, Tezro and Onyx 350, with your own IRIX disk

## What does not work, or only sometimes

- Network, serial, USB and sound: some runs fail, mostly on the Onyx 350.
- The Onyx 350 does not always reach the desktop.
- VPro on the Tezro and Onyx 350 and InfiniteReality on the Onyx 350 install, but no drawing or OpenGL test of any SGI board has passed.
- No sound recording.
- No sound on the Origin 300.

[Known issues](known-issues.md) has the rest.

## Install from your own CD

You need:

- A Windows NT 4.0 Workstation for MIPS CD image: build 1381 with Service Pack 1.
- QEMU and the `ip35` archive above.

### Make the install CD

Run this in the `shoji-VERSION-ip35` folder:

```
bin/sgimkiso --machine ip35 --nt-iso NTWKS40A.iso --drivers built -o ip35.iso
```

`sgimkiso` copies your CD, adds our HAL and drivers and writes a new ISO. Your CD is not changed. One CD serves all five machines.

With `--disk nt.raw` it also writes a 2 GiB disk, and Setup runs unattended. Without it you start from a blank disk and answer Setup's
questions.

### Choose the firmware

| Firmware | Good | Bad |
|---|---|---|
| Bring-up firmware (`devarc`), ours | Installs on every machine | Not what a real machine runs. You set the byte order by hand |
| SGI's PROM and our chain loader | SGI's firmware does the work | Needs SGI's PROM. Setup has run this way on the Origin 300 only |
| Rebuilt PROM, a tech preview | No loader | Needs SGI's PROM. Each machine reached the desktop in one run |

### Install with the bring-up firmware

Use the command for your machine from [Run the ready-made disk](#run-the-ready-made-disk), with a raw disk in place of the CHD (make an
empty one with `truncate -s 2G nt.raw`). Add the CD and a serial console. On the Origin 300 use `bus=isp0.0` in place of `bus=scsi.0`:

```
-drive if=none,id=d0,file=nt.raw,format=raw -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 \
-drive if=none,id=c0,file=ip35.iso,media=cdrom,readonly=on -device scsi-cd,bus=scsi.0,scsi-id=4,drive=c0 \
-serial null -serial telnet:127.0.0.1:4321,server=on,wait=off
```

Connect with `telnet 127.0.0.1 4321`. Setup restarts twice: type the `qom-set` and `cont` lines again each time.

On a blank disk:

1. The firmware starts `arcinst` from the CD on the serial console. Choose Configure Partitions, create the system partition and let it
   format.
2. Text-mode Setup finds our HAL by itself.
3. GUI-mode Setup asks for a name, CD key, computer name and Administrator password. After the third digit of the CD key's first box,
   press Tab.

### Start through SGI's PROM

This needs Python 3.11 or newer. SGI's file has a 4096-byte header in front of the PROM code, which the first line removes. The last
argument of `ip35flash` is the processor count (1, 2 or 4).

```
tail -c +4097 ip35prom-6.210.img > ip35.payload
python3 -I join/tools/bootcheck/ip35flash ip35.payload 2 node-flash.raw
```

1. Start your machine with `,node0-flash=f` added to `-M`, and
   `-blockdev driver=file,filename=node-flash.raw,node-name=f` in place of `-bios` and `-S`. The PROM menu is on the first serial line, so
   use `-serial stdio` in place of `-monitor stdio`.
2. Add the loader's boot disk at SCSI id 2: `firmware/chain-loader/boot-origin300.img`, `boot-fuel.img` or
   `boot-origin350-tezro-onyx350.img`. The NT disk stays at id 1 and the CD at id 4.
3. At the PROM menu choose 5, Enter Command Monitor, and run `boot -f dksc(0,2,8)shim install`. The machine resets.
4. Choose 5 again and run `boot -f dksc(0,2,8)shim commit`. NT starts.

The loader rewrites the boot flash in `node-flash.raw`.

### Start from the rebuilt PROM

Join our PROM with SGI's. For the Fuel use `layer-fuel.bin`, and for the Origin 350, Tezro and Onyx 350 use
`layer-origin350-tezro-onyx350.bin`.

```
tail -c +4097 ip35prom-6.210.img > ip35.payload
python3 -I join/tools/pack/freelink.py image ip35 ip35.payload firmware/rebuilt-prom/ip35prom-le-free.elf ip35.le.img ip35.le.map
python3 -I join/tools/pack/freelink.py check ip35 ip35.payload ip35.le.img ip35.le.map firmware/rebuilt-prom/ip35prom-le-free.elf
python3 -I join/tools/pack/ip35le.py image ip35.le.img firmware/chain-loader/layer-origin300.bin firmware/rebuilt-prom/ip35prom-le-free.elf flash.bin
python3 -I join/tools/pack/ip35le.py check flash.bin ip35.le.img firmware/chain-loader/layer-origin300.bin firmware/rebuilt-prom/ip35prom-le-free.elf
head -c 2097152 /dev/zero > prev0.bin
python3 -I join/tools/vhdisk/vhdisk build boot-le.img --size 8388608 shim=firmware/chain-loader/shim.elf flash=flash.bin prev0=prev0.bin
python3 -I join/tools/bootcheck/ip35flash ip35.payload 2 node-flash.raw
```

Start as through SGI's PROM, with `boot-le.img` at SCSI id 2. At the PROM menu choose 5 and run `boot -f dksc(0,2,8)shim reflashcommit`.
This writes our PROM over SGI's, and the machine restarts from it. Then install as with the bring-up firmware.

After an unattended install, only the onboard Ethernet port uses DHCP. Set up a second adapter in the Network applet.
