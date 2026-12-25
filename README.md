# shoji

Windows NT 4.0 for MIPS on Silicon Graphics machines.

SGI never shipped it. shoji adds the missing firmware, HALs and drivers, and `sgimkiso`, which turns a Microsoft NT 4.0 MIPS CD into an
install CD for an SGI machine.

This is a tech preview. **It has only run in emulators, never on real SGI hardware.**

## Try it

Download a disk with NT 4.0 installed and boot it, or install from your own CD.

- [Indy](docs/release/install-ip22.md)
- [O2](docs/release/install-ip32.md)
- [Origin 200 and 2000](docs/release/install-ip27.md)
- [Origin 300, Fuel, Origin 350, Tezro and Onyx 350](docs/release/install-ip35.md)

Read [the known issues](docs/release/known-issues.md) first. [The release guide](docs/release/README.md) lists the downloads.

The ready-made disks contain Microsoft's Windows NT 4.0. This repository and the release archives contain no Microsoft files.

## Licence

BSD 3-Clause, in [LICENSE](LICENSE). Third-party code in the drivers keeps its own notice, and each release archive carries those notices in
`NOTICES`.

## For developers

[docs/development.md](docs/development.md) has the repository layout and how to build and check it. [docs/NOW.md](docs/NOW.md) says where
the work stands.
