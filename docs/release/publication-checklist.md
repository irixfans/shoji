# Publication checklist

What to settle before this repository goes public. Nothing in this list has been deleted or changed: it is a list of what
was found, from a read of the tree at main `e7d13350` (2026-12-20). Each item says what it is, where it is, and what to
decide. A tick box marks a decision that is still open.

## Licence

- LICENSE is the BSD 3-Clause licence, "Copyright (c) 2026 James Braid". It matches the licence policy for our code.
- Only 43 of the roughly 2,000 source files carry an `SPDX-License-Identifier: BSD-3-Clause` line: 41 `.rs` files in the
  generated register-definition crates (`crime-defs`, `gr2-defs`, `ice1724`, `kona-defs`, `mgras-defs`, `newport-defs`,
  `odsy-defs`, `rad4-defs`), `ip32/prom/firmware/src/vendor/chips_crime.rs` and `tools/promfast/ghidra/PromDecompile.java`.
- No SPDX line: about 1,147 `.rs`, 631 `.py`, 149 `.sh`, 23 `.ld`, 11 `.c`, 7 `.h` and 3 `.S` files. None of the 173
  `Cargo.toml` files has a `license` field.
- [ ] Add the SPDX line to every file we wrote and a `license = "BSD-3-Clause"` field to each crate, in one mechanical change
  that touches each owner's tree in agreement with that owner. Files that come from elsewhere (below) keep their own licence.
- Releases: `tools/release` puts `LICENSE` and a `NOTICES` directory in every asset.

## Third-party code and the notices it needs

| Where | What | Licence and obligation |
|---|---|---|
| `crates/bcm570x/src/lib.rs` | Adapted from OpenBSD's `bge` driver (Bill Paul) | BSD with an advertising clause. Binary releases must say "This product includes software developed by Bill Paul." The release README and `NOTICES` do. [`docs/provenance.md`](../provenance.md) lists it |
| `crates/qlogic-isp/firmware/isp12160.bin` and its `LICENSE` | QLogic ISP12160 firmware 10.04.41, built into `ql12160.sys` | QLogic's BSD-style licence. Redistributing the binary needs its notice, which `NOTICES` carries. This is the one third-party binary in the tree |
| `devarc/src/aic7880_seq.rs` | Adaptec AIC-7880 sequencer, from Adaptec and Justin Gibbs | BSD with a GPL alternative. Keep the header; `NOTICES` carries it. [ ] Decide whether the GPL alternative matters for a BSD tree |
| `crates/hal2/README.md` | Adapted from NetBSD's `haltwo` driver (Ruotsalainen) | BSD. The README names it; [ ] confirm the header in each adapted source file |
| `crates/mace-audio/README.md` | Adapted from OpenBSD's `mavb` driver (Kettenis) | ISC. Same as above |
| `tools/toolchain/ia64/rustc-patches/` | Patches to the Rust compiler | MIT or Apache-2.0, as the compiler. [ ] Add the licence note beside them |
| `docs/designs/ip35-nt-platform.md` (line 553) | Notes QLogic's terms | Text only |

## Microsoft material

- No Microsoft binary, library or header is committed. `crates/nt-bindings/subsets/*.h` only `#include <ntddk.h>` and similar from
  a kit you supply, and its README says no Microsoft header is ever committed.
- Building needs Microsoft's NT 4.0 DDK, SDK and C runtime (the "kits"), and running needs the user's NT 4.0 CD. The kits image
  (`tools/toolchain/Containerfile.kits`) is private by design and its CI workflow (`.forge/workflows/kits.yml`) has
  placeholder registry names. State in the public README that the kits are not provided.
- Paths and hashes that name Microsoft's CD (`NTWKS40A.iso` under `/mirror/ftp.zx.net.nz/...` in
  `crates/arcfw/src/tests.rs`, `devarc/README.md`, `docs/designs/nt-unattended-install.md`). A path and a checksum are not the
  CD, but the mirror path names a third-party site.
- `docs/research/magnum-trace/` holds text excerpts of a trace of Microsoft's own PROM and loader running in QEMU
  (`excerpt-osloader-boot.txt` and the others, plus the scripts that made them). They are logs of behaviour, not code.
  [ ] Confirm that no excerpt reproduces more of Microsoft's text than the debug strings the loader prints.
- `docs/research/wrk-drafts/` holds only a README. The Windows Research Kernel is kept out of the tree on purpose.
- `tools/ntsetup/probes/tree-cd/` is a fake CD tree of probe files we wrote, with names that look like Microsoft's. It is ours.

## SGI material

SGI's firmware, tools and IRIX source are not in the tree, and `tools/release` refuses to package SGI's PROM images and files. Four
kinds of SGI-derived content remain.

- **SGI instruction sequences as assembly.** 145 `.rs` files hold 5,613 `naked_asm!` blocks that reproduce SGI's PROM routines
  instruction for instruction, with about 4,000 doc-comment lines that say "SGI's instructions". They are the rebuilt PROMs
  that are not yet source: `ip35/baseio` (3,111 blocks, 16 files), `ip27/baseio` (662, 13), `ip22/prom` (579, 37), `ip35/prom`
  (567, 38), `ip27/prom` (396, 25), `ip30/prom` (294, 13), `ip32/prom` (3, 2) and `tools/pack` (1, 1). The repository's own rules
  say these must not be committed. [ ] The maintainers must decide whether they go, are rewritten, or stay out of the public tree.
  `tools/release` warns about them and its `[source].exclude` list can drop them from the source tarball, but the public
  repository is a separate question.
- **Facts read from SGI's code.** `ip27/prom/ip27prom.code.json` (1.4 MB of call and disassembly facts),
  `ip32/prom/firmware-modules.json`, the function maps `ip22/prom/functions*.txt` (offsets only), and
  `ip32/prom/firmware/tests/*_stock.txt` and `*.vec` (recordings of the stock PROM's behaviour used as test answers).
  [ ] Decide whether each is a fact or a copy of SGI's data.
- **A decompiler script.** `tools/promfast/ghidra/PromDecompile.java` produces a decompilation of a PROM. The script is ours
  and carries an SPDX line. Its output must never be committed. [ ] Confirm nothing under `docs/` is its output.
- **Screens and logs of SGI's PROM.** `docs/research/prom-assets` and `docs/research/iris-o2` hold screenshots and serial logs
  of the stock PROM's console. [ ] Decide whether they publish.

## Binary files in the tree

| Files | Notes |
|---|---|
| 817 `.png` | Screenshots in `docs/notebooks`: NT, IRIX and PROM screens. The NT screens show Microsoft's user interface and icons. [ ] Decide whether a screenshot of NT is acceptable to publish. The IRIX and PROM screens show SGI's text |
| 2 `.pcap` | `docs/notebooks/origint/origin200-net.pcap`, `docs/notebooks/windo2/o2-net.pcap`: emulator traffic |
| `crates/qlogic-isp/firmware/isp12160.bin` | QLogic firmware, see above |

## Private paths, hostnames and addresses

None of these is a credential. Each is a path or name that means nothing outside our lab.

- `/path/to/nvme/origami/testbench/<machine>/` at `README.md` line 71, and `/storage` in 11 more files: `crates/nt-bindings/farm.sh`,
  `tools/bootcheck/boot`, `tools/toolchain/build-all.sh`, `tools/promdiff/README.md`, `docs/designs/nt-unattended-install.md`,
  `docs/notebooks/graphics.md`, `docs/notebooks/windo2.md`, `docs/notebooks/octane/octane-audio-install-20261128.boot.txt`, and
  `docs/status/gaps/{firmware,graphics,ip32}.md`.
- `/scratch` in 44 files (mostly `docs/notebooks/prom/ip30-slice*`, `docs/notebooks/octane`, `docs/notebooks/windo2`,
  `ip32/prom/tools/run`), and `/tmp/` in 15.
- `https://labhost/...` at `docs/designs/o2-flash-install.md` line 3: a link to a private repository on our forge.
- Names of our other repositories (`chips`, `gr4` and others) in `docs/` and in the `PIN` files under `crates/`.
  `.forge/workflows/kits.yml` and `AGENTS.md` carry `shoji`. These resolve only for people with access.
- Lab addresses: the bench's tap device `192.0.2.1/24` and guest `192.0.2.1` (`ip27/setup-impact/winnt.sif`, the other answer files,
  `tools/bootcheck/checks` and the notebooks; 99 files hold a `10.x.x.x` address in all). They are private-range addresses.
- `.forge/workflows/`: `checks.yml`, `denylist.yml` and `kits.yml` run only on our forge. A public GitHub mirror ignores them.
  `denylist.yml` reads its patterns from a forge secret, so its patterns are not in the tree.
- The repository has no host name of the lab's machines (`labhost`, `labhost`, `labhost`) in any file.
- [ ] Rewrite or remove the paths and links above in a separate change, then rerun the denylist check on the result.

## What the release script already enforces

`tools/release/release build` scans every staged tree and every finished archive before it writes anything. It refuses a file
that has the name of a Microsoft or SGI file, a listed SHA-256 (SGI's PROM images, Microsoft's loader and PROM), or a binary
that names Microsoft or Silicon Graphics as its maker. The list is in `tools/release/denied.toml`. It is a net: the assets
are built only from our own build outputs, and the names above are what catches a mistake.
