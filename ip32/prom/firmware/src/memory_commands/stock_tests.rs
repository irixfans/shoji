//! Replays tests/memory_commands_stock.txt (recorded by tests/record/memory_commands_stock.py) and
//! compares each call's log of loads, stores, console output and result line by line. The monitor's
//! parsers answer from the recording.

use super::*;
use std::collections::HashMap;
use std::ffi::CString;
use std::sync::{Mutex, MutexGuard};

const STOCK: &str = include_str!("../../tests/memory_commands_stock.txt");

static LOCK: Mutex<()> = Mutex::new(());

struct Call {
    line: String,
    expected: Vec<String>,
    ret: String,
}

struct Scenario {
    name: String,
    steps: Vec<Result<String, Call>>,
}

fn scenarios() -> Vec<Scenario> {
    let mut out: Vec<Scenario> = vec![];
    for line in STOCK.lines().filter(|l| !l.starts_with('#')) {
        if let Some(name) = line.strip_prefix("scenario ") {
            out.push(Scenario { name: name.into(), steps: vec![] });
        } else if line == "end" {
        } else if let Some(event) = line.strip_prefix("  ") {
            let Some(Err(call)) = out.last_mut().unwrap().steps.last_mut() else { panic!("event outside a call: {line}") };
            match event.strip_prefix("ret ") {
                Some(ret) => call.ret = ret.into(),
                None => call.expected.push(event.into()),
            }
        } else if line.starts_with("call ") {
            out.last_mut().unwrap().steps.push(Err(Call { line: line.into(), expected: vec![], ret: String::new() }));
        } else {
            out.last_mut().unwrap().steps.push(Ok(line.into()));
        }
    }
    out
}

fn num(s: &str) -> u32 {
    match s.strip_prefix('-') {
        Some(neg) => num(neg).wrapping_neg(),
        None => match s.strip_prefix("0x") {
            Some(h) => u32::from_str_radix(h, 16).unwrap(),
            None => s.parse().unwrap(),
        },
    }
}

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs one recorded call; the result is written the way the recording writes it.
fn invoke(name: &str, args: &[&str]) -> String {
    let n = |i: usize| num(args[i]);
    let command = |f: fn(u32, *mut *mut u8, u32, u32) -> u32| {
        let words: Vec<*mut u8> = args.iter().map(|a| CString::new(*a).unwrap().into_raw().cast()).collect();
        let mut argv = words.clone();
        argv.push(core::ptr::null_mut());
        format!("{:08x}", f(words.len() as u32, argv.as_mut_ptr(), 0, 0))
    };
    match name {
        "flash_range_hit" => format!("{:08x}", u32::from(flash_range_hit(n(0), n(1)))),
        "set_memory" => {
            set_memory(n(0), n(1), n(2));
            "-".into()
        }
        "get_memory" => format!("{:016x}", get_memory(n(0), n(1))),
        "signed_value" => format!("{:08x}", signed_value(n(0), n(1))),
        "digit_count" => format!("{:08x}", digit_count(n(0) as i32, n(1))),
        "log2_floor" => format!("{:08x}", log2_floor(n(0))),
        "print_number" => {
            print_number(n(0), n(1), n(2) as i32, n(3) as i32, n(4) != 0);
            "-".into()
        }
        "print_error" => {
            print_error(&[args[0].as_bytes(), b"\0"].concat());
            "-".into()
        }
        "open_region" => format!("{:08x}", open_region(n(0))),
        "transfer" => format!("{:08x}", transfer(n(0), n(1))),
        "copy_with_width" => format!("{:08x}", copy_with_width(n(0), n(1), n(2), n(3))),
        "memory_driver" => format!("{:08x}", memory_driver(n(0), n(1))),
        "memory_keyword" => format!("{:08x}", memory_keyword(n(0) as usize as *mut u32, n(1), n(2))),
        "fill_command" => command(fill_command),
        "dump_command" => command(dump_command),
        "get_command" => command(get_command),
        "put_command" => command(put_command),
        "checksum_command" => command(checksum_command),
        _ => panic!("unknown routine {name}"),
    }
}

fn run(s: &Scenario) -> Vec<String> {
    let mut failures = vec![];
    for step in &s.steps {
        match step {
            Ok(line) => {
                let f: Vec<&str> = line.split_whitespace().collect();
                match f[0] {
                    "bytes" => sim_tests::poke(num(f[1]), &f[2..].iter().map(|b| num(b) as u8).collect::<Vec<_>>()),
                    "word" => sim_tests::poke(num(f[1]), &num(f[2]).to_be_bytes()),
                    "str" => sim_tests::poke(num(f[1]), &[f[2].as_bytes(), b"\0"].concat()),
                    _ => panic!("bad setup line {line}"),
                }
            }
            Err(call) => {
                let answers: HashMap<String, String> =
                    call.expected.iter().filter(|e| e.starts_with("A ")).map(|e| e.split_once(" -> ").unwrap()).map(|(k, v)| (k.into(), v.into())).collect();
                sim_tests::answers(answers);
                let f: Vec<&str> = call.line.split_whitespace().collect();
                let ret = invoke(f[1], &f[2..]);
                let got = sim_tests::take_log();
                if got != call.expected || ret != call.ret {
                    let at = got.iter().zip(&call.expected).position(|(a, b)| a != b).unwrap_or(got.len().min(call.expected.len()));
                    failures.push(format!(
                        "{}: {}\n  first difference at event {at}: stock {:?}, ours {:?}\n  result: stock {}, ours {ret}",
                        s.name, call.line, call.expected.get(at), got.get(at), call.ret
                    ));
                }
            }
        }
    }
    failures
}

#[test]
fn matches_stock() {
    let _g = lock();
    let mut failures = vec![];
    let all = scenarios();
    assert!(all.len() > 10);
    for s in &all {
        sim_tests::reset();
        *DUMP_FORMAT.get() = 0;
        failures.extend(run(s));
    }
    assert!(failures.is_empty(), "{} calls differ from stock:\n{}", failures.len(), failures.join("\n"));
}
