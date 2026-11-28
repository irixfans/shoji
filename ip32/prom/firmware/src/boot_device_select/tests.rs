//! Host tests: the stock routines were run under an emulator on scripted trees, environment and answers
//! (`tests/record/boot_device_select.py`); each scenario in the fixture replays here on the Rust and compares the
//! return value, the calls made and the statics.

use super::sim::{script, Prompt};
use super::*;
use crate::config_tree_core::ext::{get_cstr, put_cstr, reset, take_log, w32, with};
use crate::config_tree_core::tests::SERIAL;
use crate::config_tree_core::{CHILD, CLASS, PARENT, PEER, ROOT};

const STOCK: &str = include_str!("../../tests/boot_device_select_stock.txt");

fn num(s: &str) -> u32 {
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).unwrap(),
        None => s.parse::<i64>().unwrap() as u32,
    }
}

fn unhex(s: &str) -> Vec<u8> {
    let s = s.strip_prefix('x').unwrap_or(s);
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn state(name: &str) -> String {
    match name {
        "flag" => format!("{:#x}", *LAST_PATH_IS_CD_ROM.get()),
        "count" => format!("{:#x}", *CLASS_SEARCH_COUNT.get()),
        "results" => CLASS_SEARCH_RESULTS.get().iter().map(|r| format!("{r:#x}")).collect::<Vec<_>>().join(" "),
        "path" => hex(&get_cstr(crate::boot_device_select_regs::SIM_PATH_BUF)),
        _ => panic!("no state {name}"),
    }
}

#[derive(Default)]
struct Expect {
    ret: u32,
    log: Vec<String>,
    st: Vec<(String, String)>,
}

fn check(name: &str, call_no: usize, ret: u32, want: &Expect) {
    let ctx = format!("{name} call {call_no}");
    assert_eq!(ret, want.ret, "return of {ctx}");
    assert_eq!(take_log(), want.log, "calls of {ctx}");
    for (what, text) in &want.st {
        assert_eq!(state(what), *text, "{what} after {ctx}");
    }
}

#[test]
fn stock_scenarios() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (mut name, mut scenarios, mut calls) = (String::new(), 0, 0);
    let mut pending: Option<(usize, u32, Expect)> = None;
    let finish = |p: &mut Option<(usize, u32, Expect)>, name: &str| {
        if let Some((n, ret, want)) = p.take() {
            check(name, n, ret, &want);
        }
    };
    for line in STOCK.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words: Vec<&str> = rest.split(' ').filter(|w| !w.is_empty()).collect();
        if matches!(cmd, "RET" | "LOG" | "ST") {
            let (_, _, want) = pending.as_mut().expect("expectation before a call");
            match cmd {
                "RET" => want.ret = num(words[0]),
                "LOG" => want.log.push(rest.to_string()),
                _ => want.st.push((words[0].to_string(), words[1..].join(" "))),
            }
            continue;
        }
        finish(&mut pending, &name);
        match cmd {
            "SCENARIO" => {
                name = words[0].to_string();
                reset();
                script(|s| *s = Default::default());
                *LAST_PATH_IS_CD_ROM.get() = 0;
                *CLASS_SEARCH_COUNT.get() = 0;
                *CLASS_SEARCH_RESULTS.get() = [0; 16];
                *ROOT.get() = 0;
                calls = 0;
                scenarios += 1;
            }
            "NODE" => {
                let node = num(words[0]);
                for (off, w) in [(CLASS, 1), (TYPE, 2), (PARENT, 3), (PEER, 4), (CHILD, 5)] {
                    w32(node + off, num(words[w]));
                }
            }
            "ROOT" => *ROOT.get() = num(words[0]),
            "PATH" => script(|s| s.paths.push((num(words[0]), unhex(words[1])))),
            "ENV" => {
                let at = put_cstr(Some(crate::boot_device_select_regs::SIM_ENV_VALUES + 0x100 * num(words[2])), &unhex(words[1]));
                with(|w| w.env.insert(unhex(words[0]), at));
            }
            "PROMPT" => script(|s| {
                s.prompts.push(Prompt { line: unhex(words[0]), word: (words[1] != "-").then(|| unhex(words[1])), words: num(words[2]) })
            }),
            "CALL" => {
                calls += 1;
                let ret = match words[0] {
                    "drive_path" => drive_path(num(words[1])),
                    "choose" => choose_install_drive(),
                    other => panic!("no routine {other}"),
                };
                pending = Some((calls, ret, Expect::default()));
            }
            other => panic!("no command {other}"),
        }
    }
    finish(&mut pending, &name);
    assert!(scenarios > 20, "{scenarios} scenarios");
}
