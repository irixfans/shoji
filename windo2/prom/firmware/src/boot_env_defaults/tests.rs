//! Host tests: the stock check was run under an emulator on scripted trees, environment and volume headers
//! (`tests/record/boot_env_defaults.py`). Each scenario in the fixture replays here on the Rust; the calls it makes and
//! the variables afterwards must match what stock did.

use super::sim::script;
use super::*;
use crate::boot_env_defaults_regs::SIM_ENV_VALUES;
use crate::config_tree_core::ext::{get_cstr, put_cstr, reset, take_log, w32, with};
use crate::config_tree_core::tests::SERIAL;
use crate::config_tree_core::{CHILD, CLASS, PARENT, PEER, ROOT, TYPE};

const STOCK: &str = include_str!("../../tests/boot_env_defaults_stock.txt");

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

/// The text of a variable now, or `unset`.
fn variable(name: &str) -> String {
    match with(|w| w.env.get(name.as_bytes()).copied()) {
        Some(at) => String::from_utf8_lossy(&get_cstr(at)).into_owned(),
        None => "unset".to_string(),
    }
}

#[test]
fn stock_scenarios() {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (mut name, mut scenarios) = (String::new(), 0);
    let (mut got, mut want): (Option<Vec<String>>, Vec<String>) = (None, Vec::new());
    let finish = |name: &str, got: &mut Option<Vec<String>>, want: &mut Vec<String>| {
        if let Some(log) = got.take() {
            assert_eq!(log, *want, "calls of {name}");
        }
        want.clear();
    };
    for line in STOCK.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words: Vec<&str> = rest.split(' ').filter(|w| !w.is_empty()).collect();
        match cmd {
            "SCENARIO" => {
                finish(&name, &mut got, &mut want);
                name = words[0].to_string();
                reset();
                script(|s| *s = Default::default());
                *ROOT.get() = 0;
                scenarios += 1;
            }
            "ROOT" => *ROOT.get() = num(words[0]),
            "NODE" => {
                let node = num(words[0]);
                for (off, w) in [(CLASS, 1), (TYPE, 2), (PARENT, 3), (PEER, 4), (CHILD, 5)] {
                    w32(node + off, num(words[w]));
                }
            }
            "PATH" => script(|s| s.paths.push((num(words[0]), unhex(words[1])))),
            "ENV" => {
                let at = put_cstr(Some(SIM_ENV_VALUES + 0x100 * num(words[2])), &unhex(words[1]));
                with(|w| w.env.insert(unhex(words[0]), at));
            }
            "OPEN" => script(|s| s.open = num(words[0])),
            "IOCTL" => script(|s| {
                s.ioctl = num(words[0]);
                s.header = unhex(words[1]);
            }),
            "CALL" => {
                assert!(got.is_none(), "one call per scenario: {name}");
                check_boot_variables();
                got = Some(take_log());
            }
            "LOG" => want.push(rest.to_string()),
            "ST" => assert_eq!(variable(words[0]), words[1..].join(" "), "{} after {name}", words[0]),
            other => panic!("no command {other}"),
        }
    }
    finish(&name, &mut got, &mut want);
    assert!(scenarios > 10, "{scenarios} scenarios");
}
