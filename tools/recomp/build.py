"""Compile a recomp output directory for both byte orders in the toolchain container: the check that the generated Rust builds.

The output directory is a library tree (lib.rs, rt.rs, dispatch.rs, routines/). This wraps it in a bin crate under the work
directory with the guest-call trampoline, the link script and one exported entry per routine, which the harness runs."""
import json
import os
import shutil
import subprocess

import emit
import trampoline

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
TARGETS = {"o32": {"be": "ip32/targets/mips-r5000-none.json", "le": "ip32/targets/mipsel-r5000-none.json"},
           "n64": {"be": "ip27/prom/targets/mips64-r10000-none.json", "le": "ip27/prom/targets/mips64el-r10000-none.json"}}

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
mod abi;
mod rt;
mod dispatch;
mod routines;
use rt::*;
global_asm!(r#"{tramp}"#, gcr = sym GCR);
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }
#[no_mangle]
pub extern "C" fn _start() -> ! { loop {} }
'''


def crate(outdir, workdir, name, manifest=None, opt="2"):
    """Copy the generated tree into workdir/name as a bin crate; entries come from the manifest (or outdir/manifest.json)."""
    if manifest is None:
        with open(os.path.join(outdir, "manifest.json")) as f:
            manifest = json.load(f)
    m = manifest
    dst = os.path.join(workdir, name)
    shutil.rmtree(dst, ignore_errors=True)
    os.makedirs(os.path.join(dst, "src"))
    for f in ("rt.rs", "dispatch.rs", "abi.rs"):
        shutil.copy(os.path.join(outdir, f), os.path.join(dst, "src", f))
    shutil.copytree(os.path.join(outdir, "routines"), os.path.join(dst, "src", "routines"))
    ab = m["image"]["abi"]
    entries = []
    for r in m["routines"]:
        if r["status"] in ("lifted", "instruction-level"):
            a = int(r["address"], 16)
            fn = emit.entry_name(a, ab, r["status"] == "lifted")
            entries.append('#[no_mangle]\npub unsafe extern "C" fn e_%s(g: &mut Regs) { routines::%s::%s(g) }' % (fn[2:], r["rust_name"], fn))
    os.makedirs(os.path.join(dst, ".cargo"))
    for path, text in (("src/main.rs", MAIN.replace("{tramp}", trampoline.text(ab)) + "\n".join(entries) + "\n"),
                       ("Cargo.toml", CARGO % (opt if opt.isdigit() else '"%s"' % opt)), ("link.ld", LINK),
                       (".cargo/config.toml", '[build]\nrustflags = ["-C", "link-arg=-Tlink.ld", "-C", "link-arg=--no-gc-sections", "-C", "relocation-model=static", "-C", "target-feature=+nomadd4"]\n')):
        with open(os.path.join(dst, path), "w") as f:
            f.write(text)
    return dst


def build(workdir, name, order, abi="o32", jobs=None):
    """Build crate `name` under workdir for `be` or `le`; returns the ELF path. Runs in the toolchain image (tools/toolchain/ctr)."""
    spec = TARGETS[abi][order]
    tgt = os.path.basename(spec)[:-5]
    cmd = ("cd /w/%s && CARGO_TARGET_DIR=/w/%s/target-%s cargo build --release --target /src/%s "
           "-Zbuild-std=core,compiler_builtins -Zjson-target-spec 2>&1 | tail -40" % (name, name, order, spec))
    r = subprocess.run([os.path.join(REPO, "tools", "toolchain", "ctr"), workdir, "sh", "-c", cmd], capture_output=True, text=True)
    if r.returncode or "error" in r.stdout.lower():
        raise SystemExit("build %s %s failed:\n%s%s" % (name, order, r.stdout, r.stderr))
    return os.path.join(workdir, name, "target-%s" % order, tgt, "release", "lifted")
