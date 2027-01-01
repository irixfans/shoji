# Install

Windows NT 4.0 for MIPS on an emulated SGI machine.

Start with the ready-made disk. To install from your own NT CD, go to [Install from your own CD](#install-from-your-own-cd).

## Download

| Machine | shoji archive | Ready-made disk | Emulator |
|---|---|---|---|
| [Indy](indy.md) | `shoji-VERSION-ip22.tar.gz` | `shoji-VERSION-nt4-indy.chd` | iris, `shoji-VERSION-iris-linux-x86_64.tar.gz` |
| [O2](o2.md) | `shoji-VERSION-ip32.tar.gz` | `shoji-VERSION-nt4-o2.chd` | QEMU |
| [Origin 200 and 2000](origin.md) | `shoji-VERSION-ip27.tar.gz` | `shoji-VERSION-nt4-origin200.chd`, `-origin2000.chd` | QEMU |
| [Origin 300, Fuel, Origin 350, Tezro, Onyx 350](origin300.md) | `shoji-VERSION-ip35.tar.gz` | `shoji-VERSION-nt4-origin300.chd`, `-fuel.chd`, `-origin350.chd`, `-tezro.chd`, `-onyx350.chd` | QEMU |

Get the shoji files from [shoji.irix.fans/downloads](https://shoji.irix.fans/downloads/), or the archives straight from
[the GitHub release](https://github.com/irixfans/shoji/releases). Check them with `sha256sum -c --ignore-missing SHA256SUMS`. For QEMU, get
`sgi-origami-QEMU-VERSION-linux-x86_64.tar.gz` from [qemu-sgi-origami](https://github.com/jamesbraid/qemu-sgi-origami/releases), unpack it and
put its `bin` folder first on your `PATH`, so the commands below run this QEMU and not your distribution's.

You need a Linux x86-64 desktop. QEMU needs glibc 2.35 or newer, PulseAudio and ALSA libraries and libudev. iris needs glibc 2.39 or newer, a
libstdc++ that has `GLIBCXX_3.4.30`, and the X libraries `libXcursor` and `libXfixes`.

## Run the ready-made disk

1. Unpack the shoji archive. On the Indy, unpack the iris archive too and copy `iris` into the same folder.
2. Copy the disk into that folder.
3. Run your machine's command there.

The disk holds Microsoft's Windows NT 4.0 Workstation. At the logon screen, click into the emulator window, press Ctrl+Alt+Del and log on
as Administrator with no password; the computer name is `PROBE`. If your desktop takes Ctrl+Alt+Del for itself, type `sendkey ctrl-alt-delete` at QEMU's
`(qemu)` prompt instead. Do not connect it to a network you care about.

The QEMU commands give the guest its memory with `-object memory-backend-memfd` instead of `-m`, so that Linux keeps it off transparent huge
pages, with which Windows NT on two processors stops more often. To change the memory size, change `size=`. This works where
`/sys/kernel/mm/transparent_hugepage/shmem_enabled` shows `[never]`, the usual default, or `[deny]`; any other setting gives the guest huge pages again.

While it runs, the emulator keeps your changes in a second file beside the disk, `DISK.chd.diff.chd`. To stop, shut NT down, then type
`quit` at the `(qemu)` prompt and wait: QEMU folds the changes into the disk, which takes about a minute and shows a percentage. Killing it
instead leaves the disk unchanged and the extra files beside it. Stopping iris with Ctrl+C also leaves the disk unchanged and keeps the `.diff.chd` file.

### Indy

```
echo 'devices = []' > iris.toml
./iris --machine indy_ip24 --prom firmware/devarc/flash-indy.bin --nvram nvram.bin --scsi2 shoji-VERSION-nt4-indy.chd
```

### O2

```
qemu-system-mips64 \
  -M o2,rom-image=firmware/rebuilt-prom/prom.bin,rom-size=524288,rom-offset=0,rom-pad-byte=238,rom-at29c040a-protection=disabled,rom-at29c040a-lower-lock=unlocked,rom-at29c040a-upper-lock=unlocked,emu-id=42,processor=r5000-200mhz-1mb,password-clear-input=0 \
  -cpu R5000,x-r5000-ec=3,x-r5000-ep=5,big-endian=off -object memory-backend-memfd,id=ram,size=1G -machine memory-backend=ram -accel tcg,thread=single -icount shift=4,sleep=on \
  -drive if=none,id=d0,file=shoji-VERSION-nt4-o2.chd,format=chd -device scsi-hd,bus=aic0.0,scsi-id=1,drive=d0 \
  -serial stdio
```

For an R10000 O2 use `processor=r10000-195mhz-1mb` and `-cpu R10000,big-endian=off`. Keep `-icount`: without it the PROM's settings write
can fail.

### Origin 200 and 2000

```
qemu-system-mips64 -M origin200 -object memory-backend-memfd,id=ram,size=128M -machine memory-backend=ram -smp 1 -bios firmware/devarc/flash-origin200.bin -S \
  -drive if=none,id=d0,file=shoji-VERSION-nt4-origin200.chd,format=chd -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 \
  -device psitech-rad4,addr=5 -monitor stdio
```

For an Origin 2000, use its disk, `flash-origin2000.bin`, `-M origin2000-deskside,nodes=1,baseio-preset=io6g`, and in place of the
`psitech-rad4` device the RAD4-KM in its PCI carrier:

```
-device sgi-pci-carrier,slot=io2,id=io2 -device psitech-rad4,bus=io2.0,addr=0,product=rad4-km
```

Then [set the byte order](#set-the-byte-order).

### Origin 300 family

These commands are for the Origin 300:

```
qemu-system-mips64 -M origin300 -cpu R14000 -object memory-backend-memfd,id=ram,size=512M -machine memory-backend=ram -smp 2 -bios firmware/devarc/flash-origin300.bin -S \
  -device qlogic-isp1040,bus=head-e.0,addr=1,id=isp0 \
  -drive if=none,id=d0,file=shoji-VERSION-nt4-origin300.chd,format=chd -device scsi-hd,bus=isp0.0,scsi-id=1,drive=d0 \
  -device cirrus-vga,bus=head-e.0,addr=2,romfile= -device usb-kbd -device usb-mouse -monitor stdio
```

For the other four, change these settings, put the disk on `bus=scsi.0` with `scsi-id=1`, and leave out the `qlogic-isp1040` card and the USB
keyboard and mouse.

| Machine | `-M` | CPU | Memory, the `size=` | Firmware in `firmware/devarc/` | Display |
|---|---|---|---|---|---|
| Fuel | `fuel,nodes=1` | `-cpu R14000 -smp 1` | `512M` | `flash-fuel.bin` | `-device sgi-odyssey,slot=widget-13,product=v12` |
| Origin 350 | `origin350,nodes=1` | `-cpu R16000 -smp 4` | `2G` | `flash-origin350-tezro-onyx350.bin` | `-device cirrus-vga,bus=pic-pic-head-0.0,addr=2,romfile=` |
| Tezro | `tezro,nodes=1` | `-cpu R16000 -smp 4` | `4G` | `flash-origin350-tezro-onyx350.bin` | `-device sgi-odyssey,slot=widget-12,product=v12` |
| Onyx 350 | `onyx350,nodes=1` | `-cpu R16000 -smp 4` | `8G` | `flash-origin350-tezro-onyx350.bin` | `-device sgi-kona,slot=widget-10,product=ir4` |

The Origin 350, Tezro and Onyx 350 also need clock storage. Add `,nvram0=n,nvram0-clock=c` to `-M`, and:

```
-blockdev driver=file,filename=firmware/devarc/nvram0.raw,node-name=n -blockdev driver=file,filename=firmware/devarc/nvram0-clock.raw,node-name=c
```

Then [set the byte order](#set-the-byte-order).

### Set the byte order

On the Origin machines QEMU stops before the first instruction. At the `(qemu)` prompt:

```
qom-set /machine x-cpu-byte-order little
cont
```

A restart from Windows brings the machine back big-endian, so type both lines again.

## Install from your own CD

You need a Windows NT 4.0 Workstation for MIPS CD image, build 1381 with Service Pack 1.

There are two ways through Setup:

| Machine | Unattended | Blank disk, you answer Setup |
|---|---|---|
| Indy | With the [rebuilt PROM](indy.md#other-firmware) | Yes |
| O2 | Yes | Yes, with `firmware/devarc/flash-o2.bin` |
| Origin 200 and 2000 | Yes | Yes |
| Origin 300 and Fuel | Yes | Yes |
| Origin 350, Tezro, Onyx 350 | Yes | Yes |

### 1. Make the install CD

In your unpacked shoji folder, with `FAMILY` set to `ip22`, `ip32`, `ip27` or `ip35`:

```
bin/sgimkiso --machine FAMILY --nt-iso NTWKS40A.iso --drivers built -o nt.iso --disk nt.raw
```

`sgimkiso` copies your CD, adds our HAL and drivers and writes a new ISO. Your CD is not changed. `--disk` also writes a 2 GiB disk for an
unattended install. For a blank disk, leave `--disk` out and run `qemu-img create -f raw nt.raw 2G`.

Add `--attended` to `--disk` for a prepared disk where Setup asks its own questions. It has no answer file, so it brings no CD key and no
automatic logon. This has been run on the O2 (R5000) only.

### 2. Start the machine with the CD

Use your machine's command from [Run the ready-made disk](#run-the-ready-made-disk), with the disk and CD changed.

On the Indy:

```
echo 'devices = []' > iris.toml
./iris --machine indy_ip24 --prom firmware/devarc/flash-indy.bin --nvram nvram.bin --scsi2 nt.raw --cdrom4 nt.iso
```

On the O2 and the Origins, replace the CHD's `-drive` and `-device` pair with:

```
-drive if=none,id=d0,file=nt.raw,format=raw -device scsi-hd,bus=BUS,scsi-id=1,drive=d0 \
-drive if=none,id=c0,file=nt.iso,media=cdrom,readonly=on -device scsi-cd,bus=BUS,scsi-id=4,drive=c0 \
```

| Machine | `BUS` | Also add, for the serial console |
|---|---|---|
| O2 | `aic0.0` | nothing |
| Origin 200 and 2000 | `scsi.0` | `-serial telnet:127.0.0.1:4321,server=on,wait=off` |
| Origin 300 | `isp0.0` | `-serial null -serial telnet:127.0.0.1:4321,server=on,wait=off` |
| Fuel, Origin 350, Tezro, Onyx 350 | `scsi.0` | `-serial null -serial telnet:127.0.0.1:4321,server=on,wait=off` |

On the Origins, connect with `telnet 127.0.0.1 4321` and [set the byte order](#set-the-byte-order).

### 3. Run Setup

Unattended: the firmware starts Setup from the CD, and there is nothing to answer. Setup restarts twice; on the Origins, set the byte order
after each restart. The O2's PROM waits five seconds for Esc first.

Prepared disk with `--attended`: the firmware starts Setup from the CD. There is no `arcinst` step, and the O2 uses the rebuilt PROM.

1. Answer text-mode Setup's screens. The disk already has both partitions. In the partition list, C: is highlighted and is too small: press
   Down to choose D:, then leave its file system as it is.
2. Answer GUI-mode Setup as in steps 3 and 4 below.
3. Setup restarts twice. Once it has finished, take the CD out of the command.

Setup leaves the folder `D:\$WIN_NT$.~LS` on the installed system. You can delete it.

Blank disk:

1. The firmware starts `arcinst` from the CD on the serial console. On the Indy that is serial port B, on the socket named by
   `serial_socket_b` in iris's config. Choose Configure Partitions, create the system partition and let it format.
2. Text-mode Setup finds our HAL and the display by itself.
3. GUI-mode Setup asks for a name, CD key, computer name and Administrator password. After the third digit of the CD key's first box,
   press Tab.
4. On the network page, press Start Search, then Select from list, and pick the SGI adapter.
5. Setup restarts twice. Once the desktop is up, take the CD out of the command.
