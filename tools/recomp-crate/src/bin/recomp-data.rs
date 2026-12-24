//! `recomp-data --image o2|ip27|io6|ip35|ip24 --facts IMAGE --segment FILE OUT`: SGI's data in little-endian order.
//! recomp/README.md says what OUT holds.

use recomp_crate::images::Image;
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
    let image = option(&mut args, "--image").and_then(|n| Image::by_name(n.to_str()?));
    let (facts, segment) = (option(&mut args, "--facts"), option(&mut args, "--segment"));
    let (Some(image), Some(facts), Some(segment), [out]) = (image, facts, segment, args.as_slice()) else {
        eprintln!("usage: recomp-data --image o2|ip27|io6|ip35|ip24 --facts IMAGE --segment FILE OUT");
        return ExitCode::from(2);
    };
    match recomp_crate::data::write(image, &facts, &segment, out.as_ref()) {
        Ok(r) => {
            println!(
                "recomp-data: {} bytes swapped, {} single bytes, {} string, {} ambiguous, {} unnamed \
                 (the last two keep SGI's order: unswapped.tsv)",
                r.swapped, r.bytes, r.string, r.ambiguous, r.unnamed
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("recomp-data: {e}");
            ExitCode::FAILURE
        }
    }
}
