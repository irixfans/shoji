# glbench

Measures [gl-core](../../crates/gl-core/README.md)'s CPU rasteriser two ways: on the build host, and as the MIPS instructions the guest would run.

**Host.** `tools/toolchain/ctr WORK sh /src/tools/glbench/host-bench.sh` runs `cargo bench` for gl-core (`benches/raster`): milliseconds a frame for the fixed scene `glscene.exe` draws and five heavier ones (lit spheres, a perspective textured ground, translucent quads, thousands of tiny triangles, and the Indy's 1280 by 1024 screen filled). `-- --hashes` prints the frame hashes the gl-core tests pin. The host's time says how the code does on an x86 core; it is not the guest's.

**MIPS.** `tools/toolchain/ctr WORK sh /src/tools/glbench/mips-count.sh [SCENE...]` builds `guest/` (the same scenes as a bare program) for the user-mode target's CPU and ABI (MIPS II, o32, hard float, no odd FP registers) with the flags the drivers are built with (opt-level 2, one function per codegen unit, cross-crate inlining of small functions), runs each scene under Unicorn (`count.py`) and prints the instructions it took, by function, with the frame hash. The hashes equal the host's, so the same bits come out of the MIPS FPU. The "cycles" figure is an estimate from fixed per-instruction costs (multiply 10, divide 69, single-precision add 4, multiply 7, divide 23, conversion 5) with no overlap or cache: it ranks changes and is not a time. The instruction count is exact. A scene takes seconds to minutes; the six run in parallel.

**Product.** None: this measures software. The Indy's R4400 and the O2's R5000 and R10000 run the same MIPS II code; their pipelines differ and are not modelled.

**Sources.** The R4000 family's published instruction latencies for the cycle weights (estimate only). Unicorn 2.1 as the MIPS32 core with an FPU; the program's FPU results match the host's bit for bit, which the hash comparison shows.
