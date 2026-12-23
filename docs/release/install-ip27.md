# Origin 200 and Origin 2000: installing Windows NT 4.0

This guide covers the SGI Origin 200 and Origin 2000 (IP27) on QEMU. Everything below has run only in an emulator.
[The known issues](known-issues.md) lists what is missing or unreliable. Two processors on the Origin 200 and two nodes on the Origin 2000 boot in some runs and fail in others.

## What you need

- Your own Windows NT 4.0 Workstation for MIPS CD image (build 1381 with Service Pack 1 is the supported one).
- A release of QEMU's `sgi-origami` branch. The release notes name the one these results used.
- For the two routes that start from SGI's PROM: your own Origin CPU PROM 6.156 image, and for the Origin 2000 the base I/O PROM (IO6) too.
  The release holds none of SGI's images.
- Linux on x86-64, and Python 3.11 or newer for the join and boot-disk tools.

## What works

<!-- claims:ip27 -->
| Machine | What works | Route | Check | Result |
|---|---|---|---|---|
| Origin 200 | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop | bring-up firmware | `origin200-blank-iso-setup` | passed 2026-12-21; 21 of 21 install assertions; the display is a VGA card in the emulator |
| Origin 200 | Installs unattended from the SGI CD and a prepared disk, with one processor | bring-up firmware | `origin200-iso-setup` | passed 2026-12-21 |
| Origin 200 | Installs unattended with two processors | bring-up firmware | `origin200-mp-iso-setup` | passed 2026-12-21 |
| Origin 2000 | Installs unattended with one node | bring-up firmware | `origin2000-iso-setup` | passed 2026-12-21 |
| Origin 2000 | Installs unattended with two nodes | bring-up firmware | `origin2000-mp2-iso-setup` | passed 2026-12-21 |
| Origin 200 | Starts the installed system to the desktop, one processor | stock PROM and chain loader | `origin200-prom-desktop` | passed 2026-12-19 |
| Origin 2000 | Starts the installed system to the desktop, one node | stock PROM and chain loader | `origin2000-prom-desktop` | passed 2026-12-19 |
| Origin 200 | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `origin200-le-prom-desktop` | passed in one run on 2026-12-20 |
| Origin 2000 with IMPACT | Installs NT from the SGI CD onto a blank disk with no VGA card, so our display driver is the only display, and reaches the desktop | bring-up firmware | `origin2000-impact-blank-iso-setup` | passed twice on 2026-12-22; 21 of 21 install assertions |
| Onyx2 (Origin 2000 with graphics boards) | Installs NT from the SGI CD onto a blank disk with no VGA card, so our display driver is the only display, and reaches the desktop | bring-up firmware | `onyx2-blank-iso-setup` | passed twice on 2026-12-22; 21 of 21 install assertions |
| Origin 200 with RAD4 | Installs NT from the SGI CD onto a blank disk with no VGA card, so our RAD4 driver is the only display, and reaches the desktop at 1280 x 1024 | bring-up firmware | `rad4-blank-iso-setup` | passed twice on 2026-12-22 once the family CD gave the board its default display settings; 21 of 21 install assertions |
| Origin 200 with the PCI Digital Audio Board | Plays sound, with volume control, through the driver the family CD installed | stock PROM and chain loader | `origin200-audio` | playback and volume passed 2026-12-22; recording failed |
| Origin 2000 | Plays sound, with volume control, through the driver the family CD installed | stock PROM and chain loader | `origin2000-audio` | playback and volume passed 2026-12-22; recording failed |
<!-- /claims -->

## Make the install CD

```
bin/sgimkiso --machine ip27 --nt-iso NTWKS40A.iso --drivers built -o ip27.iso
```

`sgimkiso` copies your CD's files unchanged, edits Setup's own list files to add our HAL and drivers, and writes a new ISO. Your CD is not
modified. It warns on any build other than the supported one and stops only if the CD is not an NT MIPS CD or one of our files is missing.
Setup picks the uniprocessor or multiprocessor kernel by itself from what the firmware reports, and registers the RAD4, IMPACT and
InfiniteReality display drivers, each looking for its own board. Without a board the VGA card is the display.
The RAD1 audio driver installs by itself and does nothing on a machine with no RAD1.

With `--disk nt.raw` the tool also writes a 2 GiB disk laid out as NT's own installer would, and Setup runs unattended to the desktop.
Without it the CD is for a blank disk and you answer Setup's questions.

## The three firmware routes

| Route | Files | Pros | Cons |
|---|---|---|---|
| Bring-up firmware (`devarc`) | `firmware/devarc/flash-origin200.bin`, `flash-origin2000.bin` | Needs no SGI image. Writes disks, so `arcinst` partitions a blank disk. This route ran the family CD's installs on every machine | Not the firmware a real machine has. The emulator must be told to start little-endian |
| SGI's PROM and our chain loader | `firmware/chain-loader/` | SGI's own firmware does the work. Boots the installed system | Needs your PROM image. The loader rewrites the node flash (`install`, then `commit`). Setup through it has run only on the Origin 200 with one processor |
| Our rebuilt little-endian PROM (tech preview) | `firmware/rebuilt-prom/ip27prom-le.elf` and the tools in `join/` | No separate loader: the machine starts little-endian from power-on | Needs your PROM image, which our parts are joined with. Runs on the Origin 200 only. The Origin 2000's did not start and has not been rerun. The tool that makes the PROM is an instruction-level translator that is being replaced |

## Route: bring-up firmware

The firmware is a little-endian image, so QEMU holds the machine at reset until the byte order is set. Start it, set the byte order in the
monitor, then continue:

```
qemu-system-mips64 -M origin200 -m 128M -smp 1 -bios firmware/devarc/flash-origin200.bin -S \
  -drive if=none,id=d0,file=nt.raw,format=raw -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 \
  -drive if=none,id=c0,file=ip27.iso,media=cdrom,readonly=on -device scsi-cd,bus=scsi.0,scsi-id=4,drive=c0 \
  -device VGA,romfile=,addr=5 -monitor stdio -serial telnet:127.0.0.1:4321,server=on,wait=off
(qemu) qom-set /machine x-cpu-byte-order little
(qemu) cont
```

The serial console is the first serial port (connect with `telnet 127.0.0.1 4321`). On a blank disk `arcinst` runs there: choose Configure
Partitions, create the system partition and let it format. Text mode then finds our HAL by itself, and GUI mode asks the usual questions: name,
CD key (the first box needs a Tab after its third digit), computer name, Administrator password, repair disk, components and network.
Setup restarts twice, and each restart goes back through the same firmware.

Other machines of the family:

| Machine | `-M` | Also |
|---|---|---|
| Origin 200, two processors | `origin200` | `-smp 2` |
| Origin 2000 | `origin2000,topology=origin2000-deskside,nodes=1,baseio-preset=io6g` | firmware `flash-origin2000.bin` |
| Origin 2000, two nodes | `origin2000,topology=origin2000-deskside,nodes=2,baseio-preset=io6g` | `-smp 2 -m 256M`, firmware `flash-origin2000.bin` |

## Route: SGI's PROM and the chain loader

1. Make a boot disk from the release's loader, or use the ready one: `firmware/chain-loader/boot-origin200.img` (`boot-origin2000.img` for the Origin 2000).
   `join/tools/vhdisk/vhdisk build OUT.img shim=... layer=... stock0=...` builds one from the parts beside it.
2. Start the machine with your SGI PROM in place of the bring-up image (how, is in the QEMU release's SGI manual pages), the boot disk at SCSI id 2,
   the NT disk at id 1 and the CD at id 4. For the unattended install, build the CD with `--disk`.
3. At the PROM menu choose 5, Enter Command Monitor, and run `boot -f dksc(0,2,8)shim install`. The machine resets. Choose 5 again and run
   `boot -f dksc(0,2,8)shim commit`. The shim switches the processors to little-endian and our layer starts NT's loader. Add `2` to both commands on a
   two-node Origin 2000.

`install` rewrites the machine's boot flash. That is harmless in an emulator and is one more reason this preview is for emulators.

## Route: our rebuilt PROM

Join our PROM with your own SGI PROM payload, which gives a flash image the machine starts from power-on:

```
python3 -I join/tools/pack/freelink.py image ip27 YOUR_PAYLOAD firmware/rebuilt-prom/ip27prom-le.elf ip27.le.img ip27.le.map
python3 -I join/tools/pack/freelink.py check ip27 YOUR_PAYLOAD ip27.le.img ip27.le.map firmware/rebuilt-prom/ip27prom-le.elf
python3 -I join/tools/pack/ip27le.py image ip27.le.img firmware/chain-loader/layer-origin200.bin flash.bin --origin200
python3 -I join/tools/pack/ip27le.py check flash.bin ip27.le.img firmware/chain-loader/layer-origin200.bin --origin200
```

Pad `flash.bin` with `0xff` to 1 MiB and bind it as the node's flash: `-M origin200,node0-flash=flash -blockdev driver=file,filename=flash.bin,node-name=flash`.
The QEMU release must read a little-endian CPU's node flash a doubleword at a time (the release notes say which one does). Then install as in the
bring-up route, without the byte-order commands.

## After the install

An unattended install (`--disk`) gives the Administrator account an empty password and logs on by itself, so do not connect such a guest to a
network you care about. To boot the installed disk, use the chain loader or the rebuilt PROM route: the bring-up firmware is for installs and
diagnosis.
