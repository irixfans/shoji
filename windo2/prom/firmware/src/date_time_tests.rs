//! The date and clock routines against SGI's, recorded under Unicorn (tests/record/date_time_stock.py).
//! Each scenario's inputs are applied to the clock model and memory, each call runs, and the transcript of
//! clock accesses, console text, return values and the memory afterwards must equal the recording line for line.

use crate::date_time;
use crate::date_time::ext;

const STOCK: &str = include_str!("../tests/date_time_stock.txt");

/// Lines the recorder writes as inputs; the Rust applies them without echoing.
fn is_input(line: &str) -> bool {
    ["clock ", "reg ", "busy ", "text ", "word ", "bytes ", "time-in "].iter().any(|p| line.starts_with(p))
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()
}

fn bcd(n: u32) -> u8 {
    (((n / 10) << 4) | (n % 10)) as u8
}

fn put_bytes(at: u32, bytes: &[u8]) {
    for (i, b) in bytes.iter().enumerate() {
        ext::w8(at + i as u32, *b);
    }
}

/// The clock's time-of-day and date registers as the recorder's `clock` line sets them.
fn clock(y: u32, mo: u32, d: u32, h: u32, mi: u32, s: u32) {
    ext::WORLD.with(|w| {
        let mut w = w.borrow_mut();
        for (idx, v) in [(0, s), (2, mi), (4, h), (6, 4), (7, d), (8, mo), (9, y % 100), (0x48, y / 100)] {
            w.regs[idx as usize] = bcd(v);
        }
        w.regs[0x0a] = 0x20;
        w.regs[0x0b] = 0x02;
    });
}

/// The accesses a call made, with runs of identical clock accesses counted, as the recorder writes them.
fn event_lines(events: Vec<ext::Ev>, out: &mut Vec<String>) {
    let mut i = 0;
    while i < events.len() {
        let mut j = i;
        if !matches!(events[i], ext::Ev::Out(_)) {
            while j + 1 < events.len() && events[j + 1] == events[i] {
                j += 1;
            }
        }
        let n = j - i + 1;
        let text = match &events[i] {
            ext::Ev::Rd(r, v) => format!("  rd 0x{r:02x} 0x{v:02x}"),
            ext::Ev::Wr(r, v) => format!("  wr 0x{r:02x} 0x{v:02x}"),
            ext::Ev::Out(s) => format!("  out \"{}\"", s.replace('\n', "\\n")),
        };
        out.push(if n > 1 { format!("{text} x{n}") } else { text });
        i = j + 1;
    }
}

/// Runs the routine at `addr` with the recorder's arguments. None for a routine that returns nothing.
fn dispatch(addr: u32, a: &[u32]) -> Option<u32> {
    let arg = |i: usize| a.get(i).copied().unwrap_or(0);
    Some(match addr {
        0x8102_6610 => date_time::rtc_read_byte_wrapper(arg(0)),
        0x8102_6630 => date_time::bcd_from_binary(arg(0)),
        0x8102_6670 => date_time::rtc_read_all(arg(0) != 0, arg(1)),
        0x8102_6784 => {
            date_time::rtc_init_clock();
            return None;
        }
        0x8100_F2FC => ext::get_time(),
        0x8102_6150 => date_time::set_clock(arg(0)),
        0x8102_63D8 => date_time::seconds_since_epoch(arg(0), arg(1), arg(2)),
        0x8102_650C => date_time::weekday(arg(0) as i32),
        0x8103_A868 => date_time::time_to_seconds(),
        0x8102_6800 => date_time::scratch_read(),
        0x8100_E430 => date_time::parse_date(arg(0), arg(1)) as u32,
        0x8100_E784 => date_time::date_command(arg(0), arg(1), arg(2), arg(3)),
        0x8100_E888 => date_time::epoch_command(),
        _ => panic!("no routine at {addr:#x}"),
    })
}

/// The Rust's transcript of the fixture: the same lines in the same order.
fn transcript() -> Vec<String> {
    let mut out = vec![];
    for raw in STOCK.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        if is_input(raw) {
            let f: Vec<&str> = raw.split_whitespace().collect();
            match f[0] {
                "clock" => {
                    let v: Vec<u32> = f[1..].iter().map(|s| s.parse().unwrap()).collect();
                    clock(v[0], v[1], v[2], v[3], v[4], v[5]);
                }
                "reg" => ext::WORLD.with(|w| w.borrow_mut().regs[hex(f[1]) as usize] = hex(f[2]) as u8),
                "busy" => ext::WORLD.with(|w| w.borrow_mut().busy = f[1].parse().unwrap()),
                "text" => {
                    let text = raw.split('"').nth(1).unwrap();
                    let mut bytes = text.as_bytes().to_vec();
                    bytes.push(0);
                    put_bytes(hex(f[1]), &bytes);
                }
                "word" => put_bytes(hex(f[1]), &hex(f[2]).to_be_bytes()),
                "bytes" => {
                    let bytes: Vec<u8> = f[2..].iter().map(|s| hex(s) as u8).collect();
                    put_bytes(hex(f[1]), &bytes);
                }
                "time-in" => {
                    let fields: Vec<u8> = f[2..].iter().flat_map(|s| (hex(s) as u16).to_be_bytes()).collect();
                    put_bytes(hex(f[1]), &fields);
                }
                _ => unreachable!(),
            }
            continue;
        }
        if raw.starts_with(' ') {
            // What the stock run produced: the transcript computes it, so the line is not a command.
            continue;
        }
        let f: Vec<&str> = raw.split_whitespace().collect();
        out.push(raw.to_string());
        match f[0] {
            "scenario" => ext::reset(),
            "call" => {
                let addr = hex(f[1]);
                let args: Vec<u32> = f[2..].iter().map(|s| hex(s)).collect();
                ext::WORLD.with(|w| w.borrow_mut().events.clear());
                let ret = dispatch(addr, &args);
                let events = ext::WORLD.with(|w| std::mem::take(&mut w.borrow_mut().events));
                event_lines(events, &mut out);
                if let Some(v) = ret {
                    out.push(format!("  ret 0x{v:x}"));
                }
            }
            "dump-time" => {
                let at = hex(f[1]);
                let fields: Vec<String> = (0..7).map(|i| format!("0x{:x}", ext::r16(at + 2 * i))).collect();
                out.push(format!("  time {}", fields.join(" ")));
            }
            "dump-bytes" => {
                let at = hex(f[1]);
                let n: u32 = f[2].parse().unwrap();
                let bytes: Vec<String> = (0..n).map(|i| format!("0x{:02x}", ext::r8(at + i))).collect();
                out.push(format!("  bytes {}", bytes.join(" ")));
            }
            "regs" => {
                let values: Vec<String> = f[1..]
                    .iter()
                    .map(|s| format!("0x{:02x}", ext::WORLD.with(|w| w.borrow().regs[hex(s) as usize])))
                    .collect();
                out.push(format!("  reg {}", values.join(" ")));
            }
            other => panic!("unknown fixture line {other}"),
        }
    }
    out
}

#[test]
fn date_time_matches_stock_transcript() {
    let want: Vec<&str> = STOCK.lines().filter(|l| !l.starts_with('#') && !l.is_empty() && !is_input(l)).collect();
    let got = transcript();
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert_eq!(g, w, "transcript line {}", i + 1);
    }
    assert_eq!(got.len(), want.len(), "transcript length");
}
