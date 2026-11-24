# Documentation

- [plan.md](plan.md): the working plan for Windows NT 4.0 on SGI machines.
- Designs, in [designs/](designs/):
  - [windo2-nt-platform.md](designs/windo2-nt-platform.md): O2 (IP32), R5000
  - [windy-nt-platform.md](designs/windy-nt-platform.md): Indy and Indigo2 (IP22, IP24)
  - [indy-firmware-handoff.md](designs/indy-firmware-handoff.md): the Indy PROM hook and what the ARC stage must provide
  - [windigo-nt-platform.md](designs/windigo-nt-platform.md): Indigo R4000 (IP20)
  - [origint-nt-platform.md](designs/origint-nt-platform.md): Origin 200, Origin 2000 and Onyx2 (IP27)
  - [ip35-nt-platform.md](designs/ip35-nt-platform.md): Origin 300 and 350, Tezro and the other IP35 machines
  - [octane-nt-platform.md](designs/octane-nt-platform.md): Octane and Octane2 (IP30)
  - [o2-little-endian.md](designs/o2-little-endian.md): a little-endian CPU for QEMU's O2 model
  - [prom-rust-pipeline.md](designs/prom-rust-pipeline.md): from SGI PROM images to Rust firmware
- [research/](research/): specifications, feasibility studies, reviews and spike results behind the designs.
- Engineering notebooks, in [notebooks/](notebooks/README.md):
  - [windo2.md](notebooks/windo2.md): O2 (IP32)
  - [windy.md](notebooks/windy.md): Indy and Indigo2 on iris
  - [origint.md](notebooks/origint.md): Origin 200 and 2000 (IP27)
  - [prom.md](notebooks/prom.md): the PROM-to-Rust pipeline
  - [shared.md](notebooks/shared.md): NT 4.0 MIPS facts, the toolchain, ARC and ARCS
