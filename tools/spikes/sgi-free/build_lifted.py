"""Generate the crate for a set of lifted routines and build it for both byte orders in the toolchain container."""
import os
import subprocess

import lift
import mk_trampoline

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", "..", ".."))

CARGO = '''[package]
name = "lifted"
version = "0.0.0"
edition = "2021"

[[bin]]
name = "lifted"
path = "src/main.rs"

[profile.release]
opt-level = %s
panic = "abort"
debug = false
codegen-units = 16
'''

LINK = '''ENTRY(_start)
SECTIONS {
  . = 0x82000000;
  .text : { *(.text*) }
  .rodata : { *(.rodata*) *(.srodata*) }
  .data : { *(.data*) *(.sdata*) }
  .bss : { *(.bss*) *(.sbss*) *(COMMON) }
  /DISCARD/ : { *(.MIPS.abiflags) *(.reginfo) *(.comment) *(.pdr) *(.gnu.attributes) *(.eh_frame*) }
}
'''

MAIN = '''#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]
use core::arch::global_asm;
mod rt;
mod gen;
use rt::*;
global_asm!(r#"{tramp}"#, gcr = sym GCR);
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }
#[no_mangle]
pub extern "C" fn _start() -> ! { loop {} }
'''


def generate(outdir, funcs, fetch, hand=None, opt="2", names=None):
    """funcs: [(addr, size)]; hand: {addr: rust source of `pub unsafe fn h_<addr>(g: &mut Regs)`} replacing a lifted routine.
    Returns the lift statistics and the per-routine text sizes."""
    hand = hand or {}
    os.makedirs(os.path.join(outdir, "src"), exist_ok=True)
    stats, per = lift.new_stats(), {}
    known = {a for a, _ in funcs}
    body, entries, dispatch = [], [], []
    for a, size in funcs:
        st = lift.new_stats()
        if a in hand:
            text, calls = hand[a], set()
            fn = "h_%08x" % a
            st["routines"] = 1
        else:
            text, calls = lift.lift_function(fetch, a, size, known, st)
            fn = "f_%08x" % a
        per[a] = (st, text.count("\n") + 1)
        stats.update(st)
        body.append(text)
        entries.append('#[no_mangle]\npub unsafe extern "C" fn e_%08x(g: &mut Regs) { %s(g) }' % (a, fn))
        dispatch.append("        %#x => %s(g)," % (a, fn))
    gen = ["use crate::rt::*;", "use core::arch::asm;", ""] + body + entries
    gen.append("pub unsafe fn callg(g: &mut Regs, t: u32, a: &[u32]) -> u32 {\n    for (k, v) in a.iter().enumerate() {\n        g.r[4 + k] = sx32(*v);\n    }\n    call(g, t);\n    g.r[2] as u32\n}")
    gen.append("pub unsafe fn ret_v1(g: &Regs) -> u32 {\n    g.r[3] as u32\n}")
    gen.append("pub unsafe fn call(g: &mut Regs, t: u32) {\n    match t {\n" + "\n".join(dispatch) + "\n        _ => guest_call(g, t),\n    }\n}")
    open(os.path.join(outdir, "src", "gen.rs"), "w").write("\n\n".join(gen) + "\n")
    rt = open(os.path.join(HERE, "rt", "rt.rs")).read().replace("static mut GCR", "pub static mut GCR")
    open(os.path.join(outdir, "src", "rt.rs"), "w").write(rt)
    open(os.path.join(outdir, "src", "main.rs"), "w").write(MAIN.replace("{tramp}", mk_trampoline.text()))
    open(os.path.join(outdir, "Cargo.toml"), "w").write(CARGO % (opt if opt.isdigit() else "\"%s\"" % opt))
    open(os.path.join(outdir, "link.ld"), "w").write(LINK)
    os.makedirs(os.path.join(outdir, ".cargo"), exist_ok=True)
    open(os.path.join(outdir, ".cargo", "config.toml"), "w").write(
        '[build]\nrustflags = ["-C", "link-arg=-Tlink.ld", "-C", "link-arg=--no-gc-sections", "-C", "relocation-model=static"]\n')
    return stats, per


def build(workdir, crate, order):
    """Build crate (a directory under workdir) for `be` or `le`; returns the ELF path. Runs in the toolchain image (tools/toolchain/ctr)."""
    target = {"be": "mips-r5000-none", "le": "mipsel-r5000-none"}[order]
    cmd = ("cd /w/%s && CARGO_TARGET_DIR=/w/%s/target-%s cargo build --release --target /src/ip32/targets/%s.json "
           "-Zbuild-std=core,compiler_builtins -Zjson-target-spec 2>&1 | tail -30" % (crate, crate, order, target))
    r = subprocess.run([os.path.join(REPO, "tools", "toolchain", "ctr"), workdir, "sh", "-c", cmd], capture_output=True, text=True)
    if r.returncode or "error" in r.stdout.lower():
        raise SystemExit("build %s %s failed:\n%s%s" % (crate, order, r.stdout, r.stderr))
    return os.path.join(workdir, crate, "target-%s" % order, target, "release", "lifted")
