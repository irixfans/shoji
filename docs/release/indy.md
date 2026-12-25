# Indy

SGI Indy (IP24, R4400) on the iris emulator. [Install](install.md) says how to run it, and [known issues](known-issues.md#indy) what is broken.

## What works

- Installing NT from your own CD, and starting the installed system to the desktop
- Restart
- Network (tested with ping only)
- Sound playback and volume
- Newport graphics at 1280 x 1024, 8 bits, with accelerated drawing
- OpenGL (one test scene, geometry done by the CPU)
- Crash dumps

Network, sound, graphics, restart and crash dumps were tested starting from the rebuilt PROM.

## Other firmware

The [install steps](install.md) use our bring-up firmware (`devarc`). The rebuilt PROM, a tech preview, starts from power-on and runs the
unattended install. It is in the release archive with the settings files iris needs:

```
echo 'devices = []' > iris.toml
./iris --machine indy_ip24 --prom firmware/rebuilt-prom/indy.bin --nvram firmware/rebuilt-prom/nvram.bin --scsi2 nt.raw --cdrom4 nt.iso
```

`nt.raw` and `nt.iso` come from [Install from your own CD](install.md#install-from-your-own-cd). Keep `nvram.bin.cpu-eerom` beside
`nvram.bin`: without it the PROM starts big-endian. If the machine boots IRIX or shows a menu, iris is not reading `nvram.bin`.
