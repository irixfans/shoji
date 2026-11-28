//! Host tests: the stock routines were run under an emulator on a scripted tape with the driver
//! and the shared directory code replaced by logging stand-ins (`tests/record/fs_tpd.py`); each
//! scenario in the fixture replays here on the Rust and compares the return value, the calls
//! made and memory.

use super::sim::{install_driver, script};
use super::*;
use crate::config_tree_core::ext::{r8, reset, take_log, with};
use std::collections::HashMap;
use std::sync::Mutex;

static SERIAL: Mutex<()> = Mutex::new(());

const STOCK: &str = include_str!("../../tests/fs_tpd_stock.txt");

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

/// FNV-1a over the bytes, as the recorder computes it for the long regions.
fn fnv(b: &[u8]) -> String {
    let h = b.iter().fold(SIM_FNV_OFFSET, |h, x| (h ^ u64::from(*x)).wrapping_mul(SIM_FNV_PRIME));
    format!("{h:016x}")
}

fn bytes(addr: u32, n: u32) -> Vec<u8> {
    (0..n).map(|i| r8(addr + i) as u8).collect()
}

fn configure(words: &[&str], tapes: &HashMap<String, Vec<u8>>) {
    let v = |i: usize| num(words[i]);
    match words[0] {
        "tape" => script(|s| s.tape = tapes.get(words[1]).cloned().unwrap_or_default()),
        "check" => script(|s| s.check = v(1) != 0),
        "file" => script(|s| s.files.push((unhex(words[1]), v(2), v(3)))),
        "read_fail" => script(|s| s.read_fail.push((v(1), v(2), v(3)))),
        "short" => script(|s| s.short.push((v(1), v(2)))),
        "malloc_after" => with(|w| w.fail_after = Some(w.allocs + v(1))),
        other => panic!("no CFG {other}"),
    }
}

fn call(name: &str, a: &[u32]) -> u32 {
    match name {
        "init" => {
            tpd_init();
            0
        }
        "entry" => tpd_entry(a[0]),
        "new_context" => new_context(),
        "free_context" => {
            free_context(a[0]);
            0
        }
        "probe" => probe(a[0]),
        "open" => open_file(a[0]),
        "dir" => read_directory(a[0]),
        "read" => read_file(a[0]),
        "status" => read_status(a[0]),
        "close" => close_file(a[0]),
        "info" => file_information(a[0]),
        other => panic!("no routine {other}"),
    }
}

struct Expect {
    ret: u32,
    log: Vec<String>,
    mem: Vec<(u32, String)>,
    hash: Vec<(u32, u32, String)>,
}

fn check(name: &str, call_no: usize, ret: u32, want: &Expect) {
    let ctx = format!("{name} call {call_no}");
    assert_eq!(ret, want.ret, "return of {ctx}");
    assert_eq!(take_log(), want.log, "calls of {ctx}");
    for (addr, text) in &want.mem {
        assert_eq!(hex(&bytes(*addr, text.len() as u32 / 2)), *text, "memory at {addr:#x} after {ctx}");
    }
    for (addr, n, text) in &want.hash {
        assert_eq!(fnv(&bytes(*addr, *n)), *text, "{n:#x} bytes at {addr:#x} after {ctx}");
    }
}

#[test]
fn stock_scenarios() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (mut name, mut scenarios, mut calls) = (String::new(), 0, 0);
    let mut tapes = HashMap::new();
    let mut pending: Option<(usize, u32, Expect)> = None;
    let finish = |p: &mut Option<(usize, u32, Expect)>, name: &str| {
        if let Some((n, ret, want)) = p.take() {
            check(name, n, ret, &want);
        }
    };
    for line in STOCK.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words: Vec<&str> = rest.split(' ').filter(|w| !w.is_empty()).collect();
        if matches!(cmd, "RET" | "LOG" | "MEM" | "HASH") {
            let (_, _, want) = pending.as_mut().expect("expectation before a call");
            match cmd {
                "RET" => want.ret = num(words[0]),
                "LOG" => want.log.push(rest.to_string()),
                "MEM" => want.mem.push((num(words[0]), words[1].to_string())),
                _ => want.hash.push((num(words[0]), num(words[1]), words[2].to_string())),
            }
            continue;
        }
        finish(&mut pending, &name);
        match cmd {
            "SCENARIO" => {
                name = words[0].to_string();
                reset();
                script(|s| *s = Default::default());
                assert_eq!(install_driver(), SIM_DRIVER);
                calls = 0;
                scenarios += 1;
            }
            "TAPE" => {
                tapes.insert(words[0].to_string(), unhex(words[1]));
            }
            "CFG" => configure(&words, &tapes),
            "W32" => w32(num(words[0]), num(words[1])),
            "WB" => unhex(words[1]).iter().enumerate().for_each(|(i, b)| w8(num(words[0]) + i as u32, u32::from(*b))),
            "FILL" => (0..num(words[1])).for_each(|i| w8(num(words[0]) + i, num(words[2]))),
            "CALL" => {
                calls += 1;
                let args: Vec<u32> = words[1..].iter().map(|w| num(w)).collect();
                let ret = call(words[0], &args);
                pending = Some((calls, ret, Expect { ret: 0, log: Vec::new(), mem: Vec::new(), hash: Vec::new() }));
            }
            other => panic!("no command {other}"),
        }
    }
    finish(&mut pending, &name);
    assert!(scenarios > 100, "{scenarios} scenarios");
}
