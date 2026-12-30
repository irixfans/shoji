//! `recomp-link CRATE TARGET.json OUT [PROM.json] --facts IMAGE --segment FILE [--measure | --trap-missing] [--trace-devices] [--layer FILE] [PACK_ARGS...]`: link a crate
//! and SGI's data into an O2 firmware segment, packed into OUT/prom.bin, or measure an Origin PROM's (no PROM.json).
//! recomp/README.md says what each input is.

use recomp_crate::link::{link, Options};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

/// Takes `name VALUE` out of `args`.
fn option(args: &mut Vec<OsString>, name: &str) -> Option<PathBuf> {
    let at = args.iter().position(|a| a == name)?;
    (at + 1 < args.len()).then(|| args.drain(at..at + 2).nth(1).map(PathBuf::from)).flatten()
}

fn main() -> ExitCode {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    let (facts, segment) = (option(&mut args, "--facts"), option(&mut args, "--segment"));
    let layer = option(&mut args, "--layer");
    let flag = |name: &str| args.iter().any(|a| a == name);
    let (measure, trap_missing) = (flag("--measure"), flag("--trap-missing"));
    let trace_devices = flag("--trace-devices");
    args.retain(|a| a != "--measure" && a != "--trap-missing" && a != "--trace-devices");
    let ([krate, target, out, rest @ ..], Some(facts), Some(segment)) = (args.as_slice(), facts, segment) else {
        eprintln!("usage: recomp-link CRATE TARGET.json OUT [PROM.json] --facts IMAGE --segment FILE [--measure | --trap-missing] [--trace-devices] [--layer FILE] [PACK_ARGS...]");
        return ExitCode::from(2);
    };
    let path = PathBuf::from;
    let (prom, pack_args) = rest.split_first().map_or((None, rest), |(p, more)| (Some(path(p)), more));
    let options = Options { facts, segment, measure, trap_missing, trace_devices, layer };
    match link(&path(krate), &path(target), &path(out), prom.as_deref(), &options, pack_args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("recomp-link: {e}");
            ExitCode::FAILURE
        }
    }
}
