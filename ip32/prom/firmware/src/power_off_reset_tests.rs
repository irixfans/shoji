//! Replays tests/power_off_reset_stock.txt, recorded from SGI's routines under Unicorn: the same accesses to the
//! clock chip, bus syncs, delays, console text and calls, in the same order, and the same return value.

use crate::power_off_reset::{cpu_harreset, cpu_softreset, off, power_off};
use crate::regs::{ISA_REG_STRIDE, ISA_WINDOW};
use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

const PANEL_PRESENT: u32 = 0x810557c0;
const GBE_PTR: u32 = 0x81060a88;
const ARGV_TEXT: u32 = 0x81430100;

/// What the world around the routines does; a scenario's setup lines fill it in.
pub mod world {
    use super::*;
    use std::cell::RefCell;

    /// Raised through the stack when a scenario's delay limit is reached, since power-off never returns.
    pub struct Stop;

    #[derive(Default)]
    pub struct World {
        pub events: Vec<String>,
        pub script: HashMap<u32, VecDeque<u8>>,
        pub stored: HashMap<u32, u8>,
        pub limit: Option<u32>,
        pub delays: u32,
        pub panel_present: u32,
        pub gbe: u32,
        pub strings: HashMap<u32, String>,
        pub parse_answer: (i32, [u16; 6]),
    }

    thread_local!(pub static WORLD: RefCell<World> = RefCell::new(World::default()));

    fn with<T>(f: impl FnOnce(&mut World) -> T) -> T {
        WORLD.with(|w| f(&mut w.borrow_mut()))
    }

    fn escaped(text: &[u8]) -> String {
        String::from_utf8_lossy(&text[..text.len() - 1]).replace('\n', "\\n")
    }

    pub fn r8(a: u32) -> u8 {
        with(|w| {
            let n = (a - ISA_WINDOW) / ISA_REG_STRIDE;
            let v = match w.script.get_mut(&n).and_then(|q| q.pop_front()) {
                Some(v) => v,
                None => w.stored.get(&n).copied().unwrap_or(0),
            };
            w.events.push(format!("r {n:02x} {v:02x}"));
            v
        })
    }

    pub fn w8(a: u32, v: u8) {
        with(|w| {
            let n = (a - ISA_WINDOW) / ISA_REG_STRIDE;
            w.stored.insert(n, v);
            w.events.push(format!("w {n:02x} {v:02x}"));
        })
    }

    pub fn io_sync_stub() {
        with(|w| w.events.push("sync".into()));
    }

    pub fn delay_us(us: u32) {
        let stop = with(|w| {
            w.events.push(format!("delay {us}"));
            w.delays += 1;
            w.limit.is_some_and(|l| w.delays >= l)
        });
        if stop {
            resume_unwind(Box::new(Stop));
        }
    }

    pub fn hard_reset_request() {
        with(|w| w.events.push("reset hard".into()));
    }

    pub fn soft_reset_request() {
        with(|w| w.events.push("reset soft".into()));
    }

    pub fn panic(fmt: &'static [u8]) {
        with(|w| w.events.push(format!("panic {}", escaped(fmt))));
    }

    pub fn printf0(fmt: &'static [u8]) {
        with(|w| w.events.push(format!("printf {}", escaped(fmt))));
    }

    pub fn printf3(fmt: &'static [u8], a: u32, b: u32, c: u32) {
        let mut text = escaped(fmt);
        for v in [a, b, c] {
            text = text.replacen("%d", &(v as i32).to_string(), 1);
        }
        with(|w| w.events.push(format!("printf {text}")));
    }

    pub fn panel_present() -> u32 {
        with(|w| w.panel_present)
    }

    pub fn gbe_base() -> u32 {
        with(|w| w.gbe)
    }

    pub fn expander_all_high(base: u32) {
        with(|w| w.events.push(format!("expander {base:#x}")));
    }

    pub fn parse_time(out: &mut [u16; 7], text: u32) -> i32 {
        with(|w| {
            let s = w.strings[&text].clone();
            w.events.push(format!("parse {s}"));
            let (ret, fields) = w.parse_answer;
            out[..6].copy_from_slice(&fields);
            out[6] = 0;
            ret
        })
    }

    /// SGI's conversion: a sign, then `0x` for hex or a leading `0` for octal, else decimal; it stops at the first
    /// character that is no digit of the base.
    pub fn atoi(text: u32) -> u32 {
        let s = with(|w| w.strings[&text].clone());
        let (neg, s) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s.as_str()),
        };
        let (radix, digits) = if let Some(h) = s.strip_prefix("0x") {
            (16, h)
        } else if s.len() > 1 && s.starts_with('0') {
            (8, &s[1..])
        } else {
            (10, s)
        };
        let mut v: u32 = 0;
        for c in digits.chars() {
            match c.to_digit(radix) {
                Some(d) => v = v.wrapping_mul(radix).wrapping_add(d),
                None => break,
            }
        }
        if neg { v.wrapping_neg() } else { v }
    }
}

fn num(s: &str) -> i64 {
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let v = match s.strip_prefix("0x") {
        Some(h) => i64::from_str_radix(h, 16).unwrap(),
        None => s.parse().unwrap(),
    };
    if neg { -v } else { v }
}

fn run_scenario(name: &str, lines: &[&str]) {
    use world::{Stop, WORLD, World};
    WORLD.with(|w| *w.borrow_mut() = World::default());
    let mut i = 0;
    while i < lines.len() {
        let f: Vec<&str> = lines[i].split_whitespace().collect();
        i += 1;
        let set = |g: &mut dyn FnMut(&mut World)| WORLD.with(|w| g(&mut w.borrow_mut()));
        match f[0] {
            "rtcmem" => set(&mut |w| {
                w.stored.insert(num(f[1]) as u32, num(f[2]) as u8);
            }),
            "rtc" => set(&mut |w| {
                w.script.insert(num(f[1]) as u32, f[2].split(',').map(|v| num(v) as u8).collect());
            }),
            "mem" => set(&mut |w| match num(f[1]) as u32 {
                PANEL_PRESENT => w.panel_present = num(f[2]) as u32,
                GBE_PTR => w.gbe = num(f[2]) as u32,
                other => panic!("{name}: mem {other:#x}"),
            }),
            "limit" => set(&mut |w| w.limit = Some(num(f[1]) as u32)),
            "argv" => set(&mut |w| {
                for (k, text) in f[1..].iter().enumerate() {
                    w.strings.insert(ARGV_TEXT + 0x10 * k as u32, text.to_string());
                }
            }),
            "parse" => set(&mut |w| {
                let fields: Vec<u16> = f[2..8].iter().map(|v| num(v) as u16).collect();
                w.parse_answer = (num(f[1]) as i32, fields.try_into().unwrap());
            }),
            "call" => {
                let mut expected = Vec::new();
                while i < lines.len() && lines[i].starts_with("  ") {
                    expected.push(lines[i].trim().to_string());
                    i += 1;
                }
                let arg = |k: usize| num(f[k]) as u32;
                let result = catch_unwind(AssertUnwindSafe(|| match f[1] {
                    "harreset" => cpu_harreset(),
                    "softreset" => cpu_softreset(),
                    "poweroff" => power_off(arg(2)),
                    "off" => {
                        let ret = off(arg(2), |k| ARGV_TEXT + 0x10 * k as u32);
                        world::WORLD.with(|w| w.borrow_mut().events.push(format!("ret {ret:#x}")));
                    }
                    other => panic!("{name}: call {other}"),
                }));
                if let Err(e) = result {
                    assert!(e.is::<Stop>(), "{name}: unexpected panic");
                }
                let got = WORLD.with(|w| std::mem::take(&mut w.borrow_mut().events));
                assert_eq!(got, expected, "{name}: {}", lines[i - expected.len() - 1]);
            }
            other => panic!("{name}: line {other}"),
        }
    }
}

#[test]
fn the_routines_do_what_sgis_do() {
    let text = include_str!("../tests/power_off_reset_stock.txt");
    let mut ran = 0;
    let mut current: Option<(&str, Vec<&str>)> = None;
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        if let Some(name) = line.strip_prefix("scenario ") {
            current = Some((name, Vec::new()));
        } else if line == "end" {
            let (name, lines) = current.take().unwrap();
            run_scenario(name, &lines);
            ran += 1;
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    assert!(ran >= 50, "only {ran} scenarios");
}
