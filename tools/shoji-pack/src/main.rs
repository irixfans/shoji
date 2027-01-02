//! Unified PROM packer, MIPS-aware SHJP/LZMA1 codec, and KKP bit profiler for shoji.
use shoji_pack::codec::reparse::{EncodeConfig, encode_best, verify_and_trim};
use shoji_pack::{codec, elf, machines, profile, transforms};
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

fn usage() {
    eprintln!(
        "usage: shoji-pack <command> [args...]\n\
         commands:\n\
         \tmachines                             list all supported SGI board flash layouts\n\
         \tencode  IN OUT [--preset DICT] [--fast|--elite] [--no-prev-op] [--end-marker]\n\
         \tdecode  IN OUT --len N [--preset DICT]\n\
         \tprofile IN [--elf FILE --base HEX] [--preset DICT] [--fast|--elite] [--top N]\n\
         \tpair-bench BE LE [--fast|--elite]    compare cross-endian sharing (raw, swap32, j/jal, hi/lo)\n\
         \tjbig    IN OUT WIDTH HEIGHT ROW_BYTES\n\
         \tchime   IN OUT [--base FILE]"
    );
}

fn parse_hex_or_dec(s: &str) -> Result<u64, String> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).map_err(|e| format!("bad hex `{s}`: {e}"))
    } else {
        s.parse::<u64>().map_err(|e| format!("bad integer `{s}`: {e}"))
    }
}

fn parse_encode_opts(args: &[String]) -> Result<(Option<PathBuf>, EncodeConfig), String> {
    let mut preset: Option<PathBuf> = None;
    let mut cfg = EncodeConfig::default();
    let mut no_prev_op = false;
    let mut end_marker = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => {
                i += 1;
                let p = args.get(i).ok_or("--preset needs a path")?;
                preset = Some(PathBuf::from(p));
            }
            "--fast" => cfg = EncodeConfig::fast(),
            "--elite" => cfg = EncodeConfig::elite(),
            "--no-prev-op" => no_prev_op = true,
            "--end-marker" => end_marker = true,
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 1;
    }
    if no_prev_op {
        cfg.try_prev_op = false;
    }
    if end_marker {
        cfg.end_marker = true;
    }
    Ok((preset, cfg))
}

fn parse_chime_opts(args: &[String]) -> Result<Option<PathBuf>, String> {
    let mut base: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--base" => {
                i += 1;
                let p = args.get(i).ok_or("--base needs a path")?;
                base = Some(PathBuf::from(p));
            }
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 1;
    }
    Ok(base)
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first().map(String::as_str) else {
        usage();
        return Err("missing command".into());
    };
    match cmd {
        "machines" => {
            for m in machines::MACHINES {
                println!(
                    "{:<5} {:<36} {:?}  flash={:>7} B  usable={:>7} B  le_xor={}  {}",
                    m.id, m.family, m.arch, m.flash_bytes, m.usable_bytes, m.le_lane_xor, m.reserved_note
                );
            }
            Ok(())
        }
        "encode" => {
            if args.len() < 3 {
                return Err("encode IN OUT [--preset DICT] [--fast|--elite] [--no-prev-op] [--end-marker]".into());
            }
            let input = fs::read(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let out_path = PathBuf::from(&args[2]);
            let (preset_path, cfg) = parse_encode_opts(&args[3..])?;
            let preset = match preset_path {
                Some(p) => fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?,
                None => Vec::new(),
            };
            let prefix = preset.len();
            let mut buf = preset;
            buf.extend_from_slice(&input);
            let enc = encode_best(&buf, prefix, &cfg);
            fs::write(&out_path, &enc.bytes).map_err(|e| format!("{}: {e}", out_path.display()))?;
            let report = profile::build_report(&enc, input.len(), None, 0);
            print!("{}", profile::format_report(&report));
            Ok(())
        }
        "decode" => {
            if args.len() < 3 {
                return Err("decode IN OUT --len N [--preset DICT]".into());
            }
            let stream = fs::read(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let out_path = PathBuf::from(&args[2]);
            let mut len: Option<usize> = None;
            let mut preset = Vec::new();
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--len" => {
                        i += 1;
                        let v = args.get(i).ok_or("--len needs a value")?;
                        len = Some(parse_hex_or_dec(v)? as usize);
                    }
                    "--preset" => {
                        i += 1;
                        let p = args.get(i).ok_or("--preset needs a path")?;
                        preset = fs::read(p).map_err(|e| format!("{p}: {e}"))?;
                    }
                    other => return Err(format!("unknown option `{other}`")),
                }
                i += 1;
            }
            let target_len = len.ok_or("decode requires --len N")?;
            let prefix = preset.len();
            let mut out = preset;
            out.resize(prefix + target_len, 0);
            let mut probs = vec![0u16; prom_unpack::SHJP_PROBS_28 + 160];
            let mut consumed = 0usize;
            let dargs = prom_unpack::DecodeArgs {
                in_ptr: stream.as_ptr() as usize,
                in_end: stream.as_ptr() as usize + stream.len(),
                out_ptr: out.as_mut_ptr() as usize,
                limit: out.len(),
                probs: probs.as_mut_ptr() as usize,
                preset: prefix,
                ring_mask: usize::MAX,
                lane_xor: 0,
                tables_buf: 0,
                tick_fn: 0,
                tick_ctx: 0,
            };
            let rc = unsafe { prom_unpack::decode_ref(&dargs, Some(&mut consumed)) };
            if rc != prom_unpack::RC_OK {
                return Err("stream failed to decode".into());
            }
            fs::write(&out_path, &out[prefix..]).map_err(|e| format!("{}: {e}", out_path.display()))?;
            println!("decoded {} bytes (consumed {} of {} input bytes)", target_len, consumed, stream.len());
            Ok(())
        }
        "profile" => {
            if args.len() < 2 {
                return Err("profile IN [--elf FILE --base HEX] [--preset DICT] [--fast|--elite] [--top N]".into());
            }
            let input = fs::read(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let mut preset = Vec::new();
            let mut elf_path: Option<PathBuf> = None;
            let mut base_addr = 0u64;
            let mut top_n = 25usize;
            let mut cfg = EncodeConfig::default();
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--preset" => {
                        i += 1;
                        let p = args.get(i).ok_or("--preset needs a path")?;
                        preset = fs::read(p).map_err(|e| format!("{p}: {e}"))?;
                    }
                    "--elf" => {
                        i += 1;
                        elf_path = Some(PathBuf::from(args.get(i).ok_or("--elf needs a path")?));
                    }
                    "--base" => {
                        i += 1;
                        base_addr = parse_hex_or_dec(args.get(i).ok_or("--base needs a value")?)?;
                    }
                    "--top" => {
                        i += 1;
                        top_n = parse_hex_or_dec(args.get(i).ok_or("--top needs a value")?)? as usize;
                    }
                    "--fast" => cfg = EncodeConfig::fast(),
                    "--elite" => cfg = EncodeConfig::elite(),
                    other => return Err(format!("unknown option `{other}`")),
                }
                i += 1;
            }
            let elf_info = if let Some(p) = elf_path {
                let bytes = fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                Some(elf::parse(&bytes)?)
            } else {
                None
            };
            let prefix = preset.len();
            let mut buf = preset;
            buf.extend_from_slice(&input);
            let enc = encode_best(&buf, prefix, &cfg);
            let report = profile::build_report(
                &enc,
                input.len(),
                elf_info.as_ref().map(|e| (e, base_addr)),
                top_n,
            );
            print!("{}", profile::format_report(&report));
            Ok(())
        }
        "pair-bench" => {
            if args.len() < 3 {
                return Err("pair-bench BE LE [--fast|--elite]".into());
            }
            let be = fs::read(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let le = fs::read(&args[2]).map_err(|e| format!("{}: {e}", args[2]))?;
            let mut cfg = EncodeConfig::default();
            for a in &args[3..] {
                match a.as_str() {
                    "--fast" => cfg = EncodeConfig::fast(),
                    "--elite" => cfg = EncodeConfig::elite(),
                    other => return Err(format!("unknown option `{other}`")),
                }
            }
            let be_enc = encode_best(&be, 0, &cfg);
            let le_solo = encode_best(&le, 0, &cfg);
            println!("BE solo:       {:>7} B ({} raw)", be_enc.bytes.len(), be.len());
            println!("LE solo:       {:>7} B ({} raw)", le_solo.bytes.len(), le.len());

            let run_dict = |label: &str, dict: &[u8], extra: usize| {
                let mut combined = Vec::with_capacity(dict.len() + le.len());
                combined.extend_from_slice(dict);
                combined.extend_from_slice(&le);
                let enc = encode_best(&combined, dict.len(), &cfg);
                assert_eq!(verify_and_trim(&combined, dict.len(), &enc.bytes), enc.bytes.len());
                let total = enc.bytes.len() + extra;
                let r = total as f64 / le_solo.bytes.len().max(1) as f64;
                println!("{label:<14} {:>7} B (stream {} + table {}, r={r:.3})", total, enc.bytes.len(), extra);
            };

            let swapped = transforms::swap32(&be);
            run_dict("dict=BE", &be, 0);
            run_dict("dict=swap32", &swapped, 0);

            let (j_tbl, j_pred) = transforms::redirects_j_jal(&be, &le);
            let mut be_plus_j = be.clone();
            be_plus_j.extend_from_slice(&j_pred);
            run_dict("dict=BE+j/jal", &be_plus_j, j_tbl.len());

            let (n_hilo, hilo_pred) = transforms::redirects_hi_lo(&j_pred, &le);
            let mut be_plus_hilo = be.clone();
            be_plus_hilo.extend_from_slice(&hilo_pred);
            println!("hi/lo pairs predicted: {n_hilo}");
            run_dict("dict=BE+hi/lo", &be_plus_hilo, j_tbl.len());
            Ok(())
        }
        "jbig" => {
            if args.len() != 6 {
                return Err("jbig IN OUT WIDTH HEIGHT ROW_BYTES".into());
            }
            let raw = fs::read(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let w = parse_hex_or_dec(&args[3])? as usize;
            let h = parse_hex_or_dec(&args[4])? as usize;
            let rb = parse_hex_or_dec(&args[5])? as usize;
            let (rate, stream) = codec::jbig::encode_jbig_best(&raw, w, h, rb);
            fs::write(&args[2], &stream).map_err(|e| format!("{}: {e}", args[2]))?;
            println!("jbig {}x{} ({} B -> {} B, rate=1/{})", w, h, h * rb, stream.len(), 1 << rate);
            Ok(())
        }
        "chime" => {
            if args.len() < 3 {
                return Err("chime IN OUT [--base FILE]".into());
            }
            let target = fs::read(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let base = match parse_chime_opts(&args[3..])? {
                Some(p) => fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?,
                None => vec![0u8; target.len()],
            };
            if base.len() != target.len() {
                return Err(format!(
                    "chime --base length ({}) does not match input length ({})",
                    base.len(),
                    target.len()
                ));
            }
            let stream = codec::chime::encode_chime(&target, &base);
            fs::write(&args[2], &stream).map_err(|e| format!("{}: {e}", args[2]))?;
            println!("chime {} B -> {} B ({:.2} bpb)", target.len(), stream.len(), 8.0 * stream.len() as f64 / target.len().max(1) as f64);
            Ok(())
        }
        other => {
            usage();
            Err(format!("unknown command `{other}`"))
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("shoji-pack: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn encode_flags_keep_overrides_regardless_of_order() {
        let (_, cfg) = parse_encode_opts(&s(&["--no-prev-op", "--end-marker", "--fast"])).unwrap();
        assert!(!cfg.try_prev_op);
        assert!(cfg.end_marker);
        let (_, cfg2) = parse_encode_opts(&s(&["--elite", "--no-prev-op"])).unwrap();
        assert!(!cfg2.try_prev_op);
        assert!(parse_encode_opts(&s(&["--bogus"])).is_err());
    }

    #[test]
    fn chime_rejects_unknown_or_incomplete_flags() {
        assert_eq!(parse_chime_opts(&s(&[])).unwrap(), None);
        assert_eq!(parse_chime_opts(&s(&["--base", "a.bin"])).unwrap(), Some(PathBuf::from("a.bin")));
        assert!(parse_chime_opts(&s(&["--bas", "a.bin"])).is_err());
        assert!(parse_chime_opts(&s(&["--base"])).is_err());
    }

    #[test]
    fn chime_rejects_mismatched_base_length_without_panicking() {
        let dir = std::env::temp_dir().join(format!("shoji-pack-chime-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let target = dir.join("t.bin");
        let base = dir.join("b.bin");
        let out = dir.join("o.bin");
        fs::write(&target, [1u8; 16]).unwrap();
        fs::write(&base, [0u8; 8]).unwrap();
        let res = run(&s(&[
            "chime",
            target.to_str().unwrap(),
            out.to_str().unwrap(),
            "--base",
            base.to_str().unwrap(),
        ]));
        let _ = fs::remove_dir_all(&dir);
        assert!(res.is_err());
    }
}
