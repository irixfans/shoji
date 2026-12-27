# Putting a built image into a real O2's flash

Nothing here has run on a real O2. The steps follow the stock PROM's code and the part's marking, graded as in the chips repository's `software/firmware/ip32` pages (`prom-sloader.md`, `prom-rom.md`, `prom-software.md`). The image is the 524,288-byte `prom.bin` that `tools/bootcheck/o2prom-image.sh` builds (dual image with `PROM_DUAL=1`). Its host check is [`tools/pack/o2flash.py`](../../tools/pack/o2flash.py), which runs after every dual pack.

## What the check says

```
python3 tools/pack/o2flash.py check prom.bin [--stock ip32prom.image]
```

It fails when the file is not 524,288 bytes or a segment (`sloader`, `env`, `post1`, `firmware`, `version`) has a bad header or body sum. It lists the `env` variables the image seeds, because they replace the machine's stored ones. It then gives a verdict per route. `--stock` is the image the target holds now: SGI's `ip32prom.image` or a raw dump.

## Route 1: an external programmer (the route to use)

The flash is one 512 KiB part at `0xbfc00000`, a socketed AT29C040A at U203 on the two boards photographed (**inferred** from photographs, `prom-rom.md`; other board revisions **unknown**). Swapping a socketed part is within the hardware rule; desoldering is not.

1. Power off, unplug, and discharge. Lift the part from U203 and keep it for the way back.
2. Write all 524,288 bytes of `prom.bin` at offset 0 with a programmer that supports the AT29C040A, and verify. Write the file as it is, with no byte swap.
3. Seat the part in the same orientation and power on. The first stage finds `post1` and `firmware` by name, and checks `post1`'s sum; a missing one sends it into the serial recovery loader (route 2).
4. The stored environment is now the image's. Re-enter any other variable with `setenv`. The Ethernet address is not in this flash (the one-wire ID chip holds it, `prom-firmware-env.md`).

## Route 2: the serial recovery loader (recovery only)

The stock first stage runs this loader only when `post1` or `firmware` is missing or `post1` returns (established, `prom-sloader.md`). A healthy machine cannot be sent into it; this route repairs a machine whose flash is damaged. It cannot carry our image unless the first stage is the stock one:

- It refuses every address below flash `0x4000`, so the first 16 KiB (`sloader` and, in the dual image, the start block) is never written. `o2flash.py check --stock` reports `refused` with the number of bytes that differ. Our dual image replaces the first words with its start block, so it differs. Then use route 1.
- When the first 16 KiB is equal, `o2flash.py hex prom.bin out.hex --stock ip32prom.image` writes the records. They cover whole pages from `0x4000` to the end of whichever of the two images is longer, in order, and end with one byte in the next page: the loader programs a page only when a later record pushes it out, so without that byte the last page is lost. It refuses an image whose last flash page holds data. A model of the loader in `tools/pack/test_o2flash.py` shows the file leaves flash from `0x4000` equal to the image and the first stage untouched, and that dropping the last record loses the last page.
- Connect UART A (DB-9), 8 data bits, even parity, 1 stop bit. The loader prompts `SL-<rate>-8E>` starting at 9600 baud; a break steps to the next rate (4800, 9600, 19200, 38400, 57600, 115200). Answer with `SLD` to download, then send `out.hex` as plain text. It prints a dot per page and ends with a status letter: `$` is end of file, `X` a bad checksum, `A` an address outside `0x4000` to `0x7ffff`.
- That the loader's byte stores program the AT29C040A is **inferred** from the part's page-write rule; the protection and lock state of a fitted part is **unknown**.

## Route 3: SGI's own tool

IRIX's `/sbin/flashinst` writes a container, not the raw image: a 256-byte header (magic `PROM`) followed by the flash contents. IRIX's installer runs it after installing the base software, in whole-flash mode from offset 0; the 4.18 command monitor names no command that writes the flash. It checks the magic, the body sum, the length, the PROM version (it skips an image no newer than the installed one) and the CPU-module mask (chips `software/firmware/ip32/prom-software.md`, "The container header and what writes it", at `00307b014`; established for the 4.18 header and the 6.5-base and 6.5.30 binaries' messages). Unknown: whether a release differs in a check.

We do not build that container yet, so `o2flash.py check` still prints `unknown` for this route.

## What is not covered

- A board or CPU module that boots our little-endian half still needs its mode PROM set for little-endian ([authentic-firmware](authentic-firmware.md) section 3.2); flashing does not change it.
- Recovery from a bad write is route 1 again, with the kept stock part or a stock image.
