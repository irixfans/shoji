# Known issues

Everything below was seen in an emulator. None of it has been checked on real hardware, and the real machines may differ.

## Things you must supply or build

- **There is no O2 firmware in the release.** Building it needs your own PROM image, because the build packs SGI's modules into
  it. The Indy's firmware is shipped as parts, and you join them with your own PROM image.
- **There is no standalone launcher.** The emulator command lines live in `tools/bootcheck/boot`. The tool that makes the install
  CD is still being written (see [the guide](README.md#make-the-install-cd)).
- **The Origin and Origin 300 installs run through a bring-up stage that you build from source** (`devarc/build.sh`). Setup
  through SGI's PROM and the chain loader has not been run.
- **The Indy needs iris branch `indy/nt`**, which is not in iris's main branch. Setup needs its fix for unaligned accesses.
  The Origin and Origin 300 families need a QEMU `sgi-origami` that reads the node flash a doubleword at a time and has
  the little-endian PIC. The O2 needs a QEMU that models the little-endian CPU module.

## Reliability

- Several checks passed in one run and failed in the next without a cause: two-processor starts on the Origin 200 and 2000,
  the Onyx 350's desktop, and the network, serial, USB and sound checks of the Origin 300 family. The tables say which. Expect an
  occasional bad boot.
- Two-processor NT boots on the Origin family stopped with STOP 0x3B in 29 of 32 runs when the emulator ran single-threaded.
  The cause is not confirmed. The checks use the multi-threaded mode.
- The `origin2000-rad4km-mp2-setup` run once stopped with STOP 0xA while NT mapped an image: a race in NT's mapping, known,
  not retried.
- The Tezro and Onyx 350 uniprocessor sets are the ones that pass Setup. `tezro-setup` hangs in GUI mode and `onyx350-setup` stops
  with STOP 0x3B in the installed system's first boot.
- The Origin 350's Server Setup (`origin350-server-setup`) fails on a timeout in the check's start-up script. The cause is not found.

## Features that are missing or limited

- **Graphics is a stand-in on the Origin 300 family.** NT shows a VGA card, not SGI's board. The Origin 200 and 2000 use a plain
  RAD4 framebuffer. The Indy and O2 have accelerated drivers but OpenGL is software with a few test scenes.
- **The Indy's Newport runs at 1280 x 1024 with 8 bits only.**
- **Sound:** the Indy has playback and volume but no recording. The O2's playback check is out of date, so only the driver
  install counts. Details are in [the feature table](features.md).
- **Crash dumps:** the O2 dump hangs after the STOP. No Origin 300 family machine other than the Origin 300 and 350 has a dump
  check.
- **Switching to IRIX** works on the Origin 300 family only, with your own IRIX disk. On the Indy it fails, and on the Origin 200
  and 2000 and O2 the release has no image that can switch back.
- **Our own PROM instead of SGI's** reached the NT desktop on the Origin 200, the Origin 300 with two processors, Fuel, Origin 350,
  Onyx 350 and Tezro (2026-12-20, one run each). It does not start on the Origin 2000 yet, and the release does not use it on any
  of them.
- **USB** has no driver for the O2, Origin 200 or Origin 2000, and the Indy has no USB hardware. The Origin 300 family has a USB stack.
- **Serial on the Indy** fails its check on the iris this release names, for want of a loopback in iris.
- **NT Server** is installed only where the table says so. Server Setup needs your NT 4.0 Server CD.
- **Real hardware:** nothing is known. In particular, whether a real PROM replays the mode word at reset, how real flash behaves
  when the chain loader rewrites it, and the byte order of a real O2 module are inferred or unknown, and are stated as such in
  the documents under `docs/status`.

## Security

The answer files give the Administrator account an empty password and log on automatically for the checks. Do not expose
a guest installed from this release to a network you do not control.
