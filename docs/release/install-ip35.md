# Origin 300, Fuel, Origin 350, Tezro and Onyx 350: installing Windows NT 4.0

This guide covers SGI's IP35 family on QEMU. Everything below has run only in an emulator. [The known issues](known-issues.md) lists what is
missing or unreliable. None of these machines has a display of its own in the emulator: the checks put a VGA card in a PCI slot, and
the installed system uses it. That shows the rest of the system works and shows nothing about SGI's graphics boards.

## What you need

- Your own Windows NT 4.0 Workstation for MIPS CD image (build 1381 with Service Pack 1 is the supported one).
- A release of QEMU's `sgi-origami` branch. The release notes name the one these results used.
- For the routes that start from SGI's PROM, your own IP35 CPU PROM 6.210 image. The Origin 350, Tezro and Onyx 350 also need the machine's
  clock stores, which QEMU's `qemu-sgi-machine-init` makes from that image, even on the bring-up route. The release holds none of SGI's images.
- Linux on x86-64, and Python 3.11 or newer for the join and boot-disk tools.

## What works

<!-- claims:ip35 -->
| Machine | What works | Route | Check | Result |
|---|---|---|---|---|
| Origin 300 | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop | bring-up firmware | `origin300-blank-iso-setup` | passed 2026-12-23 with USB input; 45 of 45 install assertions |
| Origin 300 | Installs unattended from the SGI CD and a prepared disk | bring-up firmware | `origin300-iso-setup` | passed 2026-12-23 |
| Fuel | Installs unattended | bring-up firmware | `fuel-iso-setup` | passed 2026-12-21 |
| Origin 350 | Installs unattended | bring-up firmware | `origin350-iso-setup` | passed 2026-12-21 |
| Tezro | Installs unattended | bring-up firmware | `tezro-iso-setup` | passed 2026-12-21 |
| Onyx 350 | Installs unattended | bring-up firmware | `onyx350-iso-setup` | passed 2026-12-21 |
| Origin 300 | Installs through SGI's PROM and the chain loader | stock PROM and chain loader | `origin300-prom-setup` | passed 2026-12-20 |
| Origin 300 | Starts the installed system to the desktop, two processors | stock PROM and chain loader | `origin300-prom-desktop` | passed 2026-12-19 |
| Fuel | Starts the installed system to the desktop | stock PROM and chain loader | `fuel-prom-desktop` | passed 2026-12-19 |
| Origin 350 | Starts the installed system to the desktop | stock PROM and chain loader | `origin350-prom-desktop` | passed 2026-12-19 |
| Tezro | Starts the installed system to the desktop | stock PROM and chain loader | `tezro-prom-desktop` | passed 2026-12-19 |
| Origin 300 | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `origin300-le-prom-desktop` | passed in one run on 2026-12-20 |
| Fuel | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `fuel-le-prom-desktop` | passed in one run on 2026-12-20 |
| Origin 350 | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `origin350-le-prom-desktop` | passed in one run on 2026-12-20 |
| Tezro | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `tezro-le-prom-desktop` | passed in one run on 2026-12-20 |
| Onyx 350 | Starts the installed system to the desktop from our PROM alone | rebuilt PROM | `onyx350-le-prom-desktop` | passed in one run on 2026-12-20 |
| Fuel with VPro | Installs NT from the SGI CD onto a blank disk with no VGA card, so our display driver is the only display, and reaches the desktop | bring-up firmware | `fuel-vpro-blank-iso-setup` | passed twice on 2026-12-22; 18 of 18 install assertions |
| Origin 300 | Keeps a boot variable that NT sets (TimeZone) through a power cycle, in the PROM's own NVRAM rows | stock PROM and chain loader | `origin300-store` | passed 2026-12-22; it failed on the code before the change |
| Fuel with a DM8 | Plays sound, with volume control, through the driver the family CD installed | stock PROM and chain loader | `fuel-audio` | passed 2026-12-22 |
| Tezro | Plays sound, with volume control, on the uniprocessor kernel | stock PROM and chain loader | `tezro-audio` | passed 2026-12-22 on its second run; the first stalled before NT |
| Origin 300 with a DM8 (not a configuration SGI lists) | Plays sound, with volume control, through the driver the family CD installed | bring-up firmware | `origin300-audio` | passed 2026-12-22; failed 2026-12-23 with USB input: the volume playback's recording came out 5136 frames short |
<!-- /claims -->

## Make the install CD

```
bin/sgimkiso --machine ip35 --nt-iso NTWKS40A.iso --drivers built -o ip35.iso
```

`sgimkiso` copies your CD's files unchanged, edits Setup's own list files to add our HAL and drivers, and writes a new ISO. Your CD is not
modified. It warns on any build other than the supported one and stops only if the CD is not an NT MIPS CD or one of our files is missing.
There is one CD for the family: Setup picks the uniprocessor or multiprocessor kernel and the SCSI, display, keyboard and pointer drivers
from what the firmware reports. The driver for the DM8 audio option installs by itself and does nothing on a machine with no DM8.

With `--disk nt.raw` the tool also writes a 2 GiB disk laid out as NT's own installer would, and Setup runs unattended to the desktop.
Without it the CD is for a blank disk and you answer Setup's questions.

## The three firmware routes

| Route | Files | Pros | Cons |
|---|---|---|---|
| Bring-up firmware (`devarc`) | `firmware/devarc/flash-origin300.bin`, `flash-fuel.bin`, `flash-origin350-tezro-onyx350.bin` | Needs no SGI image for the Origin 300 and Fuel. Writes disks, so `arcinst` partitions a blank disk. This route ran every install of the family CD | Not the firmware a real machine has. The emulator must be told to start little-endian |
| SGI's PROM and our chain loader | `firmware/chain-loader/` | SGI's own firmware does the work. Boots the installed system on the Origin 300, Fuel, Origin 350 and Tezro. Setup through it has run on the Origin 300 | Needs your PROM image. The loader rewrites the node flash (`install`, then `commit`). The Onyx 350 boots in some runs and fails in others |
| Our rebuilt little-endian PROM (tech preview) | `firmware/rebuilt-prom/ip35prom-le-free.elf` and the tools in `join/` | No separate loader: the machine starts little-endian from power-on | Needs your PROM image, which our parts are joined with. Each machine reached the desktop in one run only. The tool that makes the PROM is an instruction-level translator that is being replaced |

## Emulator settings

| Machine | `-M` | `-cpu` | `-m` | `-smp` | Display card |
|---|---|---|---|---|---|
| Origin 300 | `origin300` | R14000 | 512M | 2 | `-device cirrus-vga,bus=head-e.0,addr=2,romfile=` |
| Fuel | `fuel,topology=fuel,nodes=1` | R14000 | 512M | 1 | `-vga none -device VGA,bus=head-e.0,addr=2,romfile=,vgamem_mb=1` |
| Origin 350 | `origin350,topology=origin350-ip53,nodes=1` | R16000 | 2G | 4 | `-device cirrus-vga,bus=pic-pic-head-0.0,addr=2,romfile=` |
| Tezro | `tezro,topology=tezro-ip53,nodes=1` | R16000 | 4G | 4 | `-device cirrus-vga,bus=pic-pic-xio-f-head-1.0,addr=2,romfile=` |
| Onyx 350 | `onyx350,topology=onyx350-ip53,nodes=1` | R16000 | 8G | 4 | `-device cirrus-vga,bus=pic-pic-head-1.0,addr=2,romfile=` |

The Origin 300 has no disk controller on its board in the emulator: add an ISP1040 card, `-device qlogic-isp1040,bus=head-e.0,addr=1,id=isp0`,
put the disk and CD on `bus=isp0.0`, and add `-device usb-kbd -device usb-mouse` for the keyboard and mouse on the board's USB controller. The other
four machines have their own ISP12160 on `bus=scsi.0`. On every machine the NT disk is SCSI id 1 and the CD is id 4:

```
-drive if=none,id=d0,file=nt.raw,format=raw -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 \
-drive if=none,id=c0,file=ip35.iso,media=cdrom,readonly=on -device scsi-cd,bus=scsi.0,scsi-id=4,drive=c0
```

## Route: bring-up firmware

The firmware is a little-endian image, so QEMU holds the machine at reset until the byte order is set. Pad the flash to the exact size the machine
takes, 1,476,264 bytes, with `0xff`, then start it with the settings above, the disks above, and `-bios`:

```
qemu-system-mips64 -M origin300 -cpu R14000 -m 512M -smp 2 -bios flash-padded.bin -S [disks and cards] \
  -monitor stdio -serial null -serial telnet:127.0.0.1:4321,server=on,wait=off
(qemu) qom-set /machine x-cpu-byte-order little
(qemu) cont
```

The first serial line is the L1 controller, and the console is the second (connect with `telnet 127.0.0.1 4321`). On a blank disk `arcinst` runs there:
choose Configure Partitions, create the system partition and let it format. Text mode then finds our HAL by itself, and GUI mode asks the usual
questions: name, CD key (the first box needs a Tab after its third digit), computer name, Administrator password, repair disk, components and network.
Setup restarts twice, each time through the same firmware. For the Origin 350, Tezro and Onyx 350 add
`-blockdev` stores for `nvram0` and `nvram0-clock` made by `qemu-sgi-machine-init --machine NAME --boot-prom YOUR_PROM_IMAGE DIR`, and
`,nvram0=nvram0,nvram0-clock=nvram0-clock` to `-M`.

## Route: SGI's PROM and the chain loader

1. Use the ready boot disk, `firmware/chain-loader/boot-origin300.img`, `boot-fuel.img` or `boot-origin350-tezro-onyx350.img`.
2. Start the machine with SGI's PROM in its boot flash (the QEMU release's SGI manual pages say how), the boot disk at SCSI id 2, the NT disk at
   id 1 and the CD at id 4. For the unattended install build the CD with `--disk`.
3. At the PROM menu choose 5, Enter Command Monitor, and run `boot -f dksc(0,2,8)shim install`. The machine resets. Choose 5 again and run
   `boot -f dksc(0,2,8)shim commit` (`boot -f dksc(0,2,8)nt` does the same on the Origin 300).

`install` rewrites the machine's boot flash. That is harmless in an emulator and is one more reason this preview is for emulators.

## Route: our rebuilt PROM

Join our PROM with your own SGI PROM payload:

```
python3 -I join/tools/pack/freelink.py image ip35 YOUR_PAYLOAD firmware/rebuilt-prom/ip35prom-le-free.elf ip35.le.img ip35.le.map
python3 -I join/tools/pack/freelink.py check ip35 YOUR_PAYLOAD ip35.le.img ip35.le.map firmware/rebuilt-prom/ip35prom-le-free.elf
python3 -I join/tools/pack/ip35le.py image ip35.le.img firmware/chain-loader/layer-origin300.bin firmware/rebuilt-prom/ip35prom-le-free.elf flash.bin
python3 -I join/tools/pack/ip35le.py check flash.bin ip35.le.img firmware/chain-loader/layer-origin300.bin firmware/rebuilt-prom/ip35prom-le-free.elf
```

Use `layer-fuel.bin` or `layer-origin350-tezro-onyx350.bin` for those machines. `flash.bin` is the code area of the machine's boot flash, and the
chain loader's shim writes it there from SGI's PROM menu. Put it on a boot disk beside the shim, and an empty 2 MiB file for the shim to save SGI's
old code area in:

```
head -c 2097152 /dev/zero > prev0.bin
python3 -I join/tools/vhdisk/vhdisk build boot-le.img --size 8388608 shim=firmware/chain-loader/shim.elf flash=flash.bin prev0=prev0.bin
python3 -I join/tools/bootcheck/ip35flash YOUR_PAYLOAD 2 node-flash.raw
```

Start the machine with `node-flash.raw` as its boot flash (the QEMU manual page for the machine has the options) and `boot-le.img` at SCSI id 2. At the
PROM menu choose 5 and run `boot -f dksc(0,2,8)shim reflashcommit`. It writes our PROM over SGI's and clears the mode word's big-endian bit in one run, and
the reset that follows starts the machine from our PROM. Install NT from there as in the bring-up route, with the PROM's own console in place of the
bring-up firmware's. The second argument of `ip35flash` is the processor count (1, 2 or 4).

## After the install

An unattended install turns DHCP on for the onboard Ethernet port only. Set up any second adapter in the Network applet's TCP/IP properties.

An unattended install (`--disk`) gives the Administrator account an empty password and logs on by itself, so do not connect such a guest to a
network you care about. Boot the installed disk through the chain loader or the rebuilt PROM: the bring-up firmware is for installs and diagnosis.
