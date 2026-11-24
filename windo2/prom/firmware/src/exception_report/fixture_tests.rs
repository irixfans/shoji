//! Host tests: each case in `tests/exception_tables_stock.txt` was run under an emulator on the
//! stock routines (`tests/record/exception_tables.py`). The case sets the record, frame and
//! flags, calls one routine, then compares the return, the calls made and the tables, record and
//! flags after it.

use super::sim_tests::{self, Stop, CACHE_TABLE, CURRENT, FAULT_TABLE, INT_TABLE, RECORD};
use super::sys::{r32, w32};
use super::*;
use std::sync::Mutex;

static SERIAL: Mutex<()> = Mutex::new(());

const STOCK: &str = include_str!("../../tests/exception_tables_stock.txt");

/// The frame the cases point the record at; the same address in the recording.
const FRAME: u32 = 0x8106_2000;

fn num(s: &str) -> u32 {
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).unwrap(),
        None => s.parse::<u32>().unwrap(),
    }
}

fn apply_set(w: &[&str]) {
    let v = num(w[2]);
    match w[0] {
        "rec" => w32(RECORD + 4 * num(w[1]), v),
        "frame" => w32(FRAME + num(w[1]), v),
        "mem" => w32(num(w[1]), v),
        "dump" => sim_tests::set_dump_saved_regs(v),
        other => panic!("no set {other}"),
    }
}

/// Run one call. Returns what the recording prints: the value, `void`, or `stop` when the call
/// unwinds at a stand-in that does not return.
fn call(name: &str, a: &[&str]) -> String {
    let v = |i: usize| num(a[i]);
    let r = std::panic::catch_unwind(|| match name {
        "install" => install_exception_handler(v(0), v(1)).to_string(),
        "remove" => remove_exception_handler(v(0)).to_string(),
        "unexpected" => {
            unexpected_exception();
            "void".to_string()
        }
        "report" => {
            report_exception(v(0));
            "void".to_string()
        }
        "report_current" => {
            report_current_exception();
            "void".to_string()
        }
        "saved_regs" => {
            report_saved_regs(v(0));
            "void".to_string()
        }
        "cache_decode" => {
            cache_error_decode(v(0));
            "void".to_string()
        }
        other => panic!("no call {other}"),
    });
    match r {
        Ok(s) => s,
        Err(e) => {
            assert!(e.downcast_ref::<Stop>().is_some(), "{name} panicked outside a stand-in");
            "stop".to_string()
        }
    }
}

/// The words of one state the recording dumps: the record, a table or a single word.
fn state(name: &str) -> Vec<String> {
    let words = |base: u32, n: u32| (0..n).map(|i| sim_tests::word(r32(base + 4 * i))).collect();
    match name {
        "rec" => words(RECORD, 128),
        "fault" => words(FAULT_TABLE, 32),
        "int" => words(INT_TABLE, 8),
        "cache" => words(CACHE_TABLE, 3),
        "cur" => vec![sim_tests::word(r32(CURRENT))],
        "flag" => vec![format!("{:#x}", sim_tests::dump_saved_regs())],
        other => panic!("no state {other}"),
    }
}

#[test]
fn matches_stock_recording() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if info.payload().downcast_ref::<Stop>().is_none() {
            prev(info)
        }
    }));
    let mut case = String::new();
    let mut ret = String::new();
    let mut expect_log: Vec<String> = Vec::new();
    let mut got_log: Vec<String> = Vec::new();
    let mut in_call = false;
    for (n, line) in STOCK.lines().enumerate() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.is_empty() || w[0].starts_with('#') {
            continue;
        }
        let at = format!("{case}, line {}", n + 1);
        if in_call && w[0] != "ret" && w[0] != "log" && w[0] != "state" {
            assert_eq!(got_log, expect_log, "calls of {at}");
            in_call = false;
        }
        match w[0] {
            "case" => {
                case = w[1].to_string();
                crate::config_tree_core::ext::reset();
                init_tables();
            }
            "set" => apply_set(&w[1..]),
            "call" => {
                expect_log.clear();
                ret = call(w[1], &w[2..]);
                got_log = sim_tests::take_log();
                in_call = true;
            }
            "ret" => assert_eq!(ret, w[1], "return of {at}"),
            "log" => expect_log.push(line["log ".len()..].to_string()),
            "state" => assert_eq!(state(w[1]).join(" "), w[2..].join(" "), "{} after {at}", w[1]),
            other => panic!("unknown directive {other} at {at}"),
        }
    }
    if in_call {
        assert_eq!(got_log, expect_log, "calls of {case}, last case");
    }
    assert!(!case.is_empty(), "no cases in the recording");
}
