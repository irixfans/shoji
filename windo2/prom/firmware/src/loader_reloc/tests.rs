//! Host tests: the stock routines were run under an emulator on synthetic relocatable objects with
//! scripted firmware around them (`tests/record/loader_reloc.py`); each scenario in the fixture
//! replays here on the Rust and compares the return value, the calls made, memory and the statics.

use super::sim::script;
use super::*;
use crate::config_tree_core::ext::{r8, reset, take_log, w8, with};
use std::sync::Mutex;

static SERIAL: Mutex<()> = Mutex::new(());

const STOCK: &str = include_str!("../../tests/loader_reloc_stock.txt");

const FD: u32 = 4;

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
    match name {
        "index" => SECTION_INDEX.get().iter().map(|i| format!("{i:04x}")).collect(),
        _ => panic!("no state {name}"),
    }
}

fn configure(words: &[&str]) {
    let v = |i: usize| num(words[i]);
    match words[0] {
        "verbose" => script(|s| s.verbose = v(1) != 0),
        "opposite" => *OPPOSITE_ENDIAN.get() = v(1),
        "read_fail" => script(|s| s.read_fail.push((v(1), v(2)))),
        "short" => script(|s| s.short_read.push((v(1), v(2)))),
        "seek_fail" => script(|s| s.seek_fail.push((v(1), v(2)))),
        "malloc_after" => with(|w| w.fail_after = Some(w.allocs + v(1))),
        other => panic!("no CFG {other}"),
    }
}

/// What the caller hands over: the file, the header block and the section headers.
#[derive(Default)]
struct Input {
    file: Vec<u8>,
    header: Vec<u8>,
    sections: Vec<u8>,
    pre: Vec<(u32, u32, u32)>,
}

fn call(input: &Input) -> u32 {
    script(|s| {
        s.file = input.file.clone();
        s.start();
    });
    for (base, bytes) in [(SIM_HEADER, &input.header), (SIM_SECTIONS, &input.sections)] {
        for (i, b) in bytes.iter().enumerate() {
            w8(base + i as u32, u32::from(*b));
        }
    }
    for (addr, n, byte) in &input.pre {
        for i in 0..*n {
            w8(addr + i, *byte);
        }
    }
    w32(SIM_ERROR_OUT, SIM_MARKER);
    load_relocatable(FD, SIM_TEXT, SIM_DATA, SIM_HEADER, SIM_ERROR_OUT)
}

#[derive(Default)]
struct Expect {
    ret: u32,
    log: Vec<String>,
    mem: Vec<(u32, String)>,
    st: Vec<(String, String)>,
}

fn check(name: &str, call_no: usize, ret: Option<u32>, want: &Expect) {
    let ctx = format!("{name} call {call_no}");
    if let Some(ret) = ret {
        assert_eq!(ret, want.ret, "return of {ctx}");
    }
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
    let (mut name, mut input, mut scenarios, mut calls) = (String::new(), Input::default(), 0, 0);
    // The call made and its return, or None for a routine run on its own, then what to expect of it.
    let mut pending: Option<(usize, Option<u32>, Expect)> = None;
    let finish = |p: &mut Option<(usize, Option<u32>, Expect)>, name: &str| {
        if let Some((n, ret, want)) = p.take() {
            check(name, n, ret, &want);
        }
    };
    for line in STOCK.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words: Vec<&str> = rest.split(' ').filter(|w| !w.is_empty()).collect();
        if matches!(cmd, "RET" | "LOG" | "MEM" | "ST") {
            let (_, _, want) = pending.as_mut().expect("expectation before a call");
            match cmd {
                "RET" => want.ret = num(words[0]),
                "LOG" => want.log.push(rest.to_string()),
                "MEM" => want.mem.push((num(words[0]), words[1].to_string())),
                _ => want.st.push((words[0].to_string(), words[1..].join(" "))),
            }
            continue;
        }
        finish(&mut pending, &name);
        match cmd {
            "SCENARIO" => {
                name = words[0].to_string();
                reset();
                reset_for_test();
                script(|s| *s = Default::default());
                input = Input::default();
                calls = 0;
                scenarios += 1;
            }
            "CFG" => configure(&words),
            "FILE" => {
                input.file = unhex(words.first().copied().unwrap_or(""));
                input.pre.clear();
            }
            "HEADER" => input.header = unhex(words[0]),
            "SECTIONS" => input.sections = unhex(words[0]),
            "PRE" => input.pre.push((num(words[0]), num(words[1]), num(words[2]))),
            "CALL" => {
                calls += 1;
                let ret = call(&input);
                pending = Some((calls, Some(ret), Expect::default()));
            }
            "FN" => {
                calls += 1;
                let arg = num(words[1]);
                match words[0] {
                    "error_text" => print_error_text(arg),
                    "storage_class" => print_storage_class(arg),
                    "section_type" => print_section_type(arg),
                    other => panic!("no FN {other}"),
                }
                pending = Some((calls, None, Expect::default()));
            }
            other => panic!("no command {other}"),
        }
    }
    finish(&mut pending, &name);
    assert!(scenarios > 20, "{scenarios} scenarios");
}
