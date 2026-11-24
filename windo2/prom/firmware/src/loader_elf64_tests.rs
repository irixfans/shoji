//! Replays the stock 64-bit ELF loader's runs (tests/loader_elf64_stock.txt): synthetic ELF64
//! files, scripted reads, descriptors and allocations; the file, the console and the descriptor
//! calls in order, the return value, the memory it wrote and the loader's statics.

use super::sys::{self, FIRST_FD, NETWORK_DRIVER};
use super::*;
use crate::config_tree_core::ext::{put_cstr, reset, take_log, w32};
use std::collections::HashMap;
use std::sync::Mutex;

/// The loader's statics are shared by the process, so tests that call it take turns.
static LOCK: Mutex<()> = Mutex::new(());

const NAME: u32 = 0x8060_0000;
const EHDR: u32 = 0x8060_1000;
const ENTRY_OUT: u32 = 0x8060_2000;
const IOB: u32 = 0x8060_3000;
const DESC: u32 = 0x8060_4000;
/// Memory the recording filled with 0xa5 first, so that a clear shows.
const PREFILL: [(u32, u32); 3] = [(0x8020_0000, 0x300), (0x8021_0000, 0x300), (0x809f_fc00, 0x400)];
const IDENT: [u8; 5] = [0x7f, 0x45, 0x4c, 0x46, 2];

struct Scenario {
    name: String,
    file: Vec<u8>,
    opts: HashMap<String, String>,
    ret: u32,
    log: Vec<String>,
    mem: Vec<(u32, u32, String)>,
    state: String,
}

fn unhex(text: &str) -> Vec<u8> {
    let (mut out, mut it) = (Vec::new(), text.chars().peekable());
    while let Some(c) = it.next() {
        if c == '(' {
            let n: String = it.by_ref().take_while(|c| *c != ')').collect();
            out.extend(std::iter::repeat_n(0, n.parse().unwrap()));
        } else {
            let lo = it.next().unwrap();
            out.push(u8::from_str_radix(&format!("{c}{lo}"), 16).unwrap());
        }
    }
    out
}

/// An image written as patches (offset:hex) to an earlier scenario's.
fn patched(base: &[u8], patches: &str) -> Vec<u8> {
    let mut out = base.to_vec();
    for p in patches.split(' ') {
        let (at, hex) = p.split_once(':').unwrap();
        let at = usize::from_str_radix(at, 16).unwrap();
        let bytes = unhex(hex);
        out[at..at + bytes.len()].copy_from_slice(&bytes);
    }
    out
}

fn parse(text: &str) -> (Vec<Scenario>, Vec<&str>) {
    let (mut all, mut cur, mut vectors) = (Vec::new(), None::<Scenario>, Vec::new());
    for line in text.lines() {
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        if cur.is_none() && key != "scenario" {
            vectors.push(line);
            continue;
        }
        match key {
            "scenario" => {
                cur = Some(Scenario {
                    name: rest.into(),
                    file: vec![],
                    opts: HashMap::new(),
                    ret: 0,
                    log: vec![],
                    mem: vec![],
                    state: String::new(),
                })
            }
            "end" => all.push(cur.take().unwrap()),
            _ => {
                let s = cur.as_mut().unwrap();
                match key {
                    "file" => match rest.strip_prefix('@') {
                        Some(r) => {
                            let (base, patches) = r.split_once(' ').unwrap_or((r, ""));
                            let earlier = all.iter().find(|e: &&Scenario| e.name == base).unwrap();
                            s.file = if patches.is_empty() { earlier.file.clone() } else { patched(&earlier.file, patches) };
                        }
                        None => s.file = unhex(rest),
                    },
                    "opt" => {
                        let (k, v) = rest.split_once('=').unwrap();
                        s.opts.insert(k.into(), v.into());
                    }
                    "return" => s.ret = u32::from_str_radix(rest.trim_start_matches("0x"), 16).unwrap(),
                    "mem" => {
                        let f: Vec<&str> = rest.split(' ').collect();
                        let addr = u32::from_str_radix(f[0].trim_start_matches("0x"), 16).unwrap();
                        s.mem.push((addr, f[1].parse().unwrap(), f[2].into()));
                    }
                    "state" => s.state = rest.into(),
                    _ => s.log.push(line.into()),
                }
            }
        }
    }
    (all, vectors)
}

fn fnv(bytes: impl Iterator<Item = u32>) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}")
}

fn numbers(v: &str) -> Vec<u32> {
    v.split(',').filter(|x| !x.is_empty()).map(|x| x.parse().unwrap()).collect()
}

fn setup(s: &Scenario) {
    reset();
    *STATE.get() = State::new();
    for (at, n) in PREFILL {
        for i in 0..n {
            w8(at + i, 0xa5);
        }
    }
    put_cstr(Some(NAME), b"/dev/disk/kernel");
    for (i, b) in IDENT.iter().enumerate() {
        w8(EHDR + i as u32, u32::from(*b));
    }
    if s.opts.contains_key("net") {
        w32(IOB + 0x58, NETWORK_DRIVER);
    }
    w32(DESC + 4, 0x900);
    w32(DESC + 8, 0x100);
    let flag = |k: &str| s.opts.get(k).is_some_and(|v| v == "1");
    let pair = |k: &str| s.opts.get(k).map(|v| numbers(v)).map(|v| (v[0], v[1]));
    sys::SCRIPT.with(|sc| {
        let mut sc = sc.borrow_mut();
        *sc = sys::Script::default();
        sc.file = s.file.clone();
        sc.pos = IDENT.len() as u64;
        sc.debug = flag("debug");
        sc.verbose = u32::from(flag("verbose"));
        sc.fd_entry = IOB;
        sc.valid_fds = match s.opts.get("valid_fd") {
            Some(v) => numbers(v).first().map_or(0..0, |f| *f..*f + 3),
            None => FIRST_FD..FIRST_FD + 3,
        };
        sc.next_fd = FIRST_FD + 1;
        sc.read_fail = pair("read_fail");
        sc.short_read = pair("short_read");
        sc.seek_fail = s.opts.get("seek_fail").map_or(0, |v| v.parse().unwrap());
        sc.open_fail = s.opts.get("open_fail").map_or(0, |v| v.parse().unwrap());
        sc.descriptor = if s.opts.get("desc").is_some_and(|v| v == "0") { 0 } else { DESC };
        sc.fits = s.opts.get("fits").map_or(vec![1], |v| numbers(v));
        sc.range = s.opts.get("range").map_or(0, |v| v.parse().unwrap());
        sc.register = s.opts.get("register").map_or(0, |v| v.parse().unwrap());
    });
    if let Some(k) = s.opts.get("malloc_fail_after") {
        crate::config_tree_core::ext::with(|w| w.fail_after = Some(k.parse().unwrap()));
    }
}

fn state_words() -> String {
    let st = state();
    let w = |at: usize| u32::from_be_bytes(st.work[at..at + 4].try_into().unwrap());
    let words = [
        st.position,
        st.start_found,
        st.start_value,
        st.start_section,
        st.first_exec_seen,
        st.first_exec[0],
        st.first_exec[1],
        w(0),
        w(4),
        w(8),
        w(12),
        st.sections,
        st.accum[0],
        st.accum[1],
        st.symtab,
        st.binding_local,
        st.location[0],
        st.location[1],
        sys::verbose_word(),
    ];
    words.iter().map(|v| format!("{v:x}")).collect::<Vec<_>>().join(" ")
}

fn run(s: &Scenario) -> Result<(), String> {
    setup(s);
    let ret = load_elf64(NAME, FIRST_FD, ENTRY_OUT, EHDR);
    let log = take_log();
    let want: Vec<&String> = s.log.iter().collect();
    for (i, (got, want)) in log.iter().zip(want.iter()).enumerate() {
        if got != *want {
            return Err(format!("log line {i}:\n  stock {want}\n  ours  {got}"));
        }
    }
    if log.len() != want.len() {
        return Err(format!("log has {} lines, stock {}", log.len(), want.len()));
    }
    if ret != s.ret {
        return Err(format!("returned {ret:#x}, stock {:#x}", s.ret));
    }
    for (addr, n, hash) in &s.mem {
        let got = fnv((0..*n).map(|i| r8(addr + i)));
        if &got != hash {
            return Err(format!("memory at {addr:#x} ({n} bytes) differs"));
        }
    }
    let got = state_words();
    if got != s.state {
        return Err(format!("statics\n  stock {}\n  ours  {got}", s.state));
    }
    Ok(())
}

#[test]
fn loader_matches_the_stock_runs() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (scenarios, _) = parse(include_str!("../tests/loader_elf64_stock.txt"));
    assert!(scenarios.len() > 100);
    let failures: Vec<String> =
        scenarios.iter().filter_map(|s| run(s).err().map(|e| format!("{}: {e}", s.name))).collect();
    assert!(failures.is_empty(), "{} of {} runs differ:\n{}", failures.len(), scenarios.len(), failures[..failures.len().min(6)].join("\n"));
}

const SYMTAB: u32 = 0x8061_0000;
const SECTIONS: u32 = 0x8061_1000;
const SHDRS: u32 = 0x8061_2000;
const RELOCS: u32 = 0x8061_3000;
const BASE: u32 = 0x8061_4000;
const RELOCS2: u32 = 0x8061_6000;

fn hx(v: &[u32]) -> String {
    v.iter().map(|x| format!("{x:x}")).collect::<Vec<_>>().join(" ")
}

fn outcome(r: Fail<()>, tail: &[u32]) -> String {
    match r {
        Ok(()) => hx(&[&[0xffff], tail].concat()),
        Err(code) => hx(&[&[code], tail].concat()),
    }
}

/// One call of a relocation helper with the state and memory the recording gave it.
fn helper(line: &str, fixtures: &HashMap<String, Vec<u8>>) -> Result<(), String> {
    let (verb, rest) = line.split_once(' ').unwrap();
    let (input, want) = rest.split_once(" -> ").unwrap();
    let n: Vec<u32> = input.split(' ').map(|x| u32::from_str_radix(x, 16).unwrap()).collect();
    reset();
    let places = [("SYMTAB", SYMTAB), ("SECTIONS", SECTIONS), ("SHDRS", SHDRS), ("RELOCS", RELOCS), ("BASE", BASE), ("RELOCS2", RELOCS2)];
    for (name, at) in places {
        for (i, b) in fixtures[name].iter().enumerate() {
            w8(at + i as u32, u32::from(*b));
        }
    }
    *STATE.get() = State::new();
    let st = state();
    st.sections = SECTIONS;
    st.symtab = SYMTAB;
    st.shdrs = SHDRS;
    let set_work = |w: &[u32]| {
        for (i, v) in w.iter().enumerate() {
            state().work[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
        }
    };
    let work = || (0..4).map(work_word_at).collect::<Vec<u32>>();
    let got = match verb {
        "op" => {
            let st = state();
            st.accum = [n[0], n[1]];
            set_work(&n[2..6]);
            st.location = [n[6], n[7]];
            st.binding_local = n[8];
            let status = apply_reloc_op(pair(n[9], n[10]), n[11], n[12] != 0);
            hx(&[&[status, state().accum[0], state().accum[1]], &work()[..]].concat())
        }
        "rela" => {
            state().accum = [n[0], n[1]];
            outcome(rela_accumulate(n[2], BASE), &state().accum)
        }
        "rel" => {
            state().accum = [n[0], n[1]];
            set_work(&n[2..6]);
            state().binding_local = n[6];
            let base = (BASE + n[10]).wrapping_sub(0x100);
            outcome(rel_accumulate(n[7], n[8], n[9], base, RELOCS), &state().accum)
        }
        "sym" => match symbol_value(n[0], n[1]) {
            Ok(v) => hx(&[0xffff, (v >> 32) as u32, v as u32]),
            Err(code) => format!("{code:x} -"),
        },
        "fetch" => {
            set_work(&n[2..6]);
            fetch_operand(n[0], BASE, n[1]);
            hx(&work())
        }
        "store" => {
            set_work(&n[2..6]);
            let r = store_operand(n[0], BASE, n[1]);
            let hash = fnv((0..0x40).map(|i| r8(BASE + i)));
            format!("{} {hash}", r.err().map_or("ok".to_string(), |c| c.to_string()))
        }
        "lo16" | "lo16b" => {
            let table = if verb == "lo16" { RELOCS } else { RELOCS2 };
            let at = find_lo16(n[0], n[1], table);
            hx(&[if at == 0 { u32::MAX } else { at - table }])
        }
        "reg" => hx(&[u32::from(region_mismatch(n[0], n[1], n[2], n[3]))]),
        _ => return Err(format!("unknown helper {verb}")),
    };
    if got == want { Ok(()) } else { Err(format!("{line}\n  ours {got}")) }
}

fn work_word_at(i: usize) -> u32 {
    work_word(4 * i)
}

#[test]
fn helpers_match_the_stock_routines() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (_, vectors) = parse(include_str!("../tests/loader_elf64_stock.txt"));
    let mut fixtures = HashMap::new();
    let mut calls = Vec::new();
    for line in vectors {
        match line.strip_prefix("fix ") {
            Some(f) => {
                let (name, hex) = f.split_once(' ').unwrap();
                fixtures.insert(name.to_string(), unhex(hex));
            }
            None => calls.push(line),
        }
    }
    assert!(calls.len() > 500);
    let failures: Vec<String> = calls.iter().filter_map(|l| helper(l, &fixtures).err()).collect();
    assert!(failures.is_empty(), "{} of {} calls differ:\n{}", failures.len(), calls.len(), failures[..failures.len().min(6)].join("\n"));
}

#[test]
fn unlisted_stub_returns_one() {
    assert_eq!(unlisted_return_stub_035810(0, 0, 0, 0), 1);
}
