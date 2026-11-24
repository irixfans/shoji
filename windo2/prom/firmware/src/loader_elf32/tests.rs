//! Host tests: the stock routines were run under an emulator on synthetic ELF files with scripted
//! firmware around them (`tests/record/loader_elf32.py`); each scenario in the fixture replays
//! here on the Rust and compares the return value, the calls made, memory and the loader's statics.

use super::sim::script;
use super::*;
use crate::config_tree_core::ext::{reset, take_log, with};
use std::sync::Mutex;

static SERIAL: Mutex<()> = Mutex::new(());

const STOCK: &str = include_str!("../../tests/loader_elf32_stock.txt");

const PATH: u32 = SIM_PATH;
const HDR: u32 = SIM_HEADER;
const ENTRY_OUT: u32 = SIM_ENTRY_OUT;
const FD: u32 = 4;
const PATH_TEXT: &[u8] = b"boot()unix\0";

fn num(s: &str) -> u32 {
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).unwrap(),
        None => s.parse::<i64>().unwrap() as u32,
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn state(name: &str) -> String {
    let word = |g: &Global<u32>| format!("{:#x}", *g.get());
    match name {
        "filepos" => word(&FILE_POSITION),
        "found" => word(&ENTRY_FOUND),
        "entry_value" => word(&ENTRY_VALUE),
        "entry_section" => word(&ENTRY_SECTION),
        "exec_seen" => word(&EXEC_SEEN),
        "exec_high" => word(&EXEC_BASE_HIGH),
        "exec_low" => word(&EXEC_BASE_LOW),
        "load_table" => word(&LOAD_TABLE),
        "addend" => word(&ADDEND),
        "symbols" => word(&SYMBOLS),
        "local" => word(&SYMBOL_LOCAL),
        "reloc_address" => word(&RELOC_ADDRESS),
        "field" => hex(&*FIELD.get()),
        _ => panic!("no state {name}"),
    }
}

fn configure(words: &[&str]) {
    let v = |i: usize| num(words[i]);
    match words[0] {
        "debug" => *ENV_DEBUG.get() = v(1),
        "verbose" => *ENV_VERBOSE.get() = v(1),
        "tftp" => script(|s| s.tftp = v(1) != 0),
        "top" => script(|s| s.top = if words[1] == "none" { None } else { Some((v(1), v(2))) }),
        "fits" => script(|s| s.fits = (v(1), v(2))),
        "reserved" => script(|s| s.reserved.push((v(1), v(2)))),
        "list_rc" => script(|s| s.list_rc = v(1)),
        "open_rc" => script(|s| s.open_rc = v(1)),
        "read_fail" => script(|s| s.read_fail.push((v(1), v(2)))),
        "short" => script(|s| s.short_read.push((v(1), v(2)))),
        "seek_fail" => script(|s| s.seek_fail.push((v(1), v(2)))),
        "bad_fd" => script(|s| s.bad_fd = v(1) != 0),
        "malloc_after" => with(|w| w.fail_after = Some(w.allocs + v(1))),
        other => panic!("no CFG {other}"),
    }
}

/// Put a file and the five bytes of it the boot loader has read in place, and run the loader.
fn call(file: &[u8], pre: &[(u32, u32, u32)]) -> u32 {
    script(|s| {
        s.file = file.to_vec();
        s.start(FD);
    });
    for i in 0..0x50 {
        w8(HDR + i, 0);
    }
    for (i, b) in file.iter().take(5).enumerate() {
        w8(HDR + i as u32, u32::from(*b));
    }
    for (addr, n, byte) in pre {
        for i in 0..*n {
            w8(addr + i, *byte);
        }
    }
    w32(ENTRY_OUT, SIM_MARKER);
    for (i, b) in PATH_TEXT.iter().enumerate() {
        w8(PATH + i as u32, u32::from(*b));
    }
    load_elf32(PATH, FD, ENTRY_OUT, HDR)
}

struct Expect {
    ret: u32,
    log: Vec<String>,
    mem: Vec<(u32, String)>,
    st: Vec<(String, String)>,
}

fn check(name: &str, call_no: usize, ret: u32, want: &Expect) {
    let ctx = format!("{name} call {call_no}");
    assert_eq!(ret, want.ret, "return of {ctx}");
    assert_eq!(take_log(), want.log, "calls of {ctx}");
    for (addr, text) in &want.mem {
        let n = text.len() as u32 / 2;
        let got: Vec<u8> = (0..n).map(|i| r8(addr + i) as u8).collect();
        assert_eq!(hex(&got), *text, "memory at {addr:#x} after {ctx}");
    }
    for (what, text) in &want.st {
        assert_eq!(state(what), *text, "{what} after {ctx}");
    }
}

#[test]
fn stock_scenarios() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (mut name, mut file, mut pre, mut scenarios, mut calls) = (String::new(), Vec::new(), Vec::new(), 0, 0);
    let mut pending: Option<(usize, u32, Expect)> = None;
    let finish = |p: &mut Option<(usize, u32, Expect)>, name: &str| {
        if let Some((n, ret, want)) = p.take() {
            check(name, n, ret, &want);
        }
    };
    for line in STOCK.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words: Vec<&str> = rest.split(' ').filter(|w| !w.is_empty()).collect();
        match cmd {
            "RET" | "LOG" | "MEM" | "ST" => {
                let (_, _, want) = pending.as_mut().expect("expectation before a call");
                match cmd {
                    "RET" => want.ret = num(words[0]),
                    "LOG" => want.log.push(rest.to_string()),
                    "MEM" => want.mem.push((num(words[0]), words[1].to_string())),
                    _ => want.st.push((words[0].to_string(), words[1..].join(" "))),
                }
                continue;
            }
            _ => {}
        }
        finish(&mut pending, &name);
        match cmd {
            "SCENARIO" => {
                name = words[0].to_string();
                reset();
                reset_for_test();
                script(|s| *s = Default::default());
                script(|s| s.fits = (0, u32::MAX));
                *ENV_DEBUG.get() = 0;
                *ENV_VERBOSE.get() = 0;
                calls = 0;
                scenarios += 1;
            }
            "CFG" => configure(&words),
            "FILE" => {
                file = unhex(words.first().copied().unwrap_or(""));
                pre.clear();
            }
            "PRE" => pre.push((num(words[0]), num(words[1]), num(words[2]))),
            "CALL" => {
                calls += 1;
                let ret = call(&file, &pre);
                pending = Some((calls, ret, Expect { ret: 0, log: Vec::new(), mem: Vec::new(), st: Vec::new() }));
            }
            other => panic!("no command {other}"),
        }
    }
    finish(&mut pending, &name);
    assert!(scenarios > 20, "{scenarios} scenarios");
}
