//! Start System's, boot's, go's and ls's text routines against answers recorded from SGI's under
//! Unicorn (tests/record/boot_start_system.py).

use crate::boot_start_system_parse::*;
use std::cell::RefCell;

const STOCK: &str = include_str!("../tests/boot_start_system_stock.txt");

/// The file's text for bytes: hex, `-` for empty, `~` for none.
fn parse(h: &str) -> Option<Vec<u8>> {
    match h {
        "~" => None,
        "-" => Some(vec![]),
        _ => Some((0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect()),
    }
}

fn hx(b: Option<&[u8]>) -> String {
    match b {
        None => "~".into(),
        Some([]) => "-".into(),
        Some(b) => b.iter().map(|c| format!("{c:02x}")).collect(),
    }
}

fn z(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.push(0);
    v
}

fn name(b: &[u8]) -> &[u8] {
    &b[..b.len() - 1]
}

/// The zero-ended string at `p`, or None for null.
fn cstr(p: *const u8) -> Option<Vec<u8>> {
    if p.is_null() {
        return None;
    }
    let mut v = vec![];
    while unsafe { *p.add(v.len()) } != 0 {
        v.push(unsafe { *p.add(v.len()) });
    }
    Some(v)
}

/// The records that start with `prefix`, split into at most `fields` space-separated fields.
fn lines(prefix: &str, fields: usize) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    STOCK.lines().filter_map(move |l| l.strip_prefix(prefix)).map(move |l| l.splitn(fields, ' ').collect())
}

#[test]
fn word_splitter_matches_stock() {
    let mut n = 0;
    for f in lines("word ", 4) {
        let text = z(&parse(f[0]).unwrap());
        let mut cursor = text.as_ptr();
        let mut out = [0xaau8; 64];
        let got = unsafe { next_word(&mut cursor, out.as_mut_ptr()) };
        let offset = cursor as usize - text.as_ptr() as usize;
        assert_eq!((got as u8).to_string(), f[1], "{}", f[0]);
        assert_eq!(hx(Some(&out[..48])), f[2], "{}", f[0]);
        assert_eq!(offset.to_string(), f[3], "{}", f[0]);
        n += 1;
    }
    assert_eq!(n, 31);
    let f = lines("wordnull ", 3).next().unwrap();
    let mut cursor: *const u8 = std::ptr::null();
    let mut out = [0xaau8; 64];
    assert!(!unsafe { next_word(&mut cursor, out.as_mut_ptr()) });
    assert!(cursor.is_null() && f[0] == "0" && f[2] == "0" && hx(Some(&out[..48])) == f[1]);
}

#[test]
fn candidates_match_stock() {
    let names = [SYSTEM, LOADER, PARTITION, FILE];
    let mut scenarios = 0;
    let mut it = STOCK.lines().peekable();
    while let Some(head) = it.next() {
        let Some(h) = head.strip_prefix("cand ") else { continue };
        let h: Vec<&str> = h.split(' ').collect();
        let first_start = h[0] == "1";
        let values: Vec<Option<Vec<u8>>> = h[1..].iter().map(|v| parse(v).map(|b| z(&b))).collect();
        let mut c = Candidates::new();
        while let Some(call) = it.next_if(|l| l.starts_with("  call ")) {
            let f: Vec<&str> = call.trim_start().split(' ').collect();
            let asked = RefCell::new(vec![]);
            let getenv = |n: &[u8]| {
                asked.borrow_mut().push(hx(Some(name(n))));
                let i = names.iter().position(|k| *k == name(n)).expect("a variable the scenario sets");
                values[i].as_ref().map_or(std::ptr::null(), |v| v.as_ptr())
            };
            let got = unsafe { next_candidate(&mut c, f[1] == "1", first_start, getenv) };
            let got = got.map(|p| p.to_vec());
            let asked = if asked.borrow().is_empty() { "-".to_string() } else { asked.borrow().join(",") };
            assert_eq!(asked, f[2], "{head}");
            assert_eq!(hx(got.as_deref()), f[3], "{head}");
        }
        scenarios += 1;
    }
    assert_eq!(scenarios, 32);
}

const SYSTEM: &[u8] = b"SystemPartition";
const LOADER: &[u8] = b"OSLoader";
const PARTITION: &[u8] = b"OSLoadPartition";
const FILE: &[u8] = b"OSLoadFileName";

#[test]
fn partition_text_matches_stock() {
    let mut n = 0;
    for f in lines("part ", 5) {
        let (system, load) = (parse(f[0]).map(|b| z(&b)), parse(f[1]).map(|b| z(&b)));
        let ptr = |v: &Option<Vec<u8>>| v.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
        let mut buf = [b'x'; 96];
        let got = unsafe { partition_text(&mut buf, ptr(&system), ptr(&load)) };
        let asked = format!("{},{}", hx(Some(name(list_variables(true).0))), hx(Some(name(list_variables(false).0))));
        assert_eq!(asked, f[2]);
        assert_eq!((got as u8).to_string(), f[3], "{f:?}");
        assert_eq!(hx(Some(&buf[..64])), f[4], "{f:?}");
        n += 1;
    }
    assert_eq!(n, 11);
}

#[test]
fn load_failures_match_stock() {
    let unable = hx(Some(name(b"Unable to load %s: \0")));
    let mut n = 0;
    for f in lines("fail ", 3) {
        let (rc, named): (u32, bool) = (f[0].parse().unwrap(), f[1] == "1");
        let log: Vec<&str> = f[2].split(',').collect();
        assert_eq!(&log[..2], ["restart 1".to_string(), format!("printf {unable} {}", hx(Some(b"progname")))]);
        let want = match load_failure(rc, named) {
            LoadFailure::InvalidNamed => format!("printf {} {}", hx(Some(name(NOT_A_VALID_FILE))), hx(Some(b"progname"))),
            LoadFailure::InvalidBootfile => format!("printf {} {}", hx(Some(name(INVALID_BOOTFILE))), hx(Some(b"bootfile"))),
            LoadFailure::Text(line) => format!("printf {} ~", hx(Some(name(line)))),
            LoadFailure::ErrorNumber => format!("errno {rc} 0x0"),
        };
        assert_eq!(log[2..], [want], "rc {rc} named {named}");
        n += 1;
    }
    assert_eq!(n, 16);
}

#[test]
fn start_system_failure_lines_match_stock() {
    let mut n = 0;
    for f in lines("start ", 3) {
        let rc: u32 = f[0].parse().unwrap();
        let tail = f[2].split_once(",load").map(|(_, t)| t.trim_start_matches(',')).unwrap();
        let want = match (rc, start_failure(rc)) {
            (0, _) => String::new(),
            (_, Some(line)) => format!("printf {} {}", hx(Some(name(line))), hx(Some(b"part/file"))),
            (_, None) => format!("errno {rc} {}", hx(Some(name(UNABLE_TO_LOAD_BOOTFILE)))),
        };
        assert_eq!(tail, want, "rc {rc}");
        n += 1;
    }
    assert_eq!(n, 8);
}

#[test]
fn boot_option_scan_matches_stock() {
    let mut n = 0;
    let mut it = STOCK.lines().peekable();
    while let Some(head) = it.next() {
        let Some(h) = head.strip_prefix("boot ") else { continue };
        let h: Vec<&str> = h.split(' ').collect();
        let mut rest = vec![];
        while let Some(l) = it.next_if(|l| l.starts_with("  ")) {
            rest.push(l.trim_start());
        }
        let flags: Vec<&str> = rest[0].strip_prefix("flags ").unwrap().split(' ').collect();
        let file = rest[1].strip_prefix("file ").unwrap();
        let log: Vec<&str> = rest[2..].iter().map(|l| l.strip_prefix("log ").unwrap()).collect();
        // The words of the command, the candidate and the delete that fails (counting the empty first word).
        let args: Vec<Option<Vec<u8>>> = if h[0] == "!" { vec![] } else { h[0].split(',').map(|a| parse(a).map(|b| z(&b))).collect() };
        let candidate = parse(h[1]).map(|b| z(&b));
        let fail_at: Option<usize> = h[2].parse().ok();
        let ret: u32 = h[5].parse().unwrap();

        // What the stock run did during the scan: the deletes after the empty one, then what came next.
        let deletes: Vec<&str> = log.iter().skip_while(|l| !l.starts_with("delete")).take_while(|l| l.starts_with("delete")).copied().collect();
        let next = log.iter().skip_while(|l| !l.starts_with("delete")).find(|l| !l.starts_with("delete"));
        let want_end = match next {
            None => format!("return {ret}"),
            Some(l) if l.starts_with(&format!("printf {} ", hx(Some(name(UNKNOWN_OPTION))))) => {
                format!("unknown {}", l.rsplit(' ').next().unwrap())
            }
            Some(_) => "done".into(),
        };

        let mut argv: Vec<*const u8> = vec![std::ptr::null()];
        argv.extend(args.iter().map(|a| a.as_ref().map_or(std::ptr::null(), |a| a.as_ptr())));
        let mut file_ptr = candidate.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());
        let mut opts = BootOptions::default();
        let mut added = vec![];
        let mut count = 1;
        let end = unsafe {
            scan_boot_args(argv.len() as u32, argv.as_ptr(), &mut file_ptr, &mut opts, |w| {
                count += 1;
                added.push(format!("delete {}", hx(cstr(w).as_deref())));
                Some(count) == fail_at
            })
        };
        let got_end = match end {
            ScanEnd::Done => "done".to_string(),
            ScanEnd::Return(v) => format!("return {v}"),
            ScanEnd::Unknown(p) => format!("unknown {}", hx(cstr(p).as_deref())),
        };
        let words: Vec<&str> = deletes.iter().skip(1).copied().collect();
        assert_eq!(added, words, "{head}");
        assert_eq!(got_end, want_end, "{head}");
        assert_eq!(format!("{} {} {}", opts.run_loaded as u8, opts.no_start as u8, opts.file_named as u8), flags.join(" "), "{head}");
        assert_eq!(hx(cstr(file_ptr).as_deref()), file, "{head}");
        n += 1;
    }
    assert_eq!(n, 168);
}

#[test]
fn boot_loader_choice_matches_stock() {
    let mut seen = [0u32; 4];
    let mut it = STOCK.lines().peekable();
    while let Some(head) = it.next() {
        if !head.starts_with("boot ") {
            continue;
        }
        let mut rest = vec![];
        while let Some(l) = it.next_if(|l| l.starts_with("  ")) {
            rest.push(l.trim_start());
        }
        let flags: Vec<bool> = rest[0].strip_prefix("flags ").unwrap().split(' ').map(|f| f == "1").collect();
        let called = rest.iter().filter_map(|l| l.strip_prefix("log ")).find(|l| l.starts_with("load"));
        let Some(call) = called else { continue };
        let word = call.split(' ').next().unwrap();
        let (call_for, index) = match loader_call(flags[0], flags[1]) {
            LoaderCall::Entry => ("load_an", 0),
            LoaderCall::RunLoaded => ("load_a", 1),
            LoaderCall::LoadOnly => ("load_n", 2),
            LoaderCall::Load => ("load", 3),
        };
        assert_eq!(word, call_for, "{head}");
        seen[index] += 1;
        if word == "load_n" {
            // The recorded memory block is at page 0x300 with 0x100 pages.
            assert_eq!(call.split(' ').nth(2), Some(format!("0x{:x}", load_top(0x300, 0x100)).as_str()), "{head}");
        }
    }
    assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
}

#[test]
fn go_words_match_stock() {
    const STORED_ENTRY: u32 = 0x8002_0000;
    const RUN_ANSWER: u32 = 4660;
    let mut n = 0;
    let mut it = STOCK.lines().peekable();
    while let Some(head) = it.next() {
        let Some(h) = head.strip_prefix("go ") else { continue };
        let h: Vec<&str> = h.split(' ').collect();
        let mut want = vec![];
        while let Some(l) = it.next_if(|l| l.starts_with("  ")) {
            want.push(l.trim_start().strip_prefix("log ").unwrap().to_string());
        }
        let args: Vec<Vec<u8>> = if h[0] == "!" { vec![] } else { h[0].split(',').map(|a| z(&parse(a).unwrap())).collect() };
        let boot_file = parse(h[1]).map(|b| z(&b));
        let fail_at: Option<usize> = h[2].parse().ok();
        let ret: u32 = h[3].parse().unwrap();

        let log = RefCell::new(vec![]);
        let count = RefCell::new(0usize);
        // Stock's stand-in number parser takes a whole word of lowercase hex digits.
        let number = |p: *const u8| {
            let text = cstr(p).unwrap();
            log.borrow_mut().push(format!("parse {}", hx(Some(&text))));
            let whole = text.iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c));
            whole.then(|| u32::from_str_radix(std::str::from_utf8(&text).unwrap(), 16).unwrap_or(0))
        };
        let argv: Vec<*const u8> = args.iter().map(|a| a.as_ptr()).collect();
        let got = unsafe {
            go_arguments(
                argv.len() as u32,
                argv.as_ptr(),
                STORED_ENTRY,
                boot_file.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()),
                number,
                || log.borrow_mut().push("init".into()),
                |w| {
                    *count.borrow_mut() += 1;
                    log.borrow_mut().push(format!("delete {}", hx(cstr(w).as_deref())));
                    Some(*count.borrow()) == fail_at
                },
            )
        };
        let result = match got {
            Ok(entry) => {
                log.borrow_mut().push("restart".into());
                log.borrow_mut().push(format!("run 0x{entry:x} 0 {} env 0x81072000", count.borrow()));
                RUN_ANSWER
            }
            Err(v) => v,
        };
        assert_eq!(*log.borrow(), want, "{head}");
        assert_eq!(result, ret, "{head}");
        n += 1;
    }
    assert_eq!(n, 40);
}
