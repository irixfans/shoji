//! usage: odsy-modes [--strict] [--hex] [-o FILE] [--inf FILE] FILE.vfo...
//!
//! Converts the VPro `.vfo` files named on the command line into the value `odsy.sys` reads modes from (REG_BINARY `OdsyModes`
//! under the service's `Device0` key). `-o` writes the value to a file, `--hex` prints it as hex on stdout, `--inf FILE` writes an INF that
//! sets it (for the OEM tree's `CMDLINES.TXT`). Each file's result is
//! on stderr. Exit 0 when at least one file converted (with `--strict`, when all did), 1 otherwise, 2 for a bad command line.
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut strict = false;
    let mut hex = false;
    let mut out = None;
    let mut inf = None;
    let mut paths = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--strict" => strict = true,
            "--hex" => hex = true,
            "-o" => match args.next() {
                Some(p) => out = Some(p),
                None => return usage(),
            },
            "--inf" => match args.next() {
                Some(p) => inf = Some(p),
                None => return usage(),
            },
            s if s.starts_with('-') => return usage(),
            _ => paths.push(a),
        }
    }
    if paths.is_empty() || (out.is_none() && inf.is_none() && !hex) {
        return usage();
    }
    let mut files = Vec::new();
    for p in paths {
        match std::fs::read(&p) {
            Ok(d) => files.push((p, d)),
            Err(e) => {
                eprintln!("{p}: {e}");
                return ExitCode::from(1);
            }
        }
    }
    let o = odsy_modes::run(&files);
    o.report.iter().for_each(|l| eprintln!("{l}"));
    let Some(v) = o.value else { return ExitCode::from(1) };
    if let Some(p) = out {
        if let Err(e) = std::fs::write(&p, &v) {
            eprintln!("{p}: {e}");
            return ExitCode::from(1);
        }
    }
    if let Some(p) = inf {
        if let Err(e) = std::fs::write(&p, odsy_modes::inf(&v)) {
            eprintln!("{p}: {e}");
            return ExitCode::from(1);
        }
    }
    if hex {
        println!("{}", v.iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
    ExitCode::from(if strict && !o.all_ok { 1 } else { 0 })
}

fn usage() -> ExitCode {
    eprintln!("usage: odsy-modes [--strict] [--hex] [-o FILE] [--inf FILE] FILE.vfo...");
    ExitCode::from(2)
}
