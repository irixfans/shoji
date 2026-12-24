# O2: installing Windows NT 4.0

This guide covers the SGI O2 (IP32) on QEMU. Everything below has run only in an emulator. [The known issues](known-issues.md) lists what is
missing or unreliable.

## What you need

- Your own Windows NT 4.0 Workstation for MIPS CD image (build 1381 with Service Pack 1 is the supported one).
- A release of QEMU's `sgi-origami` branch that carries the O2 flash fix, which is still in review. The release notes name the QEMU release that has it.
- No SGI PROM image. The O2's PROM image in this release is built from our source and SGI's data files in `ip32/prom/data`
  (art, sounds, the version and environment segments and the SCSI sequencer program), with no SGI image as an input.
- Linux on x86-64.

## What works

<!-- claims:ip32 -->
| Machine | What works | Route | Check | Result |
|---|---|---|---|---|
| O2 | Installs NT from the SGI CD onto a blank disk, answered by hand, and reaches the desktop | bring-up firmware | `o2-blank-iso-setup` | passed 2026-12-21 and again 2026-12-22; 12 of 12 install assertions |
| O2 | Installs unattended from the SGI CD and a prepared disk | rebuilt PROM | `o2-iso-setup` | passed 2026-12-21 |
| O2 | Starts the installed system to the desktop on the R5000 module | rebuilt PROM | `o2-prom-desktop` | passed 2026-12-19 |
| O2 | Starts the installed system to the desktop on the R10000 module | rebuilt PROM | `o2-r10000-prom-desktop` | passed 2026-12-19 |
| O2 | Answers ping through the MACE Ethernet driver | rebuilt PROM | `o2-net-node` | passed 2026-12-19 |
| O2 | Shuts down and powers off | rebuilt PROM | `o2-poweroff` | passed 2026-12-19 |
<!-- /claims -->

## Make the install CD

```
bin/sgimkiso --machine ip32 --nt-iso NTWKS40A.iso --drivers built -o ip32.iso
```

`sgimkiso` copies your CD's files unchanged, edits Setup's own list files to add our HAL and drivers, and writes a new ISO. Your CD is not
modified. It warns on any build other than the supported one and stops only if the CD is not an NT MIPS CD or one of our files is missing.

With `--disk nt.raw` the tool also writes a 2 GiB disk laid out as NT's own installer would, and Setup runs unattended to the desktop.
Without it the CD is for a blank disk and you answer Setup's questions.

## The three firmware routes

| Route | O2 | Pros | Cons |
|---|---|---|---|
| Bring-up firmware (`devarc`) | `firmware/devarc/flash-o2.bin` | Writes disks, so `arcinst` can partition a blank disk. The only route that installs the blank-disk CD | A test and diagnostic firmware of ours, not what an O2 runs. Not a PROM |
| SGI's PROM and our chain loader | not offered | | The O2's byte order comes from the CPU module, not from software, so there is nothing for a loader to switch |
| Our rebuilt little-endian PROM (tech preview) | `firmware/rebuilt-prom/prom.bin` | The machine's own firmware path from power-on. Runs the unattended install and every later boot | Reads disks through the PROM and has no write path yet, so `arcinst` cannot partition a blank disk. The PROM is made by an instruction-level translator that is being replaced |

The emulator is started with a CPU module that is little-endian from power-on (`big-endian=off`). Nobody has measured what a real O2 module does, so
that is an assumption.

## Route: our rebuilt PROM, unattended

Build the CD with `--disk nt.raw`, then:

```
qemu-system-mips64 \
  -M o2,rom-image=firmware/rebuilt-prom/prom.bin,rom-size=524288,rom-offset=0,rom-pad-byte=238,rom-at29c040a-protection=disabled,rom-at29c040a-lower-lock=unlocked,rom-at29c040a-upper-lock=unlocked,emu-id=42,processor=r5000-200mhz-1mb,password-clear-input=0 \
  -cpu R5000,x-r5000-ec=3,x-r5000-ep=5,big-endian=off -m 1G -accel tcg,thread=single -icount shift=4,sleep=off \
  -drive if=none,id=d0,file=nt.raw,format=raw -device scsi-hd,bus=aic0.0,scsi-id=1,drive=d0 \
  -drive if=none,id=c0,file=ip32.iso,media=cdrom,readonly=on -device scsi-cd,bus=aic0.0,scsi-id=4,drive=c0 \
  -serial stdio
```

`-icount shift=4` matters: the flash chip model's write timing runs on the emulator's virtual clock, and a loaded host breaks the PROM's settings
write without it. The PROM waits five seconds for Esc, then starts the layer, which finds no NT on the disk and runs Setup from the CD. Setup
restarts twice. For the R10000 module use `processor=r10000-195mhz-1mb` and `-cpu R10000,big-endian=off`.

## Route: bring-up firmware, blank disk

Run the same command with `firmware/devarc/flash-o2.bin` in place of `prom.bin` and with the CD built without `--disk`. The blank disk is a
2 GiB raw file (`truncate -s 2G nt.raw`). The firmware runs `arcinst` from the CD on the serial console: choose Configure Partitions, create the
system partition and let it format. Text mode finds our HAL, the CRIME display and the MACE keyboard and pointer by itself. GUI mode asks the
usual questions: name, CD key (the first box needs a Tab after its third digit), computer name, Administrator password, repair disk, components and
network. When the desktop appears the install is done. Booting that disk afterwards with `prom.bin` has not been run: the PROM route has run only on disks that the PROM route installed.

## After the install

An unattended install (`--disk`) gives the Administrator account an empty password and logs on by itself, so do not connect such a guest to a
network you care about. On an attended install Setup's network page does not detect the Ethernet adapter: press Start Search, then Select from list, and pick "SGI O2 MACE Ethernet Adapter". The OpenGL driver and the audio driver install by themselves.
